//! DomHost and Turnstile: Rustryx extensions (Astryx runs in a browser, where every element
//! is already DOM; GPUI draws on a canvas) that show a real DOM element at an element's box
//! on the web, through fork patch R46.
//!
//! - [`DomHost`]: a box in the layout where the DOM element an app registered under its name
//!   ([`register`] on the web) shows over the canvas, moved and clipped with the box, cut
//!   away wherever a later layer paints over it (a popover, a dialog's backdrop), in the
//!   focus order and under the box's node in the accessibility tree. Natively it draws its
//!   [`fallback`](DomHost::fallback), or nothing.
//! - [`Turnstile`]: Cloudflare Turnstile's bot check in a DomHost: the page loads
//!   `challenges.cloudflare.com`'s `api.js` once, renders the widget into the hosted
//!   element, hands the token to `on_token` and renders a new widget when the theme, the size
//!   or the reset key changes. Natively it renders nothing, and the app takes another path
//!   (a desktop app's sign-in proves the device instead).

mod turnstile;
#[cfg(target_family = "wasm")]
mod web;

pub mod examples;
#[cfg(test)]
mod tests;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*,
};

#[cfg(target_family = "wasm")]
pub use gpui_web::dom_host::{register, registered, unregister};
pub use turnstile::{
    TURNSTILE_TEST_SITE_KEY, Turnstile, TurnstileAppearance, TurnstileEvent, TurnstileSize,
    TurnstileTheme,
};

use crate::doc::{ComponentDoc, PropMapping, RustApi};

/// A box that shows a real DOM element on the web (fork patch R46), a Rustryx extension.
///
/// On the web the element registered under the box's `name` ([`register`], before it loads
/// anything: moving an iframe reloads it) shows at the box's bounds over the canvas: moved
/// and clipped with it by its scrolling ancestors, cut away wherever the frame paints over
/// the box after it (a popover, a dialog's backdrop), kept in the page but hidden while the
/// box isn't drawn. It joins the focus order (Tab reaches it, and Tab and Shift-Tab in it go
/// back to GPUI) unless [`focusable`](Self::focusable) is off, and the accessibility tree
/// under the box's node, which [`label`](Self::label) names. Style the box as any `div`:
/// it takes no children.
///
/// Where the platform shows no DOM elements (natively; check [`DomHost::is_supported`]) it
/// draws its [`fallback`](Self::fallback), or nothing at all.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct DomHost {
    name: SharedString,
    label: Option<SharedString>,
    focusable: bool,
    fallback: Option<AnyElement>,
    style: StyleRefinement,
}

impl DomHost {
    /// A host for the DOM element registered under `name`, which also identifies the box.
    pub fn new(name: impl Into<SharedString>) -> Self {
        DomHost {
            name: name.into(),
            label: None,
            focusable: true,
            fallback: None,
            style: StyleRefinement::default(),
        }
    }

    /// Whether DOM elements show here: on the web, not natively
    /// ([`rustryx_primitives::dom_overlays_supported`]).
    pub fn is_supported(window: &Window, cx: &App) -> bool {
        rustryx_primitives::dom_overlays_supported(window, cx)
    }

    /// The accessible name of the box's node (a group then), which the DOM element joins.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Whether the DOM element takes part in the focus order (on unless turned off): Tab
    /// focuses it, and its own focus (a click in it) focuses the box.
    pub fn focusable(mut self, focusable: bool) -> Self {
        self.focusable = focusable;
        self
    }

    /// What draws where DOM elements don't show (natively): another path to the same end.
    pub fn fallback(mut self, fallback: impl IntoElement) -> Self {
        self.fallback = Some(fallback.into_any_element());
        self
    }

    /// The element id of the host's box.
    fn id(&self) -> ElementId {
        ElementId::Name(self.name.clone())
    }
}

impl Styled for DomHost {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for DomHost {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !DomHost::is_supported(window, cx) {
            return match self.fallback {
                Some(fallback) => fallback,
                None => div().into_any_element(),
            };
        }
        let mut host = gpui::dom_host(self.name.clone());
        if self.focusable {
            let focus = rustryx_primitives::control_focus(&self.id(), window, cx);
            host = host.track_focus(&focus);
        }
        if let Some(label) = self.label {
            // A generic container takes no name in ARIA: a named host is a group.
            host = host.role(gpui::Role::Group).aria_label(label);
        }
        host.style().refine(&self.style);
        host.into_any_element()
    }
}

// ----------------------------------------------------------------------------
// Docs

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `DomHost`, a Rustryx extension: its props and its example.
pub const DOM_HOST_DOC: ComponentDoc = ComponentDoc {
    name: "DomHost",
    rust_type: "rustryx::components::dom_host::DomHost",
    props: &[
        p("name", RustApi::Argument("name")),
        p("label", RustApi::Method("label")),
        p("isFocusable", RustApi::Method("focusable")),
        p("fallback", RustApi::Method("fallback")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};

/// The docs entry of `Turnstile`, a Rustryx extension: its props and its example.
pub const TURNSTILE_DOC: ComponentDoc = ComponentDoc {
    name: "Turnstile",
    rust_type: "rustryx::components::dom_host::Turnstile",
    props: &[
        p("siteKey", RustApi::Argument("site_key")),
        p("onToken", RustApi::Method("on_token")),
        p("onError", RustApi::Method("on_error")),
        p("theme", RustApi::Method("theme")),
        p("size", RustApi::Method("size")),
        p("appearance", RustApi::Method("appearance")),
        p("action", RustApi::Method("action")),
        p("cData", RustApi::Method("c_data")),
        p("language", RustApi::Method("language")),
        p("resetKey", RustApi::Method("reset_key")),
        p("label", RustApi::Method("label")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};
