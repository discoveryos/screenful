# screenful

> a screenful of UI

[![Build Status](https://github.com/discoveryos/screenful/workflows/CI/badge.svg)](https://github.com/discoveryos/screenful/actions?query=workflow%3ACI+)
[![Crate Status](https://img.shields.io/crates/v/screenful.svg)](https://crates.io/crates/screenful)
[![Docs Status](https://docs.rs/screenful/badge.svg)](https://docs.rs/crate/screenful/)

`screenful` is a [Rust](https://www.rust-lang.org) library to build rich terminal
user interfaces and dashboards. It is heavily inspired by the `Javascript`
library [blessed-contrib](https://github.com/yaronn/blessed-contrib) and the
`Go` library [termui](https://github.com/gizak/termui).

The library supports multiple backends:
  - [crossterm](https://github.com/crossterm-rs/crossterm) [default]
  - [termion](https://github.com/ticki/termion)

The immediate-mode `Frame` API builds all widgets for each frame and diffs
terminal cells, minimizing ANSI escape sequences. For dynamic interfaces,
`screenful::retained` adds a second model: components with state and effects, a
React-style keyed reconciler, and incremental commits to a retained buffer.

Crossterm applications can use `screenful::runner::Runner` to own terminal
setup, event polling, dispatch, and teardown. Components handle a
backend-agnostic `screenful::retained::Input` and request a redraw by returning
`true` from `on_event`.

### Rust version requirements

Since version 0.2.0, `screenful` requires **rustc version 1.65.0 or greater**.

### [Documentation](https://docs.rs/screenful)

### Demo

The demo can be run with all available backends.

```
# crossterm
cargo run --example demo --release -- --tick-rate 200
# termion
cargo run --example demo --no-default-features --features=termion --release -- --tick-rate 200
```

where `tick-rate` is the UI refresh rate in ms.

The UI code is in [examples/demo/ui.rs](https://github.com/discoveryos/screenful/blob/main/examples/demo/ui.rs) while the
application state is in [examples/demo/app.rs](https://github.com/discoveryos/screenful/blob/main/examples/demo/app.rs).

If the user interface contains glyphs that are not displayed correctly by your terminal, you may want to run
the demo without those symbols:

```
cargo run --example demo --release -- --tick-rate 200 --enhanced-graphics false
```

### Widgets

The library comes with the following list of widgets:

  * [Block](https://github.com/discoveryos/screenful/blob/main/examples/block.rs)
  * [Gauge](https://github.com/discoveryos/screenful/blob/main/examples/gauge.rs)
  * [Sparkline](https://github.com/discoveryos/screenful/blob/main/examples/sparkline.rs)
  * [Chart](https://github.com/discoveryos/screenful/blob/main/examples/chart.rs)
  * [BarChart](https://github.com/discoveryos/screenful/blob/main/examples/barchart.rs)
  * [List](https://github.com/discoveryos/screenful/blob/main/examples/list.rs)
  * [Table](https://github.com/discoveryos/screenful/blob/main/examples/table.rs)
  * [Paragraph](https://github.com/discoveryos/screenful/blob/main/examples/paragraph.rs)
  * [Canvas (with line, point cloud, map)](https://github.com/discoveryos/screenful/blob/main/examples/canvas.rs)
  * [Tabs](https://github.com/discoveryos/screenful/blob/main/examples/tabs.rs)
  * [Flex](https://github.com/discoveryos/screenful/blob/main/examples/flex.rs) — flexbox container (dependency-free)
  * Ink-inspired components: `Button`, `Link`, `Newline`, `Progress`, `ScrollBox`, `Select`, `Spacer`, `Spinner`, `TextInput`

### Flexbox layout

`screenful::layout::flex` is a pure-Rust flexbox solver with the same vocabulary
as Ink's layout adapter: `flex_direction`, `flex_grow`/`flex_shrink`, `gap`,
`padding`, `margin`, `justify_content`, `align_items`, wrapping and absolute
positioning. No Yoga or other layout dependency is required.

```rust
use screenful::layout::flex::{FlexStyle, Justify};
use screenful::widgets::{Block, Borders, Flex, Widget};

let ui = Flex::row()
    .style(FlexStyle::default().justify_content(Justify::Center))
    .child(FlexStyle::default().width(20), |area, buf| {
        Block::default().borders(Borders::ALL).render(area, buf);
    })
    .spacer()
    .child(FlexStyle::default().width(10), |area, buf| {
        Block::default().title("Side").borders(Borders::ALL).render(area, buf);
    });
```

Run `cargo run --example flex` for a full demo. Click on each item to see the
source of the example. Run the examples with with 
cargo (e.g. to run the gauge example `cargo run --example gauge`), and quit by pressing `q`.

### Retained UI and React-style reconciler

`screenful::retained` adds a second render model next to the immediate-mode
`Frame` API. Implement `Component`, return an `Element` tree, and let
`Reconciler` diff it against the previous frame:

```rust
use screenful::layout::Rect;
use screenful::retained::{Component, ComponentElement, Context, Element,
                          Reconciler, TextElement};

struct Counter;

impl Component for Counter {
    fn render(&mut self, ctx: &mut Context) -> Element {
        let count = ctx.use_state("count", 0usize);
        count.update(|value| *value += 1);
        TextElement::new(format!("renders: {}", count.get())).into()
    }
}

let mut reconciler = Reconciler::new();
reconciler.render(ComponentElement::new(Counter).into(), Rect::new(0, 0, 20, 1));
```

The reconciler matches children by `key` and type, reuses component instances
(so hooks keep their state across reorders), reports minimal changes through
`patches()`/`stats()`, commits only changed fibers to a retained buffer, and
runs `use_effect` callbacks after commit. It also supports fragments,
`use_memo`, and effect cleanup. The simpler `Runtime` type provides the same
component/state/effect model without keyed diffing. Run
`cargo run --example retained` for an interactive demo.

### Event runner

`screenful::runner::Runner` wires crossterm input into the reconciler. It maps
key, mouse, resize, and tick events to `Input`, dispatches them to mounted
components, redraws only when a component handles an event, and restores the
terminal on exit.

```rust,no_run
use screenful::retained::{Component, Context, Element, Input, TextElement};
use screenful::runner::Runner;
use std::time::Duration;

struct App;

impl Component for App {
    fn render(&mut self, _ctx: &mut Context) -> Element {
        TextElement::new("press q to quit").into()
    }

    fn on_event(&mut self, event: &Input) -> bool {
        matches!(event, Input::Key('+'))
    }
}

fn main() -> std::io::Result<()> {
    let mut app = Runner::new(App, Duration::from_millis(100))?;
    app.run()
}
```

Run `cargo run --example event_runner` for a complete demo. The runner is
available with the default `crossterm` feature.

### More Ink-style widgets

Alongside `Button`, `Link`, `Newline`, `ScrollBox`, and `Spacer`, the widget
module provides `TextInput`, `Select`, `Spinner`, and `Progress`. The stateful
widgets expose `handle_input` helpers that accept the same `Input` enum used by
the reconciler, so they work with the event runner without backend-specific
code. Run `cargo run --example progress_spinner` for a combined demo.

You can run all examples by running `cargo make run-examples` (require
`cargo-make` that can be installed with `cargo install cargo-make`).

### Alternatives

You might want to checkout [Cursive](https://github.com/gyscos/Cursive) for an
alternative solution to build text user interfaces in Rust.

## License

[MIT](LICENSE)
