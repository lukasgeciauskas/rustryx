//! Layers: the stack every floating surface joins (popovers, menus, dialogs,
//! hover cards), upstream `Layer/layerStack.ts`, `useLayerDismissal` and
//! `outsidePress`.
//!
//! [`layer`] draws its content above the rest of the window (a GPUI
//! `deferred` draw, the counterpart of a portal) and puts it on the window's
//! layer stack while it is drawn. The stack orders layers by nesting depth,
//! then by when they opened, and the topmost one:
//!
//! - closes on Escape (`EscapeBehavior::Close`), or swallows it (`Block`);
//! - closes on a press outside it and outside the layers nested in it.
//!
//! A layer that is drawn but not on screen in the sense that matters (upstream
//! `isPresent`, asked at press time) is skipped: the press goes to the layer beneath it.
//! [`layer_depth`] reads the depth content renders at, and [`topmost_layer`] the layer an
//! Escape would reach, so a surface can order itself against another layer.
//!
//! [`anchored_layer`] wraps a trigger without changing its layout and draws a
//! layer on one side of it, placed by [`crate::anchored::position_layer`].
//! Focus trapping and entrance motion come with the components that need
//! them (Popover, Dialog, Tooltip).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::panic::Location;
use std::rc::{Rc, Weak};

use gpui::{
    Anchor, AnyElement, App, Bounds, DispatchPhase, Element, ElementId, Global, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseDownEvent, ParentElement as _, Pixels, Point,
    Styled as _, Subscription, Window, WindowId, anchored, deferred,
};

use crate::anchored::{LayerOptions, LayerPosition, position_layer};
use crate::{provide, use_context};

/// Upstream `layerTextReset` (AST-038): the text a layer's content starts from, set by the
/// theme ([`set_layer_text_reset`]), which owns the body type tokens.
#[derive(Clone)]
struct LayerTextReset(Rc<ResetFn>);

/// Builds the reset from the theme in effect.
type ResetFn = dyn Fn(&Window, &App) -> gpui::TextStyleRefinement;

impl Global for LayerTextReset {}

/// Sets the text every layer's content starts from (upstream `layerTextReset`, applied at a
/// layer's content boundary): the body type and the other text properties at their initial
/// values, so a popover or a dialog does not take its trigger's text. `rustryx_theme`'s
/// `init` sets it; without it a layer's content inherits the text around its trigger.
pub fn set_layer_text_reset(
    reset: impl Fn(&Window, &App) -> gpui::TextStyleRefinement + 'static,
    cx: &mut App,
) {
    cx.set_global(LayerTextReset(Rc::new(reset)));
}

/// The text a layer's content starts from, if a reset is set.
fn layer_text_reset(window: &Window, cx: &App) -> Option<gpui::TextStyleRefinement> {
    cx.try_global::<LayerTextReset>()
        .map(|reset| (reset.0)(window, cx))
}

/// What Escape does to the topmost layer, upstream `LayerEscapeBehavior`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EscapeBehavior {
    /// Dismisses it.
    #[default]
    Close,
    /// Keeps it open and stops Escape there, for a layer that must be
    /// answered (an alert dialog).
    Block,
}

type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

/// Whether a layer is on screen right now, asked at press time (upstream `isPresent`).
type PresentFn = Rc<dyn Fn(&Window, &App) -> bool>;

struct Entry {
    /// Its rank on the stack: nesting depth, or the least depth it asked for. A layer
    /// keeps its place (`seq`) when its depth changes, as upstream's re-registration does
    /// (an in-flow region registers again instead).
    depth: Cell<usize>,
    seq: u64,
    escape: Cell<EscapeBehavior>,
    dismiss: RefCell<Dismiss>,
    /// Asked at press time; none means drawn is present.
    present: RefCell<Option<PresentFn>>,
    /// Where it was drawn last frame, in window coordinates.
    bounds: Cell<Option<Bounds<Pixels>>>,
    /// Pressing these does not count as outside (the trigger).
    inside: RefCell<Vec<Bounds<Pixels>>>,
}

#[derive(Default)]
struct WindowStack {
    entries: Vec<Weak<Entry>>,
    next_seq: u64,
    _escape: Option<Subscription>,
}

impl WindowStack {
    fn live(&mut self) -> Vec<Rc<Entry>> {
        self.entries.retain(|entry| entry.strong_count() > 0);
        self.entries.iter().filter_map(Weak::upgrade).collect()
    }
}

impl Entry {
    /// Where it ranks: nesting depth, then registration order.
    fn rank(&self) -> (usize, u64) {
        (self.depth.get(), self.seq)
    }

    /// Upstream `isPresentEntry`: whether it is on screen, asked now.
    fn is_present(&self, window: &Window, cx: &App) -> bool {
        let present = self.present.borrow().clone();
        present.is_none_or(|present| present(window, cx))
    }
}

