//! A small crossterm event runner for retained applications.
//!
//! [`Runner`] owns terminal setup/teardown, maps crossterm events to the
//! backend-agnostic [`Input`](crate::retained::Input), dispatches them through
//! a [`Reconciler`](crate::retained::Reconciler), and redraws only when a
//! component reports that it handled an event.
//!
//! ```rust,no_run
//! use screenful::retained::{Component, Context, Element, TextElement};
//! use screenful::runner::Runner;
//! use std::io;
//! use std::time::Duration;
//!
//! struct Hello;
//!
//! impl Component for Hello {
//!     fn render(&mut self, _ctx: &mut Context) -> Element {
//!         TextElement::new("press q to quit").into()
//!     }
//! }
//!
//! fn main() -> io::Result<()> {
//!     let mut app = Runner::new(Hello, Duration::from_millis(100))?;
//!     app.run()
//! }
//! ```

use crate::backend::CrosstermBackend;
use crate::retained::{Component, ComponentElement, Input, Reconciler};
use crate::Terminal;
use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event as CrosstermEvent, KeyCode,
        MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, Write};
use std::marker::PhantomData;
use std::time::Duration;

/// Convert a crossterm event into a component-friendly [`Input`].
///
/// Unknown key codes and paste events are exposed as [`Input::Custom`] using
/// their debug representation, so applications can still react to them.
pub fn map_event(event: CrosstermEvent) -> Option<Input> {
    match event {
        CrosstermEvent::Key(key) => Some(match key.code {
            KeyCode::Char(ch) => Input::Key(ch),
            KeyCode::Esc => Input::Escape,
            KeyCode::Enter => Input::Enter,
            KeyCode::Backspace => Input::Backspace,
            KeyCode::Tab => Input::Tab,
            KeyCode::Up => Input::Up,
            KeyCode::Down => Input::Down,
            KeyCode::Left => Input::Left,
            KeyCode::Right => Input::Right,
            other => Input::Custom(format!("key:{:?}", other)),
        }),
        CrosstermEvent::Mouse(mouse) => match mouse.kind {
            MouseEventKind::Down(_) | MouseEventKind::Drag(_) => Some(Input::Mouse {
                x: mouse.column,
                y: mouse.row,
                pressed: true,
            }),
            MouseEventKind::Up(_) | MouseEventKind::Moved => Some(Input::Mouse {
                x: mouse.column,
                y: mouse.row,
                pressed: false,
            }),
            MouseEventKind::ScrollUp => Some(Input::Custom("scroll:up".to_string())),
            MouseEventKind::ScrollDown => Some(Input::Custom("scroll:down".to_string())),
        },
        CrosstermEvent::Resize(width, height) => Some(Input::Resize { width, height }),
        CrosstermEvent::FocusGained => Some(Input::Custom("focus:gained".to_string())),
        CrosstermEvent::FocusLost => Some(Input::Custom("focus:lost".to_string())),
        other => Some(Input::Custom(format!("{:?}", other))),
    }
}

/// Owns a crossterm terminal, a reconciler, and the event loop for one
/// component tree.
///
/// The initial frame is rendered during construction. After that, `run` polls
/// input and only redraws when [`Component::on_event`] returns `true`.
pub struct Runner<C, W = io::Stdout>
where
    C: Component,
    W: Write,
{
    terminal: Terminal<CrosstermBackend<W>>,
    reconciler: Reconciler,
    tick_rate: Duration,
    active: bool,
    _component: PhantomData<C>,
}

impl<C> Runner<C, io::Stdout>
where
    C: Component,
{
    /// Create a runner over stdout with the given tick interval.
    pub fn new(component: C, tick_rate: Duration) -> io::Result<Self> {
        Self::with_writer(io::stdout(), component, tick_rate)
    }
}

