//! Start switches for testing the example on real devices (`docs/LAM_ASM.md`, "What needs a
//! real machine"). `main.rs` reads them: `?turnstile=<site key>` and `?vapid=<public key>`
//! in a browser, `LAM_ASM_TURNSTILE` and `LAM_ASM_VAPID` natively, where neither changes what
//! the desktop app shows.
//!
//! - **Turnstile:** the sign-in's bot check takes a real widget's site key (Cloudflare's
//!   dashboard) in place of Cloudflare's test key, which always passes.
//! - **Web Push:** Settings, Display offers a test under Notifications, on the web: it
//!   subscribes this browser with the VAPID public key (`rustryx::primitives::web_push`) and
//!   shows the subscription to send pushes to.

use gpui::{App, Global, SharedString};
use rustryx::components::dom_host::TURNSTILE_TEST_SITE_KEY;

/// What the switches gave.
#[derive(Default)]
struct Switches {
    turnstile_site_key: Option<SharedString>,
    vapid_public_key: Option<SharedString>,
}

impl Global for Switches {}

/// A key as an address or a variable gives it: trimmed, printable ASCII without spaces,
/// at most 256 characters; `None` for anything else.
fn key(text: &str) -> Option<SharedString> {
    let text = text.trim();
    (!text.is_empty() && text.len() <= 256 && text.chars().all(|c| c.is_ascii_graphic()))
        .then(|| SharedString::from(text.to_string()))
}

/// A Turnstile site key, as the switch gives it. Turnstile itself says when a key is not
/// one of the site's (in its widget, on the page).
pub fn parse_site_key(text: &str) -> Option<SharedString> {
    key(text)
}

/// A VAPID public key, as the switch gives it. Whether it is a P-256 key is checked when
/// the test subscribes (`web_push::decode_vapid_key`), which says so on the page.
/// A space is put back as the `+` an address turns into one (standard base64).
pub fn parse_vapid_key(text: &str) -> Option<SharedString> {
    key(&text.trim().replace(' ', "+"))
}

/// The sign-in's bot check uses `site_key` in place of Cloudflare's test key. False, and
/// nothing changes, when it is no key.
pub fn use_turnstile_site_key(site_key: &str, cx: &mut App) -> bool {
    let Some(site_key) = parse_site_key(site_key) else {
        return false;
    };
    cx.default_global::<Switches>().turnstile_site_key = Some(site_key);
    true
}

/// Settings offers a Web Push test with this VAPID public key (on the web). False, and
/// nothing changes, when it is no key.
pub fn offer_push_test(vapid_public_key: &str, cx: &mut App) -> bool {
    let Some(vapid_public_key) = parse_vapid_key(vapid_public_key) else {
        return false;
    };
    cx.default_global::<Switches>().vapid_public_key = Some(vapid_public_key);
    true
}

/// The bot check's site key: the switch's, else Cloudflare's test key.
pub fn turnstile_site_key(cx: &App) -> SharedString {
    cx.try_global::<Switches>()
        .and_then(|switches| switches.turnstile_site_key.clone())
        .unwrap_or_else(|| TURNSTILE_TEST_SITE_KEY.into())
}

/// The Web Push test's VAPID public key, when the switch gave one.
pub fn vapid_public_key(cx: &App) -> Option<SharedString> {
    cx.try_global::<Switches>()
        .and_then(|switches| switches.vapid_public_key.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_trimmed_and_checked() {
        assert_eq!(
            parse_site_key(" 0x4AAAAAAABkMYinukE8nzY ").as_deref(),
            Some("0x4AAAAAAABkMYinukE8nzY")
        );
        for bad in ["", "   ", "two words\tkey", "kéy", &"x".repeat(257)] {
            assert_eq!(parse_site_key(bad), None, "{bad:?}");
        }
        // A standard base64 key's `+` arrives from an address as a space.
        assert_eq!(parse_vapid_key("BEl6 2iU").as_deref(), Some("BEl6+2iU"));
    }

    #[gpui::test]
    fn the_switches_replace_the_defaults(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            assert_eq!(turnstile_site_key(cx).as_ref(), TURNSTILE_TEST_SITE_KEY);
            assert_eq!(vapid_public_key(cx), None);
            assert!(!use_turnstile_site_key("  ", cx));
            assert!(!offer_push_test("", cx));
            assert_eq!(turnstile_site_key(cx).as_ref(), TURNSTILE_TEST_SITE_KEY);

            assert!(use_turnstile_site_key("1x00000000000000000000BB", cx));
            assert!(offer_push_test("BAbc", cx));
            assert_eq!(turnstile_site_key(cx).as_ref(), "1x00000000000000000000BB");
            assert_eq!(vapid_public_key(cx).as_deref(), Some("BAbc"));
        });
    }
}
