//! \`Tour\`: a guided product tour (upstream lab \`Tour\`, \`spec:AST-119\` and
//! \`component:Tour\`). One callout moves from step to step; the app lists the steps as
//! data ([\`TourStep\`]), names the active one and writes every word the person reads.
//!
//! - **Steps** (FR1–FR3): a step left out of the array does not exist, so the count and
//!   Back and Next follow the array. When the active step leaves the array, the step that
//!   followed it takes its place and is reported through \`on_active_id_change\`; with none
//!   after it the tour ends as \`Complete\`.
//! - **The active step** (FR4, FR5): the app owns \`active_id\`; Back, Next and a skip report
//!   the step they move to, and every end reports why.
//! - **Anchors** (FR6–FR10): a step's [\`TourAnchor\`] is the element it describes; without
//!   one the callout shows centered. An anchor out of view scrolls into view; a missing
//!   anchor follows [\`TourMissingAnchorBehavior\`]; a step's \`show_action\` prepares its
//!   anchor first. An anchor that leaves while its step shows hides the callout (with a
//!   backdrop, it shows centered).
//! - **Callout** (FR11–FR13, FR17): a dialog named by its title and described by its body
//!   and the step count, with the catalog's control words; a ring marks the anchor, and a
//!   backdrop dims the page around it.
//! - **Focus and keyboard** (FR14–FR16): without a backdrop a step never holds the keyboard:
//!   its callout comes right before its anchor in the Tab order (through an empty focus
//!   entry), and Escape ends the tour only while focus is in the callout or on the anchor;
//!   elsewhere it goes to the layer beneath (the dialog or popover that holds the anchor).
//!   With a backdrop the step is modal. Focus follows the tour, not the app.
//! - **Layers** (FR6): a callout beside an anchor in a dialog or a popover, and a centered
//!   step, draw above that layer (for a centered step, the top-most layer open as it
//!   started); a layer that opens later draws above the step.

mod anchor;

pub mod examples;

#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, Corners, Element, ElementId, Entity,
    FocusHandle, GlobalElementId, Hsla, InspectorElementId, LayoutId, Pixels, Point, Role,
    SharedString, Style, StyleRefinement, Subscription, Window, deferred, div, point, px, quad,
    size,
};
use rustryx_components::button::{Button, ButtonVariant, IconButton};
use rustryx_components::doc::{ComponentDoc, PropMapping, RustApi};
use rustryx_components::focus::{focus_ring, with_forced_border};
use rustryx_components::icon::{Icon, IconSize};
use rustryx_components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx_i18n::{LogicalStyled, use_direction};
use rustryx_primitives::layer::{MODAL_DEPTH, OpenLayer, topmost_layer};
use rustryx_primitives::size::ElementSize;
use rustryx_primitives::{
    FocusNext, FocusPrevious, LayerAlign, LayerOptions, Placement, Politeness, announce,
    dev_warn_once, forced_colors, is_focus_visible, layer, layer_dismissal, position_layer,
    prefers_reduced_motion,
};
use rustryx_theme::ThemeStyled;

use anchor::{AnchorView, ReturnTarget};
pub use anchor::{TourAnchor, TourAnchorElement};

/// Why a tour ended (upstream \`TourEndReason\`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TourEndReason {
    /// The last step's Done, or an end that a step list change (FR3) or a missing anchor
    /// (FR8) makes.
    Complete,
    /// The Skip control.
    Skip,
    /// The close control.
    Close,
    /// Escape (FR14).
    Escape,
    /// A press on the dimmed page (\`component:Tour\` FR1).
    Backdrop,
}

impl TourEndReason {
    /// Upstream's value for the reason.
    pub fn as_str(self) -> &'static str {
        match self {
            TourEndReason::Complete => "complete",
            TourEndReason::Skip => "skip",
            TourEndReason::Close => "close",
            TourEndReason::Escape => "escape",
            TourEndReason::Backdrop => "backdrop",
        }
    }
}

/// What a step does when it starts and its anchor is not drawn (upstream
/// \`TourMissingAnchorBehavior\`, FR8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TourMissingAnchorBehavior {
    /// Show the step centered, with no ring, and move to the anchor when a later frame
    /// draws it.
    #[default]
    Center,
    /// Move on in the direction of travel: the next step after Next, the previous after
    /// Back. A skipped last step ends the tour as \`Complete\`.
    SkipStep,
    /// End the tour as \`Complete\`.
    EndTour,
}

impl TourMissingAnchorBehavior {
    /// Upstream's value for the behavior.
    pub fn as_str(self) -> &'static str {
        match self {
            TourMissingAnchorBehavior::Center => "center",
            TourMissingAnchorBehavior::SkipStep => "skipStep",
            TourMissingAnchorBehavior::EndTour => "endTour",
        }
    }
}

/// What a step's \`show_action\` returns (upstream \`void | Promise<void>\`, FR9).
pub enum TourShow {
    /// Done at once: the step reads its anchor now.
    Ready,
    /// Failed at once (upstream: the action threw): a missing anchor.
    Failed,
    /// Settles later; the step waits for it. An \`Err\` counts as a missing anchor.
    Pending(Pin<Box<dyn Future<Output = Result<(), ()>>>>),
}

impl TourShow {
    /// A step that waits for \`future\`; an \`Err\` counts as a missing anchor.
    pub fn pending<E: 'static>(future: impl Future<Output = Result<(), E>> + 'static) -> Self {
        TourShow::Pending(Box::pin(async move { future.await.map_err(|_| ()) }))
    }

    /// A step that waits for \`future\`, which cannot fail (a \`Task<()>\`, say).
    pub fn waiting(future: impl Future<Output = ()> + 'static) -> Self {
        TourShow::Pending(Box::pin(async move {
            future.await;
            Ok(())
        }))
    }
}

impl From<()> for TourShow {
    fn from(_: ()) -> Self {
        TourShow::Ready
    }
}

type ShowActionFn = Rc<dyn Fn(&mut Window, &mut App) -> TourShow>;
type BodyFn = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type IdFn = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
type EndFn = Rc<dyn Fn(TourEndReason, &mut Window, &mut App)>;
type AfterPaint = Box<dyn FnOnce(&mut Window, &mut App)>;

/// A step's body (upstream \`body\`, a \`ReactNode\`).
#[derive(Clone)]
pub enum TourBody {
    /// Text, which is also the callout's accessible description.
    Text(SharedString),
    /// Any content, built each frame.
    Element(BodyFn),
}

/// One step of a tour (upstream \`TourStep\`): plain data the app builds each frame.
///
/// \`\`\`ignore
/// TourStep::new("save", "Save your work")
///     .body("Changes save to the cloud.")
///     .anchor(&save)
/// \`\`\`
#[derive(Clone)]
pub struct TourStep {
    id: SharedString,
    title: SharedString,
    body: Option<TourBody>,
    anchor: Option<TourAnchor>,
    placement: Option<Placement>,
    alignment: Option<LayerAlign>,
    show_action: Option<ShowActionFn>,
}

