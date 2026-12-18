//! The reveal state machine and its two element builders.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Div, ElementId, FocusHandle, InteractiveElement as _, ParentElement as _, Stateful,
    StatefulInteractiveElement as _, Styled as _, Visibility, Window, canvas, div,
};
use rustryx_primitives::{coarse_primary_pointer, prefers_reduced_motion};
use rustryx_theme::current;
use web_time::Instant;

/// Upstream `UseContainerRevealOptions`.
#[derive(Clone, Copy, Debug)]
pub struct UseContainerRevealOptions {
    /// Upstream `isEnabled`: when false, content always shows and the container
    /// takes no reveal behavior.
    pub enabled: bool,
}

impl Default for UseContainerRevealOptions {
    fn default() -> Self {
        UseContainerRevealOptions { enabled: true }
    }
}

/// Upstream `forceState`: something else owns the interaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealState {
    /// Revealed whatever the pointer does.
    Active,
    /// Hover does not reveal; keyboard focus and a coarse pointer still do.
    Inactive,
}

/// Upstream `forceVisibility`: one piece of content ignores the container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevealVisibility {
    /// Always shown.
    Shown,
    /// Always hidden.
    Hidden,
}

/// Upstream `ContainerRevealOptions`, given to [`ContainerReveal::container`] or
/// [`ContainerReveal::apply`] (upstream `getContainerProps`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContainerRevealOptions {
    /// Upstream `forceState`: pins the trigger state when a caller owns it (an open menu, a
    /// scroll).
    pub force_state: Option<RevealState>,
    /// Upstream `hoverDelay`: how long the pointer rests before hover reveals.
    pub hover_delay: Duration,
}

/// Upstream `ContentRevealOptions`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ContentRevealOptions {
    /// Upstream `isRevealInverted`: shown at rest, hidden while the pointer is on the
    /// container (hover only; focus does not conceal).
    pub inverted: bool,
    /// Upstream `isLayoutPreserved`: hidden content keeps its box (no layout shift).
    pub layout_preserved: bool,
    /// Upstream `forceVisibility`: this content ignores the container and stays shown or
    /// hidden.
    pub force_visibility: Option<RevealVisibility>,
}

/// What the container remembers between frames.
#[derive(Default)]
struct RevealData {
    /// Whether a frame has rendered: the first takes its state without a fade.
    mounted: bool,
    hovered_since: Option<Instant>,
    /// The reveal's opacity when it last changed direction, and when.
    from: f32,
    target: f32,
    changed_at: Option<Instant>,
    /// The concealed content's opacity, likewise.
    conceal_from: f32,
    conceal_target: f32,
    conceal_changed_at: Option<Instant>,
    /// The container's options as its last frame gave them, for content built before
    /// the container (and for the frame's first content).
    options: ContainerRevealOptions,
    /// The reveal is moving (or waiting out the hover delay): the next frame is due.
    animating: bool,
}

/// What this frame reads: the clock, the motion and the input.
struct RevealFrame {
    now: Instant,
    duration: Duration,
    ease: rustryx_theme::CubicBezier,
    coarse: bool,
    /// Focus is inside the container.
    focused: Cell<bool>,
    /// The container's options this frame, once given.
    options: Cell<Option<ContainerRevealOptions>>,
    /// The opacities this frame, once worked out: (reveal, conceal).
    values: Cell<Option<(f32, f32)>>,
}

/// One container's reveal, upstream `useContainerReveal`'s return value.
#[derive(Clone)]
pub struct ContainerReveal {
    id: ElementId,
    enabled: bool,
    data: Rc<RefCell<RevealData>>,
    /// The container's own focus handle, or the element's when it tracks one itself.
    focus: FocusHandle,
    /// Whether `focus` is the element's own (already tracked by it).
    external_focus: bool,
    frame: Rc<RevealFrame>,
}

