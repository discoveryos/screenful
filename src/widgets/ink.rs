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
use std::marker::PhantomData;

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
}
