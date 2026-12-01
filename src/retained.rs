//! Retained, declarative render model — the Ink-like counterpart to the
//! crate's immediate-mode `Frame` API.
//!
//! [`Runtime`] offers a simple component/state/effect loop. [`Reconciler`] adds
//! a React-style fiber reconciler on top of the same element tree: keyed child
//! matching, component instances (and their state) preserved by identity,
//! diff patches, and an incremental commit to a retained buffer.
//!
//! ```rust,no_run
//! use screenful::layout::Rect;
//! use screenful::retained::{BoxElement, Component, ComponentElement, Context,
//!                           Element, Reconciler, TextElement};
//! use screenful::layout::flex::FlexStyle;
//!
//! struct Hello;
//!
//! impl Component for Hello {
//!     fn render(&mut self, ctx: &mut Context) -> Element {
//!         let count = ctx.use_state("count", 0usize);
//!         BoxElement::new(FlexStyle::default())
//!             .child(TextElement::new(format!("count: {}", count.get())).into())
//!             .into()
//!     }
//! }
//!
//! let mut reconciler = Reconciler::new();
//! reconciler.render(ComponentElement::new(Hello).into(), Rect::new(0, 0, 40, 5));
//! ```

use crate::backend::Backend;
use crate::buffer::Buffer;
use crate::layout::flex::{Edges, FlexNode, FlexStyle};
use crate::layout::Rect;
use crate::style::{Modifier, Style};
use crate::terminal::{Frame, Terminal};
use crate::widgets::{Block, Borders, Widget};
use std::any::{type_name, Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::rc::Rc;

/// A persistent piece of component state.
#[derive(Clone)]
pub struct StateHandle<T> {
    value: Rc<RefCell<T>>,
}

impl<T> StateHandle<T> {
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.value.borrow().clone()
    }

    pub fn set(&self, value: T) {
        *self.value.borrow_mut() = value;
    }

    pub fn update<F>(&self, f: F)
    where
        F: FnOnce(&mut T),
    {
        f(&mut self.value.borrow_mut());
    }
}

/// Per-frame context passed to [`Component::render`].
///
/// Each component instance has its own context, so state and effect keys are
/// local to that instance. A keyed component that moves in the tree keeps its
/// context; one that is replaced gets a fresh one.
pub struct Context {
    size: Rect,
    states: HashMap<String, Box<dyn Any>>,
    memos: HashMap<String, (u64, Box<dyn Any>)>,
    effect_deps: HashMap<String, u64>,
    effects: Vec<Box<dyn FnOnce()>>,
    cleanups: HashMap<String, Box<dyn FnOnce()>>,
}

impl Default for Context {
    fn default() -> Self {
        Context {
            size: Rect::default(),
            states: HashMap::new(),
            memos: HashMap::new(),
            effect_deps: HashMap::new(),
            effects: Vec::new(),
            cleanups: HashMap::new(),
        }
    }
}

impl Context {
    /// The terminal area available to this frame.
    pub fn size(&self) -> Rect {
        self.size
    }

    /// Get (or lazily create) a state slot keyed by type and name.
    pub fn use_state<T: 'static>(&mut self, key: &str, default: T) -> StateHandle<T> {
        self.state(key, default)
    }

    /// Public alias for [`use_state`](Self::use_state), useful from event loops.
    pub fn state<T: 'static>(&mut self, key: &str, default: T) -> StateHandle<T> {
        let id = format!("{}::{}", type_name::<T>(), key);
        let entry = self
            .states
            .entry(id)
            .or_insert_with(|| Box::new(Rc::new(RefCell::new(default))));
        StateHandle {
            value: entry
                .downcast_ref::<Rc<RefCell<T>>>()
                .expect("state key reused with a different type")
                .clone(),
        }
    }

    /// Cache a computed value until `deps` changes. The equivalent of React's
    /// `useMemo`; the previous value is reused (and cloned) on unchanged deps.
    pub fn use_memo<T, F>(&mut self, key: &str, deps: u64, compute: F) -> T
    where
        T: Clone + 'static,
        F: FnOnce() -> T,
    {
        let id = format!("{}::{}", type_name::<T>(), key);
        if let Some((previous_deps, value)) = self.memos.get(&id) {
            if *previous_deps == deps {
                if let Some(value) = value.downcast_ref::<T>() {
                    return value.clone();
                }
            }
        }
        let value = compute();
        self.memos.insert(id, (deps, Box::new(value.clone())));
        value
    }

    /// Run `effect` after the frame when `deps` differs from the last render.
    /// Any cleanup registered with [`use_cleanup`](Self::use_cleanup) runs
    /// before the new effect.
    pub fn use_effect<F>(&mut self, key: &str, deps: u64, effect: F)
    where
        F: FnOnce() + 'static,
    {
        let changed = self.effect_deps.get(key) != Some(&deps);
        if changed {
            self.effect_deps.insert(key.to_string(), deps);
            if let Some(cleanup) = self.cleanups.remove(key) {
                self.effects.push(cleanup);
            }
            self.effects.push(Box::new(effect));
        }
    }

    /// Register a cleanup that runs when the fiber unmounts or its effect
    /// dependencies change.
    pub fn use_cleanup<F>(&mut self, key: &str, cleanup: F)
    where
        F: FnOnce() + 'static,
    {
        self.cleanups.insert(key.to_string(), Box::new(cleanup));
    }

    fn take_effects(&mut self) -> Vec<Box<dyn FnOnce()>> {
        std::mem::take(&mut self.effects)
    }

    fn take_cleanups(&mut self) -> Vec<Box<dyn FnOnce()>> {
        self.cleanups.drain().map(|(_, cleanup)| cleanup).collect()
    }
}

/// Backend-agnostic input event passed to [`Component::on_event`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Key(char),
    Escape,
    Enter,
    Backspace,
    Tab,
    Up,
    Down,
    Left,
    Right,
    Mouse { x: u16, y: u16, pressed: bool },
    Resize { width: u16, height: u16 },
    Tick,
    /// A custom event, useful for application-specific messages.
    Custom(String),
}

/// A declarative component. `render` is called once per reconciled frame.
///
/// The `Any` supertrait lets the reconciler identify component types so an
/// instance is only reused when the type and key match.
pub trait Component: Any {
    fn render(&mut self, ctx: &mut Context) -> Element;

    /// Handle an input event. Return `true` when a redraw is needed. Events
    /// are dispatched to every mounted component in the reconciler tree.
    fn on_event(&mut self, _event: &Input) -> bool {
        false
    }

    /// Concrete type of the component, used for fiber matching.
    fn component_type(&self) -> TypeId {
        Any::type_id(self)
    }
}

/// Host element category, used when matching old and new children.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Box,
    Text,
    Button,
    Raw,
    Fragment,
    Component(TypeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Box,
    Text,
    Button,
    Raw,
}

/// The drawable properties of a host element. Kept separately from the
/// element's children so the reconciler can diff props without touching the
/// subtree.
#[derive(Debug, Clone)]
struct HostProps {
    role: Role,
    style: FlexStyle,
    text: String,
    label: String,
    focused: bool,
    text_style: Style,
    title: Option<String>,
    borders: Borders,
}

