# Changelog

All notable changes to `screenful` are documented here.

## To be released

## v0.3.0 - 2026-11-30

### Added

- Runnable `progress_spinner` example showing the progress bar and spinner
  widgets with the event runner.

## v0.2.0 - 2026-11-30

### Added

- A crossterm event runner (`screenful::runner::Runner`) that maps events to
  backend-agnostic `Input`, dispatches them to mounted components, redraws only
  when a component handles an event, and restores the terminal on exit.
- Reconciler hooks and tree features: `use_memo`, effect cleanup, fragments,
  input dispatch, `render_root`, `draw_current`, and cleanup on unmount.
- Ink-inspired widgets `TextInput`, `Select`, `Spinner`, and `Progress`, with
  state helpers that accept the same `Input` enum used by the reconciler.
- A migration guide in `docs/MIGRATION.md` and a screenful-specific CI workflow.

### Changed

- Raised the minimum supported Rust version to `1.65.0` for `let-else` syntax
  used by the reconciler and runner.
- Refreshed README and crate documentation for the event runner and the new
  retained/reconciled APIs.

### Note

A pre-reset artifact was published during the migration before the version was
reset. Use `0.3.0` or newer; that artifact is not part of this changelog.

## v0.1.0 - 2026-11-30

Initial `screenful` release: the version line was reset and the project was
rebranded from `tui-rs` to `screenful`.

### Added

- Pure-Rust flexbox layout (`screenful::layout::flex`) with Ink-style vocabulary:
  `flex_direction`, `flex_grow`/`flex_shrink`, gaps, padding, margin,
  justification, alignment, wrapping, and absolute positioning. No Yoga or
  other layout dependency.
- A `Flex` container and the initial Ink-inspired widgets: `Button`, `Link`,
  `Newline`, `ScrollBox`, and `Spacer`.
- A retained render model (`Runtime`) for component/state/effect applications.
- A React-style `Reconciler` with keyed child matching, component identity and
  state preservation, patches/stats, effects, and incremental commits to a
  retained buffer.

### Changed

- Rebranded the crate, documentation, examples, and repository links to
  `https://github.com/discoveryos/screenful`.
- Reset the crate version to `0.1.0` and updated docs.rs metadata.
