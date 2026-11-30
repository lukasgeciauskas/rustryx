//! A step's anchor (upstream `anchorRef`, `spec:AST-119` FR6). GPUI elements have no refs,
//! so the element a step describes is wrapped, layout-transparently, with
//! [`TourAnchor::wrap`]. The wrapper keeps, for the window, where the element was drawn
//! last and whether it was drawn at all (a ref that holds an element in the document), and
//! it puts the active step's focus entry right before the element in the Tab order.

use std::collections::HashMap;
use std::panic::Location;
use std::rc::{Rc, Weak};

use gpui::prelude::*;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, FocusHandle, Global,
    GlobalElementId, InspectorElementId, LayoutId, Pixels, ScrollHandle, SharedString, Window,
    WindowId, div, px, size,
};
use rustryx_primitives::anchor::ScrollRoot;
use rustryx_primitives::{
    LayerScoped, provide_in_layer, use_context, use_layer_context, with_context,
};

/// Where focus returns to an anchor: a focus handle, or an Astryx control by id (which
/// focuses itself the next time it renders).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ReturnTarget {
    Handle(FocusHandle),
    Control(ElementId),
}

impl ReturnTarget {
    pub(crate) fn focus(&self, window: &mut Window, cx: &mut App) {
        match self {
            ReturnTarget::Handle(handle) => handle.focus(window, cx),
            ReturnTarget::Control(id) => {
                rustryx_primitives::request_focus(id, cx);
                window.refresh();
            }
        }
    }
}

/// What the window keeps for one anchor.
pub(crate) struct AnchorRecord {
    /// Alive while the wrapper was drawn in the last frame: the element is "in the
    /// document".
    alive: Weak<()>,
    /// Its box in window coordinates, as laid out (a press scale does not move it).
    pub(crate) bounds: Bounds<Pixels>,
    /// The corner radius the ring follows, when the caller gave one.
    pub(crate) radius: Option<Pixels>,
    /// Where focus returns to it, when it takes focus.
    pub(crate) focus: Option<ReturnTarget>,
    /// The scroller it moves with (upstream: its nearest scrolling ancestor).
    pub(crate) scroll: Option<ScrollHandle>,
    /// A focus scope around the element: focus "on or inside the anchor" is focus this
    /// handle contains.
    pub(crate) scope: FocusHandle,
    /// The active step's focus entry, put right before the element this frame.
    pub(crate) entry: Option<FocusHandle>,
    /// The layer the anchor was drawn in, as a layer-scoped value.
    layer: Option<LayerScoped<AnchorLayer>>,
    /// The depth of that layer on the window's stack (0 on the page).
    depth: usize,
}

#[derive(Default)]
struct Anchors(HashMap<(WindowId, SharedString), AnchorRecord>);

impl Global for Anchors {}

fn key(name: &SharedString, window: &Window) -> (WindowId, SharedString) {
    (window.window_handle().window_id(), name.clone())
}

fn record_mut<'a>(name: &SharedString, window: &Window, cx: &'a mut App) -> &'a mut AnchorRecord {
    let key = key(name, window);
    if !cx.default_global::<Anchors>().0.contains_key(&key) {
        let scope = cx.focus_handle();
        cx.global_mut::<Anchors>().0.insert(
            key.clone(),
            AnchorRecord {
                alive: Weak::new(),
                bounds: Bounds::default(),
                radius: None,
                focus: None,
                scroll: None,
                scope,
                entry: None,
                layer: None,
                depth: 0,
            },
        );
    }
    cx.global_mut::<Anchors>()
        .0
        .get_mut(&key)
        .expect("inserted above")
}

/// What a Tour reads of an anchor that is in the document.
#[derive(Clone)]
pub(crate) struct AnchorView {
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) radius: Option<Pixels>,
    pub(crate) focus: Option<ReturnTarget>,
    pub(crate) scroll: Option<ScrollHandle>,
    pub(crate) scope: FocusHandle,
}

/// The element a tour step describes (upstream `TourStep.anchorRef`): any element, such as
/// a button, a card, a table cell or a chart region, named by an id and wrapped with
/// [`TourAnchor::wrap`]. The element keeps its own behavior and styles, and need not take
/// focus. A step whose anchor is not drawn has a missing anchor
/// ([`TourMissingAnchorBehavior`](super::TourMissingAnchorBehavior)).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TourAnchor(SharedString);

impl TourAnchor {
    /// An anchor named `name`, unique in the window.
    pub fn new(name: impl Into<SharedString>) -> Self {
        TourAnchor(name.into())
    }

    /// The anchor's name.
    pub fn name(&self) -> &SharedString {
        &self.0
    }

    /// Wraps the element this anchor names: it lays out as if unwrapped, and the tour
    /// reads where it was drawn.
    pub fn wrap(&self, element: impl IntoElement) -> TourAnchorElement {
        TourAnchorElement {
            anchor: self.clone(),
            child: element.into_any_element(),
            radius: None,
            focus: None,
            control: None,
            scroll: None,
            entry: None,
        }
    }

    /// Whether the element was drawn in the last frame (upstream: the ref holds an element
    /// in the document).
    pub(crate) fn is_present(&self, window: &Window, cx: &App) -> bool {
        cx.try_global::<Anchors>()
            .and_then(|a| a.0.get(&key(&self.0, window)))
            .is_some_and(|r| r.alive.upgrade().is_some())
    }

