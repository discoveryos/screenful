//! Small Ink-inspired widgets ported from `qubrix-code/src/ink/components`.
//!
//! These are plain [`Widget`] / [`StatefulWidget`] implementations, so they
//! work both inside a [`Flex`](crate::widgets::Flex) container and with the
//! original `Frame::render_widget` API.

use crate::buffer::Buffer;
use crate::layout::flex::{Dimension, FlexStyle};
use crate::layout::Rect;
use crate::style::{Modifier, Style};
use crate::widgets::{StatefulWidget, Widget};
use crate::retained::Input;
use std::borrow::Cow;
use std::marker::PhantomData;
use unicode_width::UnicodeWidthStr;

/// Ink's `<Spacer/>`: an empty child that expands along the main axis.
///
/// Use [`Spacer::style`] when adding it to a [`Flex`](crate::widgets::Flex), or
/// render it directly as a no-op widget.
#[derive(Debug, Clone, Copy, Default)]
pub struct Spacer {
    grow: f32,
}

impl Spacer {
    pub fn new() -> Self {
        Spacer { grow: 1.0 }
    }

    pub fn grow(mut self, grow: f32) -> Self {
        self.grow = grow.max(0.0);
        self
    }

    pub fn style(self) -> FlexStyle {
        FlexStyle::default().flex_grow(self.grow)
    }
}

impl Widget for Spacer {
    fn render(self, _area: Rect, _buf: &mut Buffer) {}
}

/// Ink's `<Newline/>`: a full-width flex child that starts a new line.
#[derive(Debug, Clone, Copy, Default)]
pub struct Newline;

impl Newline {
    pub fn new() -> Self {
        Newline
    }

    pub fn style(self) -> FlexStyle {
        FlexStyle::default()
            .width(Dimension::Percent(100.0))
            .height(0)
    }
}

impl Widget for Newline {
    fn render(self, _area: Rect, _buf: &mut Buffer) {}
}

/// Ink's `<Button/>`: a labelled button with an optional focused style.
#[derive(Debug, Clone)]
pub struct Button<'a> {
    label: &'a str,
    focused: bool,
    style: Style,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Button {
            label,
            focused: false,
            style: Style::default(),
        }
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

impl Widget for Button<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let label = self.label;
        let text = format!("[ {} ]", label);
        let style = if self.focused {
            self.style.add_modifier(Modifier::REVERSED)
        } else {
            self.style
        };
        buf.set_stringn(area.x, area.y, &text, area.width as usize, style);
    }
}

/// Ink's `<Link/>`: underlined hyperlink text.
///
/// Ink emits an OSC 8 escape sequence. Terminal cells in `screenful` carry
/// styles rather than raw escape sequences, so the URL is recorded as a
/// underline style; set the URL yourself if your backend supports OSC 8.
#[derive(Debug, Clone)]
pub struct Link<'a> {
    url: &'a str,
    label: &'a str,
    style: Style,
}

impl<'a> Link<'a> {
    pub fn new(url: &'a str, label: &'a str) -> Self {
        Link {
            url,
            label,
            style: Style::default(),
        }
    }

    pub fn url(&self) -> &'a str {
        self.url
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

impl Widget for Link<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let style = self.style.add_modifier(Modifier::UNDERLINED);
        buf.set_stringn(area.x, area.y, self.label, area.width as usize, style);
    }
}

/// State for [`ScrollBox`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ScrollBoxState {
    offset: u16,
}

impl ScrollBoxState {
    pub fn new(offset: u16) -> Self {
        ScrollBoxState { offset }
    }

    pub fn offset(self) -> u16 {
        self.offset
    }

    pub fn scroll_to(&mut self, offset: u16) {
        self.offset = offset;
    }

    pub fn scroll(&mut self, delta: i16) {
        if delta >= 0 {
            self.offset = self.offset.saturating_add(delta as u16);
        } else {
            let amount = (-delta) as u16;
            self.offset = self.offset.saturating_sub(amount);
        }
    }
}

/// Ink's `<ScrollBox/>`: clips content to the visible area and scrolls it by
/// [`ScrollBoxState::offset`].
pub struct ScrollBox<'a> {
    content_height: u16,
    render: Box<dyn Fn(Rect, &mut Buffer) + 'a>,
    _marker: PhantomData<&'a ()>,
}

impl<'a> ScrollBox<'a> {
    pub fn new<F>(content_height: u16, render: F) -> Self
    where
        F: Fn(Rect, &mut Buffer) + 'a,
    {
        ScrollBox {
            content_height,
            render: Box::new(render),
            _marker: PhantomData,
        }
    }
}

