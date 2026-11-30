//! Progress bar and spinner demo using the Ink-style widgets with the event
//! runner and the reconciler.
//!
//! Ticks advance the spinner and the progress bar; `+` / `-` adjust progress;
//! press `q` or `Escape` to quit.

use screenful::layout::flex::{Edges, FlexStyle, Gutter};
use screenful::retained::{
    BoxElement, Component, Context, Element, Input, RawElement, TextElement,
};
use screenful::runner::Runner;
use screenful::widgets::{
    Borders, Progress, Spinner, SpinnerState, StatefulWidget, Widget,
};
use std::{cell::RefCell, io, rc::Rc, time::Duration};

struct Demo {
    progress: Rc<RefCell<f64>>,
    spinner: Rc<RefCell<SpinnerState>>,
}

impl Component for Demo {
    fn render(&mut self, ctx: &mut Context) -> Element {
        let frames = ctx.use_state("frames", 0u64);
        frames.update(|value| *value += 1);

        let progress = self.progress.clone();
        let spinner = self.spinner.clone();

        BoxElement::new(
            FlexStyle::default()
                .padding(Edges::all(1.0))
                .gap(Gutter::Row, 1.0),
        )
        .title(" progress + spinner ")
        .borders(Borders::ALL)
        .child(TextElement::new(format!("frames: {}", frames.get())).into())
        .child(
            RawElement::new(FlexStyle::default().width(30).height(1), move |area, buf| {
                Progress::new(*progress.borrow())
                    .label("working")
                    .render(area, buf);
            })
            .into(),
        )
        .child(
            RawElement::new(FlexStyle::default().width(2).height(1), move |area, buf| {
                StatefulWidget::render(
                    Spinner::braille(),
                    area,
                    buf,
                    &mut spinner.borrow_mut(),
                );
            })
            .into(),
        )
        .child(TextElement::new("+ / - adjust progress · q to quit").into())
        .into()
    }

    fn on_event(&mut self, event: &Input) -> bool {
        match event {
            Input::Tick => {
                self.spinner.borrow_mut().handle_input(event);
                let mut progress = self.progress.borrow_mut();
                *progress = (*progress + 0.01).min(1.0);
                true
            }
            Input::Key('+') => {
                let mut progress = self.progress.borrow_mut();
                *progress = (*progress + 0.1).min(1.0);
                true
            }
            Input::Key('-') => {
                let mut progress = self.progress.borrow_mut();
                *progress = (*progress - 0.1).max(0.0);
                true
            }
            _ => false,
        }
    }
}

fn main() -> io::Result<()> {
    let app = Demo {
        progress: Rc::new(RefCell::new(0.25)),
        spinner: Rc::new(RefCell::new(SpinnerState::default())),
    };
    let mut runner = Runner::new(app, Duration::from_millis(100))?;
    runner.run()
}
