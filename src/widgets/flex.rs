//! Flexbox container widget and small Ink-inspired components.
//!
//! Ported in spirit from `qubrix-code/src/ink/components`: `Flex` plays the
//! role of `<Box>`, while [`Spacer`](crate::widgets::Spacer),
//! [`Newline`](crate::widgets::Newline), [`Button`](crate::widgets::Button),
//! [`Link`](crate::widgets::Link) and [`ScrollBox`](crate::widgets::ScrollBox)
//! cover the common patterns of Ink's component set.

use crate::buffer::Buffer;
use crate::layout::flex::{Dimension, FlexDirection, FlexNode, FlexStyle};
use crate::layout::Rect;
use crate::widgets::Widget;

type Child<'a> = Box<dyn Fn(Rect, &mut Buffer) + 'a>;

/// A container that lays its children out with the dependency-free flexbox
/// solver in [`crate::layout::flex`].
///
/// ```rust
/// use screenful::buffer::Buffer;
/// use screenful::layout::{flex::{FlexStyle, Justify}, Rect};
/// use screenful::widgets::{Flex, Block, Borders, Widget};
///
/// let flex = Flex::row()
///     .style(FlexStyle::default().justify_content(Justify::Center))
///     .child(FlexStyle::default().width(10), |area, buf| {
///         Block::default().borders(Borders::ALL).render(area, buf);
///     });
/// let mut buf = Buffer::empty(Rect::new(0, 0, 30, 3));
/// flex.render(*buf.area(), &mut buf);
/// ```
pub struct Flex<'a> {
    style: FlexStyle,
    children: Vec<(FlexStyle, Child<'a>)>,
}

impl<'a> Flex<'a> {
    pub fn row() -> Self {
        Flex {
            style: FlexStyle::default().flex_direction(FlexDirection::Row),
            children: Vec::new(),
        }
    }

    pub fn column() -> Self {
        Flex {
            style: FlexStyle::default().flex_direction(FlexDirection::Column),
            children: Vec::new(),
        }
    }

    pub fn style(mut self, style: FlexStyle) -> Self {
        self.style = style;
        self
    }

    /// Add a child with its own flex style and a render closure.
    pub fn child<F>(mut self, style: FlexStyle, render: F) -> Self
    where
        F: Fn(Rect, &mut Buffer) + 'a,
    {
        self.children.push((style, Box::new(render)));
        self
    }

    /// Ink's `<Spacer/>`: a flexible empty child that absorbs free space.
    pub fn spacer(self) -> Self {
        self.child(FlexStyle::default().flex_grow(1.0), |_, _| {})
    }

    /// Ink's `<Newline/>`: a full-width child that pushes the next child to a
    /// new line when wrapping is enabled.
    pub fn newline(self) -> Self {
        self.child(
            FlexStyle::default().width(Dimension::Percent(100.0)).height(0),
            |_, _| {},
        )
    }

    pub fn len(&self) -> usize {
        self.children.len()
    }

    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }
}

impl Widget for Flex<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let mut root = FlexNode::new(self.style.clone());
        for (style, _) in &self.children {
            root.push(FlexNode::new(style.clone()));
        }
        let rects = root.solve(area);
        for ((_, render), rect) in self.children.into_iter().zip(rects) {
            render(rect, buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Color, Style};

    #[test]
    fn flex_widget_passes_computed_rects_to_children() {
        let seen = std::cell::RefCell::new(Vec::new());
        let flex = Flex::row()
            .child(FlexStyle::default().width(4).height(1), |area, _| {
                seen.borrow_mut().push(area.x);
            })
            .child(FlexStyle::default().width(4).height(1), |area, _| {
                seen.borrow_mut().push(area.x);
            });
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        flex.render(*buf.area(), &mut buf);
        assert_eq!(*seen.borrow(), vec![0, 4]);
    }

    #[test]
    fn spacer_absorbs_free_space() {
        let flex = Flex::row()
            .child(FlexStyle::default().width(4).height(1), |area, buf| {
                buf.set_string(area.x, area.y, "L", Style::default().fg(Color::Reset));
            })
            .spacer()
            .child(FlexStyle::default().width(4).height(1), |area, buf| {
                buf.set_string(
                    area.right() - 1,
                    area.y,
                    "R",
                    Style::default().fg(Color::Reset),
                );
            });
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 1));
        flex.render(*buf.area(), &mut buf);
        assert_eq!(buf.get(0, 0).symbol, "L");
        assert_eq!(buf.get(19, 0).symbol, "R");
    }
}