impl TourStep {
    /// A step named \`id\` (upstream \`id\`, unique in the array) headed \`title\` (upstream
    /// \`title\`, the callout's heading and accessible name).
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        TourStep {
            id: id.into(),
            title: title.into(),
            body: None,
            anchor: None,
            placement: None,
            alignment: None,
            show_action: None,
        }
    }

    /// Upstream \`body\`: text under the title.
    #[must_use]
    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(TourBody::Text(body.into()));
        self
    }

    /// Upstream \`body\` as any content, built each frame.
    #[must_use]
    pub fn body_element(
        mut self,
        body: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        self.body = Some(TourBody::Element(Rc::new(body)));
        self
    }

    /// Upstream \`anchorRef\`: the element the step describes. Without it the callout shows
    /// centered, with no ring.
    #[must_use]
    pub fn anchor(mut self, anchor: &TourAnchor) -> Self {
        self.anchor = Some(anchor.clone());
        self
    }

    /// Upstream \`placement\`: the side of the anchor the callout sits on (\`Below\` by
    /// default).
    #[must_use]
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = Some(placement);
        self
    }

    /// Upstream \`alignment\`: how the callout lines up along that side (\`Start\` by
    /// default).
    #[must_use]
    pub fn alignment(mut self, alignment: LayerAlign) -> Self {
        self.alignment = Some(alignment);
        self
    }

    /// Upstream \`showAction\`: runs before the step reads its anchor, for example to open
    /// the panel the anchor is in. The step waits for a [\`TourShow::Pending\`]; a failure
    /// counts as a missing anchor.
    #[must_use]
    pub fn show_action(
        mut self,
        action: impl Fn(&mut Window, &mut App) -> TourShow + 'static,
    ) -> Self {
        self.show_action = Some(Rc::new(action));
        self
    }

    /// The step's id.
    pub fn id(&self) -> &SharedString {
        &self.id
    }

    /// The step's title.
    pub fn title(&self) -> &SharedString {
        &self.title
    }
}

/// The steps with every later duplicate of an id left out (FR1).
pub(crate) fn unique_steps(steps: Vec<TourStep>) -> Vec<TourStep> {
    let mut seen: Vec<SharedString> = Vec::new();
    steps
        .into_iter()
        .filter(|step| {
            if seen.contains(&step.id) {
                return false;
            }
            seen.push(step.id.clone());
            true
        })
        .collect()
}

/// The first id after \`id\` in \`former\` that \`ids\` still has: \`Some(None)\` when none
/// follows, \`None\` when \`id\` was not a step (upstream \`nextSurvivor\`).
pub(crate) fn next_survivor(
    former: &[SharedString],
    id: &SharedString,
    ids: &[SharedString],
) -> Option<Option<SharedString>> {
    let index = former.iter().position(|item| item == id)?;
    Some(
        former[index + 1..]
            .iter()
            .find(|item| ids.contains(item))
            .cloned(),
    )
}

/// The step that takes the place of an active step that left the array (FR3).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Promotion {
    /// The active id whose step left.
    pub(crate) from: SharedString,
    /// The step that took its place, or \`None\` when none follows.
    pub(crate) to: Option<SharedString>,
}

/// Upstream's promotion rule, from the ids of the last frame (\`known\`) and this frame's.
pub(crate) fn resolve_promotion(
    known: &[SharedString],
    promotion: Option<&Promotion>,
    active: Option<&SharedString>,
    ids: &[SharedString],
) -> Option<Promotion> {
    let active = active?;
    if ids.contains(active) {
        return None;
    }
    match promotion {
        Some(p) if p.from == *active => match &p.to {
            Some(to) if !ids.contains(to) => Some(Promotion {
                from: active.clone(),
                to: next_survivor(known, to, ids).flatten(),
            }),
            _ => Some(p.clone()),
        },
        _ => next_survivor(known, active, ids).map(|to| Promotion {
            from: active.clone(),
            to,
        }),
    }
}

/// The step that shows: the active one, or the one that took its place (FR3, FR4).
pub(crate) fn effective_id(
    active: Option<&SharedString>,
    ids: &[SharedString],
    promotion: Option<&Promotion>,
) -> Option<SharedString> {
    let active = active?;
    if ids.contains(active) {
        return Some(active.clone());
    }
    promotion.and_then(|p| p.to.clone())
}

/// The step count's words (upstream \`@astryx.tour.stepCount\`).
pub fn step_count_text(i18n: &rustryx_i18n::I18n, index: usize, total: usize) -> SharedString {
    i18n.format(
        "@astryx.tour.stepCount",
        &[("current", (index + 1).into()), ("total", total.into())],
    )
}

/// The words of a callout's controls: the catalog's, with the label props winning (FR11).
#[derive(Clone, Debug, PartialEq)]
pub struct TourLabels {
    /// Back (catalog only).
    pub back: SharedString,
    /// Next.
    pub next: SharedString,
    /// Done.
    pub done: SharedString,
    /// Skip.
    pub skip: SharedString,
    /// The close control's accessible name (catalog only).
    pub close: SharedString,
}

impl TourLabels {
    /// The labels in \`i18n\`, with \`next\`, \`done\` and \`skip\` in place of the catalog's.
    pub fn resolve(
        i18n: &rustryx_i18n::I18n,
        next: Option<&SharedString>,
        done: Option<&SharedString>,
        skip: Option<&SharedString>,
    ) -> Self {
        TourLabels {
            back: i18n.t("@astryx.tour.back"),
            next: next.cloned().unwrap_or_else(|| i18n.t("@astryx.tour.next")),
            done: done.cloned().unwrap_or_else(|| i18n.t("@astryx.tour.done")),
            skip: skip.cloned().unwrap_or_else(|| i18n.t("@astryx.tour.skip")),
            close: i18n.t("@astryx.tour.close"),
        }
    }
}

/// Which way the person was going when a step starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Travel {
    Forward,
    Back,
}

/// The step that shows.
#[derive(Clone)]
struct ShownStep {
    id: SharedString,
    /// The step started without its anchor and shows centered until it has one.
    started_missing: bool,
    /// The step as it started, shown if it leaves the array before the next starts.
    step: TourStep,
    index: usize,
    /// Focus stays where the person placed it, so the step is announced.
    announces: bool,
}

/// A step's \`show_action\`, run once for each start.
struct Preparation {
    id: SharedString,
    /// Focus was on the tour before the action ran.
    held_focus: bool,
    /// What had focus before the action ran.
    focus_before: Option<FocusHandle>,
    /// Whether the step's anchor was drawn before the action ran.
    anchor_before: Option<bool>,
}

/// What the step that starts next does about focus, decided as it starts.
struct FocusPlan {
    id: SharedString,
    moves_focus: bool,
}

/// The props the deferred effects read (upstream \`useCommittedRef\`).
#[derive(Clone)]
struct Latest {
    steps: Rc<Vec<TourStep>>,
    on_active_id_change: IdFn,
    on_end: EndFn,
    on_missing_anchor: Option<IdFn>,
    missing_anchor_behavior: TourMissingAnchorBehavior,
    backdrop: bool,
}

/// Where the callout is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Host {
    /// Beside an anchor in the Tour's own layer.
    Anchor(SharedString),
    /// Beside an anchor in another layer (a dialog, a popover), above that layer.
    AnchorAbove(SharedString),
    /// Centered in the viewport.
    Center,
}