impl HostProps {
    fn from_element(element: &Element) -> Option<Self> {
        let (role, style, text, label, focused, text_style, title, borders) = match element {
            Element::Box(e) => (
                Role::Box,
                &e.style,
                "",
                "",
                false,
                Style::default(),
                e.title.clone(),
                e.borders,
            ),
            Element::Text(e) => (
                Role::Text,
                &e.style,
                e.text.as_str(),
                "",
                false,
                e.text_style,
                None,
                Borders::NONE,
            ),
            Element::Button(e) => (
                Role::Button,
                &e.style,
                "",
                e.label.as_str(),
                e.focused,
                e.text_style,
                None,
                Borders::NONE,
            ),
            Element::Raw(e) => (
                Role::Raw,
                &e.style,
                "",
                "",
                false,
                Style::default(),
                None,
                Borders::NONE,
            ),
            Element::Fragment(_) | Element::Component(_) => return None,
        };
        Some(HostProps {
            role,
            style: style.clone(),
            text: text.to_owned(),
            label: label.to_owned(),
            focused,
            text_style,
            title,
            borders,
        })
    }

    fn same_as(&self, other: &HostProps) -> bool {
        self.role == other.role
            && same_style(&self.style, &other.style)
            && self.text == other.text
            && self.label == other.label
            && self.focused == other.focused
            && self.text_style == other.text_style
            && self.title == other.title
            && self.borders == other.borders
    }

    fn border_edges(&self) -> Edges {
        Edges::new(
            if self.borders.contains(Borders::TOP) { 1.0 } else { 0.0 },
            if self.borders.contains(Borders::RIGHT) {
                1.0
            } else {
                0.0
            },
            if self.borders.contains(Borders::BOTTOM) {
                1.0
            } else {
                0.0
            },
            if self.borders.contains(Borders::LEFT) {
                1.0
            } else {
                0.0
            },
        )
    }
}

/// `FlexStyle::position` uses NaN for `auto`; NaN never compares equal to
/// itself, so normalize edge values before diffing two styles.
fn normalized_edges(edges: Edges) -> Edges {
    let normalize = |value: f32| if value.is_nan() { 0.0 } else { value };
    Edges {
        top: normalize(edges.top),
        right: normalize(edges.right),
        bottom: normalize(edges.bottom),
        left: normalize(edges.left),
    }
}

fn same_style(a: &FlexStyle, b: &FlexStyle) -> bool {
    let mut a = a.clone();
    let mut b = b.clone();
    a.padding = normalized_edges(a.padding);
    a.margin = normalized_edges(a.margin);
    a.border = normalized_edges(a.border);
    a.position = normalized_edges(a.position);
    b.padding = normalized_edges(b.padding);
    b.margin = normalized_edges(b.margin);
    b.border = normalized_edges(b.border);
    b.position = normalized_edges(b.position);
    a == b
}

/// A bordered container with flexbox children — the equivalent of Ink's `<Box>`.
pub struct BoxElement {
    key: Option<String>,
    style: FlexStyle,
    title: Option<String>,
    borders: Borders,
    children: Vec<Element>,
}

impl BoxElement {
    pub fn new(style: FlexStyle) -> Self {
        BoxElement {
            key: None,
            style,
            title: None,
            borders: Borders::NONE,
            children: Vec::new(),
        }
    }

    /// Identity used by the reconciler to preserve this node across reorders.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn borders(mut self, borders: Borders) -> Self {
        self.borders = borders;
        self
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = Element>) -> Self {
        self.children.extend(children);
        self
    }
}

impl From<BoxElement> for Element {
    fn from(value: BoxElement) -> Self {
        Element::Box(value)
    }
}

/// Styled text leaf.
pub struct TextElement {
    key: Option<String>,
    style: FlexStyle,
    text: String,
    text_style: Style,
}

impl TextElement {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        TextElement {
            key: None,
            style: FlexStyle::default()
                .width(text.chars().count() as u16)
                .height(1),
            text,
            text_style: Style::default(),
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn style(mut self, style: FlexStyle) -> Self {
        self.style = style;
        self
    }

