//! React-style reconciler demo: keyed components keep their state when their
//! order changes, and effects run after commit.
//!
//! Press any key to reorder the two counters; press `q` to quit.

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use screenful::{
    backend::{Backend, CrosstermBackend},
    layout::flex::{Edges, FlexStyle, Gutter},
    retained::{BoxElement, Component, ComponentElement, Context, Element, Reconciler, TextElement},
    widgets::Borders,
    Terminal,
};
use std::{cell::RefCell, error::Error, io, rc::Rc};

struct Counter(&'static str);

impl Component for Counter {
    fn render(&mut self, ctx: &mut Context) -> Element {
        let renders = ctx.use_state("renders", 0usize);
        renders.update(|value| *value += 1);
        TextElement::new(format!("{}: renders={}", self.0, renders.get()))
            .key(self.0)
            .into()
    }
}

struct App {
    events: Rc<RefCell<Vec<String>>>,
}

impl Component for App {
    fn render(&mut self, ctx: &mut Context) -> Element {
        let frame = ctx.use_state("frame", 0usize);
        frame.update(|value| *value += 1);
        let current = frame.get();

        let events = self.events.clone();
        ctx.use_effect("commit", current as u64, move || {
            events.borrow_mut().push(format!("commit {}", current));
        });

        let (first, second) = if current % 2 == 0 {
            ("a", "b")
        } else {
            ("b", "a")
        };

        BoxElement::new(
            FlexStyle::default()
                .padding(Edges::all(1.0))
                .gap(Gutter::Row, 1.0),
        )
        .title(" screenful reconciler ")
        .borders(Borders::ALL)
        .child(
            TextElement::new("press any key to reorder keyed components · q to quit")
                .key("hint")
                .into(),
        )
        .child(ComponentElement::new(Counter(first)).key(first).into())
        .child(ComponentElement::new(Counter(second)).key(second).into())
        .child(
            TextElement::new(format!(
                "frame {} · effects {} · last patch: {:?}",
                current,
                self.events.borrow().len(),
                "see Reconciler::stats()"
            ))
            .key("status")
            .into(),
        )
        .into()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let events = Rc::new(RefCell::new(Vec::new()));
    let mut reconciler = Reconciler::new();
    let result = run(&mut terminal, &mut reconciler, events);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;
    if let Err(err) = result {
        println!("{:?}", err);
    }
    Ok(())
}

fn run<B: Backend>(
    terminal: &mut Terminal<B>,
    reconciler: &mut Reconciler,
    events: Rc<RefCell<Vec<String>>>,
) -> io::Result<()> {
    loop {
        reconciler.draw(
            terminal,
            ComponentElement::new(App {
                events: events.clone(),
            })
            .into(),
        )?;
        if let Event::Key(key) = event::read()? {
            if key.code == KeyCode::Char('q') {
                return Ok(());
            }
        }
    }
}