/// A Tour's own state, kept between frames.
pub(crate) struct TourState {
    known_ids: Vec<SharedString>,
    promotion: Option<Promotion>,
    /// The promotion last reported: \`Some(to)\` while one holds.
    reported_promotion: Option<Option<SharedString>>,
    shown: Option<ShownStep>,
    /// The next step prepares: no callout shows.
    pending: bool,
    /// How many steps have started; each start is one occasion to announce.
    starts: u64,
    /// The step the sync effect last ran for.
    synced: Option<Option<SharedString>>,
    generation: u64,
    travel: Option<(SharedString, Travel)>,
    last_shown_id: Option<SharedString>,
    reported_missing: Option<SharedString>,
    preparation: Option<Preparation>,
    focus_plan: Option<FocusPlan>,
    announced_start: Option<u64>,
    /// The start the show effect (scroll, focus entry) ran for.
    shown_start: Option<u64>,
    /// The step that took a focus entry before its anchor as it showed.
    entry_for: Option<SharedString>,
    latest: Option<Latest>,
    /// The callout's surface: a focus scope, no tab stop.
    pub(crate) region: FocusHandle,
    /// The heading, which focus moves to at a step change.
    pub(crate) heading: FocusHandle,
    /// The end of the callout, from which Shift+Tab finds its last control.
    end: FocusHandle,
    /// The focus entry, an empty tab stop that holds the callout's place.
    pub(crate) entry: FocusHandle,
    _subscriptions: Vec<Subscription>,
    /// What had focus when the callout first showed (the popover's opener).
    opener: Option<FocusHandle>,
    /// Focus entered the callout while the tour ran.
    entered: bool,
    host: Option<Host>,
    /// Where focus goes if the Tour stops drawing while focus is in its callout.
    release_target: Option<ReturnTarget>,
    focus_in_callout: bool,
    /// Set while the Tour reads the layer stack: its own layers are then not present, so
    /// they do not count.
    reading_stack: Rc<Cell<bool>>,
    /// The layer a centered step shows above, read as the start (the count) began: the
    /// top-most layer then open, or none. Read again when that layer closes.
    center_over: Option<(u64, Option<OpenLayer>)>,
}

impl TourState {
    fn new(window: &mut Window, cx: &mut App) -> Self {
        let region = cx.focus_handle().tab_stop(false);
        let heading = cx.focus_handle().tab_stop(false);
        let end = cx.focus_handle().tab_stop(false);
        let entry = cx.focus_handle().tab_stop(true);
        let tab_direction = Rc::new(Cell::new(0i8));
        // The Tab press under way: 1 forward, -1 backward, else 0 (upstream's key
        // listeners on the document).
        let keys = {
            let direction = tab_direction.clone();
            cx.intercept_keystrokes(move |event, _, _| {
                let k = &event.keystroke;
                direction.set(if k.key == "tab" {
                    if k.modifiers.shift { -1 } else { 1 }
                } else {
                    0
                });
            })
        };
        // Focus that lands on the entry goes to the callout: its first control for Tab,
        // its last for Shift+Tab.
        let handoff = {
            let (direction, heading, end) = (tab_direction.clone(), heading.clone(), end.clone());
            window.on_focus_in(&entry, cx, move |window, cx| {
                let backward = direction.replace(0) < 0;
                if backward {
                    end.focus(window, cx);
                    window.focus_prev(cx);
                } else {
                    heading.focus(window, cx);
                    window.focus_next(cx);
                }
            })
        };
        TourState {
            known_ids: Vec::new(),
            promotion: None,
            reported_promotion: None,
            shown: None,
            pending: false,
            starts: 0,
            synced: None,
            generation: 0,
            travel: None,
            last_shown_id: None,
            reported_missing: None,
            preparation: None,
            focus_plan: None,
            announced_start: None,
            shown_start: None,
            entry_for: None,
            latest: None,
            region,
            heading,
            end,
            entry,
            _subscriptions: vec![keys, handoff],
            opener: None,
            entered: false,
            host: None,
            release_target: None,
            focus_in_callout: false,
            reading_stack: Rc::default(),
            center_over: None,
        }
    }

    fn shown_anchor(&self) -> Option<TourAnchor> {
        self.shown.as_ref().and_then(|shown| {
            self.latest
                .as_ref()
                .and_then(|l| l.steps.iter().find(|s| s.id == shown.id).cloned())
                .unwrap_or_else(|| shown.step.clone())
                .anchor
        })
    }
}

/// A guided tour: one callout that moves from step to step (upstream lab \`Tour\`). The app
/// lists the steps as data and names the active one.
///
/// \`\`\`ignore
/// let save = TourAnchor::new("save");
/// div()
///     .child(save.wrap(Button::new("save", "Save")).control("save"))
///     .child(Tour::new(
///         "onboarding",
///         vec![
///             TourStep::new("save", "Save your work").body("Changes save to the cloud.").anchor(&save),
///             TourStep::new("done", "You are set"),
///         ],
///         active_id,
///         |id, _, cx| set_active(Some(id), cx),
///         |_reason, _, cx| set_active(None, cx),
///     ))
/// \`\`\`
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Tour {
    id: ElementId,
    steps: Vec<TourStep>,
    active_id: Option<SharedString>,
    on_active_id_change: IdFn,
    on_end: EndFn,
    missing_anchor_behavior: TourMissingAnchorBehavior,
    on_missing_anchor: Option<IdFn>,
    scroll_into_view: bool,
    step_count: bool,
    skip_button: bool,
    backdrop: bool,
    next_label: Option<SharedString>,
    done_label: Option<SharedString>,
    skip_label: Option<SharedString>,
    style: StyleRefinement,
}

impl Tour {
    /// A tour over \`steps\` (upstream \`steps\`, in order) showing \`active_id\` (upstream
    /// \`activeId\`; \`None\` means it is not running). Back, Next and a skip report the step
    /// they move to through \`on_active_id_change\` (upstream \`onActiveIdChange\`), and every
    /// end reports its reason through \`on_end\` (upstream \`onEnd\`): set \`active_id\` to
    /// \`None\` in response.
    pub fn new(
        id: impl Into<ElementId>,
        steps: impl IntoIterator<Item = TourStep>,
        active_id: Option<SharedString>,
        on_active_id_change: impl Fn(SharedString, &mut Window, &mut App) + 'static,
        on_end: impl Fn(TourEndReason, &mut Window, &mut App) + 'static,
    ) -> Self {
        Tour {
            id: id.into(),
            steps: steps.into_iter().collect(),
            active_id,
            on_active_id_change: Rc::new(on_active_id_change),
            on_end: Rc::new(on_end),
            missing_anchor_behavior: TourMissingAnchorBehavior::Center,
            on_missing_anchor: None,
            scroll_into_view: true,
            step_count: false,
            skip_button: false,
            backdrop: false,
            next_label: None,
            done_label: None,
            skip_label: None,
            style: StyleRefinement::default(),
        }
    }

    /// Upstream \`missingAnchorBehavior\`: what a step does when it starts and its anchor
    /// is not drawn (\`Center\` by default).
    pub fn missing_anchor_behavior(mut self, behavior: TourMissingAnchorBehavior) -> Self {
        self.missing_anchor_behavior = behavior;
        self
    }

    /// Upstream \`onMissingAnchor\`: called once for each step that starts without its
    /// anchor.
    pub fn on_missing_anchor(
        mut self,
        f: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_missing_anchor = Some(Rc::new(f));
        self
    }

    /// Upstream \`hasScrollIntoView\`: scroll an anchor that is out of view into view when
    /// its step shows (on by default).
    pub fn scroll_into_view(mut self, scroll: bool) -> Self {
        self.scroll_into_view = scroll;
        self
    }

    /// Upstream \`hasStepCount\`: "2 of 5" in the callout.
    pub fn step_count(mut self, shown: bool) -> Self {
        self.step_count = shown;
        self
    }

    /// Upstream \`hasSkipButton\`: a Skip control that ends the tour with \`Skip\`.
    pub fn skip_button(mut self, shown: bool) -> Self {
        self.skip_button = shown;
        self
    }

    /// Upstream \`hasBackdrop\`: dims the page around the anchor. A step with a backdrop is
    /// modal: Tab stays in the callout, Escape ends the tour from anywhere, and a press
    /// outside the callout, the anchor included, ends it with \`Backdrop\`.
    pub fn backdrop(mut self, backdrop: bool) -> Self {
        self.backdrop = backdrop;
        self
    }

    /// Upstream \`nextLabel\`: words for Next, in place of the catalog's.
    pub fn next_label(mut self, label: impl Into<SharedString>) -> Self {
        self.next_label = Some(label.into());
        self
    }