impl StatefulWidget for ScrollBox<'_> {
    type State = ScrollBoxState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut ScrollBoxState) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let content_height = self.content_height.max(area.height);
        let mut content = Buffer::empty(Rect {
            x: 0,
            y: 0,
            width: area.width,
            height: content_height,
        });
        let content_area = *content.area();
        (self.render)(content_area, &mut content);

        let max_offset = content_height.saturating_sub(area.height);
        state.offset = state.offset.min(max_offset);

        for y in 0..area.height {
            for x in 0..area.width {
                let cell = content.get(x, state.offset + y).clone();
                *buf.get_mut(area.x + x, area.y + y) = cell;
            }
        }
    }
}

/// Move `index` back to the previous UTF-8 character boundary.
fn previous_boundary(value: &str, index: usize) -> usize {
    let mut index = index.min(value.len());
    if index == 0 {
        return 0;
    }
    index -= 1;
    while index > 0 && !value.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// Move `index` forward to the next UTF-8 character boundary.
fn next_boundary(value: &str, index: usize) -> usize {
    let mut index = (index + 1).min(value.len());
    while index < value.len() && !value.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// State for [`TextInput`]. Cursor offsets are byte indices at UTF-8 character
/// boundaries, so multi-byte characters are edited atomically.
#[derive(Debug, Clone, Default)]
pub struct TextInputState {
    value: String,
    cursor: usize,
}

impl TextInputState {
    pub fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let cursor = value.len();
        TextInputState { value, cursor }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn set_value(&mut self, value: impl Into<String>) {
        self.value = value.into();
        self.cursor = self.value.len();
    }

    pub fn clear(&mut self) {
        self.value.clear();
        self.cursor = 0;
    }

    /// Update the input from a backend-agnostic [`Input`]. Returns `true` when
    /// the value or cursor changed.
    pub fn handle_input(&mut self, event: &Input) -> bool {
        match event {
            Input::Key(ch) if !ch.is_control() => {
                self.value.insert(self.cursor, *ch);
                self.cursor += ch.len_utf8();
                true
            }
            Input::Backspace if self.cursor > 0 => {
                let start = previous_boundary(&self.value, self.cursor);
                self.value.drain(start..self.cursor);
                self.cursor = start;
                true
            }
            Input::Left if self.cursor > 0 => {
                self.cursor = previous_boundary(&self.value, self.cursor);
                true
            }
            Input::Right if self.cursor < self.value.len() => {
                self.cursor = next_boundary(&self.value, self.cursor);
                true
            }
            Input::Custom(key) if key == "key:Home" => {
                let changed = self.cursor != 0;
                self.cursor = 0;
                changed
            }
            Input::Custom(key) if key == "key:End" => {
                let changed = self.cursor != self.value.len();
                self.cursor = self.value.len();
                changed
            }
            _ => false,
        }
    }
}

/// Ink's `<TextInput/>`: a single-line editor with an optional placeholder.
#[derive(Debug, Clone)]
pub struct TextInput<'a> {
    placeholder: &'a str,
    style: Style,
    focused: bool,
}

impl<'a> TextInput<'a> {
    pub fn new() -> Self {
        TextInput {
            placeholder: "",
            style: Style::default(),
            focused: false,
        }
    }

    pub fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

impl Default for TextInput<'_> {
    fn default() -> Self {
        Self::new()
    }
}

impl StatefulWidget for TextInput<'_> {
    type State = TextInputState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut TextInputState) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        state.cursor = state.cursor.min(state.value.len());

        let (text, style) = if state.value.is_empty() {
            (
                Cow::Borrowed(self.placeholder),
                self.style.add_modifier(Modifier::DIM),
            )
        } else {
            let width = area.width as usize;
            let mut start = 0;
            while start < state.cursor {
                if UnicodeWidthStr::width(&state.value[start..state.cursor]) < width {
                    break;
                }
                let next = next_boundary(&state.value, start);
                if next == start {
                    break;
                }
                start = next;
            }
            (Cow::Borrowed(&state.value[start..]), self.style)
        };

        buf.set_stringn(area.x, area.y, text.as_ref(), area.width as usize, style);

        if self.focused {
            let offset = UnicodeWidthStr::width(&state.value[..state.cursor]) as u16;
            let cursor_x = area.x + offset.min(area.width - 1);
            let cell = buf.get_mut(cursor_x, area.y);
            cell.modifier.insert(Modifier::REVERSED);
        }
    }
}

/// State for [`Select`].
#[derive(Debug, Clone, Copy, Default)]
pub struct SelectState {
    selected: usize,
}

impl SelectState {
    pub fn new(selected: usize) -> Self {
        SelectState { selected }
    }

    pub fn selected(self) -> usize {
        self.selected
    }

    pub fn select(&mut self, selected: usize) {
        self.selected = selected;
    }

