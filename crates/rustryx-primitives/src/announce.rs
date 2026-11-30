//! Screen reader announcements, upstream `useAnnounce`.
//!
//! Upstream writes messages into two visually hidden ARIA live regions on
//! `document.body`. Here [`announcer`] draws the two regions as AccessKit
//! nodes (a polite `status` and an assertive `alert`, live and atomic);
//! render it once at the root of each window. [`announce`] writes to them:
//!
//! - Messages written in the same frame are read together, in order; an
//!   identical repeat is kept once.
//! - The text clears 2 s later, so stale status text leaves the tree.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

use accesskit::{Live, Role};
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, ParentElement as _, Pixels, SharedString, Style, Styled as _, Window,
    WindowId, canvas, div,
};

/// How urgently a message is read, upstream `AnnouncePoliteness`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Politeness {
    /// When the screen reader is idle. The default.
    #[default]
    Polite,
    /// Interrupts the current speech. For errors and time-critical alerts.
    Assertive,
}

/// How long a message stays in the tree, upstream `CLEAR_DELAY_MS`.
const CLEAR_DELAY: Duration = Duration::from_millis(2000);

#[derive(Default)]
struct Region {
    text: SharedString,
    /// Messages of the frame being built, joined into `text`, each with the key of the
    /// announcer that replaces its own earlier message (`hasReplace`), if any.
    pending: Vec<(Option<SharedString>, SharedString)>,
    generation: u64,
}

#[derive(Default)]
struct Channel {
    polite: Region,
    assertive: Region,
    /// The window's live regions have painted a frame: the page has loaded.
    loaded: bool,
}

impl Channel {
    fn region(&mut self, politeness: Politeness) -> &mut Region {
        match politeness {
            Politeness::Polite => &mut self.polite,
            Politeness::Assertive => &mut self.assertive,
        }
    }
}

#[derive(Default)]
struct Channels(HashMap<WindowId, Rc<RefCell<Channel>>>);

impl Global for Channels {}

fn channel(window: &Window, cx: &mut App) -> Rc<RefCell<Channel>> {
    cx.default_global::<Channels>()
        .0
        .entry(window.window_handle().window_id())
        .or_default()
        .clone()
}

/// Reads `message` to screen reader users, upstream `announce(message,
/// {politeness})`. Needs an [`announcer`] in the window.
pub fn announce(
    message: impl Into<SharedString>,
    politeness: Politeness,
    window: &mut Window,
    cx: &mut App,
) {
    write(None, message.into(), politeness, window, cx);
}

/// Like [`announce`], for an announcer made with upstream's `hasReplace`: a message
/// replaces the one the same `key` wrote earlier that has not been read yet, so a burst
/// of changes speaks only the latest state (AST-086 FR9).
pub fn announce_replacing(
    key: impl Into<SharedString>,
    message: impl Into<SharedString>,
    politeness: Politeness,
    window: &mut Window,
    cx: &mut App,
) {
    write(Some(key.into()), message.into(), politeness, window, cx);
}

fn write(
    key: Option<SharedString>,
    message: SharedString,
    politeness: Politeness,
    window: &mut Window,
    cx: &mut App,
) {
    if message.trim().is_empty() {
        return;
    }
    let channel = channel(window, cx);
    let weak = Rc::downgrade(&channel);
    let generation = {
        let mut channel = channel.borrow_mut();
        let region = channel.region(politeness);
        if key.is_some() {
            region.pending.retain(|(k, _)| *k != key);
        }
        if !region.pending.iter().any(|(_, m)| *m == message) {
            region.pending.push((key, message));
        }
        region.text = region
            .pending
            .iter()
            .map(|(_, m)| m.as_ref())
            .collect::<Vec<_>>()
            .join(" ")
            .into();
        region.generation += 1;
        region.generation
    };
    window.refresh();

    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(CLEAR_DELAY).await;
            let Some(channel) = weak.upgrade() else {
                return;
            };
            let cleared = {
                let mut channel = channel.borrow_mut();
                let region = channel.region(politeness);
                if region.generation == generation {
                    region.text = SharedString::default();
                    region.pending.clear();
                    true
                } else {
                    false
                }
            };
            if cleared {
                cx.update(|window, _| window.refresh()).ok();
            }
        })
        .detach();
}

/// Marks a subtree as a live container: an element that delivers what is added inside
/// it to screen reader users itself (upstream's live containers, an ancestor with role
/// `log`, `status` or `alert`, or `aria-live`), so a component inside one leaves its
/// own announcement to it instead of saying the same words again. Provided with
/// [`provide_live_container`]; a layer opened from inside one (a popover, a dialog) is
/// outside it, as a portal is upstream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiveContainer;

