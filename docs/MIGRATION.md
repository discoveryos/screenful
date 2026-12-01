# Migrating to screenful

`screenful` is the successor to `tui-rs` in this repository. It is not a fork:
the crate, documentation, and examples have been rebranded in place, and new
Ink-inspired APIs have been added.

## Dependency and imports

```diff
- tui = "..."
+ screenful = "0.3"
```

```diff
- use tui::{backend::CrosstermBackend, widgets::Block, Terminal};
+ use screenful::{backend::CrosstermBackend, widgets::Block, Terminal};
```

The backend features are unchanged: `crossterm` is enabled by default; use
`default-features = false, features = ["termion"]` for termion.

Repository and docs links now point to:

- <https://github.com/discoveryos/screenful>
- <https://docs.rs/screenful>

## Immediate-mode code

Existing `Frame`/`Widget` code continues to work; only the crate name changes.
The same buffered-diff drawing model is still available:

```rust
use screenful::backend::TestBackend;
use screenful::widgets::{Block, Borders, Widget};
use screenful::Terminal;

let mut terminal = Terminal::new(TestBackend::new(20, 5)).unwrap();
terminal.draw(|f| {
    f.render_widget(
        Block::default().title("screenful").borders(Borders::ALL),
        f.size(),
    );
}).unwrap();
```

## New layout API

For Ink-like layout, use `screenful::layout::flex` and the `Flex` widget
instead of nesting `Layout`/`Constraint` calls:

```diff
- let chunks = Layout::default()
-     .direction(Direction::Horizontal)
-     .constraints([Constraint::Percentage(50), Constraint::Percentage(50)].as_ref())
-     .split(area);
+ let ui = screenful::widgets::Flex::row()
+     .child(screenful::layout::flex::FlexStyle::default().flex_grow(1.0), |a, b| {
+         screenful::widgets::Block::default().borders(screenful::widgets::Borders::ALL).render(a, b)
+     })
+     .child(screenful::layout::flex::FlexStyle::default().flex_grow(1.0), |a, b| {
+         screenful::widgets::Block::default().borders(screenful::widgets::Borders::ALL).render(a, b)
+     });
```

`FlexStyle` uses the same vocabulary as Ink: `flex_grow`, `flex_shrink`,
`padding`, `gap`, `justify_content`, `align_items`, and `flex_direction`. The
solver is pure Rust; no Yoga dependency is required.

## Retained and reconciled UI

New applications can use `screenful::retained` instead of rebuilding widgets on
every frame:

```rust
use screenful::layout::flex::FlexStyle;
use screenful::retained::{BoxElement, Component, Context, Element, TextElement};

struct Hello;

impl Component for Hello {
    fn render(&mut self, ctx: &mut Context) -> Element {
        let count = ctx.use_state("count", 0usize);
        BoxElement::new(FlexStyle::default())
            .child(TextElement::new(format!("renders: {}", count.get())).into())
            .into()
    }
}
```

- `Runtime<C>` is the simple component/state/effect model.
- `Reconciler` adds keyed children, fragments, `use_memo`, effect cleanup,
  patches, and retained-buffer commits.

## Input and event loop

`screenful::runner::Runner` handles crossterm setup, event polling, dispatch,
and teardown. Implement `Component::on_event` and return `true` when a redraw
is required:

```rust,ignore
use screenful::retained::{Component, Context, Element, Input, TextElement};

struct App;

impl Component for App {
    fn render(&mut self, _ctx: &mut Context) -> Element {
        TextElement::new("press q to quit").into()
    }

    fn on_event(&mut self, event: &Input) -> bool {
        matches!(event, Input::Key('+'))
    }
}

let mut app = screenful::runner::Runner::new(
    App,
    std::time::Duration::from_millis(100),
)?;
app.run()?;
```

## Version note

An earlier pre-reset package was published before the version reset. Prefer
`0.3.1` or newer; the pre-reset artifact is not the current release line.
