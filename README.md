# screenful

> a screenful of UI

[![Build Status](https://github.com/discoveryos/screenful/workflows/CI/badge.svg)](https://github.com/discoveryos/screenful/actions?query=workflow%3ACI+)
[![Crate Status](https://img.shields.io/crates/v/screenful.svg)](https://crates.io/crates/screenful)
[![Docs Status](https://docs.rs/screenful/badge.svg)](https://docs.rs/crate/screenful/)

<img src="./assets/demo.gif" alt="Demo cast under Linux Termite with Inconsolata font 12pt">

`screenful` is a [Rust](https://www.rust-lang.org) library to build rich terminal
user interfaces and dashboards. It is heavily inspired by the `Javascript`
library [blessed-contrib](https://github.com/yaronn/blessed-contrib) and the
`Go` library [termui](https://github.com/gizak/termui).

The library supports multiple backends:
  - [crossterm](https://github.com/crossterm-rs/crossterm) [default]
  - [termion](https://github.com/ticki/termion)

The library is based on the principle of immediate rendering with intermediate
buffers. This means that at each new frame you should build all widgets that are
supposed to be part of the UI. While providing a great flexibility for rich and
interactive UI, this may introduce overhead for highly dynamic content. So, the
implementation try to minimize the number of ansi escapes sequences generated to
draw the updated UI. In practice, given the speed of `Rust` the overhead rather
comes from the terminal emulator than the library itself.

Moreover, the library does not provide any input handling nor any event system and
you may rely on the previously cited libraries to achieve such features.

### Rust version requirements

Since version 0.17.0, `screenful` requires **rustc version 1.56.1 or greater**.

### [Documentation](https://docs.rs/screenful)

### Demo

The demo shown in the gif can be run with all available backends.

```
# crossterm
cargo run --example demo --release -- --tick-rate 200
# termion
cargo run --example demo --no-default-features --features=termion --release -- --tick-rate 200
```

where `tick-rate` is the UI refresh rate in ms.

The UI code is in [examples/demo/ui.rs](https://github.com/discoveryos/screenful/blob/master/examples/demo/ui.rs) while the
application state is in [examples/demo/app.rs](https://github.com/discoveryos/screenful/blob/master/examples/demo/app.rs).

If the user interface contains glyphs that are not displayed correctly by your terminal, you may want to run
the demo without those symbols:

```
cargo run --example demo --release -- --tick-rate 200 --enhanced-graphics false
```

### Widgets

The library comes with the following list of widgets:

  * [Block](https://github.com/discoveryos/screenful/blob/master/examples/block.rs)
  * [Gauge](https://github.com/discoveryos/screenful/blob/master/examples/gauge.rs)
  * [Sparkline](https://github.com/discoveryos/screenful/blob/master/examples/sparkline.rs)
  * [Chart](https://github.com/discoveryos/screenful/blob/master/examples/chart.rs)
  * [BarChart](https://github.com/discoveryos/screenful/blob/master/examples/barchart.rs)
  * [List](https://github.com/discoveryos/screenful/blob/master/examples/list.rs)
  * [Table](https://github.com/discoveryos/screenful/blob/master/examples/table.rs)
  * [Paragraph](https://github.com/discoveryos/screenful/blob/master/examples/paragraph.rs)
  * [Canvas (with line, point cloud, map)](https://github.com/discoveryos/screenful/blob/master/examples/canvas.rs)
  * [Tabs](https://github.com/discoveryos/screenful/blob/master/examples/tabs.rs)

Click on each item to see the source of the example. Run the examples with with 
cargo (e.g. to run the gauge example `cargo run --example gauge`), and quit by pressing `q`.

You can run all examples by running `cargo make run-examples` (require
`cargo-make` that can be installed with `cargo install cargo-make`).

### Alternatives

You might want to checkout [Cursive](https://github.com/gyscos/Cursive) for an
alternative solution to build text user interfaces in Rust.

## License

[MIT](LICENSE)