/// Marks `child` and its descendants in this layer as inside a [`LiveContainer`]. A
/// container with a live role renders its content through this.
#[must_use]
#[track_caller]
pub fn provide_live_container(child: impl IntoElement, cx: &App) -> impl IntoElement {
    crate::context::provide_in_layer(LiveContainer, child, cx)
}

/// Whether the element rendering now sits inside a [`LiveContainer`] of its layer
/// (upstream's `closest(LIVE_CONTAINER_SELECTOR) != null`).
pub fn in_live_container(cx: &App) -> bool {
    crate::context::use_layer_context::<LiveContainer>(cx).is_some()
}

/// Whether the window had drawn its live regions before the frame being built, upstream's
/// "after the page loaded" (AST-086 FR2): a message present in the window's first frame is
/// not announced, one that appears later is.
pub fn page_loaded(window: &Window, cx: &mut App) -> bool {
    channel(window, cx).borrow().loaded
}

/// Announces the text an element rendered, upstream `useAnnounceRenderedText`: content a
/// caller gives as an element (a picker's empty message, a selection count) is read as it
/// renders, through the polite live region or the owner's announcer.
///
/// The target is the element named with `aria_id`; its text comes from the frame that
/// painted it (fork patch R41's `Window::text_content_by_aria_id`, the DOM's `innerText`),
/// so text a child component generates is read too, block boxes apart and whitespace
/// collapsed as upstream's `renderedText` reads it. Parts marked `aria_hidden` are read as
/// well: GPUI's text content keeps them, as `innerText` does, where upstream leaves them out.
///
/// Render [`Self::probe`] each frame inside the target (or anywhere that paints while the
/// target does): with `shown` false it re-arms and draws nothing.
#[must_use = "an announcement does nothing until its probe is rendered"]
pub struct AnnounceRenderedText {
    key: ElementId,
    target: SharedString,
    shown: bool,
    occasion: SharedString,
    skip_first_render: bool,
    politeness: Politeness,
    replace_key: Option<SharedString>,
    fallback_text: Option<SharedString>,
    once_per_occasion: bool,
}

/// What [`AnnounceRenderedText`] remembers between frames.
struct RenderedTextState {
    /// The occasion and text last spoken, or `None` once the target hid (re-armed).
    spoken: Option<String>,
    announced_occasion: Option<SharedString>,
    first_run: bool,
    /// The owner rendered in the window's first frame: part of the page the person
    /// arrived at.
    rendered_with_page: bool,
}

impl AnnounceRenderedText {
    /// Announces the text of the element whose `aria_id` is `target` while `shown`,
    /// keeping its state under `key`.
    pub fn new(key: impl Into<ElementId>, target: impl Into<SharedString>, shown: bool) -> Self {
        AnnounceRenderedText {
            key: key.into(),
            target: target.into(),
            shown,
            occasion: SharedString::default(),
            skip_first_render: false,
            politeness: Politeness::Polite,
            replace_key: None,
            fallback_text: None,
            once_per_occasion: false,
        }
    }

    /// Upstream's `occasion`: a new reason to speak the same words again (for a search
    /// that matches nothing, the query).
    pub fn occasion(mut self, occasion: impl Into<SharedString>) -> Self {
        self.occasion = occasion.into();
        self
    }

    /// Upstream `skipFirstRender`: text present as the window first draws is silent, and
    /// so is text inside a live container, which speaks its own content.
    pub fn skip_first_render(mut self, skip: bool) -> Self {
        self.skip_first_render = skip;
        self
    }

    /// Upstream `politeness` (polite by default).
    pub fn politeness(mut self, politeness: Politeness) -> Self {
        self.politeness = politeness;
        self
    }

    /// Upstream `announce` given an owner's `hasReplace` announcer: the text replaces
    /// what the same `key` wrote and has not been read yet ([`announce_replacing`]).
    pub fn replacing(mut self, key: impl Into<SharedString>) -> Self {
        self.replace_key = Some(key.into());
        self
    }

    /// Upstream `fallbackText`: said when the target renders no text.
    pub fn fallback_text(mut self, text: impl Into<SharedString>) -> Self {
        self.fallback_text = Some(text.into());
        self
    }

    /// Upstream `isOncePerOccasion`: text that changes later under the same occasion
    /// stays silent.
    pub fn once_per_occasion(mut self, once: bool) -> Self {
        self.once_per_occasion = once;
        self
    }