    /// Upstream \`doneLabel\`: words for Done, in place of the catalog's.
    pub fn done_label(mut self, label: impl Into<SharedString>) -> Self {
        self.done_label = Some(label.into());
        self
    }

    /// Upstream \`skipLabel\`: words for Skip, in place of the catalog's.
    pub fn skip_label(mut self, label: impl Into<SharedString>) -> Self {
        self.skip_label = Some(label.into());
        self
    }
}

impl Styled for Tour {
    /// Upstream \`xstyle\`, \`className\` and \`style\`: on the callout's surface.
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Whether focus is on the tour: on nothing, in the callout, or on or inside the anchor of
/// the step that shows (upstream \`holdsFocus\`).
fn holds_focus(state: &Entity<TourState>, window: &Window, cx: &App) -> bool {
    let s = state.read(cx);
    window.focused(cx).is_none()
        || s.region.contains_focused(window, cx)
        || s.shown_anchor()
            .and_then(|a| a.view(window, cx))
            .is_some_and(|v| v.scope.contains_focused(window, cx))
}

/// The sync effect (upstream's Effect on \`effectiveId\`): runs the step's \`show_action\`,
/// then starts it.
fn sync_step(state: &Entity<TourState>, generation: u64, window: &mut Window, cx: &mut App) {
    let Some((id, latest, prepared)) = state.update(cx, |s, _| {
        if s.generation != generation {
            return None;
        }
        let id = s.synced.clone().flatten()?;
        if s.reported_missing.as_ref() != Some(&id) {
            s.reported_missing = None;
        }
        if s.preparation.as_ref().is_some_and(|p| p.id != id) {
            s.preparation = None;
        }
        Some((id, s.latest.clone()?, s.preparation.is_some()))
    }) else {
        return;
    };
    let Some(step) = latest.steps.iter().find(|s| s.id == id).cloned() else {
        return;
    };
    let travel = state.update(cx, |s, _| match s.travel.take() {
        Some((target, travel)) if target == id => travel,
        _ => Travel::Forward,
    });
    if prepared {
        start(state, generation, &step, false, travel, window, cx);
        return;
    }
    let preparation = Preparation {
        id: id.clone(),
        held_focus: holds_focus(state, window, cx),
        focus_before: window.focused(cx),
        anchor_before: step.anchor.as_ref().map(|a| a.is_present(window, cx)),
    };
    state.update(cx, |s, _| s.preparation = Some(preparation));
    match step.show_action.as_ref().map(|action| action(window, cx)) {
        None | Some(TourShow::Ready) => start(state, generation, &step, false, travel, window, cx),
        Some(TourShow::Failed) => start(state, generation, &step, true, travel, window, cx),
        Some(TourShow::Pending(future)) => {
            // No callout shows and focus does not move until it settles (FR9).
            state.update(cx, |s, _| s.pending = true);
            window.refresh();
            let state = state.clone();
            window
                .spawn(cx, async move |cx| {
                    let rejected = future.await.is_err();
                    cx.update(|window, cx| {
                        start(&state, generation, &step, rejected, travel, window, cx)
                    })
                    .ok();
                })
                .detach();
        }
    }
}

/// Starts a step once its preparation settled: a missing anchor (FR8), then the show.
fn start(
    state: &Entity<TourState>,
    generation: u64,
    step: &TourStep,
    rejected: bool,
    travel: Travel,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(latest) = ({
        let s = state.read(cx);
        (s.generation == generation)
            .then(|| s.latest.clone())
            .flatten()
    }) else {
        return;
    };
    let missing = rejected
        || step
            .anchor
            .as_ref()
            .is_some_and(|a| !a.is_present(window, cx));
    if missing {
        let reported = state.update(cx, |s, _| {
            let reported = s.reported_missing.as_ref() == Some(&step.id);
            s.reported_missing = Some(step.id.clone());
            reported
        });
        if !reported {
            if let Some(f) = &latest.on_missing_anchor {
                f(step.id.clone(), window, cx);
            }
            dev_warn_once(&format!("tour-missing-anchor-{}", step.id), || {
                format!(
                    "Tour: step \"{}\" started without its anchor in the document.",
                    step.id
                )
            });
        }
        let behavior = latest.missing_anchor_behavior;
        if reported && behavior != TourMissingAnchorBehavior::Center {
            return;
        }
        match behavior {
            TourMissingAnchorBehavior::EndTour => {
                (latest.on_end)(TourEndReason::Complete, window, cx);
                return;
            }
            TourMissingAnchorBehavior::SkipStep => {
                let index = latest.steps.iter().position(|s| s.id == step.id);
                let target = index
                    .and_then(|i| match travel {
                        Travel::Back => i.checked_sub(1),
                        Travel::Forward => Some(i + 1),
                    })
                    .and_then(|i| latest.steps.get(i));
                if let Some(target) = target {
                    let id = target.id.clone();
                    state.update(cx, |s, _| s.travel = Some((id.clone(), travel)));
                    (latest.on_active_id_change)(id, window, cx);
                } else if travel == Travel::Forward {
                    (latest.on_end)(TourEndReason::Complete, window, cx);
                } else {
                    // A skipped first step on Back keeps the step that was showing.
                    let former = state.read(cx).last_shown_id.clone();
                    match former.filter(|f| latest.steps.iter().any(|s| s.id == *f)) {
                        Some(former) => (latest.on_active_id_change)(former, window, cx),
                        None => (latest.on_end)(TourEndReason::Complete, window, cx),
                    }
                }
                return;
            }
            TourMissingAnchorBehavior::Center => {}
        }
    }
    // FR15: focus follows the tour, not the app. Focus the preparation's layer took
    // (upstream: focus in the layer around the new anchor) follows the tour into it.
    let holds = holds_focus(state, window, cx);
    let focused = window.focused(cx);
    let follows = state.read(cx).preparation.as_ref().is_some_and(|p| {
        let moved = p.held_focus && focused != p.focus_before;
        match p.anchor_before {
            Some(before) => moved && !before && !missing,
            None => moved,
        }
    });
    let moves_focus = latest.backdrop || holds || follows;
    let index = latest
        .steps
        .iter()
        .position(|s| s.id == step.id)
        .unwrap_or(0);
    state.update(cx, |s, _| {
        if s.shown.is_none() {
            s.opener = focused.clone();
            s.entered = false;
        }
        s.focus_plan = Some(FocusPlan {
            id: step.id.clone(),
            moves_focus,
        });
        s.last_shown_id = Some(step.id.clone());
        if s.shown.as_ref().is_none_or(|shown| shown.id != step.id) {
            s.starts += 1;
        }
        s.shown = Some(ShownStep {
            id: step.id.clone(),
            started_missing: missing,
            step: step.clone(),
            index,
            announces: !moves_focus,
        });
        s.pending = false;
    });
    window.refresh();
}

/// Scrolls \`view\` into its scroller's visible area, the nearest way, instantly under
/// reduced motion (FR7).
fn scroll_into_view(view: &AnchorView, window: &mut Window, cx: &mut App) {
    let Some(handle) = view.scroll.clone() else {
        return;
    };
    let port = handle.bounds();
    let b = view.bounds;
    let from = handle.offset();
    let nearest = |start: Pixels, end: Pixels, port_start: Pixels, port_end: Pixels| {
        if end - start > port_end - port_start || start < port_start {
            port_start - start
        } else if end > port_end {
            port_end - end
        } else {
            px(0.)
        }
    };
    let dy = nearest(b.top(), b.bottom(), port.top(), port.bottom());
    let dx = nearest(b.left(), b.right(), port.left(), port.right());
    let max = handle.max_offset();
    let to = point(
        (from.x + dx).min(px(0.)).max(-max.x),
        (from.y + dy).min(px(0.)).max(-max.y),
    );
    if to == from {
        return;
    }
    if prefers_reduced_motion(cx) {
        handle.set_offset(to);
        window.refresh();
        return;
    }
    // A smooth scroll: an ease-out over a short glide.
    const STEPS: u32 = 12;
    window
        .spawn(cx, async move |cx| {
            for i in 1..=STEPS {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let t = i as f32 / STEPS as f32;
                let eased = 1. - (1. - t).powi(3);
                handle.set_offset(point(
                    from.x + (to.x - from.x) * eased,
                    from.y + (to.y - from.y) * eased,
                ));
                if cx.update(|window, _| window.refresh()).is_err() {
                    return;
                }
            }
        })
        .detach();
}

impl RenderOnce for Tour {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = self.id.to_string();
        let state = window.use_keyed_state(
            ElementId::Name(format!("{key}-tour").into()),
            cx,
            |window, cx| {
                // The Tour stopped drawing while focus was in its callout: that focus is
                // lost with it, so it returns (upstream's unmount).
                let handle = window.window_handle();
                cx.on_release(move |s: &mut TourState, cx| {
                    let Some(target) = s.release_target.clone().filter(|_| s.focus_in_callout)
                    else {
                        return;
                    };
                    cx.defer(move |cx| {
                        handle
                            .update(cx, |_, window, cx| target.focus(window, cx))
                            .ok();
                    });
                })
                .detach();
                TourState::new(window, cx)
            },
        );
        #[cfg(test)]
        tests::record_state(&key, &state, cx);