    pub fn text_style(mut self, style: Style) -> Self {
        self.text_style = style;
        self
    }
}

impl From<TextElement> for Element {
    fn from(value: TextElement) -> Self {
        Element::Text(value)
    }
}

/// A labelled button leaf.
pub struct ButtonElement {
    key: Option<String>,
    style: FlexStyle,
    label: String,
    focused: bool,
    text_style: Style,
}

impl ButtonElement {
    pub fn new(label: impl Into<String>) -> Self {
        let label = label.into();
        ButtonElement {
            key: None,
            style: FlexStyle::default()
                .width((label.chars().count() + 4) as u16)
                .height(1),
            label,
            focused: false,
            text_style: Style::default(),
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn style(mut self, style: FlexStyle) -> Self {
        self.style = style;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn text_style(mut self, style: Style) -> Self {
        self.text_style = style;
        self
    }
}

impl From<ButtonElement> for Element {
    fn from(value: ButtonElement) -> Self {
        Element::Button(value)
    }
}

/// An escape hatch for custom drawing inside a declarative tree.
pub struct RawElement {
    key: Option<String>,
    style: FlexStyle,
    render: Option<Box<dyn Fn(Rect, &mut Buffer)>>,
}

impl RawElement {
    pub fn new<F>(style: FlexStyle, render: F) -> Self
    where
        F: Fn(Rect, &mut Buffer) + 'static,
    {
        RawElement {
            key: None,
            style,
            render: Some(Box::new(render)),
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }
}

impl From<RawElement> for Element {
    fn from(value: RawElement) -> Self {
        Element::Raw(value)
    }
}

/// A transparent group of elements, equivalent to React fragments: its
/// children are spliced into the parent's child list during reconciliation.
pub struct FragmentElement {
    style: FlexStyle,
    children: Vec<Element>,
}

impl FragmentElement {
    pub fn new(children: Vec<Element>) -> Self {
        FragmentElement {
            style: FlexStyle::default(),
            children,
        }
    }

    pub fn child(mut self, child: Element) -> Self {
        self.children.push(child);
        self
    }
}

impl From<FragmentElement> for Element {
    fn from(value: FragmentElement) -> Self {
        Element::Fragment(value)
    }
}

/// An element that mounts a [`Component`]. The reconciler preserves the
/// component instance (and therefore its state) when type and key match.
pub struct ComponentElement {
    key: Option<String>,
    style: FlexStyle,
    type_id: TypeId,
    component: Option<Box<dyn Component>>,
}

impl ComponentElement {
    pub fn new<C: Component + 'static>(component: C) -> Self {
        ComponentElement {
            key: None,
            style: FlexStyle::default(),
            type_id: TypeId::of::<C>(),
            component: Some(Box::new(component)),
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Layout style for the component's rendered output. Components are
    /// transparent for layout, so this is only exposed for introspection;
    /// set the style on the element returned from `render` to affect layout.
    pub fn style(mut self, style: FlexStyle) -> Self {
        self.style = style;
        self
    }
}

impl From<ComponentElement> for Element {
    fn from(value: ComponentElement) -> Self {
        Element::Component(value)
    }
}

/// A node in the declarative UI tree.
pub enum Element {
    Box(BoxElement),
    Text(TextElement),
    Button(ButtonElement),
    Raw(RawElement),
    Fragment(FragmentElement),
    Component(ComponentElement),
}

impl Element {
    pub fn key(&self) -> Option<&str> {
        match self {
            Element::Box(e) => e.key.as_deref(),
            Element::Text(e) => e.key.as_deref(),
            Element::Button(e) => e.key.as_deref(),
            Element::Raw(e) => e.key.as_deref(),
            Element::Fragment(_) => None,
            Element::Component(e) => e.key.as_deref(),
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Element::Box(_) => Kind::Box,
            Element::Text(_) => Kind::Text,
            Element::Button(_) => Kind::Button,
            Element::Raw(_) => Kind::Raw,
            Element::Fragment(_) => Kind::Fragment,
            Element::Component(e) => Kind::Component(e.type_id),
        }
    }

    pub fn style(&self) -> &FlexStyle {
        match self {
            Element::Box(e) => &e.style,
            Element::Text(e) => &e.style,
            Element::Button(e) => &e.style,
            Element::Raw(e) => &e.style,
            Element::Fragment(e) => &e.style,
            Element::Component(e) => &e.style,
        }
    }

    pub fn children(&self) -> &[Element] {
        match self {
            Element::Box(e) => &e.children,
            Element::Fragment(e) => &e.children,
            _ => &[],
        }
    }
}

/// Stable identity of a fiber, used by patches and dirty-region commits.
pub type FiberId = u64;

/// What the reconciler had to do to a fiber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchKind {
    /// A new fiber was created.
    Mount,
    /// A fiber was removed; `rect` is its old area.
    Unmount,
    /// A keyed fiber changed position; `rect` is its old area.
    Move { from: usize, to: usize },
    /// Host props (text, style, title, …) changed.
    Props,
    /// The flexbox layout assigned a new rect.
    Layout,
}

/// A minimal description of one change produced by a render pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub target: FiberId,
    pub kind: PatchKind,
    pub rect: Rect,
}

/// Work counters for the most recent render pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReconcileStats {
    pub frame: usize,
    pub rendered_components: usize,
    pub mounted: usize,
    pub unmounted: usize,
    pub reused: usize,
    pub moved: usize,
    pub updated_props: usize,
    pub updated_layout: usize,
    pub effects: usize,
}

enum FiberState {
    Empty,
    Host(HostProps),
    Raw {
        props: HostProps,
        render: Box<dyn Fn(Rect, &mut Buffer)>,
    },
    Component {
        component: Box<dyn Component>,
        type_id: TypeId,
    },
}

/// A retained node: one fiber per element, including transparent components.
struct Fiber {
    id: FiberId,
    key: Option<String>,
    state: FiberState,
    context: Context,
    children: Vec<Fiber>,
    rect: Rect,
    dirty: bool,
    mounted: bool,
}

impl Fiber {
    fn kind(&self) -> Kind {
        match &self.state {
            FiberState::Empty => Kind::Raw,
            FiberState::Host(props) => match props.role {
                Role::Box => Kind::Box,
                Role::Text => Kind::Text,
                Role::Button => Kind::Button,
                Role::Raw => Kind::Raw,
            },
            FiberState::Raw { .. } => Kind::Raw,
            FiberState::Component { type_id, .. } => Kind::Component(*type_id),
        }
    }

    fn props(&self) -> Option<&HostProps> {
        match &self.state {
            FiberState::Host(props) | FiberState::Raw { props, .. } => Some(props),
            _ => None,
        }
    }
}

fn new_fiber(id: FiberId) -> Fiber {
    Fiber {
        id,
        key: None,
        state: FiberState::Empty,
        context: Context::default(),
        children: Vec::new(),
        rect: Rect::default(),
        dirty: true,
        mounted: true,
    }
}

/// Initialize or update a fiber's own state from a new element.
/// Returns true when host props changed.
fn apply_element(state: &mut FiberState, element: &mut Element) -> bool {
    let props = HostProps::from_element(element);
    match state {
        FiberState::Empty => {
            *state = match element {
                Element::Raw(e) => FiberState::Raw {
                    props: props.expect("raw props"),
                    render: e.render.take().expect("raw render closure"),
                },
                Element::Component(e) => FiberState::Component {
                    component: e.component.take().expect("component instance"),
                    type_id: e.type_id,
                },
                Element::Fragment(_) | Element::Box(_) | Element::Text(_) | Element::Button(_) => {
                    FiberState::Host(props.expect("host props"))
                }
            };
            true
        }
        FiberState::Raw { props: current, render } => {
            if let Some(Element::Raw(new_raw)) = Some(element) {
                if let Some(new_render) = new_raw.render.take() {
                    *render = new_render;
                }
            }
            if let Some(new) = props {
                if !current.same_as(&new) {
                    *current = new;
                }
            }
            // Raw closures can capture external state; always repaint.
            true
        }
        FiberState::Host(current) => match props {
            Some(new) if !current.same_as(&new) => {
                *current = new;
                true
            }
            _ => false,
        },
        FiberState::Component { .. } => false,
    }
}

/// Components are transparent for layout: follow their single output child to
/// the first host fiber.
fn host_descend(fiber: &Fiber) -> Option<&Fiber> {
    match &fiber.state {
        FiberState::Host(_) | FiberState::Raw { .. } => Some(fiber),
        FiberState::Component { .. } => fiber.children.first().and_then(host_descend),
        FiberState::Empty => None,
    }
}

fn host_descend_mut(fiber: &mut Fiber) -> Option<&mut Fiber> {
    match &fiber.state {
        FiberState::Host(_) | FiberState::Raw { .. } => Some(fiber),
        FiberState::Component { .. } => fiber.children.first_mut().and_then(host_descend_mut),
        FiberState::Empty => None,
    }
}

/// Fragments are transparent: splice their children into the parent list so
/// keys and positions are computed on the visible children only.
fn flatten_fragments(elements: Vec<Element>) -> Vec<Element> {
    let mut out = Vec::new();
    for element in elements {
        match element {
            Element::Fragment(fragment) => out.extend(flatten_fragments(fragment.children)),
            other => out.push(other),
        }
    }
    out
}

/// The reconciler has a single root; a multi-child fragment is wrapped in a
/// plain box, while a single-child fragment is unwrapped.
fn normalize_root(root: Element) -> Element {
    match root {
        Element::Fragment(fragment) => {
            let children = flatten_fragments(fragment.children);
            if children.len() == 1 {
                children.into_iter().next().unwrap()
            } else {
                BoxElement::new(FlexStyle::default())
                    .children(children)
                    .into()
            }
        }
        other => other,
    }
}

fn find_fiber(fiber: &Fiber, id: FiberId) -> Option<&Fiber> {
    if fiber.id == id {
        return Some(fiber);
    }
    fiber.children.iter().find_map(|child| find_fiber(child, id))
}

fn render_host(props: &HostProps, area: Rect, buf: &mut Buffer) {
    match props.role {
        Role::Box => {
            let mut block = Block::default().borders(props.borders);
            if let Some(title) = &props.title {
                block = block.title(title.as_str());
            }
            block.render(area, buf);
        }
        Role::Text => {
            buf.set_stringn(area.x, area.y, &props.text, area.width as usize, props.text_style);
        }
        Role::Button => {
            let label = format!("[ {} ]", props.label);
            let style = if props.focused {
                props.text_style.add_modifier(Modifier::REVERSED)
            } else {
                props.text_style
            };
            buf.set_stringn(area.x, area.y, &label, area.width as usize, style);
        }
        Role::Raw => {}
    }
}

/// Render a fiber subtree into a buffer. Rectangles are absolute.
fn render_fiber(fiber: &Fiber, buf: &mut Buffer) {
    let Some(host) = host_descend(fiber) else {
        return;
    };
    match &host.state {
        FiberState::Host(props) => render_host(props, host.rect, buf),
        FiberState::Raw { props, render } => {
            render_host(props, host.rect, buf);
            render(host.rect, buf);
        }
        _ => {}
    }
    for child in &host.children {
        render_fiber(child, buf);
    }
}

struct ElementWidget<'a>(&'a Element);

impl Widget for ElementWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        render_element(self.0, area, buf);
    }
}