/// Upstream `useContainerReveal`.
///
/// ```
/// # use std::time::Duration;
/// # use gpui::{App, IntoElement, ParentElement, Styled, Window};
/// # use rustryx_components_core::button::Button;
/// # use rustryx_components_core::container_reveal::{ContainerRevealOptions, use_container_reveal};
/// # fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
/// let reveal = use_container_reveal("row", Default::default(), window, cx);
/// reveal
///     .container(ContainerRevealOptions { hover_delay: Duration::from_millis(90), ..Default::default() })
///     .flex()
///     .child("Row")
///     .child(reveal.content(Default::default()).child(Button::new("edit", "Edit")))
/// # }
/// ```
pub fn use_container_reveal(
    id: impl Into<ElementId>,
    options: UseContainerRevealOptions,
    window: &mut Window,
    cx: &mut App,
) -> ContainerReveal {
    let id = id.into();
    let data = window
        .use_keyed_state(
            ElementId::Name(format!("{id}-container-reveal").into()),
            cx,
            |_, _| {
                Rc::new(RefCell::new(RevealData {
                    from: 0.,
                    target: 0.,
                    conceal_from: 1.,
                    conceal_target: 1.,
                    ..RevealData::default()
                }))
            },
        )
        .read(cx)
        .clone();
    let focus = window
        .use_keyed_state(
            ElementId::Name(format!("{id}-container-reveal-focus").into()),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone();
    let theme = current(window, cx);
    let duration = if prefers_reduced_motion(cx) {
        Duration::ZERO
    } else {
        theme.tokens().duration.fast
    };
    let frame = RevealFrame {
        now: cx.background_executor().now(),
        duration,
        ease: theme.tokens().ease.standard,
        coarse: coarse_primary_pointer(window, cx),
        focused: Cell::new(focus.contains_focused(window, cx)),
        options: Cell::new(None),
        values: Cell::new(None),
    };
    // Last frame's reveal was moving: draw the next one.
    if options.enabled && data.borrow().animating {
        window.request_animation_frame();
    }
    ContainerReveal {
        id,
        enabled: options.enabled,
        data,
        focus,
        external_focus: false,
        frame: Rc::new(frame),
    }
}

/// The opacity between `from` and `target`, eased over `duration` since `at`.
fn value(
    from: f32,
    target: f32,
    at: Option<Instant>,
    now: Instant,
    duration: Duration,
    ease: rustryx_theme::CubicBezier,
) -> f32 {
    let Some(at) = at else { return target };
    if duration.is_zero() {
        return target;
    }
    let progress = (now.duration_since(at).as_secs_f32() / duration.as_secs_f32()).min(1.);
    from + (target - from) * ease.ease(progress)
}

impl ContainerReveal {
    /// The container is an element that tracks its own focus (a table row): focus
    /// anywhere in it reveals, through its handle.
    #[must_use]
    pub fn with_focus(mut self, focus: &FocusHandle, window: &Window, cx: &App) -> Self {
        self.frame.focused.set(focus.contains_focused(window, cx));
        self.focus = focus.clone();
        self.external_focus = true;
        self
    }

    /// The opacities this frame (reveal, conceal), worked out once from the container's
    /// options (this frame's, else its last frame's).
    fn values(&self) -> (f32, f32) {
        if let Some(values) = self.frame.values.get() {
            return values;
        }
        let f = &self.frame;
        let mut s = self.data.borrow_mut();
        let container = f.options.get().unwrap_or(s.options);
        let now = f.now;
        let mut animating = false;
        // The hover-intent gate: the pointer rests `hover_delay` before hover reveals
        // (mouse only; focus and a coarse pointer reveal at once).
        let resting = s
            .hovered_since
            .is_some_and(|since| now.duration_since(since) >= container.hover_delay);
        if s.hovered_since.is_some() && !resting {
            animating = true;
        }
        let hover = resting && container.force_state != Some(RevealState::Inactive);
        let active = match container.force_state {
            Some(RevealState::Active) => true,
            _ => hover || f.focused.get() || f.coarse,
        };
        let conceal_hidden = match container.force_state {
            Some(RevealState::Active) => true,
            Some(RevealState::Inactive) => false,
            None => hover,
        };
        let mounted = std::mem::replace(&mut s.mounted, true);
        let (duration, ease) = (f.duration, f.ease);
        let mut step = |from: &mut f32, target: &mut f32, at: &mut Option<Instant>, goal: f32| {
            if !mounted {
                *from = goal;
                *target = goal;
                return goal;
            }
            let current = value(*from, *target, *at, now, duration, ease);
            if goal != *target {
                *from = current;
                *target = goal;
                *at = Some(now);
            }
            let value = value(*from, *target, *at, now, duration, ease);
            if value != *target {
                animating = true;
            }
            value
        };
        let RevealData {
            from,
            target,
            changed_at,
            conceal_from,
            conceal_target,
            conceal_changed_at,
            ..
        } = &mut *s;
        let reveal = step(from, target, changed_at, if active { 1. } else { 0. });
        let conceal = step(
            conceal_from,
            conceal_target,
            conceal_changed_at,
            if conceal_hidden { 0. } else { 1. },
        );
        s.animating = animating;
        let values = (reveal, conceal);
        f.values.set(Some(values));
        values
    }

    /// Takes the container's options for this frame.
    fn take_options(&self, options: ContainerRevealOptions) {
        self.frame.options.set(Some(options));
        self.data.borrow_mut().options = options;
    }

    /// Asks for the next frame, at paint, while the reveal moves (content built after the
    /// container decides that).
    fn frame_probe(&self) -> impl gpui::IntoElement {
        let data = self.data.clone();
        canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                if data.borrow().animating {
                    window.request_animation_frame();
                }
            },
        )
        .absolute()
        .size_0()
    }

    /// The pointer resting on the container.
    fn hover_listener(&self) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let data = self.data.clone();
        move |hovered, window, cx| {
            let now = cx.background_executor().now();
            data.borrow_mut().hovered_since = hovered.then_some(now);
            window.refresh();
        }
    }

    /// Upstream `getContainerProps`: the container, which notices the pointer resting
    /// on it and focus inside it, with `options` (its forced state and hover delay).
    #[must_use]
    pub fn container(&self, options: ContainerRevealOptions) -> Stateful<Div> {
        let el = div().id(ElementId::Name(
            format!("{}-reveal-container", self.id).into(),
        ));
        if !self.enabled {
            return el;
        }
        self.take_options(options);
        let el = if self.external_focus {
            el
        } else {
            el.track_focus(&self.focus)
        };
        el.on_hover(self.hover_listener()).child(self.frame_probe())
    }

    /// Upstream `getContainerProps` spread onto an element made elsewhere (a table row,
    /// which a row hook receives and the Table fills with its cells afterwards). The
    /// pointer is noticed on a box laid over the element, which leaves the element's own
    /// hover listener free (GPUI takes one per element); an element that tracks its own
    /// focus gives its handle through [`Self::with_focus`] first.
    #[must_use]
    pub fn apply(&self, el: Stateful<Div>, options: ContainerRevealOptions) -> Stateful<Div> {
        if !self.enabled {
            return el;
        }
        self.take_options(options);
        let el = if self.external_focus {
            el
        } else {
            el.track_focus(&self.focus)
        };
        el.relative()
            .child(
                div()
                    .id(ElementId::Name(format!("{}-reveal-hover", self.id).into()))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .on_hover(self.hover_listener()),
            )
            .child(self.frame_probe())
    }

    /// Upstream `getContentRevealProps`: content that shows with the container's
    /// reveal. Hidden content leaves the layout unless `layout_preserved`, and never
    /// takes the pointer.
    #[must_use]
    pub fn content(&self, options: ContentRevealOptions) -> Div {
        let el = div();
        if !self.enabled {
            return el;
        }
        let (reveal, conceal) = self.values();
        let opacity = match options.force_visibility {
            Some(RevealVisibility::Shown) => 1.,
            Some(RevealVisibility::Hidden) => 0.,
            None if options.inverted => conceal,
            None => reveal,
        };
        let mut el = el.opacity(opacity);
        if opacity > 0. {
            return el;
        }
        el.style().visibility = Some(Visibility::Hidden);
        if options.layout_preserved {
            el
        } else {
            el.absolute()
        }
    }

    /// Whether the content is fully shown this frame.
    pub fn is_revealed(&self) -> bool {
        !self.enabled || self.values().0 >= 1.
    }
}