    pub fn next(&mut self, item_count: usize) {
        if item_count == 0 {
            self.selected = 0;
        } else {
            self.selected = (self.selected + 1) % item_count;
        }
    }

    pub fn previous(&mut self, item_count: usize) {
        if item_count == 0 {
            self.selected = 0;
        } else if self.selected == 0 {
            self.selected = item_count - 1;
        } else {
            self.selected -= 1;
        }
    }

    /// Move the selection from an [`Input`]. Arrow keys and `j`/`k` are
    /// supported, matching common terminal UI conventions.
    pub fn handle_input(&mut self, event: &Input, item_count: usize) -> bool {
        match event {
            Input::Down | Input::Key('j') => {
                self.next(item_count);
                item_count > 1
            }
            Input::Up | Input::Key('k') => {
                self.previous(item_count);
                item_count > 1
            }
            _ => false,
        }
    }
}

/// Ink's `<Select/>`: a highlighted list of choices.
#[derive(Debug, Clone)]
pub struct Select<'a> {
    items: &'a [&'a str],
    style: Style,
    selected_style: Style,
}

impl<'a> Select<'a> {
    pub fn new(items: &'a [&'a str]) -> Self {
        Select {
            items,
            style: Style::default(),
            selected_style: Style::default().add_modifier(Modifier::REVERSED),
        }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn selected_style(mut self, style: Style) -> Self {
        self.selected_style = style;
        self
    }
}

impl StatefulWidget for Select<'_> {
    type State = SelectState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut SelectState) {
        if self.items.is_empty() || area.width == 0 || area.height == 0 {
            return;
        }
        state.selected = state.selected.min(self.items.len() - 1);
        let height = area.height as usize;
        let start = state.selected.saturating_sub(height.saturating_sub(1));
        for (row, index) in (start..self.items.len()).take(height).enumerate() {
            let prefix = if index == state.selected { "> " } else { "  " };
            let text = format!("{}{}", prefix, self.items[index]);
            let style = if index == state.selected {
                self.selected_style
            } else {
                self.style
            };
            buf.set_stringn(area.x, area.y + row as u16, &text, area.width as usize, style);
        }
    }
}

/// State for [`Spinner`]. Each call to [`tick`](Self::tick) advances one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct SpinnerState {
    frame: usize,
}

impl SpinnerState {
    pub fn tick(&mut self) -> usize {
        let frame = self.frame;
        self.frame = self.frame.wrapping_add(1);
        frame
    }

    pub fn frame(self) -> usize {
        self.frame
    }

    /// Advance the spinner when a tick event arrives.
    pub fn handle_input(&mut self, event: &Input) -> bool {
        if *event == Input::Tick {
            self.tick();
            true
        } else {
            false
        }
    }
}

/// Ink's `<Spinner/>`: an animated frame rendered from a sequence of strings.
#[derive(Debug, Clone)]
pub struct Spinner {
    frames: Vec<String>,
    style: Style,
}

impl Spinner {
    pub fn new<I, S>(frames: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Spinner {
            frames: frames.into_iter().map(Into::into).collect(),
            style: Style::default(),
        }
    }

    /// A braille spinner, matching Ink's default frames.
    pub fn braille() -> Self {
        Self::new(["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"])
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::braille()
    }
}

impl Widget for Spinner {
    fn render(self, area: Rect, buf: &mut Buffer) {
        StatefulWidget::render(self, area, buf, &mut SpinnerState::default());
    }
}

impl StatefulWidget for Spinner {
    type State = SpinnerState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut SpinnerState) {
        if self.frames.is_empty() || area.width == 0 || area.height == 0 {
            return;
        }
        let frame = state.frame() % self.frames.len();
        buf.set_stringn(area.x, area.y, &self.frames[frame], area.width as usize, self.style);
    }
}

/// Ink's `<Progress/>`: a bar filled to `ratio` (0.0–1.0).
#[derive(Debug, Clone)]
pub struct Progress<'a> {
    ratio: f64,
    label: &'a str,
    filled_style: Style,
    empty_style: Style,
}

impl<'a> Progress<'a> {
    pub fn new(ratio: f64) -> Self {
        Progress {
            ratio,
            label: "",
            filled_style: Style::default(),
            empty_style: Style::default().add_modifier(Modifier::DIM),
        }
    }

    pub fn label(mut self, label: &'a str) -> Self {
        self.label = label;
        self
    }

    pub fn style(mut self, filled: Style, empty: Style) -> Self {
        self.filled_style = filled;
        self.empty_style = empty;
        self
    }
}