fn render_element(element: &Element, area: Rect, buf: &mut Buffer) {
    render_element_with(element, area, buf, true);
}

fn render_element_with(element: &Element, area: Rect, buf: &mut Buffer, apply_self: bool) {
    if let Element::Fragment(fragment) = element {
        let mut node = FlexNode::new(fragment.style.clone());
        for child in &fragment.children {
            node.push(FlexNode::new(child.style().clone()));
        }
        let rects = if apply_self {
            node.solve(area)
        } else {
            node.solve_fixed(area)
        };
        for (child, rect) in fragment.children.iter().zip(rects) {
            render_element_with(child, rect, buf, false);
        }
        return;
    }

    let mut node = FlexNode::new(element.style().clone());
    if let Element::Box(box_element) = element {
        if box_element.borders != Borders::NONE {
            node.style.border = Edges::new(
                if box_element.borders.contains(Borders::TOP) { 1.0 } else { 0.0 },
                if box_element.borders.contains(Borders::RIGHT) {
                    1.0
                } else {
                    0.0
                },
                if box_element.borders.contains(Borders::BOTTOM) {
                    1.0
                } else {
                    0.0
                },
                if box_element.borders.contains(Borders::LEFT) {
                    1.0
                } else {
                    0.0
                },
            );
        }
    }
    for child in element.children() {
        node.push(FlexNode::new(child.style().clone()));
    }
    if let Some(props) = HostProps::from_element(element) {
        render_host(&props, area, buf);
    }
    if let Element::Raw(raw) = element {
        if let Some(render) = &raw.render {
            render(area, buf);
        }
    }
    let rects = if apply_self {
        node.solve(area)
    } else {
        node.solve_fixed(area)
    };
    for (child, rect) in element.children().iter().zip(rects) {
        render_element_with(child, rect, buf, false);
    }
}

/// React-style reconciliation: render components, diff children by key and
/// type, compute layouts, and commit only the changed fibers to a retained
/// buffer.
pub struct Reconciler {
    root: Option<Fiber>,
    area: Rect,
    buffer: Buffer,
    next_id: FiberId,
    frame: usize,
    stats: ReconcileStats,
    patches: Vec<Patch>,
    pending_effects: Vec<Box<dyn FnOnce()>>,
}

impl Default for Reconciler {
    fn default() -> Self {
        Self::new()
    }
}

impl Reconciler {
    pub fn new() -> Self {
        Reconciler {
            root: None,
            area: Rect::default(),
            buffer: Buffer::default(),
            next_id: 0,
            frame: 0,
            stats: ReconcileStats::default(),
            patches: Vec::new(),
            pending_effects: Vec::new(),
        }
    }

    /// Render one frame of `root` inside `area` and return the diff patches.
    pub fn render(&mut self, root: Element, area: Rect) -> &[Patch] {
        let root = normalize_root(root);
        self.begin(area);

        let mut ids = self.next_id;
        let mut fiber = match self.root.take() {
            Some(mut old)
                if old.kind() == root.kind() && old.key.as_deref() == root.key() =>
            {
                old.mounted = false;
                old.dirty = false;
                self.stats.reused += 1;
                old
            }
            Some(mut old) => {
                take_cleanups_from(&mut old, &mut self.pending_effects);
                self.stats.unmounted += 1;
                self.patches.push(Patch {
                    target: old.id,
                    kind: PatchKind::Unmount,
                    rect: old.rect,
                });
                let id = next_id(&mut ids);
                self.stats.mounted += 1;
                new_fiber(id)
            }
            None => {
                let id = next_id(&mut ids);
                self.stats.mounted += 1;
                new_fiber(id)
            }
        };

        fiber.key = root.key().map(ToOwned::to_owned);
        render_one(
            &mut fiber,
            root,
            area,
            &mut self.stats,
            &mut self.patches,
            &mut ids,
            &mut self.pending_effects,
        );
        self.finish(fiber, area, ids);
        &self.patches
    }

    /// Re-render the existing component tree without providing a new root
    /// element. Useful after dispatching an input event: component instances
    /// keep their identity and state.
    pub fn render_root(&mut self, area: Rect) -> &[Patch] {
        self.begin(area);
        let mut ids = self.next_id;
        let mut fiber = match self.root.take() {
            Some(mut root) => {
                root.mounted = false;
                root.dirty = false;
                self.stats.reused += 1;
                root
            }
            None => {
                let id = next_id(&mut ids);
                self.stats.mounted += 1;
                new_fiber(id)
            }
        };
        render_existing(
            &mut fiber,
            area,
            &mut self.stats,
            &mut self.patches,
            &mut ids,
            &mut self.pending_effects,
        );
        self.finish(fiber, area, ids);
        &self.patches
    }

    /// Dispatch an input event to every mounted component. Returns `true` if
    /// any component handled it and a redraw is needed.
    pub fn dispatch(&mut self, event: &Input) -> bool {
        match self.root.as_mut() {
            Some(root) => dispatch_to(root, event),
            None => false,
        }
    }

    /// Draw the retained buffer through any screenful backend. Unchanged
    /// frames are skipped because the terminal buffer already matches.
    pub fn draw<B: Backend>(&mut self, terminal: &mut Terminal<B>, root: Element) -> io::Result<()> {
        let area = terminal.get_frame().size();
        self.render(root, area);
        self.present(terminal, area)
    }

