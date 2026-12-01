//! Pure-Rust flexbox layout.
//!
//! The API mirrors the layout adapter in `qubrix-code/src/ink/layout` (edges,
//! flex direction, grow/shrink, alignment, justification, wrapping and gaps),
//! but the solver is implemented here without Yoga or any other dependency.
//!
//! ```rust
//! use screenful::layout::flex::{FlexNode, FlexStyle, FlexDirection, Justify};
//!
//! let mut root = FlexNode::new(
//!     FlexStyle::default()
//!         .flex_direction(FlexDirection::Row)
//!         .justify_content(Justify::SpaceBetween),
//! );
//! root.push(FlexNode::new(FlexStyle::default().width(10)));
//! root.push(FlexNode::new(FlexStyle::default().width(10)));
//!
//! let rects = root.solve(screenful::layout::Rect {
//!     x: 0,
//!     y: 0,
//!     width: 40,
//!     height: 3,
//! });
//! assert_eq!(rects[0].x, 0);
//! assert_eq!(rects[1].x, 30);
//! ```

use crate::layout::Rect;
use std::fmt;

/// Edge selector used by margin, padding, border and position styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    All,
    Horizontal,
    Vertical,
    Left,
    Right,
    Top,
    Bottom,
    Start,
    End,
}

/// Gap selector (CSS `gap`, `column-gap`, `row-gap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gutter {
    All,
    Column,
    Row,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Flex,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

impl FlexDirection {
    fn is_row(self) -> bool {
        matches!(self, FlexDirection::Row | FlexDirection::RowReverse)
    }

