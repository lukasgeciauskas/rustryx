//! The Details page, in a lazy part of its own (`rustryx new --split`).
//!
//! A release browser build (`rustryx web build --release`, with `"split": true` in
//! `web/app.json`) turns on the app's `split` feature and runs the splitter: what only
//! [`page`] reaches leaves the main module for `<app>.details.wasm`, fetched the first time
//! the page opens. Until it is in, the page shows a spinner; the app draws again when it is.
//! Natively, and in a build without the split, the page is a plain call.
//!
//! A part holds what only its page reaches. This page draws components the home screen
//! reaches too (Text's inline flow reaches Link), so its part is little more than the page
//! function, a few hundred bytes; a real page's own code and the components only it uses are
//! tens of kilobytes. What the app builds when it starts must not reach the page's code, or
//! that code stays in the main module. More parts: one `lazy_loader!` each.

use rustryx::components::layout::{SpacingStep, Stack, StackAlign};
use rustryx::components::link::Link;
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor};
use rustryx::gpui::{AnyElement, Context, IntoElement as _, ParentElement as _};

/// The page itself: the code its part holds.
fn page() -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S2)
        .h_align(StackAlign::Center)
        .child(Heading::new(HeadingLevel::H2, "Details"))
        .child(
            Text::new("In a split browser build, this page came in a part of its own.")
                .color(TextColor::Secondary),
        )
        // What only this page uses (here the link) is in its part, not the main module.
        .child(
            Link::new("rustryx-guides", "Rustryx's guides")
                .href("https://github.com/lukasgeciauskas/rustryx#readme")
                .external(true),
        )
        .into_any_element()
}

/// Draws the page: at once natively and without the split; in a split build once its part is
/// in, else a spinner while it downloads (started the first time) and `V` drawn again when it
/// arrives.
pub fn draw<V: 'static>(cx: &mut Context<V>) -> AnyElement {
    #[cfg(feature = "split")]
    {
        use std::sync::atomic::{AtomicBool, Ordering};

        use rustryx::components::status::Spinner;

        static REQUESTED: AtomicBool = AtomicBool::new(false);
        let mut element = None;
        if part::DETAILS.call(&raw mut element).is_ok()
            && let Some(element) = element
        {
            return element;
        }
        if !REQUESTED.swap(true, Ordering::Relaxed) {
            cx.spawn(async move |view, cx| {
                // True once the part is in; the loader fetches it again while the network
                // fails.
                part::DETAILS.load().await;
                view.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        Spinner::new("details-loading")
            .label("Loading Details…")
            .into_any_element()
    }
    #[cfg(not(feature = "split"))]
    {
        let _ = cx;
        page()
    }
}

/// The split point. The name in `extern "…"` names the part's module.
#[cfg(feature = "split")]
mod part {
    use rustryx::gpui::AnyElement;
    use wasm_split::LazyLoader;

    pub(super) static DETAILS: LazyLoader<*mut Option<AnyElement>, ()> =
        wasm_split::lazy_loader!(extern "details" fn details_part(out: *mut Option<AnyElement>));

    /// A loader's function takes one argument and can name no lifetimes: `draw` passes a
    /// pointer to its own `Option`, which the page fills.
    fn details_part(out: *mut Option<AnyElement>) {
        // SAFETY: only `draw` calls the loader, with a pointer to its live local.
        unsafe { *out = Some(super::page()) };
    }
}