    /// Draw the current tree after `render_root`, without a new root element.
    pub fn draw_current<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> io::Result<()> {
        let area = terminal.get_frame().size();
        self.render_root(area);
        self.present(terminal, area)
    }

    fn begin(&mut self, area: Rect) {
        self.frame += 1;
        self.stats = ReconcileStats {
            frame: self.frame,
            ..ReconcileStats::default()
        };
        self.patches.clear();
        self.area = area;
    }

    fn finish(&mut self, mut fiber: Fiber, area: Rect, ids: FiberId) {
        if host_descend(&fiber).is_some() {
            let host = host_descend_mut(&mut fiber).expect("host fiber");
            layout_host(host, area, true, &mut self.stats, &mut self.patches);
        }
        collect_effects(&mut fiber, &mut self.pending_effects);
        self.stats.effects = self.pending_effects.len();
        self.next_id = ids;
        self.root = Some(fiber);
        self.commit();
    }

    fn present<B: Backend>(&mut self, terminal: &mut Terminal<B>, area: Rect) -> io::Result<()> {
        if !self.patches.is_empty() {
            terminal.draw(|f| {
                f.render_widget(BufferSnapshot(&self.buffer), area);
            })?;
        }
        self.flush_effects();
        Ok(())
    }

    /// Run effects queued by the most recent render(s).
    pub fn flush_effects(&mut self) {
        for effect in std::mem::take(&mut self.pending_effects) {
            effect();
        }
    }

    /// Patches produced by the most recent render pass.
    pub fn patches(&self) -> &[Patch] {
        &self.patches
    }

    /// Work counters for the most recent render pass.
    pub fn stats(&self) -> ReconcileStats {
        self.stats
    }

    /// Number of fibers currently retained.
    pub fn fiber_count(&self) -> usize {
        fn count(fiber: &Fiber) -> usize {
            1 + fiber.children.iter().map(count).sum::<usize>()
        }
        self.root.as_ref().map(count).unwrap_or(0)
    }

    /// Text content of every text leaf, in render order. Handy for tests and
    /// for inspecting what a component tree produced.
    pub fn texts(&self) -> Vec<String> {
        fn collect(fiber: &Fiber, out: &mut Vec<String>) {
            let Some(host) = host_descend(fiber) else {
                return;
            };
            if let FiberState::Host(props) = &host.state {
                if props.role == Role::Text {
                    out.push(props.text.clone());
                }
            }
            for child in &host.children {
                collect(child, out);
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            collect(root, &mut out);
        }
        out
    }

    /// The retained image of the last committed frame.
    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// Apply the current patches to the retained buffer. Changed fibers are
    /// re-rendered; everything else stays untouched.
    fn commit(&mut self) {
        if self.buffer.area != self.area {
            self.buffer = Buffer::empty(self.area);
        }
        let patches = self.patches.clone();
        let root = self.root.take().expect("root fiber");
        let mut staging = self.buffer.clone();
        for patch in &patches {
            if matches!(patch.kind, PatchKind::Unmount | PatchKind::Move { .. }) {
                clear_rect(&mut staging, patch.rect);
            }
        }
        for patch in &patches {
            if let Some(fiber) = find_fiber(&root, patch.target) {
                render_fiber(fiber, &mut staging);
            }
        }
        self.buffer = staging;
        self.root = Some(root);
    }
}

fn next_id(ids: &mut FiberId) -> FiberId {
    let id = *ids;
    *ids += 1;
    id
}

fn clear_rect(buf: &mut Buffer, rect: Rect) {
    for y in rect.top()..rect.bottom() {
        for x in rect.left()..rect.right() {
            if y < buf.area.height && x < buf.area.width {
                buf.get_mut(x, y).reset();
            }
        }
    }
}

struct BufferSnapshot<'a>(&'a Buffer);

impl Widget for BufferSnapshot<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        for y in 0..area.height {
            for x in 0..area.width {
                let cell = self.0.get(x, y).clone();
                *buf.get_mut(x, y) = cell;
            }
        }
    }
}

fn collect_effects(fiber: &mut Fiber, out: &mut Vec<Box<dyn FnOnce()>>) {
    out.extend(fiber.context.take_effects());
    for child in &mut fiber.children {
        collect_effects(child, out);
    }
}

/// Gather cleanups from an entire subtree before it is unmounted.
fn take_cleanups_from(fiber: &mut Fiber, out: &mut Vec<Box<dyn FnOnce()>>) {
    out.extend(fiber.context.take_cleanups());
    for child in &mut fiber.children {
        take_cleanups_from(child, out);
    }
}

/// Re-render a retained tree after component state changed through an input
/// event. Component fibers keep their instance and reproduce their output;
/// host fibers keep their element identity and simply re-layout.
fn render_existing(
    fiber: &mut Fiber,
    size: Rect,
    stats: &mut ReconcileStats,
    patches: &mut Vec<Patch>,
    ids: &mut FiberId,
    effects: &mut Vec<Box<dyn FnOnce()>>,
) {
    fiber.mounted = false;
    fiber.dirty = false;

    if let FiberState::Component { component, .. } = &mut fiber.state {
        fiber.context.size = size;
        stats.rendered_components += 1;
        let output = component.render(&mut fiber.context);
        // Keep a Box as the component's single host child, matching
        // `render_one`. Only fragments are transparent here; flattening the
        // Box itself would replace its borders/layout node with its children.
        let children = match output {
            Element::Fragment(fragment) => fragment.children,
            other => vec![other],
        };
        fiber.children = reconcile_children(
            std::mem::take(&mut fiber.children),
            children,
            size,
            stats,
            patches,
            ids,
            effects,
        );
        return;
    }

    for child in &mut fiber.children {
        let host_rect = host_descend(child).map(|host| host.rect);
        let child_size = match host_rect {
            Some(rect) if rect.width > 0 && rect.height > 0 => rect,
            _ => size,
        };
        render_existing(child, child_size, stats, patches, ids, effects);
    }
}

/// Deliver an input event to every mounted component, depth-first.
fn dispatch_to(fiber: &mut Fiber, event: &Input) -> bool {
    let mut handled = false;
    if let FiberState::Component { component, .. } = &mut fiber.state {
        handled |= component.on_event(event);
    }
    for child in &mut fiber.children {
        handled |= dispatch_to(child, event);
    }
    handled
}

/// Render one component/host fiber against a new element and reconcile its
/// children.
fn render_one(
    fiber: &mut Fiber,
    mut element: Element,
    size: Rect,
    stats: &mut ReconcileStats,
    patches: &mut Vec<Patch>,
    ids: &mut FiberId,
    effects: &mut Vec<Box<dyn FnOnce()>>,
) {
    let mut children = match &mut element {
        Element::Box(box_element) => std::mem::take(&mut box_element.children),
        _ => Vec::new(),
    };

    let changed = apply_element(&mut fiber.state, &mut element);
    if changed {
        fiber.dirty = true;
        if !fiber.mounted {
            stats.updated_props += 1;
            patches.push(Patch {
                target: fiber.id,
                kind: PatchKind::Props,
                rect: fiber.rect,
            });
        }
    }

    let output = match &mut fiber.state {
        FiberState::Component { component, .. } => {
            fiber.context.size = size;
            stats.rendered_components += 1;
            Some(component.render(&mut fiber.context))
        }
        _ => None,
    };
    if let Some(output) = output {
        children = vec![output];
    }

    fiber.children = reconcile_children(
        std::mem::take(&mut fiber.children),
        children,
        size,
        stats,
        patches,
        ids,
        effects,
    );
}