        // FR1: a later step with an id an earlier one has is ignored.
        let given = self.steps.len();
        let steps = unique_steps(self.steps);
        if steps.len() != given {
            dev_warn_once(&format!("tour-duplicate-ids-{key}"), || {
                "Tour: two steps share an id. The later step is ignored. Give each step a unique id."
                    .to_string()
            });
        }
        let ids: Vec<SharedString> = steps.iter().map(|s| s.id.clone()).collect();
        let steps = Rc::new(steps);
        let active_id = self.active_id.clone();
        let backdrop = self.backdrop;

        // FR3: the step that takes a removed active step's place shows until the app takes
        // its id.
        let promotion = state.update(cx, |s, _| {
            let promotion =
                resolve_promotion(&s.known_ids, s.promotion.as_ref(), active_id.as_ref(), &ids);
            s.known_ids = ids.clone();
            s.promotion = promotion.clone();
            promotion
        });
        let effective = effective_id(active_id.as_ref(), &ids, promotion.as_ref());
        if let Some(active) = &active_id
            && effective.is_none()
            && promotion.is_none()
        {
            dev_warn_once(&format!("tour-unknown-id-{key}-{active}"), || {
                format!("Tour: activeId \"{active}\" matches no step, so nothing shows.")
            });
        }
        let latest = Latest {
            steps: steps.clone(),
            on_active_id_change: self.on_active_id_change.clone(),
            on_end: self.on_end.clone(),
            on_missing_anchor: self.on_missing_anchor.clone(),
            missing_anchor_behavior: self.missing_anchor_behavior,
            backdrop,
        };
        let reported = promotion.as_ref().map(|p| p.to.clone());
        let (report, sync) = state.update(cx, |s, _| {
            s.latest = Some(latest.clone());
            let report = (s.reported_promotion != reported).then(|| reported.clone());
            s.reported_promotion = reported.clone();
            let sync = (s.synced.as_ref() != Some(&effective)).then(|| {
                s.synced = Some(effective.clone());
                s.generation += 1;
                s.generation
            });
            (report.flatten(), sync)
        });
        // Sync the app with the step that replaces a removed active step.
        if let Some(to) = report {
            let latest = latest.clone();
            window.defer(cx, move |window, cx| match to {
                Some(id) => (latest.on_active_id_change)(id, window, cx),
                None => (latest.on_end)(TourEndReason::Complete, window, cx),
            });
        }

        let root = div().id(self.id.clone()).absolute().size_0();
        let region = state.read(cx).region.clone();
        let in_callout = region.contains_focused(window, cx);

        // The app ended the tour (FR16): focus the tour holds goes to the anchor when it
        // takes focus, else back where it was when the callout opened.
        if effective.is_none() {
            let ended = state.update(cx, |s, _| {
                if sync.is_some() {
                    s.reported_missing = None;
                    s.preparation = None;
                    s.pending = false;
                }
                let shown = s.shown.take()?;
                let anchor = s.shown_anchor_of(&shown, &steps);
                let (opener, entered) = (s.opener.take(), s.entered);
                s.focus_plan = None;
                s.entry_for = None;
                s.host = None;
                s.entered = false;
                s.focus_in_callout = false;
                s.release_target = None;
                Some((anchor, opener, entered))
            });
            if let Some((anchor, opener, entered)) = ended {
                let on_nothing = window.focused(cx).is_none();
                if in_callout || on_nothing {
                    let target = anchor
                        .and_then(|a| a.view(window, cx))
                        .and_then(|v| v.focus);
                    match target {
                        Some(target) => {
                            window.defer(cx, move |window, cx| target.focus(window, cx))
                        }
                        None => {
                            if (in_callout || entered)
                                && let Some(opener) = opener
                            {
                                window.defer(cx, move |window, cx| opener.focus(window, cx));
                            }
                        }
                    }
                }
            }
            return root.into_any_element();
        }
        if let Some(generation) = sync {
            let state = state.clone();
            window.defer(cx, move |window, cx| {
                sync_step(&state, generation, window, cx)
            });
        }

        let Some(shown) = state.read(cx).shown.clone() else {
            return root.into_any_element();
        };
        let live = ids.iter().position(|id| *id == shown.id);
        let shown_index = live.unwrap_or(shown.index);
        let step = live
            .map(|i| steps[i].clone())
            .unwrap_or_else(|| shown.step.clone());
        let pending = state.read(cx).pending;
        let anchor = step.anchor.clone();
        let anchor_view = anchor.as_ref().and_then(|a| a.view(window, cx));
        let same_layer = anchor
            .as_ref()
            .and_then(|a| a.same_layer(window, cx))
            .unwrap_or(true);
        // Where the callout sits: beside the anchor while it is drawn; centered for a step
        // with none, one that started without it, and a backdrop step whose anchor left;
        // else it shows no surface (FR6, FR8, FR10).
        let host = match (&anchor, &anchor_view) {
            (Some(a), Some(_)) if same_layer && !backdrop => Some(Host::Anchor(a.name().clone())),
            (Some(a), Some(_)) => Some(Host::AnchorAbove(a.name().clone())),
            (None, _) => Some(Host::Center),
            (Some(_), None) if shown.started_missing || backdrop => Some(Host::Center),
            (Some(_), None) => None,
        };
        let anchor_scope = anchor_view.as_ref().map(|v| v.scope.clone());
        let (entry_here, opener_back, new_start) = state.update(cx, |s, _| {
            s.focus_in_callout = in_callout;
            if in_callout {
                s.entered = true;
                s.release_target = anchor_view
                    .as_ref()
                    .and_then(|v| v.focus.clone())
                    .or_else(|| s.opener.clone().map(ReturnTarget::Handle));
            }
            // A new host draws the callout again: focus it held goes to the new heading.
            let mut opener_back = None;
            if s.host != host && in_callout {
                if host.is_some() {
                    s.focus_plan = Some(FocusPlan {
                        id: shown.id.clone(),
                        moves_focus: true,
                    });
                } else {
                    // The anchor left: focus leaves the hidden callout (AST-116 AR1).
                    opener_back = s.opener.clone();
                }
            }
            s.host = host.clone();
            // FR14: a step takes its focus entry as its callout shows, beside an anchor in
            // the document and without a backdrop.
            let start = s.starts;
            let new_start = s.shown_start != Some(start);
            if new_start {
                s.shown_start = Some(start);
                s.entry_for = (!backdrop && anchor_view.is_some()).then(|| shown.id.clone());
            }
            if backdrop {
                s.entry_for = None;
            }
            (
                s.entry_for.as_ref() == Some(&shown.id),
                opener_back,
                new_start,
            )
        });
        if let Some(opener) = opener_back {
            window.defer(cx, move |window, cx| opener.focus(window, cx));
        }
        // FR7: the anchor of a step that starts scrolls into view.
        if new_start
            && self.scroll_into_view
            && let Some(view) = anchor_view.clone()
        {
            window.defer(cx, move |window, cx| scroll_into_view(&view, window, cx));
        }
        let Some(host) = host else {
            return root.into_any_element();
        };

