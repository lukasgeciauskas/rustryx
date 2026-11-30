//! DomHost and Turnstile examples: the gallery's DOM hosts and the doc example of both.
//! They are Rustryx extensions: Astryx runs in a browser, where every element is DOM.

use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, Window, px};

use crate::dom_host::{DomHost, TURNSTILE_TEST_SITE_KEY, Turnstile, TurnstileSize};
use crate::layout::{SpacingStep, Stack};
use crate::text::{Text, TextType};

/// The name the browser's color input is registered under.
const COLOR_INPUT: &str = "gallery-color-input";

/// Registers the browser's own color input as a DOM host, once (the web only).
#[cfg(target_family = "wasm")]
fn register_color_input() {
    if crate::dom_host::registered(COLOR_INPUT).is_some() {
        return;
    }
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    if let Ok(input) = document.create_element("input") {
        input.set_attribute("type", "color").ok();
        input.set_attribute("value", "#22d3ee").ok();
        input.set_attribute("aria-label", "Highlight color").ok();
        input
            .set_attribute(
                "style",
                "width:100%;height:100%;border:0;padding:0;background:transparent;cursor:pointer",
            )
            .ok();
        crate::dom_host::register(COLOR_INPUT, &input);
    }
}

/// Builds the gallery's DOM hosts, which are also DomHost's and Turnstile's doc example.
#[must_use]
pub fn examples(window: &mut Window, cx: &mut App) -> AnyElement {
    #[cfg(target_family = "wasm")]
    register_color_input();
    let token = window.use_keyed_state("turnstile-token", cx, |_, _| None::<SharedString>);
    let label = |text: &'static str| Text::new(text).text_type(TextType::Supporting);
    let shown = token.read(cx).clone();
    let web = DomHost::is_supported(window, cx);
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(label(
            "DomHost (a Rustryx extension): the browser's own color input, hosted at a box",
        ))
        .child(
            DomHost::new(COLOR_INPUT)
                .label("Highlight color")
                .w(px(64.))
                .h(px(32.))
                .fallback(
                    Text::new("DOM elements show in the browser build only.")
                        .text_type(TextType::Supporting),
                ),
        )
        .child(label(
            "Turnstile (a Rustryx extension): Cloudflare's bot check, with the test key that always passes",
        ))
        .child(
            Turnstile::new("gallery-turnstile", TURNSTILE_TEST_SITE_KEY)
                .size(TurnstileSize::Normal)
                .action("gallery")
                .on_token(move |next, window, cx| {
                    token.update(cx, |t, _| *t = next);
                    window.refresh();
                }),
        )
        .child(Text::new(match (web, shown) {
            (false, _) => SharedString::from(
                "Natively Turnstile renders nothing: a desktop sign-in proves the device instead.",
            ),
            (true, None) => "Waiting for the challenge…".into(),
            (true, Some(token)) => format!(
                "Passed: a token of {} characters for the server to check",
                token.len()
            )
            .into(),
        }))
        .into_any_element()
}