impl Widget for Progress<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let width = area.width as usize;
        let label_width = if self.label.is_empty() {
            0
        } else {
            UnicodeWidthStr::width(self.label) + 1
        };
        let bar_width = width.saturating_sub(label_width);
        let ratio = if self.ratio.is_finite() {
            self.ratio.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let filled = (ratio * bar_width as f64).round() as usize;

        if filled > 0 {
            let filled_text = "█".repeat(filled);
            buf.set_stringn(area.x, area.y, &filled_text, bar_width, self.filled_style);
        }
        let empty_count = bar_width.saturating_sub(filled);
        if empty_count > 0 {
            let empty_text = "░".repeat(empty_count);
            buf.set_stringn(
                area.x + filled as u16,
                area.y,
                &empty_text,
                empty_count,
                self.empty_style,
            );
        }
        if label_width > 0 && bar_width + 1 < width {
            buf.set_stringn(
                area.x + bar_width as u16 + 1,
                area.y,
                self.label,
                width - bar_width - 1,
                Style::default(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Color;

    #[test]
    fn button_renders_label() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        Button::new("OK").render(*buf.area(), &mut buf);
        assert_eq!(buf.get(0, 0).symbol, "[");
        assert_eq!(buf.get(1, 0).symbol, " ");
        assert_eq!(buf.get(2, 0).symbol, "O");
        assert_eq!(buf.get(3, 0).symbol, "K");
    }

    #[test]
    fn link_is_underlined() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        Link::new("https://example.com", "example").render(*buf.area(), &mut buf);
        assert!(buf.get(0, 0).modifier.contains(Modifier::UNDERLINED));
    }

    #[test]
    fn scroll_box_clips_and_scrolls() {
        let widget = ScrollBox::new(5, |area, buf| {
            for y in 0..area.height {
                buf.set_string(
                    area.x,
                    area.y + y,
                    &format!("line {}", y),
                    Style::default().fg(Color::Reset),
                );
            }
        });
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 2));
        let mut state = ScrollBoxState::new(2);
        widget.render(*buf.area(), &mut buf, &mut state);
        let first = buf
            .content()
            .iter()
            .map(|c| c.symbol.as_str())
            .collect::<String>();
        assert!(first.contains('2'));
        assert_eq!(state.offset(), 2);
    }

    #[test]
    fn text_input_edits_utf8_and_renders_a_cursor() {
        let mut state = TextInputState::new("ab");
        assert!(state.handle_input(&Input::Key('é')));
        assert_eq!(state.value(), "abé");
        assert_eq!(state.cursor(), 4);
        assert!(state.handle_input(&Input::Backspace));
        assert_eq!(state.value(), "ab");
        assert!(state.handle_input(&Input::Left));
        assert!(state.handle_input(&Input::Key('X')));
        assert_eq!(state.value(), "aXb");

        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        TextInput::new()
            .focused(true)
            .render(*buf.area(), &mut buf, &mut state);
        let line: String = buf.content().iter().map(|c| c.symbol.as_str()).collect();
        assert!(line.starts_with("aXb"));
        assert!(buf.get(2, 0).modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn select_moves_and_renders_the_highlight() {
        let items = ["red", "green", "blue"];
        let mut state = SelectState::new(1);
        assert!(state.handle_input(&Input::Down, items.len()));
        assert_eq!(state.selected(), 2);
        state.handle_input(&Input::Down, items.len());
        assert_eq!(state.selected(), 0);

        state.select(2);
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 2));
        StatefulWidget::render(Select::new(&items), *buf.area(), &mut buf, &mut state);
        assert_eq!(buf.get(0, 0).symbol, " ");
        assert_eq!(buf.get(0, 1).symbol, ">");
        assert!(buf.get(0, 1).modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn spinner_advances_on_tick() {
        let spinner = Spinner::new(["|", "/"]);
        let mut state = SpinnerState::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 4, 1));
        StatefulWidget::render(spinner.clone(), *buf.area(), &mut buf, &mut state);
        assert_eq!(buf.get(0, 0).symbol, "|");
        assert!(state.handle_input(&Input::Tick));
        StatefulWidget::render(spinner, *buf.area(), &mut buf, &mut state);
        assert_eq!(buf.get(0, 0).symbol, "/");
    }

    #[test]
    fn progress_renders_filled_and_empty_cells() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 1));
        Progress::new(0.5).render(*buf.area(), &mut buf);
        let line: String = buf.content().iter().map(|c| c.symbol.as_str()).collect();
        assert_eq!(line, "███░░░");

        let mut full = Buffer::empty(Rect::new(0, 0, 4, 1));
        Progress::new(1.0).label("ok").render(*full.area(), &mut full);
        let full_line: String = full.content().iter().map(|c| c.symbol.as_str()).collect();
        assert_eq!(full_line, "█ ok");
    }
}