        let theme = rustryx_theme::current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        let dir = use_direction(cx);
        let i18n = rustryx_i18n::current(cx);
        let labels = TourLabels::resolve(
            &i18n,
            self.next_label.as_ref(),
            self.done_label.as_ref(),
            self.skip_label.as_ref(),
        );
        let first = shown_index == 0;
        let last = shown_index + 1 == steps.len();
        let on_end = self.on_end.clone();
        let on_change = self.on_active_id_change.clone();
        let (heading, end, entry) = {
            let s = state.read(cx);
            (s.heading.clone(), s.end.clone(), s.entry.clone())
        };

        // The focus entry holds the callout's place: right before the anchor, or, for a
        // step without one, at the Tour's own place in the page.
        let entry_drawn = !backdrop;
        let tour_place_entry = if backdrop {
            None
        } else if entry_here {
            if let Some(a) = &anchor
                && anchor_view.is_some()
            {
                a.place_entry(&entry, window, cx);
            }
            None
        } else {
            Some(
                div()
                    .id("tour-focus-entry")
                    .debug_selector(|| "tour-focus-entry".into())
                    .track_focus(&entry)
                    .size_0(),
            )
        };

        // The callout.
        let close = {
            let on_end = on_end.clone();
            div().debug_selector(|| "tour-close".into()).child(
                IconButton::new(
                    ElementId::Name(format!("{key}-close").into()),
                    labels.close.clone(),
                    Icon::new("close").size(IconSize::Sm),
                )
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .on_click(move |event, window, cx| {
                    // A callout that prepares takes no press; keys still reach it.
                    if !(pending && !event.is_keyboard()) {
                        on_end(TourEndReason::Close, window, cx);
                    }
                }),
            )
        };
        // The heading takes focus at a step change (no tab stop, upstream `tabIndex={-1}`).
        let mut title = div()
            .id(ElementId::Name(format!("{key}-heading").into()))
            .debug_selector(|| "tour-heading".into())
            .track_focus(&heading)
            .role(Role::Heading)
            .aria_level(4)
            .aria_label(step.title.clone())
            .relative()
            .flex_1()
            .min_w_0()
            .child(Heading::new(HeadingLevel::H4, step.title.clone()));
        if is_focus_visible(&heading, window) {
            title = title.child(focus_ring(t, t.radius.element.to_pixels(rem), rem));
        }
        let header = div()
            .flex()
            .flex_row_logical(dir)
            .gap(t.spacing.s2)
            .items_start()
            .justify_between()
            .child(title)
            .child(close);
        let body = step.body.clone().map(|body| match body {
            TourBody::Text(text) => div()
                .debug_selector(|| "tour-body".into())
                .child(Text::new(text).text_type(TextType::Body))
                .into_any_element(),
            TourBody::Element(build) => div()
                .debug_selector(|| "tour-body".into())
                .text_style(&t.text.body)
                .font_stack(&t.font.family.body)
                .text_color(t.color.text_primary)
                .child(build(window, cx))
                .into_any_element(),
        });
        let count_text = step_count_text(&i18n, shown_index, steps.len());
        let count = self.step_count.then(|| {
            div().debug_selector(|| "tour-step-count".into()).child(
                Text::new(count_text.clone())
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            )
        });
        let skip = self.skip_button.then(|| {
            let on_end = on_end.clone();
            div().debug_selector(|| "tour-skip".into()).child(
                Button::new(
                    ElementId::Name(format!("{key}-skip").into()),
                    labels.skip.clone(),
                )
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .on_click(move |event, window, cx| {
                    if !(pending && !event.is_keyboard()) {
                        on_end(TourEndReason::Skip, window, cx);
                    }
                }),
            )
        });
        // A step that prepares shows no callout, so its controls move no step (FR9).
        let back = (!first).then(|| {
            let target = shown_index
                .checked_sub(1)
                .and_then(|i| steps.get(i))
                .map(|s| s.id.clone());
            let (state, on_change) = (state.clone(), on_change.clone());
            div().debug_selector(|| "tour-back".into()).child(
                Button::new(
                    ElementId::Name(format!("{key}-back").into()),
                    labels.back.clone(),
                )
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .disabled(pending)
                .on_click(move |_, window, cx| {
                    if let Some(target) = target.clone() {
                        state.update(cx, |s, _| s.travel = Some((target.clone(), Travel::Back)));
                        on_change(target, window, cx);
                    }
                }),
            )
        });
        let next = {
            let target = steps.get(shown_index + 1).map(|s| s.id.clone());
            let (on_end, on_change) = (on_end.clone(), on_change.clone());
            let (label, selector) = if last {
                (labels.done.clone(), "tour-done")
            } else {
                (labels.next.clone(), "tour-next")
            };
            div().debug_selector(move || selector.into()).child(
                Button::new(ElementId::Name(format!("{key}-next").into()), label)
                    .variant(ButtonVariant::Primary)
                    .size(ElementSize::Sm)
                    .disabled(pending)
                    .on_click(move |_, window, cx| match target.clone() {
                        Some(target) => on_change(target, window, cx),
                        None => on_end(TourEndReason::Complete, window, cx),
                    }),
            )
        };
        let mut footer = div()
            .flex()
            .flex_row_logical(dir)
            .flex_wrap()
            .gap(t.spacing.s2)
            .items_center();
        footer = if count.is_some() {
            footer.justify_between()
        } else {
            footer.justify_end()
        };
        let footer = footer.children(count).child(
            div()
                .flex()
                .flex_row_logical(dir)
                .flex_wrap()
                .gap(t.spacing.s2)
                .justify_end()
                .children(skip)
                .children(back)
                .child(next),
        );
        let description: Vec<SharedString> = match &step.body {
            Some(TourBody::Text(text)) => vec![text.clone()],
            _ => Vec::new(),
        }
        .into_iter()
        .chain(self.step_count.then(|| count_text.clone()))
        .collect();
        let mut callout = div()
            .id(ElementId::Name(format!("{key}-callout").into()))
            .debug_selector(|| "tour-callout".into())
            .track_focus(&region)
            .relative()
            .flex()
            .flex_col()
            .gap(t.spacing.s3)
            .max_w(px(320.))
            .bg(t.color.background_popover)
            .rounded(t.radius.container)
            .shadow_token(&t.shadow.low)
            .map(|el| with_forced_border(el, cx))
            .p(t.spacing.s3)
            .font_stack(&t.font.family.body)
            .text_style(&t.text.body)
            .text_color(t.color.text_primary)
            // FR17: a dialog named by its title and described by its body and count.
            .role(Role::Dialog)
            .aria_label(step.title.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(t.spacing.s1)
                    .child(header)
                    .children(body),
            )
            .child(footer)
            // The end of the callout, from which Shift+Tab finds its last control.
            .child(div().id("tour-end").track_focus(&end).size_0());
        if !description.is_empty() {
            callout = callout.aria_description(
                description
                    .iter()
                    .map(|s| s.as_ref())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        if backdrop {
            callout = callout.aria_modal(true).tab_trap();
        }
        if pending {
            // A step that prepares shows no callout; it stays in the focus order.
            callout = callout.aria_busy(true).opacity(0.);
        } else {
            callout = callout.occlude();
        }
        if !backdrop {
            // FR14: the callout comes right before its anchor in the Tab order. Tab from its
            // last control goes on from the entry, so to the anchor; Shift+Tab from its
            // first goes on back from the entry.
            let (region_next, region_prev) = (region.clone(), region.clone());
            let (entry_next, entry_prev) = (entry.clone(), entry.clone());
            callout = callout
                .on_action(move |_: &FocusNext, window, cx| {
                    window.focus_next(cx);
                    if !region_next.contains_focused(window, cx) && entry_drawn {
                        entry_next.focus(window, cx);
                        window.focus_next(cx);
                    }
                })
                .on_action(move |_: &FocusPrevious, window, cx| {
                    window.focus_prev(cx);
                    if !region_prev.contains_focused(window, cx) && entry_drawn {
                        entry_prev.focus(window, cx);
                        window.focus_prev(cx);
                    }
                });
        }
        theme.refine(callout.style(), "popover", &[], None);
        theme.refine(callout.style(), "tour", &[], None);
        callout.style().refine(&self.style);

        // The effects that wait for the callout to show: focus to the heading (FR15) and
        // the announcement of a step that leaves focus where it is.
        let after_paint: AfterPaint = {
            let (state, heading) = (state.clone(), heading.clone());
            let (id, title) = (shown.id.clone(), step.title.clone());
            Box::new(move |window, cx| {
                let (focus, speak) = state.update(cx, |s, _| {
                    if s.pending || s.shown.as_ref().is_none_or(|sh| sh.id != id) {
                        return (false, false);
                    }
                    let focus = match s.focus_plan.take() {
                        Some(plan) if plan.id == id => plan.moves_focus,
                        other => {
                            s.focus_plan = other;
                            false
                        }
                    };
                    let speak = s.shown.as_ref().is_some_and(|sh| sh.announces)
                        && s.announced_start != Some(s.starts);
                    if speak {
                        s.announced_start = Some(s.starts);
                    }
                    (focus, speak)
                });
                if focus {
                    heading.focus(window, cx);
                }
                if speak {
                    announce(title, Politeness::Polite, window, cx);
                }
            })
        };
        // The ring around the anchor and the dimmed page (FR13).
        let backdrop_props: &[(&str, &str)] = if backdrop {
            &[("backdrop", "backdrop")]
        } else {
            &[]
        };
        let mut overlay_style = StyleRefinement::default();
        theme.refine(&mut overlay_style, "tour-overlay", backdrop_props, None);
        let mut highlight_style = StyleRefinement::default();
        theme.refine(&mut highlight_style, "tour-highlight", backdrop_props, None);
        let gap = t.spacing.s1.to_pixels(rem);
        let ring = (anchor_view.is_some() && !pending).then(|| Ring {
            gap,
            width: t.focus.outline_width.to_pixels(rem),
            radius: anchor_view
                .as_ref()
                .and_then(|v| v.radius)
                .map(|r| r + gap)
                .unwrap_or_else(|| t.radius.element.to_pixels(rem)),
            surface: t.color.background_surface,
            accent: t.color.accent,
            forced: forced_colors(cx).map(|c| c.highlight),
        });
        let overlay = TourOverlay {
            anchor: matches!(host, Host::Anchor(_) | Host::AnchorAbove(_))
                .then(|| anchor.clone())
                .flatten(),
            // Laid out as the overlay prepaints, after the providers around the Tour have
            // popped: the callout takes the Tour's theme and locale with it.
            callout: Some(
                rustryx_i18n::provider(i18n.clone(), rustryx_theme::scope(theme.clone(), callout))
                    .into_any_element(),
            ),
            options: LayerOptions {
                placement: step.placement.unwrap_or(Placement::Below),
                align: step.alignment.unwrap_or(LayerAlign::Start),
                // Clear of the ring, which reaches past the anchor.
                offset: t.spacing.s3.to_pixels(rem),
                rtl: dir.is_rtl(),
                ..LayerOptions::default()
            },
            backdrop: backdrop.then(|| on_end.clone()),
            ring,
            dim: t.color.overlay,
            overlay_style,
            highlight_style,
            after_paint: Some(after_paint),
        };

        // Escape ends the tour: with a backdrop from anywhere; without one only while focus
        // is in the callout, or on or inside the anchor (FR14, AST-116 FR15). Elsewhere the
        // step is not present, and the press goes to the layer beneath it (upstream
        // `isPresent`, asked at press time).
        let reading = state.read(cx).reading_stack.clone();
        let present = {
            let (reading, region, scope) = (reading.clone(), region.clone(), anchor_scope.clone());
            move |window: &Window, cx: &App| {
                !reading.get()
                    && (backdrop
                        || region.contains_focused(window, cx)
                        || scope
                            .as_ref()
                            .is_some_and(|scope| scope.contains_focused(window, cx)))
            }
        };
        let escape = on_end.clone();
        let on_escape =
            move |window: &mut Window, cx: &mut App| escape(TourEndReason::Escape, window, cx);
        let mut root = root.children(tour_place_entry);
        match host {
            Host::Anchor(_) => {
                // In the Tour's layer: a deferred draw under the layers the anchor opens,
                // and a dismissal region that takes Escape while it is present.
                root = root
                    .child(
                        layer_dismissal(
                            ElementId::Name(format!("{key}-escape").into()),
                            div(),
                            on_escape,
                        )
                        .is_present(present),
                    )
                    .child(
                        div()
                            .id("tour-flow")
                            .child(deferred(overlay).with_priority(0)),
                    );
            }
            Host::AnchorAbove(_) | Host::Center => {
                // FR6: above the layer the step shows over, the anchor's or, for a centered
                // step, the top-most one open as it started, and below a layer that opens
                // later, as upstream's top layer stacks. A backdrop step is modal.
                let over = match host {
                    Host::AnchorAbove(_) => anchor
                        .as_ref()
                        .and_then(|a| a.layer_depth(window, cx))
                        .unwrap_or(0),
                    _ => center_over(&state, &reading, window, cx)
                        .and_then(|layer| layer.depth())
                        .unwrap_or(0),
                };
                let depth = if backdrop {
                    (over + 1).max(MODAL_DEPTH)
                } else {
                    over + 1
                };
                root = root.child(
                    div().id("tour-top").child(
                        layer(overlay, on_escape)
                            .light_dismiss(false)
                            .min_depth(depth)
                            .is_present(present),
                    ),
                );
            }
        }
        root.into_any_element()
    }
}

impl TourState {
    fn shown_anchor_of(&self, shown: &ShownStep, steps: &[TourStep]) -> Option<TourAnchor> {
        steps
            .iter()
            .find(|s| s.id == shown.id)
            .cloned()
            .unwrap_or_else(|| shown.step.clone())
            .anchor
    }
}

/// The layer a centered step shows above (upstream: the latest open modal it starts in,
/// and the top layer above every layer open then): the window's top-most layer as the
/// step started, the Tour's own left out; read again when that layer closes, as upstream's
/// tour leaves a host that closes. `None` when no layer was open.
fn center_over(
    state: &Entity<TourState>,
    reading: &Cell<bool>,
    window: &Window,
    cx: &mut App,
) -> Option<OpenLayer> {
    let start = state.read(cx).starts;
    let kept = state
        .read(cx)
        .center_over
        .clone()
        .filter(|(at, layer)| *at == start && layer.as_ref().is_none_or(OpenLayer::is_open));
    if let Some((_, layer)) = kept {
        return layer;
    }
    reading.set(true);
    let top = topmost_layer(window, cx);
    reading.set(false);
    state.update(cx, |s, _| s.center_over = Some((start, top.clone())));
    top
}

/// How the ring around the anchor paints (upstream \`styles.ring\`).
struct Ring {
    /// The gap between the anchor and the ring (\`--spacing-1\`).
    gap: Pixels,
    /// Each band's width (\`--focus-outline-width\`).
    width: Pixels,
    radius: Pixels,
    surface: Hsla,
    accent: Hsla,
    /// Under forced colors the ring is an outline in the system highlight color.
    forced: Option<Hsla>,
}

/// What a step draws above the page: the overlay (dimmed with a backdrop), the ring around
/// the anchor and the callout beside it or in the middle of the viewport. Everything is
/// placed against the window as it prepaints, after the anchor, so the ring stays on it.
struct TourOverlay {
    anchor: Option<TourAnchor>,
    callout: Option<AnyElement>,
    options: LayerOptions,
    backdrop: Option<EndFn>,
    ring: Option<Ring>,
    dim: Hsla,
    overlay_style: StyleRefinement,
    highlight_style: StyleRefinement,
    after_paint: Option<AfterPaint>,
}

struct OverlayFrame {
    overlay: AnyElement,
    highlight: Option<(AnyElement, Bounds<Pixels>)>,
    callout: Option<AnyElement>,
}

impl Element for TourOverlay {
    type RequestLayoutState = ();
    type PrepaintState = OverlayFrame;