/// Upstream `topPresentEntry`: the top-most present layer of `stack`. The stack is not
/// borrowed while presence is asked.
fn top_present(stack: &RefCell<WindowStack>, window: &Window, cx: &App) -> Option<Rc<Entry>> {
    let live = stack.borrow_mut().live();
    live.into_iter()
        .filter(|e| e.is_present(window, cx))
        .max_by_key(|e| e.rank())
}

/// Whether `point` is on a layer drawn above `entry` on the stack, present or not: a press
/// there is not outside `entry`.
fn above_contains(stack: &RefCell<WindowStack>, entry: &Entry, point: Point<Pixels>) -> bool {
    let live = stack.borrow_mut().live();
    live.iter()
        .filter(|e| e.rank() > entry.rank())
        .any(|e| e.bounds.get().is_some_and(|b| b.contains(&point)))
}

#[derive(Default)]
struct LayerStacks(HashMap<WindowId, Rc<RefCell<WindowStack>>>);

impl Global for LayerStacks {}

fn window_stack(window: &Window, cx: &mut App) -> Rc<RefCell<WindowStack>> {
    let id = window.window_handle().window_id();
    let stacks = cx.default_global::<LayerStacks>();
    if let Some(stack) = stacks.0.get(&id) {
        return stack.clone();
    }
    let stack = Rc::new(RefCell::new(WindowStack::default()));
    stacks.0.insert(id, stack.clone());
    let weak = Rc::downgrade(&stack);
    let handle = window.window_handle();
    let subscription = cx.observe_keystrokes(move |event, window, cx| {
        if window.window_handle() != handle || event.keystroke.key != "escape" {
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        let Some(stack) = weak.upgrade() else { return };
        let top = top_present(&stack, window, cx);
        if let Some(top) = top
            && top.escape.get() == EscapeBehavior::Close
        {
            let dismiss = top.dismiss.borrow().clone();
            dismiss(window, cx);
        }
    });
    stack.borrow_mut()._escape = Some(subscription);
    stack
}

/// The least depth of a modal layer, above any non-modal nesting.
pub const MODAL_DEPTH: usize = 100;

/// The nesting depth a layer gives its content.
#[derive(Clone, Copy)]
pub(crate) struct LayerDepth(pub(crate) usize);

/// The depth of the surface content draws on: only layers that draw a surface of
/// their own ([`layer`], [`anchored_layer`]) change it, so a [`layer_dismissal`]
/// region, which draws in flow, keeps the layer-scoped contexts around it (upstream
/// resets them at a layer's content boundary, not at a `LayerDepthProvider`).
#[derive(Clone, Copy)]
pub(crate) struct SurfaceDepth(pub(crate) usize);

/// The layer whose content this is, for a nested [`layer_dismissal`] region to
/// tell its host's surface and trigger.
#[derive(Clone)]
struct HostLayer(Weak<Entry>);

/// Whether a layer is open in `window`, upstream `hasOpenLayer`.
pub fn has_open_layer(window: &Window, cx: &App) -> bool {
    cx.try_global::<LayerStacks>()
        .and_then(|stacks| stacks.0.get(&window.window_handle().window_id()))
        .is_some_and(|stack| !stack.borrow_mut().live().is_empty())
}

/// How deep in layers the content rendering now is (upstream `useLayerDepth`): 0 outside
/// every layer, else the depth of the innermost layer, or [`layer_dismissal`] region, it
/// sits in. A layer's depth ranks it on the stack and orders its draw, so a surface that
/// must show above the layer some content sits in takes this depth plus one as its
/// [`Layer::min_depth`]. Read it during render.
pub fn layer_depth(cx: &App) -> usize {
    use_context::<LayerDepth>(cx).map_or(0, |d| d.0)
}

/// A layer open on a window's stack, held without keeping it open (see [`topmost_layer`]).
#[derive(Clone)]
pub struct OpenLayer(Weak<Entry>);

impl OpenLayer {
    /// Its depth on the stack while it is open (drawn in the last frame), `None` once it
    /// has closed. A surface that must show above it takes this depth plus one as its
    /// [`Layer::min_depth`].
    pub fn depth(&self) -> Option<usize> {
        self.0.upgrade().map(|entry| entry.depth.get())
    }

    /// Whether it is still open: drawn in the last frame.
    pub fn is_open(&self) -> bool {
        self.0.strong_count() > 0
    }
}

impl PartialEq for OpenLayer {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for OpenLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("OpenLayer").field(&self.depth()).finish()
    }
}

/// The top-most present layer of `window` (upstream `topPresentEntry`), the one an Escape
/// would reach now; `None` when no layer is on screen.
pub fn topmost_layer(window: &Window, cx: &App) -> Option<OpenLayer> {
    let stack = cx
        .try_global::<LayerStacks>()?
        .0
        .get(&window.window_handle().window_id())?
        .clone();
    top_present(&stack, window, cx).map(|entry| OpenLayer(Rc::downgrade(&entry)))
}

