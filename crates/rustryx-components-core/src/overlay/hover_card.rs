//! HoverCard, upstream `HoverCard/`: richer content than a tooltip, on hover
//! and focus of its trigger. It shares Tooltip's triggers and timing (the
//! hover bridge between trigger and card, focus and touch triggers,
//! controlled and default-open modes, text triggers with a dashed cue) and
//! draws a card instead:
//!
//! - one surface carrying the `hover-card` target, padded by `spacing-3`,
//!   in the body font (FR1); a dialog named by `label`, else a group (FR3);
//! - interactive content keeps its own presses, and a press inside never
//!   reaches the trigger (FR11);
//! - focus inside the card holds it open, and when the card closes with focus
//!   inside, focus returns to the trigger (FR6, FR7).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, Entity, FocusHandle, IntoElement, MouseButton, ParentElement,
    RenderOnce, SharedString, Stateful, StyleRefinement, Styled, Window, div, prelude::*,
};
use rustryx_primitives::{LayerAlign, Placement, anchored_layer};

use super::tooltip::{
    FocusTrigger, Surface, SurfaceSpec, Tooltip, TooltipContent, TooltipState, TouchTrigger,
    TriggerTiming, hide_now, is_visible, show_now, sync_focus, sync_props, sync_visibility,
    trigger_hover, trigger_press, trigger_tap, with_surface,
};

/// Content on hover and focus of a trigger, upstream `HoverCard`.
///
/// ```
/// # use rustryx_components_core::overlay::HoverCard;
/// # use rustryx_components_core::text::Text;
/// # fn example() -> impl gpui::IntoElement {
/// HoverCard::new("author")
///     .label("Ada Lovelace")
///     .content(Text::new("Wrote the first program."))
///     .text("Ada Lovelace")
/// # }
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct HoverCard {
    tooltip: Tooltip,
    label: Option<SharedString>,
}

impl HoverCard {
    /// A hover card with this element id, opening after 300 ms and closing 200 ms after the
    /// pointer leaves.
    pub fn new(id: impl Into<ElementId>) -> Self {
        HoverCard {
            tooltip: Tooltip::new(id, TooltipContent::Text(SharedString::default()))
                .delay(Duration::from_millis(300))
                .hide_delay(Duration::from_millis(200)),
            label: None,
        }
    }

    fn map(mut self, f: impl FnOnce(Tooltip) -> Tooltip) -> Self {
        self.tooltip = f(self.tooltip);
        self
    }

    /// Upstream `content`: shown while the card is open.
    pub fn content(self, content: impl IntoElement) -> Self {
        let element = Rc::new(RefCell::new(Some(content.into_any_element())));
        self.map(|t| t.content(TooltipContent::Ready(element)))
    }

    /// Upstream `content`, built by `f` only while the card is open.
    pub fn content_fn(self, f: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.map(|t| t.content(TooltipContent::Element(Rc::new(f))))
    }

    /// Upstream `label`: names the card, which is then a dialog.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        let label: SharedString = label.into();
        self.label = (!label.is_empty()).then_some(label);
        self
    }

    /// Upstream `children`: the element the card is for.
    pub fn child(self, trigger: impl IntoElement) -> Self {
        self.map(|t| t.child(trigger))
    }

    /// Upstream text `children`: a focusable span of text as the trigger,
    /// with a dashed underline as its hover cue.
    pub fn text(self, text: impl Into<SharedString>) -> Self {
        self.map(|t| t.text(text))
    }

    /// Upstream `placement`: above by default.
    pub fn placement(self, placement: Placement) -> Self {
        self.map(|t| t.placement(placement))
    }

    /// Upstream `alignment`: centered by default.
    pub fn alignment(self, alignment: LayerAlign) -> Self {
        self.map(|t| t.alignment(alignment))
    }

    /// Upstream `delay`: hover time before it opens (default 300 ms).
    pub fn delay(self, delay: Duration) -> Self {
        self.map(|t| t.delay(delay))
    }

    /// Upstream `hideDelay`: time before it closes once the pointer leaves
    /// the trigger and the card (default 200 ms).
    pub fn hide_delay(self, delay: Duration) -> Self {
        self.map(|t| t.hide_delay(delay))
    }

    /// Upstream `focusTrigger`.
    pub fn focus_trigger(self, trigger: FocusTrigger) -> Self {
        self.map(|t| t.focus_trigger(trigger))
    }

    /// Upstream `touchTrigger`.
    pub fn touch_trigger(self, trigger: TouchTrigger) -> Self {
        self.map(|t| t.touch_trigger(trigger))
    }

    /// Upstream `isEnabled`.
    pub fn enabled(self, enabled: bool) -> Self {
        self.map(|t| t.enabled(enabled))
    }

    /// Upstream `hasHoverIndication`: the dashed cue (by default, on text
    /// triggers only).
    pub fn hover_indication(self, indicate: bool) -> Self {
        self.map(|t| t.hover_indication(indicate))
    }

    /// Upstream `isDefaultOpen`: open when it first renders.
    pub fn default_open(self, open: bool) -> Self {
        self.map(|t| t.default_open(open))
    }

    /// Upstream `isOpen`: holds it open or closed; Escape asks through
    /// `on_open_change`.
    pub fn open(self, open: impl Into<Option<bool>>) -> Self {
        self.map(|t| t.open(open))
    }

    /// Upstream `onOpenChange`.
    pub fn on_open_change(self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.map(|t| t.on_open_change(f))
    }
}