    /// The anchor as drawn last, while it is in the document.
    pub(crate) fn view(&self, window: &Window, cx: &App) -> Option<AnchorView> {
        let record = cx
            .try_global::<Anchors>()
            .and_then(|a| a.0.get(&key(&self.0, window)))?;
        record.alive.upgrade()?;
        Some(AnchorView {
            bounds: record.bounds,
            radius: record.radius,
            focus: record.focus.clone(),
            scroll: record.scroll.clone(),
            scope: record.scope.clone(),
        })
    }

    /// Puts `entry` right before the element in the Tab order for this frame.
    pub(crate) fn place_entry(&self, entry: &FocusHandle, window: &Window, cx: &mut App) {
        record_mut(&self.0, window, cx).entry = Some(entry.clone());
    }

    /// The depth of the layer the anchor was drawn in (0 on the page), while it is in the
    /// document: a callout above that layer takes a greater one.
    pub(crate) fn layer_depth(&self, window: &Window, cx: &App) -> Option<usize> {
        let record = cx
            .try_global::<Anchors>()
            .and_then(|a| a.0.get(&key(&self.0, window)))?;
        record.alive.upgrade()?;
        Some(record.depth)
    }

    /// Whether the anchor sits in the layer of the element rendering now (a dialog or a
    /// popover around the anchor is another layer). Read during render.
    pub(crate) fn same_layer(&self, window: &Window, cx: &mut App) -> Option<bool> {
        let layer = cx
            .try_global::<Anchors>()
            .and_then(|a| a.0.get(&key(&self.0, window)))
            .and_then(|r| r.layer.clone())?;
        Some(with_context(&layer, cx, |cx| {
            use_layer_context::<AnchorLayer>(cx).is_some()
        }))
    }
}

/// Marks the layer an anchor was drawn in.
#[derive(Clone)]
pub(crate) struct AnchorLayer;

/// Rendered where the anchor is: it keeps the anchor's layer, as a value a later read
/// compares with the layer it renders in.
#[derive(IntoElement)]
struct CaptureLayer(SharedString);

impl RenderOnce for CaptureLayer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let layer = use_context::<LayerScoped<AnchorLayer>>(cx);
        record_mut(&self.0, window, cx).layer = layer;
        div()
    }
}

/// The element [`TourAnchor::wrap`] returns.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
pub struct TourAnchorElement {
    anchor: TourAnchor,
    child: AnyElement,
    radius: Option<Pixels>,
    focus: Option<FocusHandle>,
    control: Option<ElementId>,
    scroll: Option<ScrollHandle>,
    entry: Option<AnyElement>,
}

impl TourAnchorElement {
    /// The element's corner radius, which the ring follows, grown by the ring's gap
    /// (upstream reads the anchor's computed `border-radius`; GPUI cannot read an
    /// element's style). Without it the ring takes `--radius-element`.
    pub fn radius(mut self, radius: impl Into<Pixels>) -> Self {
        self.radius = Some(radius.into());
        self
    }

    /// The element's focus handle when it takes focus: focus returns to it when the tour
    /// ends from its step. For an element whose focus the caller tracks.
    pub fn focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// The element is the Astryx control with this `id` (a Button, say), whose tab stop
    /// focus returns to when the tour ends from its step.
    pub fn control(mut self, id: impl Into<ElementId>) -> Self {
        self.control = Some(id.into());
        self
    }
}

impl Element for TourAnchorElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name(
            format!("tour-anchor-{}", self.anchor.0).into(),
        ))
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
        self.scroll = use_context::<ScrollRoot>(cx).map(|root| root.0);
        let depth = rustryx_primitives::layer_depth(cx);
        record_mut(&self.anchor.0, window, cx).depth = depth;
        // The anchor's layer, kept as a value: the provider pushes it while its child
        // renders. The element is not drawn.
        let mut capture = provide_in_layer(AnchorLayer, CaptureLayer(self.anchor.0.clone()), cx)
            .into_any_element();
        capture.request_layout(window, cx);
        drop(capture);
        // Transparent: the child's node stands in the parent's layout.
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // Element state lives only while the element is drawn, so the weak token tells a
        // later read whether the anchor is in the document.
        let id = id.expect("anchors have an element id");
        let token = window.with_element_state::<Rc<()>, _>(id, |token, _| {
            let token = token.unwrap_or_default();
            (token.clone(), token)
        });
        let focus = self
            .control
            .clone()
            .map(ReturnTarget::Control)
            .or_else(|| self.focus.clone().map(ReturnTarget::Handle));
        let (scope, entry) = {
            let record = record_mut(&self.anchor.0, window, cx);
            record.alive = Rc::downgrade(&token);
            record.bounds = bounds;
            record.radius = self.radius;
            record.focus = focus;
            record.scroll = self.scroll.clone();
            (record.scope.clone(), record.entry.take())
        };
        // Focus anywhere in the element is focus this scope contains.
        window.set_focus_handle(&scope, cx);
        // The focus entry: an empty tab stop right before the element, which takes no space
        // and hands focus to the callout (`spec:AST-119` FR14).
        self.entry = entry.map(|entry| {
            let mut el = div()
                .id("tour-focus-entry")
                .debug_selector(|| "tour-focus-entry".into())
                .track_focus(&entry)
                .size_0()
                .into_any_element();
            el.layout_as_root(
                size(
                    AvailableSpace::Definite(px(0.)),
                    AvailableSpace::Definite(px(0.)),
                ),
                window,
                cx,
            );
            el.prepaint_at(bounds.origin, window, cx);
            el
        });
        self.child.prepaint(window, cx);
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
        // The entry's tab stop goes in before the element's own.
        if let Some(entry) = self.entry.as_mut() {
            entry.paint(window, cx);
        }
        self.child.paint(window, cx);
    }
}