/// Keyed child matching, then unkeyed matching by kind and position. Reused
/// fibers keep their component instance, hooks, effects, and rect history.
fn reconcile_children(
    old: Vec<Fiber>,
    new: Vec<Element>,
    size: Rect,
    stats: &mut ReconcileStats,
    patches: &mut Vec<Patch>,
    ids: &mut FiberId,
    effects: &mut Vec<Box<dyn FnOnce()>>,
) -> Vec<Fiber> {
    let mut old: Vec<Option<Fiber>> = old.into_iter().map(Some).collect();
    let mut elements: Vec<Option<Element>> = flatten_fragments(new)
        .into_iter()
        .map(Some)
        .collect();
    let mut slots: Vec<Option<Fiber>> = (0..elements.len()).map(|_| None).collect();
    let mut used = vec![false; old.len()];

    let mut keyed: HashMap<String, usize> = HashMap::new();
    for (index, slot) in old.iter().enumerate() {
        if let Some(fiber) = slot {
            if let Some(key) = &fiber.key {
                keyed.entry(key.clone()).or_insert(index);
            }
        }
    }

    // Keyed children are matched first, independent of their position.
    for index in 0..elements.len() {
        let key = elements[index]
            .as_ref()
            .and_then(|element| element.key())
            .map(ToOwned::to_owned);
        let Some(key) = key else {
            continue;
        };
        let Some(&old_index) = keyed.get(&key) else {
            continue;
        };
        let same_kind = old[old_index]
            .as_ref()
            .map(|fiber| fiber.kind() == elements[index].as_ref().unwrap().kind())
            .unwrap_or(false);
        if !used[old_index] && same_kind {
            used[old_index] = true;
            slots[index] = old[old_index].take();
            stats.reused += 1;
            if let Some(fiber) = &slots[index] {
                if old_index != index {
                    stats.moved += 1;
                    patches.push(Patch {
                        target: fiber.id,
                        kind: PatchKind::Move {
                            from: old_index,
                            to: index,
                        },
                        rect: fiber.rect,
                    });
                }
            }
        }
    }

    // Unkeyed children match the next unused old fiber of the same kind.
    let unkeyed: Vec<usize> = (0..old.len())
        .filter(|&index| !used[index] && old[index].as_ref().unwrap().key.is_none())
        .collect();
    let mut cursor = 0;
    for index in 0..elements.len() {
        if slots[index].is_some()
            || elements[index]
                .as_ref()
                .and_then(|element| element.key())
                .is_some()
        {
            continue;
        }
        let kind = elements[index].as_ref().unwrap().kind();
        let candidate = unkeyed[cursor..]
            .iter()
            .copied()
            .find(|&old_index| !used[old_index] && old[old_index].as_ref().unwrap().kind() == kind);
        if let Some(old_index) = candidate {
            used[old_index] = true;
            slots[index] = old[old_index].take();
            stats.reused += 1;
            cursor = unkeyed
                .iter()
                .position(|&index| index == old_index)
                .unwrap()
                + 1;
        }
    }

    for index in 0..old.len() {
        if !used[index] {
            if let Some(mut fiber) = old[index].take() {
                take_cleanups_from(&mut fiber, effects);
                stats.unmounted += 1;
                patches.push(Patch {
                    target: fiber.id,
                    kind: PatchKind::Unmount,
                    rect: fiber.rect,
                });
            }
        }
    }

    let mut result = Vec::with_capacity(elements.len());
    for index in 0..elements.len() {
        let element = elements[index].take().unwrap();
        let mut fiber = match slots[index].take() {
            Some(mut fiber) => {
                fiber.mounted = false;
                fiber.dirty = false;
                fiber
            }
            None => {
                stats.mounted += 1;
                let fiber = new_fiber(next_id(ids));
                patches.push(Patch {
                    target: fiber.id,
                    kind: PatchKind::Mount,
                    rect: Rect::default(),
                });
                fiber
            }
        };
        fiber.key = element.key().map(ToOwned::to_owned);
        render_one(&mut fiber, element, size, stats, patches, ids, effects);
        result.push(fiber);
    }
    result
}

/// Flexbox layout pass. Only the host descendants of fibers participate in
/// layout; component fibers are transparent.
fn layout_host(
    fiber: &mut Fiber,
    area: Rect,
    apply_self: bool,
    stats: &mut ReconcileStats,
    patches: &mut Vec<Patch>,
) {
    let previous = fiber.rect;
    fiber.rect = area;

    let mut node = FlexNode::new(
        fiber
            .props()
            .map(|props| props.style.clone())
            .unwrap_or_default(),
    );
    if let Some(props) = fiber.props() {
        if props.borders != Borders::NONE {
            node.style.border = props.border_edges();
        }
    }

    let child_indices: Vec<usize> = fiber
        .children
        .iter()
        .enumerate()
        .filter_map(|(index, child)| host_descend(child).map(|_| index))
        .collect();
    for &index in &child_indices {
        let child = host_descend(&fiber.children[index]).expect("host child");
        node.push(FlexNode::new(
            child.props().map(|props| props.style.clone()).unwrap_or_default(),
        ));
    }

    let rects = if apply_self {
        node.solve(area)
    } else {
        node.solve_fixed(area)
    };
    for (slot, &index) in child_indices.iter().enumerate() {
        let child = host_descend_mut(&mut fiber.children[index]).expect("host child");
        layout_host(child, rects[slot], false, stats, patches);
    }

    if fiber.dirty || previous != area {
        fiber.dirty = false;
        stats.updated_layout += 1;
        patches.push(Patch {
            target: fiber.id,
            kind: PatchKind::Layout,
            rect: area,
        });
    }
}

/// Owns a single component and its state across frames — the simple retained
/// model. Use [`Reconciler`] for keyed, multi-component reconciliation.
pub struct Runtime<C: Component> {
    component: C,
    context: Context,
}

impl<C: Component> Runtime<C> {
    pub fn new(component: C) -> Self {
        Runtime {
            component,
            context: Context::default(),
        }
    }

    pub fn context(&mut self) -> &mut Context {
        &mut self.context
    }

    pub fn component(&self) -> &C {
        &self.component
    }

    pub fn component_mut(&mut self) -> &mut C {
        &mut self.component
    }