impl Styled for HoverCard {
    /// Upstream `xstyle`: the card surface.
    fn style(&mut self) -> &mut StyleRefinement {
        self.tooltip.style()
    }
}

impl RenderOnce for HoverCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.tooltip.card(self.label)
    }
}

type ShowFn = Rc<dyn Fn(&mut Window, &mut App)>;
/// Builds a hover card's content while it shows.
pub type HoverCardContentFn = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Upstream `HoverCardOptions`: how a hover card attached with [`use_hover_card`] opens.
#[derive(Clone)]
pub struct HoverCardOptions {
    /// Upstream `placement` (above by default).
    pub placement: Placement,
    /// Upstream `alignment` (centered by default).
    pub alignment: LayerAlign,
    /// Upstream `delay`: hover time before it opens (300 ms).
    pub delay: Duration,
    /// Upstream `hideDelay`: time before it closes after the pointer or focus leaves
    /// (200 ms).
    pub hide_delay: Duration,
    /// Upstream `focusTrigger`.
    pub focus_trigger: FocusTrigger,
    /// Upstream `touchTrigger`.
    pub touch_trigger: TouchTrigger,
    /// The element performs an action of its own on a tap (a row that opens something,
    /// a button), so under `TouchTrigger::Auto` a tap leaves the card alone.
    pub trigger_acts: bool,
    /// Upstream `isEnabled`.
    pub enabled: bool,
    /// Upstream `label`: names the card, which is then a dialog (else a group).
    pub label: Option<SharedString>,
    /// Upstream `isOpen`: holds it open or closed.
    pub open: Option<bool>,
    /// Upstream `isDefaultOpen`.
    pub default_open: bool,
    /// Upstream `onShow`.
    pub on_show: Option<ShowFn>,
    /// Upstream `onHide`.
    pub on_hide: Option<ShowFn>,
}

impl Default for HoverCardOptions {
    fn default() -> Self {
        HoverCardOptions {
            placement: Placement::Above,
            alignment: LayerAlign::Center,
            delay: Duration::from_millis(300),
            hide_delay: Duration::from_millis(200),
            focus_trigger: FocusTrigger::Auto,
            touch_trigger: TouchTrigger::Auto,
            trigger_acts: false,
            enabled: true,
            label: None,
            open: None,
            default_open: false,
            on_show: None,
            on_hide: None,
        }
    }
}

/// A hover card that any element can carry, upstream `useHoverCard`: hover over the
/// element opens it after `delay` and leaving closes it after `hide_delay` (the pointer
/// may cross onto the card), focus on the element's own focus handle opens it per
/// `focus_trigger`, a press on the element closes a preview, a tap opens it per
/// `touch_trigger`, and Escape or a press outside closes it. The card hangs on a layer
/// over the element, so it can carry one where a wrapper cannot go (a table row, through
/// `BodyRowProps::hooks`).
///
/// ```
/// # use std::rc::Rc;
/// # use gpui::{App, FocusHandle, IntoElement, Window};
/// # use rustryx_components_core::overlay::{HoverCardContentFn, HoverCardOptions, use_hover_card};
/// # // The Table's `BodyRowProps` (`rustryx_components::table`, a crate above this one):
/// # // its hooks, as `rustryx-table` defines them.
/// # struct BodyRowProps { hooks: Vec<Box<dyn FnOnce(gpui::Stateful<gpui::Div>) -> gpui::Stateful<gpui::Div>>> }
/// # use rustryx_components_core::text::Text;
/// # fn profile() -> Text { Text::new("Ada Lovelace") }
/// # fn example(props: &mut BodyRowProps, row_focus: FocusHandle, window: &mut Window, cx: &mut App) {
/// let card = use_hover_card("row-7-card", HoverCardOptions::default(), window, cx);
/// let content: HoverCardContentFn = Rc::new(|_, _| profile().into_any_element());
/// let attach = card.attachment(Some(&row_focus), content, window, cx);
/// props.hooks.push(Box::new(move |row| attach.apply(row)));
/// # }
/// ```
#[derive(Clone)]
pub struct UseHoverCard {
    id: ElementId,
    state: Entity<TooltipState>,
    options: HoverCardOptions,
}