impl<C, W> Runner<C, W>
where
    C: Component,
    W: Write,
{
    /// Create a runner over an arbitrary writer, useful for embedding or tests.
    pub fn with_writer(writer: W, component: C, tick_rate: Duration) -> io::Result<Self> {
        let mut terminal = Terminal::new(CrosstermBackend::new(writer))?;
        enable_raw_mode()?;
        if let Err(err) = execute!(
            terminal.backend_mut(),
            EnterAlternateScreen,
            EnableMouseCapture
        ) {
            let _ = disable_raw_mode();
            return Err(err);
        }

        let mut reconciler = Reconciler::new();
        if let Err(err) = reconciler.draw(&mut terminal, ComponentElement::new(component).into()) {
            let _ = disable_raw_mode();
            let _ = execute!(
                terminal.backend_mut(),
                LeaveAlternateScreen,
                DisableMouseCapture
            );
            return Err(err);
        }

        Ok(Runner {
            terminal,
            reconciler,
            tick_rate,
            active: true,
            _component: PhantomData,
        })
    }

    /// Change how often [`Input::Tick`] is delivered while waiting for events.
    pub fn set_tick_rate(&mut self, tick_rate: Duration) {
        self.tick_rate = tick_rate;
    }

    /// Access the reconciler to inspect stats, patches, or the retained buffer.
    pub fn reconciler(&self) -> &Reconciler {
        &self.reconciler
    }

    /// Mutable access to the reconciler.
    pub fn reconciler_mut(&mut self) -> &mut Reconciler {
        &mut self.reconciler
    }

    /// Access the underlying terminal.
    pub fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<W>> {
        &mut self.terminal
    }

    /// Run until `q` or `Escape` is pressed.
    pub fn run(&mut self) -> io::Result<()> {
        self.run_until(|input| matches!(input, Input::Key('q') | Input::Escape))
    }

    /// Run until `should_quit` accepts an event. The predicate runs before the
    /// event is dispatched to components.
    pub fn run_until<F>(&mut self, mut should_quit: F) -> io::Result<()>
    where
        F: FnMut(&Input) -> bool,
    {
        let result = self.event_loop(&mut should_quit);
        let restored = self.restore();
        result.and(restored)
    }

    fn event_loop<F>(&mut self, should_quit: &mut F) -> io::Result<()>
    where
        F: FnMut(&Input) -> bool,
    {
        loop {
            if event::poll(self.tick_rate)? {
                let Some(input) = map_event(event::read()?) else {
                    continue;
                };
                if should_quit(&input) {
                    return Ok(());
                }
                if self.reconciler.dispatch(&input) {
                    self.reconciler.draw_current(&mut self.terminal)?;
                }
            } else if self.reconciler.dispatch(&Input::Tick) {
                self.reconciler.draw_current(&mut self.terminal)?;
            }
        }
    }

    fn restore(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        self.active = false;
        let raw = disable_raw_mode();
        let screen = execute!(
            self.terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture
        );
        let cursor = self.terminal.show_cursor();
        raw.and(screen).and(cursor)
    }

}

impl<C, W> Drop for Runner<C, W>
where
    C: Component,
    W: Write,
{
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyModifiers, MouseButton, MouseEvent};

    #[test]
    fn maps_keys_to_input() {
        assert_eq!(
            map_event(CrosstermEvent::Key(KeyEvent::new(
                KeyCode::Char('x'),
                KeyModifiers::empty()
            ))),
            Some(Input::Key('x'))
        );
        assert_eq!(
            map_event(CrosstermEvent::Key(KeyEvent::new(
                KeyCode::Esc,
                KeyModifiers::empty()
            ))),
            Some(Input::Escape)
        );
        assert_eq!(
            map_event(CrosstermEvent::Key(KeyEvent::new(
                KeyCode::F(1),
                KeyModifiers::empty()
            ))),
            Some(Input::Custom("key:F(1)".to_string()))
        );
    }

    #[test]
    fn maps_mouse_and_resize_events() {
        let mouse = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 4,
            row: 7,
            modifiers: KeyModifiers::empty(),
        };
        assert_eq!(
            map_event(CrosstermEvent::Mouse(mouse)),
            Some(Input::Mouse {
                x: 4,
                y: 7,
                pressed: true
            })
        );
        assert_eq!(
            map_event(CrosstermEvent::Resize(80, 24)),
            Some(Input::Resize {
                width: 80,
                height: 24
            })
        );
    }
}