    /// Render one frame through any screenful backend.
    pub fn draw<B: Backend>(&mut self, terminal: &mut Terminal<B>) -> io::Result<()> {
        let component = &mut self.component;
        let context = &mut self.context;
        terminal.draw(|f: &mut Frame<B>| {
            context.size = f.size();
            let element = component.render(context);
            f.render_widget(ElementWidget(&element), f.size());
        })?;
        for effect in context.take_effects() {
            effect();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_element_renders_into_buffer() {
        let element: Element = TextElement::new("hello").into();
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        render_element(&element, *buf.area(), &mut buf);
        assert_eq!(buf.get(0, 0).symbol, "h");
        assert_eq!(buf.get(4, 0).symbol, "o");
    }

    #[test]
    fn box_element_lays_out_children() {
        let element: Element = BoxElement::new(FlexStyle::default())
            .child(TextElement::new("ab").into())
            .child(TextElement::new("cd").into())
            .into();
        let mut buf = Buffer::empty(Rect::new(0, 0, 10, 1));
        render_element(&element, *buf.area(), &mut buf);
        let line: String = buf.content().iter().map(|c| c.symbol.as_str()).collect();
        assert!(line.starts_with("abcd"));
    }

    #[test]
    fn state_persists_between_lookups() {
        let mut ctx = Context::default();
        let first = ctx.use_state("count", 0usize);
        first.set(7);
        let second = ctx.use_state("count", 0usize);
        assert_eq!(second.get(), 7);
    }

    #[test]
    fn effects_run_only_when_dependencies_change() {
        let mut ctx = Context::default();
        ctx.use_effect("effect", 1, || {});
        ctx.use_effect("effect", 1, || {});
        assert_eq!(ctx.take_effects().len(), 1);
        ctx.use_effect("effect", 2, || {});
        assert_eq!(ctx.take_effects().len(), 1);
        assert!(ctx.take_effects().is_empty());
    }

    #[test]
    fn component_renders_an_element_tree() {
        struct App;
        impl Component for App {
            fn render(&mut self, ctx: &mut Context) -> Element {
                let count = ctx.use_state("count", 0usize);
                BoxElement::new(FlexStyle::default())
                    .child(TextElement::new(format!("n={}", count.get())).into())
                    .into()
            }
        }

        let mut runtime = Runtime::new(App);
        let Runtime { component, context } = &mut runtime;
        let element = component.render(context);
        match element {
            Element::Box(box_element) => match &box_element.children[0] {
                Element::Text(text) => assert_eq!(text.text, "n=0"),
                _ => panic!("expected text child"),
            },
            _ => panic!("expected box element"),
        }
    }

    #[test]
    fn draw_current_keeps_a_box_root_intact() {
        use crate::backend::TestBackend;

        struct App;
        impl Component for App {
            fn render(&mut self, _ctx: &mut Context) -> Element {
                BoxElement::new(FlexStyle::default())
                    .title("app")
                    .borders(Borders::ALL)
                    .child(TextElement::new("hello").into())
                    .into()
            }
        }

        let mut terminal = Terminal::new(TestBackend::new(20, 5)).unwrap();
        let mut reconciler = Reconciler::new();
        reconciler
            .draw(&mut terminal, ComponentElement::new(App).into())
            .unwrap();
        let before = terminal.backend().buffer().get(0, 0).symbol.clone();
        assert_eq!(before, "┌");

        reconciler.draw_current(&mut terminal).unwrap();
        let after = terminal.backend().buffer().get(0, 0).symbol.clone();
        assert_eq!(after, "┌");
        assert_eq!(terminal.backend().buffer().get(1, 0).symbol, "a");
    }

    fn counter(key: &'static str) -> Element {
        ComponentElement::new(Counter { key })
            .key(key)
            .into()
    }

    struct Counter {
        key: &'static str,
    }

    impl Component for Counter {
        fn render(&mut self, ctx: &mut Context) -> Element {
            let count = ctx.use_state("renders", 0usize);
            count.update(|value| *value += 1);
            TextElement::new(format!("{}:{}", self.key, count.get())).into()
        }
    }

    #[test]
    fn reconciler_mounts_then_reuses_unchanged_tree() {
        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 40, 3);
        let element = || {
            BoxElement::new(FlexStyle::default())
                .child(TextElement::new("one").into())
                .child(TextElement::new("two").into())
                .into()
        };
        reconciler.render(element(), area);
        assert_eq!(reconciler.stats().mounted, 3);
        assert_eq!(reconciler.fiber_count(), 3);
        assert!(reconciler.patches().iter().any(|p| p.kind == PatchKind::Mount));

        reconciler.render(element(), area);
        assert_eq!(reconciler.stats().reused, 3);
        assert_eq!(reconciler.stats().mounted, 0);
        assert_eq!(reconciler.stats().unmounted, 0);
        assert!(reconciler.patches().is_empty());
    }

    #[test]
    fn reconciler_updates_only_changed_text() {
        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 40, 3);
        reconciler.render(
            BoxElement::new(FlexStyle::default())
                .child(TextElement::new("one").into())
                .child(TextElement::new("two").into())
                .into(),
            area,
        );
        reconciler.render(
            BoxElement::new(FlexStyle::default())
                .child(TextElement::new("one").into())
                .child(TextElement::new("changed").into())
                .into(),
            area,
        );
        assert_eq!(reconciler.stats().updated_props, 1);
        assert_eq!(reconciler.stats().reused, 3);
        assert_eq!(
            reconciler
                .patches()
                .iter()
                .filter(|patch| patch.kind == PatchKind::Props)
                .count(),
            1
        );
        assert_eq!(reconciler.texts(), vec!["one", "changed"]);
    }

    #[test]
    fn keyed_children_are_reused_when_reordered() {
        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 40, 3);
        let children = |first: &'static str, second: &'static str| {
            BoxElement::new(FlexStyle::default())
                .child(TextElement::new(first).key(first).into())
                .child(TextElement::new(second).key(second).into())
                .into()
        };