    /// The probe: render it each frame. While shown it reads the target's text once the
    /// frame has painted and speaks it when it is new; hidden, it re-arms.
    #[track_caller]
    pub fn probe(self, window: &mut Window, cx: &mut App) -> AnyElement {
        let state = window.use_keyed_state(self.key.clone(), cx, |window, cx| RenderedTextState {
            spoken: None,
            announced_occasion: None,
            first_run: true,
            rendered_with_page: !page_loaded(window, cx),
        });
        if !self.shown {
            state.update(cx, |s, _| {
                s.first_run = false;
                s.spoken = None;
            });
            return gpui::Empty.into_any_element();
        }
        // A live container speaks its own content.
        if self.skip_first_render && in_live_container(cx) {
            state.update(cx, |s, _| s.first_run = false);
            return gpui::Empty.into_any_element();
        }
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                // After the frame: the target's text is in the frame just painted.
                window.defer(cx, move |window, cx| self.speak(&state, window, cx));
            },
        )
        .absolute()
        .size_0()
        .into_any_element()
    }

    fn speak(self, state: &gpui::Entity<RenderedTextState>, window: &mut Window, cx: &mut App) {
        let first_run = state.update(cx, |s, _| std::mem::replace(&mut s.first_run, false));
        let Some(text) = window.text_content_by_aria_id(&self.target) else {
            return;
        };
        let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty()
            && let Some(fallback) = &self.fallback_text
        {
            text = fallback.to_string();
        }
        if text.is_empty() {
            // Nothing readable on screen either.
            return;
        }
        let spoken = format!("{}\u{0}{text}", self.occasion);
        let (repeat, rendered_with_page, announced_occasion) = {
            let s = state.read(cx);
            (
                s.spoken.as_deref() == Some(spoken.as_str()),
                s.rendered_with_page,
                s.announced_occasion.clone(),
            )
        };
        if repeat {
            return;
        }
        state.update(cx, |s, _| s.spoken = Some(spoken));
        if self.once_per_occasion && announced_occasion.as_ref() == Some(&self.occasion) {
            return;
        }
        let occasion = self.occasion.clone();
        state.update(cx, |s, _| s.announced_occasion = Some(occasion));
        let page_load = (first_run && rendered_with_page) || !page_loaded(window, cx);
        if self.skip_first_render && page_load {
            // Part of the page the person arrived at: remembered, not said.
            return;
        }
        match self.replace_key {
            Some(key) => announce_replacing(key, text, self.politeness, window, cx),
            None => announce(text, self.politeness, window, cx),
        }
    }
}

/// The text a live region holds now, for tests.
pub fn announcement(politeness: Politeness, window: &Window, cx: &mut App) -> SharedString {
    channel(window, cx)
        .borrow_mut()
        .region(politeness)
        .text
        .clone()
}

/// The two live regions of a window. Render it once, at the root.
#[must_use]
#[track_caller]
pub fn announcer() -> impl IntoElement {
    div()
        .absolute()
        .size_0()
        .overflow_hidden()
        .child(LiveRegion {
            politeness: Politeness::Polite,
            text: SharedString::default(),
            source: Location::caller(),
        })
        .child(LiveRegion {
            politeness: Politeness::Assertive,
            text: SharedString::default(),
            source: Location::caller(),
        })
}

/// One live region: an empty box with an accessibility node.
struct LiveRegion {
    politeness: Politeness,
    text: SharedString,
    source: &'static Location<'static>,
}

impl Element for LiveRegion {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Name(match self.politeness {
            Politeness::Polite => "astryx-live-region-polite".into(),
            Politeness::Assertive => "astryx-live-region-assertive".into(),
        }))
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        Some(self.source)
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // Drawing the region exposes the messages written since the last
        // frame; messages after it replace them.
        let channel = channel(window, cx);
        let mut channel = channel.borrow_mut();
        let region = channel.region(self.politeness);
        self.text = region.text.clone();
        region.pending.clear();
        drop(channel);
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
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
        if self.politeness == Politeness::Polite {
            channel(window, cx).borrow_mut().loaded = true;
        }
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(match self.politeness {
            Politeness::Polite => Role::Status,
            Politeness::Assertive => Role::Alert,
        })
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        node.set_live(match self.politeness {
            Politeness::Polite => Live::Polite,
            Politeness::Assertive => Live::Assertive,
        });
        node.set_live_atomic();
        if !self.text.is_empty() {
            node.set_label(self.text.to_string());
        }
    }
}
