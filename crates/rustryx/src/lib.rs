//! Rustryx: Meta's Astryx design system for GPUI.
//!
//! This facade re-exports every Rustryx crate. Most apps depend on this crate
//! only:
//!
//! ```no_run
//! # // A stand-in with the real crate's signature: `gpui_platform` is a dependency of
//! # // your binary, not of this library.
//! # mod gpui_platform { pub fn application() -> gpui::Application { unreachable!() } }
//! gpui_platform::application()
//!     .with_assets(rustryx::Assets::new())
//!     .run(|cx| {
//!         rustryx::init(cx);
//!         rustryx::theme::set_theme(rustryx::themes::neutral::theme(), cx);
//!         // open windows…
//!     });
//! ```

#![deny(missing_docs)]

#[cfg(feature = "charts")]
pub use rustryx_charts as charts;
pub use rustryx_components as components;
pub use rustryx_effects as effects;
/// Headless runs for agents and tests: no window, the platform's renderer on a virtual
/// clock, scripted input, pictures and element trees (`rustryx docs headless`).
#[cfg(all(feature = "headless", not(target_family = "wasm")))]
pub use rustryx_headless as headless;
pub use rustryx_i18n as i18n;
pub use rustryx_icons as icons;
#[cfg(feature = "lab")]
pub use rustryx_lab as lab;
pub use rustryx_markdown as markdown;
pub use rustryx_primitives as primitives;
/// Regular expressions in JavaScript's syntax: Markdown's text transforms and plugins take
/// them (fancy-regex natively, the browser's own `RegExp` on the web).
pub use rustryx_regex as regex;
#[cfg(feature = "richtext")]
pub use rustryx_richtext as richtext;
pub use rustryx_syntax as syntax;
pub use rustryx_theme as theme;
#[cfg(any(
    feature = "theme-butter",
    feature = "theme-chocolate",
    feature = "theme-gothic",
    feature = "theme-matcha",
    feature = "theme-neutral",
    feature = "theme-stone",
    feature = "theme-y2k"
))]
pub use rustryx_themes as themes;

/// The asset source that serves Astryx's icons. Pass it to
/// `Application::with_assets`, or wrap the app's own source with
/// [`Assets::with_fallback`].
pub type Assets<A = ()> = rustryx_icons::IconAssets<A>;

/// Sets up Rustryx: core's default theme in system mode, the system's accessibility
/// settings (Reduce Motion, the contrast preference, forced colors and reduced
/// transparency, read now and followed as they change:
/// [`rustryx_primitives::system`]), Tab/Shift+Tab focus traversal, the editing keys
/// of text fields, and the Toast that shows an app alert in a window when it gets no desktop
/// notification ([`rustryx_primitives::notify`]). Call once, before opening windows.
pub fn init(cx: &mut gpui::App) {
    rustryx_primitives::system::init(cx);
    rustryx_theme::init(cx);
    rustryx_primitives::focus::init(cx);
    rustryx_primitives::editing::init(cx);
    rustryx_components::overlay::init_alert_toasts(cx);
    #[cfg(feature = "richtext")]
    rustryx_richtext::init(cx);
}

/// The types most apps use.
pub mod prelude {
    pub use rustryx_i18n::{Direction, I18n, LogicalStyled};
    pub use rustryx_primitives::{ElementSize, provide, resolve_size, use_context};
    pub use rustryx_theme::{ThemeMode, ThemeStyled};
}