        reconciler.render(children("a", "b"), area);
        let ids_before: Vec<_> = reconciler
            .patches()
            .iter()
            .map(|patch| patch.target)
            .collect();
        reconciler.render(children("b", "a"), area);
        let stats = reconciler.stats();
        assert_eq!(stats.unmounted, 0);
        assert_eq!(stats.mounted, 0);
        assert_eq!(stats.reused, 3);
        assert!(stats.moved >= 1);
        assert_eq!(reconciler.texts(), vec!["b", "a"]);
        assert!(ids_before.len() >= 3);
    }

    #[test]
    fn component_state_follows_its_key() {
        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 40, 3);
        let tree = |first: &'static str, second: &'static str| {
            BoxElement::new(FlexStyle::default())
                .child(counter(first))
                .child(counter(second))
                .into()
        };

        reconciler.render(tree("a", "b"), area);
        assert_eq!(reconciler.texts(), vec!["a:1", "b:1"]);
        reconciler.render(tree("b", "a"), area);
        assert_eq!(reconciler.texts(), vec!["b:2", "a:2"]);
        assert_eq!(reconciler.stats().unmounted, 0);
    }

    #[test]
    fn replacing_a_component_resets_its_state() {
        struct Other;
        impl Component for Other {
            fn render(&mut self, _ctx: &mut Context) -> Element {
                TextElement::new("other").into()
            }
        }

        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 40, 3);
        reconciler.render(counter("a"), area);
        reconciler.render(ComponentElement::new(Other).key("a").into(), area);
        assert_eq!(reconciler.texts(), vec!["other"]);
        assert_eq!(reconciler.stats().unmounted, 1);
        assert_eq!(reconciler.stats().mounted, 2);
    }

    #[test]
    fn effects_run_after_commit_only_when_deps_change() {
        let runs = Rc::new(RefCell::new(0usize));
        struct WithEffect(Rc<RefCell<usize>>);
        impl Component for WithEffect {
            fn render(&mut self, ctx: &mut Context) -> Element {
                let deps = ctx.use_state("deps", 0u64);
                let runs = self.0.clone();
                ctx.use_effect("log", deps.get(), move || {
                    *runs.borrow_mut() += 1;
                });
                TextElement::new("effect").into()
            }
        }

        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 40, 3);
        reconciler.render(ComponentElement::new(WithEffect(runs.clone())).into(), area);
        assert_eq!(reconciler.stats().effects, 1);
        assert_eq!(*runs.borrow(), 0);
        reconciler.flush_effects();
        assert_eq!(*runs.borrow(), 1);

        reconciler.render(ComponentElement::new(WithEffect(runs.clone())).into(), area);
        reconciler.flush_effects();
        assert_eq!(*runs.borrow(), 1);
    }

    #[test]
    fn unmount_clears_removed_cells_from_retained_buffer() {
        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 10, 1);
        reconciler.render(
            BoxElement::new(FlexStyle::default())
                .child(TextElement::new("abc").into())
                .into(),
            area,
        );
        assert_eq!(reconciler.buffer().get(0, 0).symbol, "a");
        reconciler.render(BoxElement::new(FlexStyle::default()).into(), area);
        assert_eq!(reconciler.buffer().get(0, 0).symbol, " ");
        assert_eq!(reconciler.stats().unmounted, 1);
    }

    #[test]
    fn memo_reuses_a_value_until_dependencies_change() {
        let mut ctx = Context::default();
        let calls = Rc::new(RefCell::new(0usize));
        let compute = |ctx: &mut Context, calls: &Rc<RefCell<usize>>, deps| {
            let calls = calls.clone();
            ctx.use_memo("values", deps, move || {
                *calls.borrow_mut() += 1;
                vec![deps, 2]
            })
        };

        assert_eq!(compute(&mut ctx, &calls, 1), vec![1, 2]);
        assert_eq!(compute(&mut ctx, &calls, 1), vec![1, 2]);
        assert_eq!(*calls.borrow(), 1);
        assert_eq!(compute(&mut ctx, &calls, 2), vec![2, 2]);
        assert_eq!(*calls.borrow(), 2);
    }

    #[test]
    fn effect_cleanup_runs_before_the_next_effect() {
        let mut ctx = Context::default();
        let log = Rc::new(RefCell::new(Vec::new()));
        for (deps, label) in [(1, "first"), (2, "second")] {
            let effect_log = log.clone();
            ctx.use_effect("effect", deps, move || {
                effect_log.borrow_mut().push(format!("effect {}", label));
            });
            let cleanup_log = log.clone();
            ctx.use_cleanup("effect", move || {
                cleanup_log.borrow_mut().push(format!("cleanup {}", label));
            });
            for effect in ctx.take_effects() {
                effect();
            }
        }
        assert_eq!(
            *log.borrow(),
            vec!["effect first", "cleanup first", "effect second"]
        );
    }

    #[test]
    fn unmounting_a_component_runs_its_cleanup() {
        let log = Rc::new(RefCell::new(Vec::new()));
        struct WithCleanup(Rc<RefCell<Vec<String>>>);
        impl Component for WithCleanup {
            fn render(&mut self, ctx: &mut Context) -> Element {
                let log = self.0.clone();
                ctx.use_effect("effect", 0, move || {
                    log.borrow_mut().push("effect".to_string());
                });
                let log = self.0.clone();
                ctx.use_cleanup("effect", move || {
                    log.borrow_mut().push("cleanup".to_string());
                });
                TextElement::new("cleanup").into()
            }
        }

        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 20, 1);
        reconciler.render(
            ComponentElement::new(WithCleanup(log.clone())).key("a").into(),
            area,
        );
        reconciler.flush_effects();
        assert_eq!(*log.borrow(), vec!["effect"]);

        reconciler.render(
            ComponentElement::new(WithCleanup(log.clone())).key("b").into(),
            area,
        );
        reconciler.flush_effects();
        assert_eq!(*log.borrow(), vec!["effect", "cleanup", "effect"]);
    }

    #[test]
    fn fragments_are_spliced_into_their_parent() {
        let mut reconciler = Reconciler::new();
        reconciler.render(
            BoxElement::new(FlexStyle::default())
                .child(
                    FragmentElement::new(vec![
                        TextElement::new("a").into(),
                        TextElement::new("b").into(),
                    ])
                    .into(),
                )
                .child(TextElement::new("c").into())
                .into(),
            Rect::new(0, 0, 20, 1),
        );
        assert_eq!(reconciler.texts(), vec!["a", "b", "c"]);
        assert_eq!(reconciler.fiber_count(), 4);
    }

    #[test]
    fn events_update_retained_components() {
        let count = Rc::new(RefCell::new(0usize));
        struct InputCounter(Rc<RefCell<usize>>);
        impl Component for InputCounter {
            fn render(&mut self, ctx: &mut Context) -> Element {
                let renders = ctx.use_state("count", 0usize);
                renders.set(self.0.borrow().clone());
                TextElement::new(format!("count {}", renders.get())).into()
            }

            fn on_event(&mut self, event: &Input) -> bool {
                if *event == Input::Key('+') {
                    *self.0.borrow_mut() += 1;
                    true
                } else {
                    false
                }
            }
        }

        let mut reconciler = Reconciler::new();
        let area = Rect::new(0, 0, 20, 1);
        reconciler.render(
            ComponentElement::new(InputCounter(count.clone())).into(),
            area,
        );
        assert_eq!(reconciler.texts(), vec!["count 0"]);
        assert!(reconciler.dispatch(&Input::Key('+')));
        assert!(!reconciler.dispatch(&Input::Key('-')));
        reconciler.render_root(area);
        assert_eq!(reconciler.texts(), vec!["count 1"]);
        assert_eq!(reconciler.stats().rendered_components, 1);
        assert_eq!(reconciler.stats().updated_props, 1);
    }

    #[test]
    fn reconciler_draws_to_a_test_backend() {
        use crate::backend::TestBackend;
        use crate::Terminal;

        let backend = TestBackend::new(20, 1);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut reconciler = Reconciler::new();
        reconciler
            .draw(
                &mut terminal,
                TextElement::new("hello").into(),
            )
            .unwrap();
        let rendered: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol.as_str())
            .collect();
        assert!(rendered.starts_with("hello"));
    }
}
