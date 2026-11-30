# Changelog

All notable changes to `screenful` are documented here.

## To be released

## v0.1.0 - 2026-11-30

`screenful` is a screenful of UI: an Ink-inspired terminal UI toolkit with a
dependency-free flexbox layout, retained rendering, and a React-style
reconciler. This release resets the version line to `0.1.0`.

### Added

- Pure-Rust flexbox layout (`screenful::layout::flex`) with Ink-style vocabulary:
  `flex_direction`, `flex_grow`/`flex_shrink`, gaps, padding, margin,
  justification, alignment, wrapping, and absolute positioning. No Yoga or
  other layout dependency.
- A `Flex` container and Ink-inspired widgets: `Button`, `Link`, `Newline`,
  `ScrollBox`, `Spacer`, `TextInput`, `Select`, `Spinner`, and `Progress`.
- A retained render model (`Runtime`) for component/state/effect applications.
- A React-style `Reconciler` with keyed child matching, component identity and
  state preservation, patches/stats, effect cleanup, memoization, fragments,
  input dispatch, and incremental commits to a retained buffer.
- A crossterm event runner (`screenful::runner::Runner`) that maps events to
  backend-agnostic `Input`, dispatches them to components, redraws only on
  change, and restores the terminal on exit.
- Migration notes in `docs/MIGRATION.md` and a screenful-specific CI workflow.

### Changed

- Rebranded the crate, documentation, examples, and repository links from
  `tui-rs`/`tui` to `screenful` (`https://github.com/discoveryos/screenful`).
- Reset the crate version to `0.1.0` and updated docs.rs metadata.
- Raised the minimum supported Rust version to `1.65.0` for `let-else` syntax
  used by the reconciler and runner.

### Note

A pre-reset artifact was published during the migration before the version was
reset. Use `0.1.0` or newer; that artifact is not part of this changelog.