    fn is_reverse(self) -> bool {
        matches!(self, FlexDirection::RowReverse | FlexDirection::ColumnReverse)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Auto,
    Stretch,
    FlexStart,
    Center,
    FlexEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justify {
    FlexStart,
    Center,
    FlexEnd,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionType {
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureMode {
    Undefined,
    Exactly,
    AtMost,
}

/// A length: auto, a number of cells, or a percentage of the parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dimension {
    Auto,
    Points(f32),
    Percent(f32),
}

impl Default for Dimension {
    fn default() -> Self {
        Dimension::Auto
    }
}

impl From<u16> for Dimension {
    fn from(value: u16) -> Self {
        Dimension::Points(value as f32)
    }
}

impl From<u32> for Dimension {
    fn from(value: u32) -> Self {
        Dimension::Points(value as f32)
    }
}

impl From<i32> for Dimension {
    fn from(value: i32) -> Self {
        Dimension::Points(value as f32)
    }
}

impl From<f32> for Dimension {
    fn from(value: f32) -> Self {
        Dimension::Points(value)
    }
}

impl From<&str> for Dimension {
    fn from(value: &str) -> Self {
        let value = value.trim();
        if value.ends_with('%') {
            Dimension::Percent(value[..value.len() - 1].trim().parse().unwrap_or(0.0))
        } else {
            Dimension::Points(value.parse().unwrap_or(0.0))
        }
    }
}

/// Edge insets (margin, padding, border) in cells.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Edges {
    pub fn all(value: f32) -> Self {
        Edges {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub fn vertical_horizontal(vertical: f32, horizontal: f32) -> Self {
        Edges {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    pub fn new(top: f32, right: f32, bottom: f32, left: f32) -> Self {
        Edges {
            top,
            right,
            bottom,
            left,
        }
    }

    pub fn horizontal(self) -> f32 {
        self.left + self.right
    }

    pub fn vertical(self) -> f32 {
        self.top + self.bottom
    }

    pub fn add(self, other: Edges) -> Self {
        Edges {
            top: self.top + other.top,
            right: self.right + other.right,
            bottom: self.bottom + other.bottom,
            left: self.left + other.left,
        }
    }

    pub fn is_zero(self) -> bool {
        self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0 && self.left == 0.0
    }
}

/// Port of the `edges()` overloads from `ink/layout/geometry.ts`.
pub fn edges(value: f32) -> Edges {
    Edges::all(value)
}

/// Gap values for all, column and row gutters.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gutters {
    pub all: f32,
    pub column: f32,
    pub row: f32,
}

impl Gutters {
    fn column(self) -> f32 {
        if self.column != 0.0 {
            self.column
        } else {
            self.all
        }
    }

    fn row(self) -> f32 {
        if self.row != 0.0 {
            self.row
        } else {
            self.all
        }
    }
}

/// Flexbox style for a [`FlexNode`] or a [`Flex`](crate::widgets::Flex) child.
#[derive(Debug, Clone, PartialEq)]
pub struct FlexStyle {
    pub width: Dimension,
    pub height: Dimension,
    pub min_width: Dimension,
    pub min_height: Dimension,
    pub max_width: Dimension,
    pub max_height: Dimension,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dimension,
    pub flex_direction: FlexDirection,
    pub wrap: Wrap,
    pub justify_content: Justify,
    pub align_items: Align,
    pub align_self: Align,
    pub padding: Edges,
    pub margin: Edges,
    pub border: Edges,
    pub gutters: Gutters,
    pub display: Display,
    pub position_type: PositionType,
    pub position: Edges,
    pub overflow: Overflow,
}

impl Default for FlexStyle {
    fn default() -> Self {
        FlexStyle {
            width: Dimension::Auto,
            height: Dimension::Auto,
            min_width: Dimension::Auto,
            min_height: Dimension::Auto,
            max_width: Dimension::Auto,
            max_height: Dimension::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Dimension::Auto,
            flex_direction: FlexDirection::Row,
            wrap: Wrap::NoWrap,
            justify_content: Justify::FlexStart,
            align_items: Align::Stretch,
            align_self: Align::Auto,
            padding: Edges::default(),
            margin: Edges::default(),
            border: Edges::default(),
            gutters: Gutters::default(),
            display: Display::Flex,
            position_type: PositionType::Relative,
            position: Edges {
                top: f32::NAN,
                right: f32::NAN,
                bottom: f32::NAN,
                left: f32::NAN,
            },
            overflow: Overflow::Visible,
        }
    }
}

impl FlexStyle {
    pub fn width(mut self, value: impl Into<Dimension>) -> Self {
        self.width = value.into();
        self
    }

    pub fn height(mut self, value: impl Into<Dimension>) -> Self {
        self.height = value.into();
        self
    }

    pub fn min_width(mut self, value: impl Into<Dimension>) -> Self {
        self.min_width = value.into();
        self
    }

    pub fn min_height(mut self, value: impl Into<Dimension>) -> Self {
        self.min_height = value.into();
        self
    }

    pub fn max_width(mut self, value: impl Into<Dimension>) -> Self {
        self.max_width = value.into();
        self
    }

    pub fn max_height(mut self, value: impl Into<Dimension>) -> Self {
        self.max_height = value.into();
        self
    }

    pub fn size(mut self, width: impl Into<Dimension>, height: impl Into<Dimension>) -> Self {
        self.width = width.into();
        self.height = height.into();
        self
    }

    pub fn flex_grow(mut self, value: f32) -> Self {
        self.flex_grow = value.max(0.0);
        self
    }

    pub fn flex_shrink(mut self, value: f32) -> Self {
        self.flex_shrink = value.max(0.0);
        self
    }

    pub fn flex_basis(mut self, value: impl Into<Dimension>) -> Self {
        self.flex_basis = value.into();
        self
    }

    pub fn flex_direction(mut self, value: FlexDirection) -> Self {
        self.flex_direction = value;
        self
    }

    pub fn wrap(mut self, value: Wrap) -> Self {
        self.wrap = value;
        self
    }

    pub fn justify_content(mut self, value: Justify) -> Self {
        self.justify_content = value;
        self
    }

    pub fn align_items(mut self, value: Align) -> Self {
        self.align_items = value;
        self
    }

    pub fn align_self(mut self, value: Align) -> Self {
        self.align_self = value;
        self
    }

    pub fn padding(mut self, value: Edges) -> Self {
        self.padding = value;
        self
    }

    pub fn margin(mut self, value: Edges) -> Self {
        self.margin = value;
        self
    }

    pub fn border(mut self, value: Edges) -> Self {
        self.border = value;
        self
    }

    pub fn gap(mut self, gutter: Gutter, value: f32) -> Self {
        match gutter {
            Gutter::All => self.gutters.all = value,
            Gutter::Column => self.gutters.column = value,
            Gutter::Row => self.gutters.row = value,
        }
        self
    }

    pub fn display(mut self, value: Display) -> Self {
        self.display = value;
        self
    }

    pub fn position_type(mut self, value: PositionType) -> Self {
        self.position_type = value;
        self
    }

    /// `f32::NAN` means `auto` for an edge, matching Yoga's convention.
    pub fn position(mut self, value: Edges) -> Self {
        self.position = value;
        self
    }

    pub fn overflow(mut self, value: Overflow) -> Self {
        self.overflow = value;
        self
    }
}

fn resolve_dimension(dimension: Dimension, basis: f32, fallback: f32) -> f32 {
    match dimension {
        Dimension::Auto => fallback,
        Dimension::Points(value) => value.max(0.0),
        Dimension::Percent(percent) => (basis * percent / 100.0).max(0.0),
    }
}

fn clamp(value: f32, min: f32, max: f32) -> f32 {
    let mut value = value.max(min);
    if max.is_finite() {
        value = value.min(max.max(min));
    }
    value
}

fn to_u16(value: f32) -> u16 {
    if !value.is_finite() || value <= 0.0 {
        0
    } else if value >= u16::MAX as f32 {
        u16::MAX
    } else {
        value.round() as u16
    }
}

fn resolve_axis(
    value: Dimension,
    min: Dimension,
    max: Dimension,
    basis: f32,
    fallback: f32,
) -> f32 {
    let resolved = resolve_dimension(value, basis, fallback);
    let min_value = resolve_dimension(min, basis, 0.0);
    let max_value = match max {
        Dimension::Auto => f32::INFINITY,
        other => resolve_dimension(other, basis, f32::INFINITY),
    };
    clamp(resolved, min_value, max_value)
}

/// A node in the flexbox tree. Leaves can supply a measure callback, which is
/// the equivalent of Yoga's `setMeasureFunc` / Ink's `LayoutMeasureFunc`.
pub struct FlexNode<'a> {
    pub style: FlexStyle,
    pub children: Vec<FlexNode<'a>>,
    measure: Option<Box<dyn Fn(f32, MeasureMode) -> (f32, f32) + 'a>>,
    rect: Rect,
}

impl<'a> fmt::Debug for FlexNode<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlexNode")
            .field("style", &self.style)
            .field("children", &self.children)
            .field("rect", &self.rect)
            .field("has_measure", &self.measure.is_some())
            .finish()
    }
}

impl<'a> FlexNode<'a> {
    pub fn new(style: FlexStyle) -> Self {
        FlexNode {
            style,
            children: Vec::new(),
            measure: None,
            rect: Rect::default(),
        }
    }

    pub fn with_measure(
        style: FlexStyle,
        measure: impl Fn(f32, MeasureMode) -> (f32, f32) + 'a,
    ) -> Self {
        let mut node = FlexNode::new(style);
        node.measure = Some(Box::new(measure));
        node
    }

    pub fn push(&mut self, child: FlexNode<'a>) -> &mut Self {
        self.children.push(child);
        self
    }

    pub fn child(mut self, child: FlexNode<'a>) -> Self {
        self.children.push(child);
        self
    }

    /// Computes the layout inside `area` and returns the rects of the direct
    /// children, in insertion order.
    ///
    /// `area` is the available space for this node, so its own width/height
    /// styles are resolved against it.
    pub fn solve(&mut self, area: Rect) -> Vec<Rect> {
        self.solve_with(area, true)
    }

    /// Lay out a node whose outer rectangle has already been resolved by its
    /// parent. Unlike [`solve`](Self::solve), this does not re-resolve the
    /// node's own percentage width/height against `area`.
    pub fn solve_fixed(&mut self, area: Rect) -> Vec<Rect> {
        self.solve_with(area, false)
    }

    fn solve_with(&mut self, area: Rect, apply_self: bool) -> Vec<Rect> {
        let mut result = vec![Rect::default(); self.children.len()];
        if self.children.is_empty() {
            let width = if apply_self {
                area.width.min(to_u16(resolve_dimension(
                    self.style.width,
                    area.width as f32,
                    area.width as f32,
                )))
            } else {
                area.width
            };
            let height = if apply_self {
                area.height.min(to_u16(resolve_dimension(
                    self.style.height,
                    area.height as f32,
                    area.height as f32,
                )))
            } else {
                area.height
            };
            self.rect = Rect {
                x: area.x,
                y: area.y,
                width,
                height,
            };
            return result;
        }

        let aw = area.width as f32;
        let ah = area.height as f32;
        let width = if apply_self {
            resolve_axis(
                self.style.width,
                self.style.min_width,
                self.style.max_width,
                aw,
                aw,
            )
            .min(aw)
        } else {
            aw
        };
        let height = if apply_self {
            resolve_axis(
                self.style.height,
                self.style.min_height,
                self.style.max_height,
                ah,
                ah,
            )
            .min(ah)
        } else {
            ah
        };
        self.rect = Rect {
            x: area.x,
            y: area.y,
            width: to_u16(width),
            height: to_u16(height),
        };

        if self.style.display == Display::None {
            return result;
        }

        let insets = self.style.padding.add(self.style.border);
        let ix = area.x as f32 + insets.left;
        let iy = area.y as f32 + insets.top;
        let inner_w = (width - insets.horizontal()).max(0.0);
        let inner_h = (height - insets.vertical()).max(0.0);

        let mut flow = Vec::new();
        for (index, child) in self.children.iter_mut().enumerate() {
            if child.style.position_type == PositionType::Absolute {
                let cw = resolve_axis(
                    child.style.width,
                    child.style.min_width,
                    child.style.max_width,
                    inner_w,
                    0.0,
                )
                .min(inner_w);
                let ch = resolve_axis(
                    child.style.height,
                    child.style.min_height,
                    child.style.max_height,
                    inner_h,
                    0.0,
                )
                .min(inner_h);
                let x = if child.style.position.left.is_finite() {
                    ix + child.style.position.left
                } else if child.style.position.right.is_finite() {
                    ix + inner_w - cw - child.style.position.right
                } else {
                    ix
                };
                let y = if child.style.position.top.is_finite() {
                    iy + child.style.position.top
                } else if child.style.position.bottom.is_finite() {
                    iy + inner_h - ch - child.style.position.bottom
                } else {
                    iy
                };
                let child_rect = Rect {
                    x: to_u16(x.max(area.x as f32)),
                    y: to_u16(y.max(area.y as f32)),
                    width: to_u16(cw),
                    height: to_u16(ch),
                };
                result[index] = child_rect;
                child.solve_fixed(child_rect);
            } else {
                flow.push(index);
            }
        }

        if flow.is_empty() {
            return result;
        }

        let row = self.style.flex_direction.is_row();
        let reverse = self.style.flex_direction.is_reverse();
        let main_size = if row { inner_w } else { inner_h };
        let cross_size = if row { inner_h } else { inner_w };
        let main_gap = if row {
            self.style.gutters.column()
        } else {
            self.style.gutters.row()
        };
        let cross_gap = if row {
            self.style.gutters.row()
        } else {
            self.style.gutters.column()
        };

        struct Plan {
            index: usize,
            base: f32,
            main: f32,
            cross: f32,
            margin_main: f32,
            margin_cross: f32,
            margin: Edges,
            grow: f32,
            shrink: f32,
        }

        let mut plans: Vec<Plan> = Vec::with_capacity(flow.len());
        for &index in &flow {
            let child = &self.children[index];
            let margin = child.style.margin;
            let margin_main = if row {
                margin.horizontal()
            } else {
                margin.vertical()
            };
            let margin_cross = if row {
                margin.vertical()
            } else {
                margin.horizontal()
            };
            let basis_dimension = match child.style.flex_basis {
                Dimension::Auto => {
                    if row {
                        child.style.width
                    } else {
                        child.style.height
                    }
                }
                other => other,
            };
            let mut base = if matches!(basis_dimension, Dimension::Auto) {
                if let Some(ref measure) = child.measure {
                    measure(main_size, MeasureMode::AtMost).0
                } else {
                    0.0
                }
            } else {
                resolve_dimension(basis_dimension, main_size, 0.0)
            };
            let min = if row {
                child.style.min_width
            } else {
                child.style.min_height
            };
            let max = if row {
                child.style.max_width
            } else {
                child.style.max_height
            };
            base = resolve_axis(base.into(), min, max, main_size, 0.0);

            let cross_dimension = if row {
                child.style.height
            } else {
                child.style.width
            };
            let mut cross = if matches!(cross_dimension, Dimension::Auto) {
                if let Some(ref measure) = child.measure {
                    measure(cross_size, MeasureMode::AtMost).1
                } else {
                    cross_size - margin_cross
                }
            } else {
                resolve_dimension(cross_dimension, cross_size, 0.0)
            };
            let cross_min = if row {
                child.style.min_height
            } else {
                child.style.min_width
            };
            let cross_max = if row {
                child.style.max_height
            } else {
                child.style.max_width
            };
            cross = resolve_axis(cross.into(), cross_min, cross_max, cross_size, 0.0);
            let align = if child.style.align_self == Align::Auto {
                self.style.align_items
            } else {
                child.style.align_self
            };
            if align == Align::Stretch
                && matches!(cross_dimension, Dimension::Auto)
                && child.measure.is_none()
            {
                cross = (cross_size - margin_cross).max(0.0);
            }

            plans.push(Plan {
                index,
                base,
                main: base,
                cross,
                margin_main,
                margin_cross,
                margin,
                grow: child.style.flex_grow,
                shrink: child.style.flex_shrink,
            });
        }

        // Split into lines (single line unless wrapping is enabled).
        let mut lines: Vec<Vec<usize>> = Vec::new();
        if self.style.wrap == Wrap::NoWrap {
            lines.push((0..plans.len()).collect());
        } else {
            let mut current = Vec::new();
            let mut used = 0.0;
            for index in 0..plans.len() {
                let addition = plans[index].base + plans[index].margin_main;
                if !current.is_empty() && used + main_gap + addition > main_size {
                    lines.push(current);
                    current = Vec::new();
                    used = 0.0;
                }
                if !current.is_empty() {
                    used += main_gap;
                }
                used += addition;
                current.push(index);
            }
            if !current.is_empty() {
                lines.push(current);
            }
            if self.style.wrap == Wrap::WrapReverse {
                lines.reverse();
            }
        }

        // Resolve flexible lengths for every line.
        let mut line_cross: Vec<f32> = Vec::with_capacity(lines.len());
        for line in &lines {
            let gap_total = main_gap * line.len().saturating_sub(1) as f32;
            let bases: f32 = line.iter().map(|&i| plans[i].base + plans[i].margin_main).sum();
            let free = main_size - bases - gap_total;

            if free > 0.0 {
                let total_grow: f32 = line.iter().map(|&i| plans[i].grow).sum();
                if total_grow > 0.0 {
                    for &i in line {
                        plans[i].main = plans[i].base + free * plans[i].grow / total_grow;
                    }
                }
            } else if free < 0.0 {
                let total_shrink: f32 = line
                    .iter()
                    .map(|&i| plans[i].shrink * plans[i].base)
                    .sum();
                if total_shrink > 0.0 {
                    for &i in line {
                        plans[i].main =
                            (plans[i].base + free * plans[i].shrink * plans[i].base / total_shrink)
                                .max(0.0);
                    }
                }
            }

            let mut largest_cross: f32 = 0.0;
            for &i in line {
                let plan = &plans[i];
                let child = &self.children[plan.index];
                let align = if child.style.align_self == Align::Auto {
                    self.style.align_items
                } else {
                    child.style.align_self
                };
                let child = &self.children[plan.index];
                let cross_auto = if row {
                    matches!(child.style.height, Dimension::Auto)
                } else {
                    matches!(child.style.width, Dimension::Auto)
                };
                if align == Align::Stretch && cross_auto && child.measure.is_none() {
                    plans[i].cross = (cross_size - plan.margin_cross).max(0.0);
                }
                largest_cross = largest_cross.max(plans[i].cross + plans[i].margin_cross);
            }
            line_cross.push(largest_cross);
        }

        // The default `align-content: stretch` makes lines share any leftover
        // space on the cross axis. This also makes `align-items: center`
        // meaningful for a single line.
        let used_cross: f32 = line_cross.iter().sum::<f32>()
            + cross_gap * lines.len().saturating_sub(1) as f32;
        if used_cross < cross_size && !lines.is_empty() {
            let extra = (cross_size - used_cross) / lines.len() as f32;
            for size in &mut line_cross {
                *size += extra;
            }
        }

        let mut cross_cursor = 0.0;
        for (line_index, line) in lines.iter().enumerate() {
            let line_cross_size = line_cross[line_index];
            let gap_total = main_gap * line.len().saturating_sub(1) as f32;
            let used_main: f32 = line
                .iter()
                .map(|&i| plans[i].main + plans[i].margin_main)
                .sum();
            let free = main_size - used_main - gap_total;
            let count = line.len() as f32;
            let (before, between) = match self.style.justify_content {
                Justify::FlexStart | Justify::SpaceBetween => (0.0, if count > 1.0 {
                    if free > 0.0 && self.style.justify_content == Justify::SpaceBetween {
                        free / (count - 1.0)
                    } else {
                        main_gap
                    }
                } else {
                    main_gap
                }),
                Justify::Center => (free / 2.0, main_gap),
                Justify::FlexEnd => (free, main_gap),
                Justify::SpaceAround => {
                    let gap = if count > 0.0 && free > 0.0 {
                        free / count
                    } else {
                        0.0
                    };
                    (gap / 2.0, gap + main_gap)
                }
                Justify::SpaceEvenly => {
                    let gap = if free > 0.0 {
                        free / (count + 1.0)
                    } else {
                        0.0
                    };
                    (gap, gap + main_gap)
                }
            };

            let mut main_cursor = before;
            for &i in line {
                let plan = &plans[i];
                let child = &self.children[plan.index];
                let align = if child.style.align_self == Align::Auto {
                    self.style.align_items
                } else {
                    child.style.align_self
                };
                let cross_outer = plan.cross + plan.margin_cross;
                let cross_offset = match align {
                    Align::Center => (line_cross_size - cross_outer) / 2.0,
                    Align::FlexEnd => line_cross_size - cross_outer,
                    _ => 0.0,
                };

                let rect = if row {
                    Rect {
                        x: to_u16(ix + main_cursor + plan.margin.left),
                        y: to_u16(iy + cross_cursor + cross_offset + plan.margin.top),
                        width: to_u16(plan.main),
                        height: to_u16(plan.cross),
                    }
                } else {
                    Rect {
                        x: to_u16(ix + cross_cursor + cross_offset + plan.margin.left),
                        y: to_u16(iy + main_cursor + plan.margin.top),
                        width: to_u16(plan.cross),
                        height: to_u16(plan.main),
                    }
                };
                result[plan.index] = rect;
                self.children[plan.index].solve_fixed(rect);
                main_cursor += plan.main + plan.margin_main + between;
            }
            cross_cursor += line_cross_size + cross_gap;
        }

        if reverse {
            // Reverse directions change the order children are placed along the
            // main axis; mirror the computed rects back into insertion order.
            let coords: Vec<Rect> = flow.iter().map(|&i| result[i]).collect();
            for (slot, &index) in flow.iter().enumerate() {
                result[index] = coords[coords.len() - 1 - slot];
            }
        }

        result
    }

    /// The rect computed by the last call to [`solve`](Self::solve).
    pub fn rect(&self) -> Rect {
        self.rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: u16, height: u16) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    #[test]
    fn row_places_children_side_by_side() {
        let mut root = FlexNode::new(FlexStyle::default());
        root.push(FlexNode::new(FlexStyle::default().width(10).height(2)));
        root.push(FlexNode::new(FlexStyle::default().width(10).height(2)));
        let rects = root.solve(area(30, 4));
        assert_eq!(rects[0].x, 0);
        assert_eq!(rects[1].x, 10);
    }

    #[test]
    fn gap_separates_children() {
        let mut root = FlexNode::new(FlexStyle::default().gap(Gutter::All, 2.0));
        root.push(FlexNode::new(FlexStyle::default().width(10).height(2)));
        root.push(FlexNode::new(FlexStyle::default().width(10).height(2)));
        let rects = root.solve(area(30, 4));
        assert_eq!(rects[1].x, 12);
    }

    #[test]
    fn flex_grow_fills_remaining_space() {
        let mut root = FlexNode::new(FlexStyle::default());
        root.push(FlexNode::new(FlexStyle::default().width(5).flex_grow(1.0)));
        root.push(FlexNode::new(FlexStyle::default().width(5).flex_grow(1.0)));
        let rects = root.solve(area(30, 4));
        assert_eq!(rects[0].width, 15);
        assert_eq!(rects[1].width, 15);
        assert_eq!(rects[1].x, 15);
    }

    #[test]
    fn column_stacks_children() {
        let mut root = FlexNode::new(FlexStyle::default().flex_direction(FlexDirection::Column));
        root.push(FlexNode::new(FlexStyle::default().width(4).height(2)));
        root.push(FlexNode::new(FlexStyle::default().width(4).height(2)));
        let rects = root.solve(area(10, 10));
        assert_eq!(rects[0].y, 0);
        assert_eq!(rects[1].y, 2);
    }

    #[test]
    fn padding_and_margin_offset_children() {
        let mut root = FlexNode::new(FlexStyle::default().padding(Edges::all(2.0)));
        root.push(FlexNode::new(
            FlexStyle::default()
                .width(4)
                .height(2)
                .margin(Edges::all(1.0)),
        ));
        let rects = root.solve(area(20, 10));
        assert_eq!(rects[0].x, 3);
        assert_eq!(rects[0].y, 3);
    }

    #[test]
    fn justify_center() {
        let mut root = FlexNode::new(FlexStyle::default().justify_content(Justify::Center));
        root.push(FlexNode::new(FlexStyle::default().width(10).height(2)));
        let rects = root.solve(area(30, 4));
        assert_eq!(rects[0].x, 10);
    }

    #[test]
    fn percentage_width() {
        let mut root = FlexNode::new(FlexStyle::default());
        root.push(FlexNode::new(FlexStyle::default().width("50%").height(2)));
        let rects = root.solve(area(40, 4));
        assert_eq!(rects[0].width, 20);
    }

    #[test]
    fn nested_percentage_width_is_resolved_once() {
        let mut root = FlexNode::new(FlexStyle::default());
        let mut child = FlexNode::new(FlexStyle::default().width("50%").height(3));
        child.push(FlexNode::new(FlexStyle::default().flex_grow(1.0)));
        root.push(child);

        let rects = root.solve(area(40, 4));
        assert_eq!(rects[0].width, 20);
        assert_eq!(root.children[0].rect().width, 20);
        assert_eq!(root.children[0].children[0].rect().width, 20);
    }

    #[test]
    fn align_center() {
        let mut root = FlexNode::new(FlexStyle::default().align_items(Align::Center));
        root.push(FlexNode::new(FlexStyle::default().width(4).height(2)));
        let rects = root.solve(area(10, 8));
        assert_eq!(rects[0].y, 3);
    }

    #[test]
    fn wrap_to_next_line() {
        let mut root = FlexNode::new(FlexStyle::default().wrap(Wrap::Wrap));
        root.push(FlexNode::new(FlexStyle::default().width(8).height(2)));
        root.push(FlexNode::new(FlexStyle::default().width(8).height(2)));
        let rects = root.solve(area(10, 8));
        assert_eq!(rects[0].x, 0);
        assert_eq!(rects[1].x, 0);
        assert_eq!(rects[1].y, 4);
    }

    #[test]
    fn absolute_child_is_out_of_flow() {
        let mut root = FlexNode::new(FlexStyle::default());
        root.push(FlexNode::new(FlexStyle::default().width(5).height(2)));
        root.push(FlexNode::new(
            FlexStyle::default()
                .width(5)
                .height(2)
                .position_type(PositionType::Absolute)
                .position(Edges::new(1.0, f32::NAN, f32::NAN, 1.0)),
        ));
        let rects = root.solve(area(20, 8));
        assert_eq!(rects[0].width, 5);
        assert_eq!(rects[1].x, 1);
        assert_eq!(rects[1].y, 1);
    }

    #[test]
    fn measure_function_sizes_leaf() {
        let mut root = FlexNode::new(FlexStyle::default());
        root.push(FlexNode::with_measure(FlexStyle::default(), |width, _| {
            (width.min(7.0), 1.0)
        }));
        let rects = root.solve(area(20, 4));
        assert_eq!(rects[0].width, 7);
        assert_eq!(rects[0].height, 1);
    }
}