/// The hover card's state kept between frames under `id` (upstream `useHoverCard`).
pub fn use_hover_card(
    id: impl Into<ElementId>,
    options: HoverCardOptions,
    window: &mut Window,
    cx: &mut App,
) -> UseHoverCard {
    let id: ElementId = id.into();
    let state = TooltipState::keyed(
        ElementId::Name(format!("{id}-hover-card-state").into()),
        options.default_open,
        window,
        cx,
    );
    let (on_show, on_hide) = (options.on_show.clone(), options.on_hide.clone());
    let report: Option<super::tooltip::OpenFn> =
        (on_show.is_some() || on_hide.is_some()).then(|| {
            Rc::new(move |open: bool, window: &mut Window, cx: &mut App| {
                let f = if open { &on_show } else { &on_hide };
                if let Some(f) = f {
                    f(window, cx);
                }
            }) as super::tooltip::OpenFn
        });
    sync_props(&state, options.open, options.enabled, report, cx);
    UseHoverCard { id, state, options }
}

impl UseHoverCard {
    /// Upstream `id`: the `aria_id` of the card, for the element's `aria_controls`
    /// while the card is open (a name no node has this frame is skipped).
    pub fn aria_id(&self) -> SharedString {
        super::tooltip::tooltip_surface_name(&self.id)
    }

    /// Upstream `isOpen`: whether the card shows.
    pub fn is_open(&self, cx: &App) -> bool {
        is_visible(&self.state, cx)
    }

    /// Upstream `show`: opens it now, bypassing the hover delay.
    pub fn show(&self, window: &mut Window, cx: &mut App) {
        show_now(&self.state, window, cx);
    }

    /// Upstream `hide`: closes it now.
    pub fn hide(&self, window: &mut Window, cx: &mut App) {
        hide_now(&self.state, window, cx);
    }

    /// What attaches the card to an element this frame (upstream `ref`): `focus` is the
    /// element's own focus handle, whose focus opens the card per `focus_trigger`, and
    /// `content` builds the card while it shows. Apply it to the element with
    /// [`HoverCardAttachment::apply`], in this frame.
    pub fn attachment(
        &self,
        focus: Option<&FocusHandle>,
        content: HoverCardContentFn,
        window: &mut Window,
        cx: &mut App,
    ) -> HoverCardAttachment {
        let within = focus.is_some_and(|f| f.contains_focused(window, cx));
        let in_card = sync_focus(
            &self.state,
            within,
            self.options.focus_trigger,
            false,
            window,
            cx,
        );
        let visible = sync_visibility(&self.state, false, in_card, window, cx);
        let timing = TriggerTiming::new(
            self.options.delay,
            self.options.hide_delay,
            self.options.touch_trigger,
            self.options.trigger_acts,
            true,
        );
        // The layer's anchor: a box over the element, whose hover is the element's (GPUI
        // gives an element one hover listener, so the card listens on its own box and
        // leaves the element's free).
        let anchor = div()
            .id(ElementId::Name(
                format!("{}-hover-card-anchor", self.id).into(),
            ))
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_hover(trigger_hover(&self.state, timing));
        let layer = anchored_layer(
            ElementId::Name(format!("{}-hover-card-layer", self.id).into()),
            anchor,
        );
        let style = StyleRefinement::default();
        let surface = Surface::Card {
            label: self.options.label.clone(),
        };
        let layer = with_surface(
            layer,
            &self.state,
            SurfaceSpec {
                id: &self.id,
                content: &TooltipContent::Element(content),
                surface: &surface,
                style: &style,
                placement: self.options.placement,
                alignment: self.options.alignment,
                describes: None,
                leave_delay: timing.leave_delay,
            },
            visible,
            window,
            cx,
        );
        HoverCardAttachment {
            state: self.state.clone(),
            timing,
            layer: layer.into_any_element(),
        }
    }
}

/// A hover card ready to attach to one element this frame ([`UseHoverCard::attachment`]).
pub struct HoverCardAttachment {
    state: Entity<TooltipState>,
    timing: TriggerTiming,
    layer: AnyElement,
}

impl HoverCardAttachment {
    /// Attaches the card to `el`: its press and tap listeners, and the layer over it (the
    /// element becomes the layer's containing box: `relative`).
    #[must_use]
    pub fn apply(self, el: Stateful<Div>) -> Stateful<Div> {
        el.relative()
            .on_mouse_down(MouseButton::Left, trigger_press(&self.state, self.timing))
            .on_click(trigger_tap(&self.state, self.timing))
            .child(self.layer)
    }
}
