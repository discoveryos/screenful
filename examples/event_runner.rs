//! Event runner demo: a retained component handles `+`/`-` keys and the
//! runner owns terminal setup, polling, redraws, and teardown.
//!
//! Press `+` or `-` to change the count; press `q` or `Escape` to quit.

use screenful::layout::flex::{Edges, FlexStyle, Gutter};
use screenful::retained::{BoxElement, Component, Context, Element, Input, TextElement};
use screenful::runner::Runner;
use screenful::widgets::Borders;
use std::{io, time::Duration};

struct Counter {
    count: u64,
}

impl Component for Counter {
    fn render(&mut self, ctx: &mut Context) -> Element {
        let renders = ctx.use_state("renders", 0u64);
        renders.update(|value| *value += 1);
        BoxElement::new(
            FlexStyle::default()
                .padding(Edges::all(1.0))
                .gap(Gutter::Row, 1.0),
        )
        .title(" screenful event runner ")
        .borders(Borders::ALL)
        .child(
            TextElement::new(format!(
                "count: {}  (renders: {})",
                self.count,
                renders.get()
            ))
            .into(),
        )
        .child(TextElement::new("+ / - to change · q to quit").into())
        .into()
    }

    fn on_event(&mut self, event: &Input) -> bool {
        match event {
            Input::Key('+') => {
                self.count = self.count.saturating_add(1);
                true
            }
            Input::Key('-') => {
                self.count = self.count.saturating_sub(1);
                true
            }
            _ => false,
        }
    }
}

fn main() -> io::Result<()> {
    let mut app = Runner::new(Counter { count: 0 }, Duration::from_millis(100))?;
    app.run()
}
