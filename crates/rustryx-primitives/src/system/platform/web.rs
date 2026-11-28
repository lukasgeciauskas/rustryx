//! The web: the browser's own `prefers-reduced-motion`, `prefers-contrast`,
//! `forced-colors` and `prefers-reduced-transparency` through `matchMedia`, each list's `change` event scheduling a
//! reading, and the forced palette from a probe element's computed colors.

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlElement, MediaQueryList};

use super::super::parse::css_color;
use super::super::{ContrastPreference, SystemColor, SystemColors, SystemSettings};

/// The media query lists, parsed once; their `matches` stays live.
struct Queries {
    reduce: MediaQueryList,
    more: MediaQueryList,
    less: MediaQueryList,
    custom: MediaQueryList,
    forced: MediaQueryList,
    /// A forced palette changes with the scheme (a dark contrast theme for a light one).
    dark: MediaQueryList,
    transparency: MediaQueryList,
}

impl Queries {
    fn new() -> Option<Self> {
        let window = web_sys::window()?;
        let list = |query: &str| window.match_media(query).ok().flatten();
        Some(Queries {
            reduce: list("(prefers-reduced-motion: reduce)")?,
            more: list("(prefers-contrast: more)")?,
            less: list("(prefers-contrast: less)")?,
            custom: list("(prefers-contrast: custom)")?,
            forced: list("(forced-colors: active)")?,
            dark: list("(prefers-color-scheme: dark)")?,
            transparency: list("(prefers-reduced-transparency: reduce)")?,
        })
    }

    fn all(&self) -> [&MediaQueryList; 7] {
        [
            &self.reduce,
            &self.more,
            &self.less,
            &self.custom,
            &self.forced,
            &self.dark,
            &self.transparency,
        ]
    }
}

thread_local! {
    static QUERIES: Option<Queries> = Queries::new();
}

/// The settings now.
pub(in crate::system) fn read() -> Option<SystemSettings> {
    QUERIES.with(|queries| {
        let queries = queries.as_ref()?;
        let contrast = if queries.more.matches() {
            ContrastPreference::More
        } else if queries.less.matches() {
            ContrastPreference::Less
        } else if queries.custom.matches() {
            ContrastPreference::Custom
        } else {
            ContrastPreference::NoPreference
        };
        Some(SystemSettings {
            reduced_motion: queries.reduce.matches(),
            contrast,
            forced_colors: queries
                .forced
                .matches()
                .then(|| forced_palette(queries.dark.matches())),
            reduced_transparency: queries.transparency.matches(),
        })
    })
}

/// The browser's forced palette: each system color as a probe element that opts out of
/// forcing (`forced-color-adjust: none`) computes it. A color the browser does not
/// know, or cannot report, keeps the Windows contrast theme's of the same scheme.
fn forced_palette(dark: bool) -> SystemColors {
    let mut colors = if dark {
        SystemColors::night_sky()
    } else {
        SystemColors::desert()
    };
    let Some(window) = web_sys::window() else {
        return colors;
    };
    let Some(document) = window.document() else {
        return colors;
    };
    let Some(body) = document.body() else {
        return colors;
    };
    let Some(probe) = document
        .create_element("span")
        .ok()
        .and_then(|element| element.dyn_into::<HtmlElement>().ok())
    else {
        return colors;
    };
    let style = probe.style();
    let _ = style.set_property("display", "none");
    let _ = style.set_property("forced-color-adjust", "none");
    if body.append_child(&probe).is_err() {
        return colors;
    }
    // A keyword the browser does not know leaves the color as it was: start each from a
    // color no system color is, and keep the fallback when it stays.
    const SENTINEL: &str = "rgb(1, 2, 3)";
    for color in SystemColor::ALL {
        let _ = style.set_property("color", SENTINEL);
        let _ = style.set_property("color", color.css_name());
        let computed = window
            .get_computed_style(&probe)
            .ok()
            .flatten()
            .and_then(|computed| computed.get_property_value("color").ok());
        if let Some(value) = computed
            && value.trim() != SENTINEL
            && let Some(parsed) = css_color(&value)
        {
            colors.set(color, parsed);
        }
    }
    probe.remove();
    colors
}

/// Listens for each media query list's `change`.
pub(in crate::system) fn watch() {
    QUERIES.with(|queries| {
        let Some(queries) = queries.as_ref() else {
            return;
        };
        for list in queries.all() {
            let listener = Closure::<dyn FnMut()>::new(super::super::wake);
            let _ =
                list.add_event_listener_with_callback("change", listener.as_ref().unchecked_ref());
            // The lists live as long as the page; so do their listeners.
            listener.forget();
        }
    });
}