/// Draws `content`, the layer's surface, as a layer that `on_dismiss`
/// closes. Keep rendering it while the layer is open; stop to close it.
///
/// Place the surface with [`Layer::anchor`], or give it absolute
/// positioning itself (a full-window dialog), so it takes no space in the
/// flow. Presses outside the surface's box dismiss.
#[track_caller]
pub fn layer(
    content: impl IntoElement,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Layer {
    Layer {
        content: Some(content.into_any_element()),
        dismiss: Rc::new(on_dismiss),
        escape: EscapeBehavior::Close,
        inside: Vec::new(),
        anchor: None,
        source: Location::caller(),
        depth: 0,
        min_depth: 0,
        light_dismiss: true,
        present: None,
    }
}

/// The element [`layer`] returns.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
pub struct Layer {
    content: Option<AnyElement>,
    dismiss: Dismiss,
    escape: EscapeBehavior,
    inside: Vec<Bounds<Pixels>>,
    anchor: Option<(Point<Pixels>, Anchor)>,
    source: &'static Location<'static>,
    depth: usize,
    min_depth: usize,
    light_dismiss: bool,
    present: Option<PresentFn>,
}

impl Layer {
    /// Places the surface's `corner` at `position` in window coordinates,
    /// moved to stay inside the window (GPUI `anchored`).
    pub fn anchor(mut self, position: Point<Pixels>, corner: Anchor) -> Self {
        self.anchor = Some((position, corner));
        self
    }

    /// What Escape does while this layer is topmost.
    pub fn escape(mut self, behavior: EscapeBehavior) -> Self {
        self.escape = behavior;
        self
    }

    /// Whether a press outside the layer dismisses it; on by default. A
    /// layer that covers the window takes its own presses.
    pub fn light_dismiss(mut self, light_dismiss: bool) -> Self {
        self.light_dismiss = light_dismiss;
        self
    }

    /// A modal layer (a dialog): it draws above every layer that opened
    /// before it, and layers opened inside it draw above it.
    pub fn modal(mut self) -> Self {
        self.min_depth = MODAL_DEPTH;
        self
    }

    /// The least depth the layer takes: a surface with a stacking order of its own
    /// (a stack of bottom sheets) ranks its layers by it, above their nesting. A layer
    /// whose depth changes while it is open keeps its place among the layers of its
    /// depth.
    pub fn min_depth(mut self, depth: usize) -> Self {
        self.min_depth = self.min_depth.max(depth);
        self
    }

    /// Upstream `isPresent`: whether the layer is on screen, asked at press time. While
    /// it answers `false` the stack skips it: Escape and outside presses go to the layer
    /// beneath, and it dismisses on neither. A press on it is still not outside the
    /// layers beneath it.
    pub fn is_present(mut self, present: impl Fn(&Window, &App) -> bool + 'static) -> Self {
        self.present = Some(Rc::new(present));
        self
    }

    /// Areas that do not count as outside, such as the trigger, in window
    /// coordinates.
    pub fn inside(mut self, bounds: impl IntoIterator<Item = Bounds<Pixels>>) -> Self {
        self.inside.extend(bounds);
        self
    }
}

struct Registration(Rc<Entry>);

/// Puts a new entry on `window`'s stack, above the layers registered before it.
fn register(
    depth: usize,
    escape: EscapeBehavior,
    dismiss: &Dismiss,
    window: &mut Window,
    cx: &mut App,
) -> Rc<Entry> {
    let stack = window_stack(window, cx);
    let mut stack = stack.borrow_mut();
    let entry = Rc::new(Entry {
        depth: Cell::new(depth),
        seq: stack.next_seq,
        escape: Cell::new(escape),
        dismiss: RefCell::new(dismiss.clone()),
        present: RefCell::new(None),
        bounds: Cell::new(None),
        inside: RefCell::new(Vec::new()),
    });
    stack.next_seq += 1;
    stack.entries.push(Rc::downgrade(&entry));
    entry
}

/// A layer's place on the stack, kept between its prepaint and paint.
pub struct LayerState(Rc<Entry>);

/// Draws the content and records where it went.
struct Measured {
    entry: Rc<Entry>,
    child: AnyElement,
    /// The block size the software keyboard caps an anchored layer to (upstream
    /// `useLayerKeyboardClearance`'s `keyboardCap`): the surface lays out in a column of
    /// at most this height, so a surface that scrolls shrinks to it.
    cap: Option<Pixels>,
}

impl Element for Measured {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // The layer's content boundary: its text starts from the reset (upstream
        // `layerTextReset`), in layout, prepaint (which a deferred draw keeps) and paint.
        let reset = layer_text_reset(window, cx);
        let child = window.with_text_style(reset, |window| self.child.request_layout(window, cx));
        let Some(cap) = self.cap else {
            return (child, ());
        };
        let mut style = gpui::Style {
            display: gpui::Display::Flex,
            flex_direction: gpui::FlexDirection::Column,
            ..Default::default()
        };
        style.max_size.height = gpui::Length::Definite(cap.into());
        (window.request_layout(style, [child], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.entry
            .bounds
            .set(Some(window.element_transform().apply_bounds(bounds)));
        let reset = layer_text_reset(window, cx);
        window.with_text_style(reset, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let reset = layer_text_reset(window, cx);
        window.with_text_style(reset, |window| self.child.paint(window, cx));
    }
}

impl Element for Layer {
    type RequestLayoutState = AnyElement;
    type PrepaintState = LayerState;

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::CodeLocation(*self.source))
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        Some(self.source)
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        self.depth = use_context::<LayerDepth>(cx)
            .map_or(1, |d| d.0 + 1)
            .max(self.min_depth);
        let id = id.expect("layers have an element id");
        let entry = window.with_element_state::<Registration, _>(id, |registration, window| {
            let registration = registration.unwrap_or_else(|| {
                Registration(register(self.depth, self.escape, &self.dismiss, window, cx))
            });
            let entry = registration.0.clone();
            entry.depth.set(self.depth);
            entry.escape.set(self.escape);
            *entry.dismiss.borrow_mut() = self.dismiss.clone();
            *entry.present.borrow_mut() = self.present.clone();
            *entry.inside.borrow_mut() = std::mem::take(&mut self.inside);
            (entry, registration)
        });
        let content = self.content.take().expect("a layer is drawn once");
        let host = HostLayer(Rc::downgrade(&entry));
        let surface = Measured {
            entry,
            child: content,
            cap: None,
        };
        let placed = match self.anchor {
            Some((position, corner)) => anchored()
                .position(position)
                .anchor(corner)
                .snap_to_window()
                .child(surface)
                .into_any_element(),
            None => surface.into_any_element(),
        };
        let mut child = deferred(provide(
            SurfaceDepth(self.depth),
            provide(host, provide(LayerDepth(self.depth), placed)),
        ))
        .with_priority(self.depth)
        .into_any_element();
        let layout_id = child.request_layout(window, cx);
        (layout_id, child)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> LayerState {
        child.prepaint(window, cx);
        let id = id.expect("layers have an element id");
        window.with_element_state::<Registration, _>(id, |registration, _| {
            let registration = registration.expect("registered in request_layout");
            (LayerState(registration.0.clone()), registration)
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut AnyElement,
        state: &mut LayerState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let stack = window_stack(window, cx);
        let entry = Rc::downgrade(&state.0);
        let light_dismiss = self.light_dismiss;
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture || !light_dismiss {
                return;
            }
            let Some(entry) = entry.upgrade() else { return };
            let Some(top) = top_present(&stack, window, cx) else {
                return;
            };
            if !Rc::ptr_eq(&top, &entry) {
                return;
            }
            // Inside this layer, or a layer above it in the stack, or a
            // registered trigger: not outside.
            let position = event.position;
            let contains = |e: &Rc<Entry>| e.bounds.get().is_some_and(|b| b.contains(&position));
            if contains(&entry)
                || entry.inside.borrow().iter().any(|b| b.contains(&position))
                || above_contains(&stack, &entry, position)
            {
                return;
            }
            let dismiss = entry.dismiss.borrow().clone();
            dismiss(window, cx);
        });
        child.paint(window, cx);
    }
}

// ----------------------------------------------------------------------------
// Anchored layers

type PlacedFn = Rc<dyn Fn(LayerPosition, &mut Window, &mut App)>;
/// Places a layer: the anchor's bounds, the layer's size and the viewport,
/// with the layer's options.
pub type PositionFn =
    Rc<dyn Fn(Bounds<Pixels>, gpui::Size<Pixels>, Bounds<Pixels>, &LayerOptions) -> LayerPosition>;

/// A trigger and, while open, a layer on one side of it. See
/// [`anchored_layer`].
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
pub struct AnchoredLayer {
    id: ElementId,
    trigger: AnyElement,
    surface: Option<(AnyElement, Dismiss, LayerOptions)>,
    escape: EscapeBehavior,
    on_placed: Option<PlacedFn>,
    on_geometry: Option<GeometryFn>,
    position: Option<PositionFn>,
    depth: usize,
    light_dismiss: bool,
    match_anchor_width: bool,
    present: Option<PresentFn>,
}

/// Told the trigger's and the placed layer's boxes each frame, in window px.
type GeometryFn = Rc<dyn Fn(Bounds<Pixels>, Bounds<Pixels>, &mut Window, &mut App)>;

/// Wraps `trigger` without changing its layout: it is laid out as if
/// unwrapped, and its bounds anchor the layer [`AnchoredLayer::surface`]
/// opens. The layer joins the window's layer stack like [`layer`]: Escape
/// and presses outside it and its trigger call its `on_dismiss`.
pub fn anchored_layer(id: impl Into<ElementId>, trigger: impl IntoElement) -> AnchoredLayer {
    AnchoredLayer {
        id: id.into(),
        trigger: trigger.into_any_element(),
        surface: None,
        escape: EscapeBehavior::Close,
        on_placed: None,
        on_geometry: None,
        position: None,
        depth: 0,
        light_dismiss: true,
        match_anchor_width: false,
        present: None,
    }
}

impl AnchoredLayer {
    /// Opens `content` as a layer next to the trigger. Keep passing it while
    /// the layer is open; stop to close it.
    pub fn surface(
        mut self,
        content: impl IntoElement,
        options: LayerOptions,
        on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.surface = Some((content.into_any_element(), Rc::new(on_dismiss), options));
        self
    }

    /// What Escape does while this layer is topmost.
    pub fn escape(mut self, behavior: EscapeBehavior) -> Self {
        self.escape = behavior;
        self
    }

    /// Whether a press outside the layer and its trigger dismisses it
    /// (upstream `hasLightDismiss`); on by default.
    pub fn light_dismiss(mut self, light_dismiss: bool) -> Self {
        self.light_dismiss = light_dismiss;
        self
    }

    /// Upstream `isPresent`: whether the layer is on screen, asked at press time; see
    /// [`Layer::is_present`].
    pub fn is_present(mut self, present: impl Fn(&Window, &App) -> bool + 'static) -> Self {
        self.present = Some(Rc::new(present));
        self
    }

    /// Makes the layer at least as wide as its trigger.
    pub fn match_anchor_width(mut self, match_width: bool) -> Self {
        self.match_anchor_width = match_width;
        self
    }

    /// Places the layer with `f` instead of [`position_layer`]: a Selector
    /// puts its selected option over the trigger.
    pub fn position_with(
        mut self,
        f: impl Fn(Bounds<Pixels>, gpui::Size<Pixels>, Bounds<Pixels>, &LayerOptions) -> LayerPosition
        + 'static,
    ) -> Self {
        self.position = Some(Rc::new(f));
        self
    }

    /// Told the trigger's box and the placed layer's box each frame, in window px (a
    /// touch presentation grows the layer out of its trigger).
    pub fn on_geometry(
        mut self,
        f: impl Fn(Bounds<Pixels>, Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_geometry = Some(Rc::new(f));
        self
    }

    /// Told where the layer landed each frame (the side, after any flip).
    pub fn on_placed(mut self, f: impl Fn(LayerPosition, &mut Window, &mut App) + 'static) -> Self {
        self.on_placed = Some(Rc::new(f));
        self
    }
}

/// What an anchored layer keeps from layout to prepaint.
pub struct AnchoredState {
    surface: Option<(AnyElement, Rc<Entry>, LayerOptions)>,
    clearance: Option<KeyboardClearance>,
}

impl Element for AnchoredLayer {
    type RequestLayoutState = AnchoredState;
    type PrepaintState = Option<LayerState>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnchoredState) {
        // Transparent: the trigger's node stands in the parent's layout.
        let layout_id = self.trigger.request_layout(window, cx);
        let Some((content, dismiss, options)) = self.surface.take() else {
            return (
                layout_id,
                AnchoredState {
                    surface: None,
                    clearance: None,
                },
            );
        };
        self.depth = use_context::<LayerDepth>(cx).map_or(1, |d| d.0 + 1);
        let id = id.expect("anchored layers have an element id");
        let escape = self.escape;
        let depth = self.depth;
        let present = self.present.clone();
        let entry = window.with_element_state::<Registration, _>(id, |registration, window| {
            let registration = registration
                .unwrap_or_else(|| Registration(register(depth, escape, &dismiss, window, cx)));
            let entry = registration.0.clone();
            entry.depth.set(depth);
            entry.escape.set(escape);
            *entry.dismiss.borrow_mut() = dismiss.clone();
            *entry.present.borrow_mut() = present;
            (entry, registration)
        });
        // The software keyboard's cap, from the frame that measured it (upstream
        // `useLayerKeyboardClearance`).
        let clearance = window.with_element_state::<KeyboardClearance, _>(id, |state, window| {
            let state = state.unwrap_or_else(|| KeyboardClearance::open(window, cx));
            (state.clone(), state)
        });
        // The keyboard module samples after each frame a reader draws.
        crate::keyboard::keyboard_probe(window, cx);
        let surface = provide(
            SurfaceDepth(depth),
            provide(
                HostLayer(Rc::downgrade(&entry)),
                provide(
                    LayerDepth(depth),
                    Measured {
                        entry: entry.clone(),
                        child: content,
                        cap: clearance.0.cap.get(),
                    },
                ),
            ),
        )
        .into_any_element();
        (
            layout_id,
            AnchoredState {
                surface: Some((surface, entry, options)),
                clearance: Some(clearance),
            },
        )
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut AnchoredState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<LayerState> {
        self.trigger.prepaint(window, cx);
        let (mut surface, entry, options) = state.surface.take()?;
        // The trigger is never outside its own layer.
        *entry.inside.borrow_mut() = vec![window.element_transform().apply_bounds(bounds)];
        if self.match_anchor_width {
            surface = gpui::div()
                .min_w(bounds.size.width)
                .child(surface)
                .into_any_element();
        }
        let measured = surface.layout_as_root(
            gpui::size(
                gpui::AvailableSpace::MaxContent,
                gpui::AvailableSpace::MaxContent,
            ),
            window,
            cx,
        );
        let viewport = Bounds::new(Point::default(), window.viewport_size());
        let mut position = match &self.position {
            Some(place) => place(bounds, measured, viewport, &options),
            None => position_layer(bounds, measured, viewport, &options),
        };
        if let Some(clearance) = state.clearance.as_ref() {
            position = clearance.place(position, measured, viewport, window);
        }
        if let Some(f) = &self.on_placed {
            f(position, window, cx);
        }
        if let Some(f) = &self.on_geometry {
            let anchor = window.element_transform().apply_bounds(bounds);
            f(anchor, Bounds::new(position.origin, measured), window, cx);
        }
        window.defer_draw(
            surface,
            position.origin,
            options.priority.max(self.depth),
            None,
        );
        Some(LayerState(entry))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut AnchoredState,
        entry: &mut Option<LayerState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(entry) = entry.as_ref()
            && self.light_dismiss
        {
            dismiss_on_outside_press(&entry.0, window, cx);
        }
        self.trigger.paint(window, cx);
    }
}

/// Closes the layer of `entry` on a press outside it, its trigger, and the
/// layers above it, while it is topmost.
fn dismiss_on_outside_press(entry: &Rc<Entry>, window: &mut Window, cx: &mut App) {
    let stack = window_stack(window, cx);
    let entry = Rc::downgrade(entry);
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let Some(entry) = entry.upgrade() else { return };
        let Some(top) = top_present(&stack, window, cx) else {
            return;
        };
        if !Rc::ptr_eq(&top, &entry) {
            return;
        }
        let position = event.position;
        let inside = entry.bounds.get().is_some_and(|b| b.contains(&position))
            || entry.inside.borrow().iter().any(|b| b.contains(&position))
            || above_contains(&stack, &entry, position);
        if inside {
            return;
        }
        let dismiss = entry.dismiss.borrow().clone();
        dismiss(window, cx);
    });
}

// ----------------------------------------------------------------------------
// In-flow dismissal (upstream `Layer/useLayerDismissal.ts` with `getContainer`)

#[derive(Default)]
struct DismissalLinks {
    /// This region's place on the stack.
    entry: Weak<Entry>,
    /// The layer the region's content sits in, if any.
    host: Option<Weak<Entry>>,
}

/// What a [`layer_dismissal`] region answers between frames: whether it is the
/// top-most layer, and where its host's surface and trigger are. Cheap to clone;
/// make one, keep it (in keyed state, say) and pass it to the region each frame.
#[derive(Clone, Default)]
pub struct LayerDismissalHandle(Rc<RefCell<DismissalLinks>>);

impl LayerDismissalHandle {
    /// A handle no region has registered with yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Upstream `shouldDismissOnCloseRequest`'s stack rule: whether the region is
    /// registered and the top-most layer, so a press or a close request is its to
    /// answer rather than a layer opened above it.
    pub fn is_topmost(&self, window: &Window, cx: &mut App) -> bool {
        let Some(entry) = self.0.borrow().entry.upgrade() else {
            return false;
        };
        let stack = window_stack(window, cx);
        let top = top_present(&stack, window, cx);
        top.is_some_and(|top| Rc::ptr_eq(&top, &entry))
    }

    /// Whether `point` (window coordinates) is on the surface of the layer the region
    /// sits in, such as the Popover around it (its padding, its close control).
    pub fn host_contains(&self, point: Point<Pixels>) -> bool {
        self.host()
            .is_some_and(|host| host.bounds.get().is_some_and(|b| b.contains(&point)))
    }

    /// Whether `point` is on the host layer's trigger, the control that toggles it.
    pub fn host_trigger_contains(&self, point: Point<Pixels>) -> bool {
        self.host()
            .is_some_and(|host| host.inside.borrow().iter().any(|b| b.contains(&point)))
    }

    /// Whether `point` is on a layer opened above the region (deeper on the stack),
    /// such as a picker its content opened.
    pub fn nested_contains(&self, point: Point<Pixels>, window: &Window, cx: &mut App) -> bool {
        let Some(entry) = self.0.borrow().entry.upgrade() else {
            return false;
        };
        let stack = window_stack(window, cx);
        let live = stack.borrow_mut().live();
        live.iter()
            .filter(|e| e.rank() > entry.rank())
            .any(|e| e.bounds.get().is_some_and(|b| b.contains(&point)))
    }

    fn host(&self) -> Option<Rc<Entry>> {
        self.0.borrow().host.as_ref().and_then(Weak::upgrade)
    }
}

/// A region drawn in flow that joins the window's layer stack while it is drawn,
/// upstream `useLayerDismissal` with a `getContainer` and a `LayerDepthProvider`
/// around its content: it ranks above the layer it sits in, layers opened inside it
/// rank above it, and an Escape that reaches it while it is top-most calls
/// `on_dismiss`. It leaves presses outside it to its owner, as upstream's hook does
/// (read [`LayerDismissalHandle::is_topmost`] at press time).
///
/// Unlike [`layer`] it draws where it is laid out, so a scroller clips it.
#[track_caller]
pub fn layer_dismissal(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> LayerDismissal {
    LayerDismissal {
        id: id.into(),
        content: Some(content.into_any_element()),
        dismiss: Rc::new(on_dismiss),
        escape: EscapeBehavior::Close,
        handle: None,
        present: None,
    }
}

/// The element [`layer_dismissal`] returns.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
pub struct LayerDismissal {
    id: ElementId,
    content: Option<AnyElement>,
    dismiss: Dismiss,
    escape: EscapeBehavior,
    handle: Option<LayerDismissalHandle>,
    present: Option<PresentFn>,
}

impl LayerDismissal {
    /// Upstream `escapeBehavior`: what Escape does while the region is top-most.
    pub fn escape(mut self, behavior: EscapeBehavior) -> Self {
        self.escape = behavior;
        self
    }

    /// Upstream `isPresent`: whether the region is on screen, asked at press time. While
    /// it answers `false` the stack skips it: an Escape goes to the layer beneath, and
    /// [`LayerDismissalHandle::is_topmost`] answers `false`.
    pub fn is_present(mut self, present: impl Fn(&Window, &App) -> bool + 'static) -> Self {
        self.present = Some(Rc::new(present));
        self
    }

    /// The handle the region answers through.
    pub fn handle(mut self, handle: &LayerDismissalHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }
}

/// What a [`LayerDismissal`] keeps from layout to paint.
pub struct LayerDismissalState {
    child: AnyElement,
    entry: Rc<Entry>,
}

impl Element for LayerDismissal {
    type RequestLayoutState = LayerDismissalState;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LayerDismissalState) {
        let depth = use_context::<LayerDepth>(cx).map_or(1, |d| d.0 + 1);
        let host = use_context::<HostLayer>(cx).map(|h| h.0);
        let id = id.expect("dismissal regions have an element id");
        let escape = self.escape;
        let dismiss = self.dismiss.clone();
        let present = self.present.clone();
        let entry = window.with_element_state::<Registration, _>(id, |registration, window| {
            let registration = registration
                .filter(|r| r.0.depth.get() == depth)
                .unwrap_or_else(|| Registration(register(depth, escape, &dismiss, window, cx)));
            let entry = registration.0.clone();
            entry.escape.set(escape);
            *entry.dismiss.borrow_mut() = dismiss.clone();
            *entry.present.borrow_mut() = present;
            (entry, registration)
        });
        if let Some(handle) = &self.handle {
            *handle.0.borrow_mut() = DismissalLinks {
                entry: Rc::downgrade(&entry),
                host,
            };
        }
        let content = self
            .content
            .take()
            .expect("a dismissal region is drawn once");
        let mut child = provide(
            HostLayer(Rc::downgrade(&entry)),
            provide(LayerDepth(depth), content),
        )
        .into_any_element();
        let layout_id = child.request_layout(window, cx);
        (layout_id, LayerDismissalState { child, entry })
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut LayerDismissalState,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Where it shows: a scroller's clip cuts the region down.
        let visible = bounds.intersect(&window.content_mask().bounds);
        state
            .entry
            .bounds
            .set(Some(window.element_transform().apply_bounds(visible)));
        state.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        state: &mut LayerDismissalState,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        state.child.paint(window, cx);
    }
}

// ----------------------------------------------------------------------------
// The software keyboard's clearance (upstream `Layer/useLayerKeyboardClearance.ts` and
// `layerKeyboardClearance.ts`)

/// Upstream `LAYER_KEYBOARD_CLEARANCE_PX`: how far above the software keyboard a capped
/// layer ends, px: the clearance UIKit keeps under a popover the keyboard would cover
/// (measured in a UIKit lab on the iOS 26.2 simulator).
pub const LAYER_KEYBOARD_CLEARANCE_PX: f64 = 10.;

/// Upstream `keyboardClearanceCap`: the block size that keeps a layer
/// [`LAYER_KEYBOARD_CLEARANCE_PX`] above a keyboard covering `inset` px of the layout
/// viewport's bottom, or `None` when the layer, at its own size, is already clear.
pub fn keyboard_clearance_cap(
    top: f64,
    bottom: f64,
    viewport_height: f64,
    inset: f64,
) -> Option<f64> {
    if inset <= 0. {
        return None;
    }
    let limit = viewport_height - inset - LAYER_KEYBOARD_CLEARANCE_PX;
    if bottom <= limit {
        return None;
    }
    Some((limit - top).max(0.))
}

struct ClearanceInner {
    /// The keyboard the cap measures against, once its transition has arrived.
    keyboard: Cell<f64>,
    cap: Cell<Option<Pixels>>,
    /// The block-start edge the layer had when the cap landed (upstream's `lift`), and
    /// its own block size then.
    top: Cell<Option<Pixels>>,
    natural: Cell<Option<Pixels>>,
    _guide: RefCell<Option<crate::keyboard::GuideSubscription>>,
    pending: RefCell<Option<gpui::Task<()>>>,
}

/// An open anchored layer's keyboard clearance. While a software keyboard covers the
/// bottom of the viewport, a layer that would run under it keeps its block-start edge and
/// its block size is capped to end [`LAYER_KEYBOARD_CLEARANCE_PX`] above the keyboard.
/// A rising keyboard caps it once, when the keyboard arrives; a falling one at once. A
/// layer placed above its trigger holds its bottom edge, which a shorter box cannot lift:
/// it is left as it is. Closing drops the state, so a layer reopens at its own size.
#[derive(Clone)]
struct KeyboardClearance(Rc<ClearanceInner>);

impl KeyboardClearance {
    fn open(window: &mut Window, cx: &mut App) -> Self {
        let keyboard = crate::keyboard::get_keyboard_height(window, cx);
        let inner = Rc::new(ClearanceInner {
            keyboard: Cell::new(keyboard),
            cap: Cell::new(None),
            top: Cell::new(None),
            natural: Cell::new(None),
            _guide: RefCell::new(None),
            pending: RefCell::new(None),
        });
        let guide = crate::keyboard::keyboard_layout_guide(window, cx);
        let weak = Rc::downgrade(&inner);
        let profile = guide.profile();
        let subscription = guide.subscribe(window, cx, move |transition, window, cx| {
            let Some(inner) = weak.upgrade() else { return };
            inner.pending.borrow_mut().take();
            let to = transition.to;
            if transition.animated && transition.to > transition.from {
                // Rising: a box's height cannot change on the compositor, so the cap
                // changes once, when the keyboard arrives: Gboard's slide in Chrome, UIKit's
                // notification duration elsewhere.
                let length = match (profile, transition.curve) {
                    (Some(_), Some(curve)) => curve.duration_ms,
                    _ => crate::motion::uikit::timing::KEYBOARD_NOTIFICATION_MS,
                };
                let wait = (transition.start + length - crate::keyboard::keyboard_now(cx)).max(0.);
                let weak = Rc::downgrade(&inner);
                let task = window.spawn(cx, async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs_f64(wait / 1000.))
                        .await;
                    cx.update(|window, _| {
                        if let Some(inner) = weak.upgrade() {
                            inner.keyboard.set(to);
                            window.refresh();
                        }
                    })
                    .ok();
                });
                *inner.pending.borrow_mut() = Some(task);
                return;
            }
            // Falling, or at once.
            inner.keyboard.set(to);
            window.refresh();
        });
        *inner._guide.borrow_mut() = Some(subscription);
        KeyboardClearance(inner)
    }

    /// Where the layer goes this frame, and its cap for the next.
    fn place(
        &self,
        position: LayerPosition,
        measured: gpui::Size<Pixels>,
        viewport: Bounds<Pixels>,
        window: &mut Window,
    ) -> LayerPosition {
        let inner = &self.0;
        let keyboard = inner.keyboard.get();
        let viewport_height = f64::from(viewport.size.height);
        let mut position = position;
        let capped = inner.cap.get().is_some();
        // Capped, the layer keeps the block-start edge it had when the cap landed, and is
        // measured at the size it had then.
        let natural = match (capped, inner.natural.get()) {
            (true, Some(natural)) => natural,
            _ => measured.height,
        };
        if capped && let Some(top) = inner.top.get() {
            position.origin.y = top;
        }
        let top = f64::from(position.origin.y);
        let next = if keyboard <= 0. || position.side == crate::Placement::Above {
            None
        } else {
            keyboard_clearance_cap(top, top + f64::from(natural), viewport_height, keyboard)
        }
        .map(|cap| gpui::px(cap as f32));
        if next != inner.cap.get() {
            if !capped {
                inner.top.set(Some(position.origin.y));
                inner.natural.set(Some(natural));
            }
            if next.is_none() {
                inner.top.set(None);
                inner.natural.set(None);
            }
            inner.cap.set(next);
            window.refresh();
        }
        position
    }
}

#[cfg(test)]
#[path = "layer_tests.rs"]
mod tests;