    fn id(&self) -> Option<ElementId> {
        Some("tour-overlay".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            position: gpui::Position::Absolute,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> OverlayFrame {
        let viewport = Bounds::new(Point::default(), window.viewport_size());
        let fixed = |b: Bounds<Pixels>| {
            size(
                AvailableSpace::Definite(b.size.width),
                AvailableSpace::Definite(b.size.height),
            )
        };
        let anchor = self.anchor.as_ref().map(|a| a.view(window, cx));
        if anchor.as_ref().is_some_and(|a| a.is_none()) {
            // The anchor left this frame: no ring, no callout.
            self.ring = None;
            self.callout = None;
        }
        let anchor = anchor.flatten();
        // The overlay fills the viewport. Presses pass through it unless it is a backdrop,
        // which takes every press outside the callout, the anchor's too.
        let selector = if self.backdrop.is_some() {
            "tour-backdrop"
        } else {
            "tour-overlay"
        };
        let mut overlay = div()
            .debug_selector(move || selector.into())
            .w(viewport.size.width)
            .h(viewport.size.height);
        if self.backdrop.is_some() && self.ring.is_none() {
            // A backdrop with no anchor to light dims the whole page.
            overlay = overlay.bg(self.dim);
        }
        overlay.style().refine(&self.overlay_style);
        let mut overlay = match self.backdrop.clone() {
            Some(end) => overlay
                .id("tour-backdrop")
                .occlude()
                .on_click(move |_, window, cx| end(TourEndReason::Backdrop, window, cx))
                .into_any_element(),
            None => overlay.into_any_element(),
        };
        overlay.layout_as_root(fixed(viewport), window, cx);
        overlay.prepaint_at(viewport.origin, window, cx);
        let highlight = match (&self.ring, &anchor) {
            (Some(ring), Some(anchor)) => {
                let b = anchor.bounds.dilate(ring.gap);
                let mut el = div()
                    .debug_selector(|| "tour-highlight".into())
                    .w(b.size.width)
                    .h(b.size.height)
                    .rounded(ring.radius);
                el.style().refine(&self.highlight_style);
                let mut el = el.into_any_element();
                el.layout_as_root(fixed(b), window, cx);
                el.prepaint_at(b.origin, window, cx);
                Some((el, b))
            }
            _ => None,
        };
        let callout = self.callout.take().map(|mut callout| {
            let measured = callout.layout_as_root(
                size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                window,
                cx,
            );
            let origin = match &anchor {
                Some(anchor) => {
                    position_layer(anchor.bounds, measured, viewport, &self.options).origin
                }
                None => point(
                    (viewport.size.width - measured.width) / 2.,
                    (viewport.size.height - measured.height) / 2.,
                ),
            };
            callout.prepaint_at(origin, window, cx);
            callout
        });
        OverlayFrame {
            overlay,
            highlight,
            callout,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        frame: &mut OverlayFrame,
        window: &mut Window,
        cx: &mut App,
    ) {
        frame.overlay.paint(window, cx);
        if let (Some(ring), Some((highlight, b))) = (&self.ring, frame.highlight.as_mut()) {
            // Upstream's ring: \`0 0 0 W surface, 0 0 0 2W accent\` and, with a backdrop,
            // \`0 0 0 9999px overlay\`: spread shadows outside the ring's box, each corner its
            // radius plus the spread.
            let b = *b;
            let band = |window: &mut Window, spread: Pixels, width: Pixels, color: Hsla| {
                let corners = if ring.radius > px(0.) {
                    Corners::all(ring.radius + spread)
                } else {
                    Corners::all(px(0.))
                };
                window.paint_quad(quad(
                    b.dilate(spread),
                    corners,
                    gpui::transparent_black(),
                    width,
                    color,
                    BorderStyle::Solid,
                ));
            };
            match ring.forced {
                // Forced colors drop box shadows: the ring is an outline.
                Some(highlight) => band(window, ring.width, ring.width, highlight),
                None => {
                    if self.backdrop.is_some() {
                        let viewport = window.viewport_size();
                        let reach = (viewport.width + viewport.height) * 2.;
                        band(window, reach, reach, self.dim);
                    }
                    band(window, ring.width * 2., ring.width, ring.accent);
                    band(window, ring.width, ring.width, ring.surface);
                }
            }
            highlight.paint(window, cx);
        }
        if let Some(callout) = frame.callout.as_mut() {
            callout.paint(window, cx);
            if let Some(after) = self.after_paint.take() {
                window.defer(cx, after);
            }
        }
    }
}

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// Upstream lab \`Tour\`.
pub const TOUR_DOC: ComponentDoc = ComponentDoc {
    name: "Tour",
    rust_type: "rustryx::lab::tour::Tour (with TourStep and TourAnchor)",
    props: &[
        p(
            "steps",
            RustApi::Argument(
                "steps (TourStep::new(id, title) with .body, .anchor, .placement, .alignment, .show_action)",
            ),
        ),
        p("activeId", RustApi::Argument("active_id")),
        p("onActiveIdChange", RustApi::Argument("on_active_id_change")),
        p("onEnd", RustApi::Argument("on_end")),
        p(
            "missingAnchorBehavior",
            RustApi::Method("missing_anchor_behavior"),
        ),
        p("onMissingAnchor", RustApi::Method("on_missing_anchor")),
        p("hasScrollIntoView", RustApi::Method("scroll_into_view")),
        p("hasStepCount", RustApi::Method("step_count")),
        p("hasSkipButton", RustApi::Method("skip_button")),
        p("hasBackdrop", RustApi::Method("backdrop")),
        p("nextLabel", RustApi::Method("next_label")),
        p("doneLabel", RustApi::Method("done_label")),
        p("skipLabel", RustApi::Method("skip_label")),
        p(
            "ref",
            RustApi::Waived("GPUI elements have no refs; Styled reaches the callout's surface"),
        ),
    ],
    example: include_str!("examples.rs"),
};
