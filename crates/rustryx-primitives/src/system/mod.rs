//! The system's accessibility settings: the counterparts of the media features
//! upstream's styles follow, `prefers-reduced-motion`, `prefers-contrast`,
//! `forced-colors` (Windows' contrast themes, drawn with the CSS system colors) and
//! `prefers-reduced-transparency`.
//!
//! Each setting is the app's override where it sets one, else the system's. [`init`]
//! (which `rustryx::init` calls) reads the platform at startup and again whenever a
//! setting may have changed, and every window redraws when an answer changes:
//!
//! - **Windows:** Reduce Motion is "Animation effects" turned off
//!   (`SPI_GETCLIENTAREAANIMATION`, which Chromium reads), reduced transparency is
//!   "Transparency effects" turned off (the `EnableTransparency` value Chromium reads
//!   under `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`). A contrast theme
//!   (`SPI_GETHIGHCONTRAST` with `HCF_HIGHCONTRASTON`) turns forced colors on with the
//!   theme's palette (`GetSysColor`, each CSS system color from the `COLOR_*` Chromium
//!   takes it from, [`NativePalette`]), and the contrast preference follows that palette
//!   as Chromium reports it ([`ContrastPreference::of_forced_palette`]). A hidden window
//!   hears `WM_SETTINGCHANGE` and `WM_SYSCOLORCHANGE`, so a change applies at once.
//! - **macOS:** Reduce Motion, Increase Contrast (`prefers-contrast: more`) and Reduce
//!   Transparency from `NSWorkspace`, read again on
//!   `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`.
//!   macOS has no forced colors.
//! - **Web:** the browser's own media features through `matchMedia`, with change
//!   listeners, and its forced palette from the computed styles of a probe element.
//! - **Linux:** the desktop portal's `contrast`, GNOME's settings (`gsettings`), GTK's
//!   `settings.ini` and KDE's animation speed, read off the main thread at startup and
//!   again when a window becomes active (no change notification is reachable without a
//!   D-Bus crate). There is no forced colors mode and no transparency setting. GNOME's
//!   text size (`text-scaling-factor`) is read alongside, for the theme's Dynamic Type
//!   ([`text_scale_factor`]).
//!
//! Every platform also reads again when one of the app's windows becomes active
//! ([`note_window_activation`], which the theme's `current` calls), so a setting
//! changed in the system's settings app holds when the user comes back.
//!
//! The app's overrides ([`set_reduced_motion`], [`set_contrast`], [`set_forced_colors`],
//! [`set_reduced_transparency`]; each undone by its `follow_system_*` function) win over
//! the system, and GPUI's own
//! reduce-motion flag (`App::reduce_motion`, which its animation, gif and svg elements
//! honor) follows the answer. Under GPUI's test platform the system is never read:
//! tests set overrides or [`simulate_system`] a reading.
//!
//! # A component rule
//!
//! Upstream writes these rules as media keys on a style, such as
//! `borderColor: {default: null, '@media (forced-colors: active)': 'CanvasText'}`. A
//! component reads the setting where it picks the value:
//!
//! ```
//! use rustryx_primitives::system::{ContrastPreference, forced_colors, prefers_contrast};
//! # use gpui::{App, Hsla};
//! # struct Colors { background_muted: Hsla, text_primary: Hsla }
//! # struct Tokens { color: Colors }
//! # fn example(t: &Tokens, selected: bool, base: Hsla, stronger: Hsla, cx: &App) {
//!
//! // outlineColor: {default: null, '@media (forced-colors: active)': 'CanvasText'}
//! let outline = forced_colors(cx).map(|colors| colors.canvas_text);
//! // A selected item: {'@media (forced-colors: active)': {backgroundColor: 'Highlight',
//! // color: 'HighlightText'}}
//! let (fill, text) = match forced_colors(cx) {
//!     Some(colors) if selected => (colors.highlight, colors.highlight_text),
//!     // A fill the browser forces keeps its alpha on Canvas.
//!     Some(colors) => (colors.forced_background(t.color.background_muted), colors.canvas_text),
//!     None => (t.color.background_muted, t.color.text_primary),
//! };
//! // backgroundColor: {default: base, '@media (prefers-contrast: more)': stronger}
//! let skeleton = if prefers_contrast(cx) == ContrastPreference::More { stronger } else { base };
//! # }
//! ```
//!
//! In forced colors mode the browser also forces every color an author writes (text to
//! `CanvasText`, a background to `Canvas` with its own alpha, borders and outlines to
//! `CanvasText`, box and text shadows dropped) unless an element opts out with
//! `forced-color-adjust: none`. GPUI does the same at paint time (fork patch R25): the
//! palette in effect is pushed to GPUI (`App::set_forced_colors`) for every window, and an
//! element takes a native element's forced colors with `Styled::forced_color_role`
//! (`ForcedColorRole::Button`, `Field`, `Link`, ...), writes a forced-colors rule's system
//! colors with `Styled::forced_bg`, `forced_text_color` and `forced_border_color` (never
//! forced themselves), and opts out with `Styled::forced_color_adjust_none`:
//!
//! ```
//! use gpui::{ForcedColorRole, SystemColor};
//! # use gpui::{Hsla, Styled, div};
//! # struct Colors { background_selected: Hsla, text_primary: Hsla }
//! # struct Tokens { color: Colors }
//! # fn example(t: &Tokens) {
//!
//! // A selected option: {'@media (forced-colors: active)': {backgroundColor: 'Highlight',
//! // color: 'HighlightText'}}; outside forced colors these do nothing.
//! let option = div().bg(t.color.background_selected).text_color(t.color.text_primary)
//!     .forced_bg(SystemColor::Highlight)
//!     .forced_text_color(SystemColor::HighlightText);
//! // A <button>: ButtonFace, ButtonBorder and ButtonText in forced colors.
//! let button = div().forced_color_role(ForcedColorRole::Button);
//! # }
//! ```
//!
//! A color a component paints from the palette itself (read with [`forced_colors`]) is
//! forced again unless the element opts out or writes it through those methods.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{App, AsyncApp, Global, Window, WindowId};

mod colors;
mod parse;
mod platform;
#[cfg(test)]
mod tests;

pub use colors::{NativePalette, SystemColor, SystemColors, contrast_ratio};

/// The user's contrast preference, CSS `prefers-contrast`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ContrastPreference {
    /// No preference (`no-preference`).
    #[default]
    NoPreference,
    /// More contrast (`more`): macOS's Increase Contrast, a high-contrast desktop theme
    /// on Linux, or a forced palette whose text contrasts 7:1 or more with its background.
    More,
    /// Less contrast (`less`): a forced palette at 2.5:1 or less.
    Less,
    /// A forced palette that is neither (`custom`).
    Custom,
}

impl ContrastPreference {
    /// Every preference, in the order CSS lists them.
    pub const ALL: [ContrastPreference; 4] = [
        ContrastPreference::NoPreference,
        ContrastPreference::More,
        ContrastPreference::Less,
        ContrastPreference::Custom,
    ];

    /// The CSS keyword: `no-preference`, `more`, `less` or `custom`.
    pub fn css_name(self) -> &'static str {
        match self {
            ContrastPreference::NoPreference => "no-preference",
            ContrastPreference::More => "more",
            ContrastPreference::Less => "less",
            ContrastPreference::Custom => "custom",
        }
    }

    /// The preference a CSS keyword names, ignoring ASCII case as CSS does.
    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preference| preference.css_name().eq_ignore_ascii_case(name.trim()))
    }

    /// The preference a forced palette implies, as Chromium reports it
    /// (`OsSettingsProvider::PreferredContrast`): `more` when the palette's
    /// `CanvasText` contrasts 7:1 or more with its `Canvas` (WCAG's enhanced contrast),
    /// `less` at 2.5:1 or less, `custom` between, as CSS asks a browser to match one of
    /// them whenever forced colors are on.
    pub fn of_forced_palette(colors: &SystemColors) -> Self {
        let ratio = contrast_ratio(colors.canvas, colors.canvas_text);
        if ratio >= 7.0 {
            ContrastPreference::More
        } else if ratio <= 2.5 {
            ContrastPreference::Less
        } else {
            ContrastPreference::Custom
        }
    }
}

/// One reading of the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemSettings {
    /// Whether motion should be reduced (`prefers-reduced-motion: reduce`).
    pub reduced_motion: bool,
    /// The contrast preference (`prefers-contrast`).
    pub contrast: ContrastPreference,
    /// The palette while forced colors are on (`forced-colors: active`), else `None`.
    pub forced_colors: Option<SystemColors>,
    /// Whether transparency should be reduced (`prefers-reduced-transparency: reduce`):
    /// a frosted or translucent surface draws solid.
    pub reduced_transparency: bool,
}

impl SystemSettings {
    /// What Windows reports under a contrast theme with `colors`: forced colors on with
    /// that palette and the contrast preference it implies
    /// ([`ContrastPreference::of_forced_palette`]), with motion as `reduced_motion` says.
    pub fn forced(colors: SystemColors, reduced_motion: bool) -> Self {
        SystemSettings {
            reduced_motion,
            contrast: ContrastPreference::of_forced_palette(&colors),
            forced_colors: Some(colors),
            reduced_transparency: false,
        }
    }
}

/// What the app forces, setting by setting; `None` follows the system.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemOverrides {
    /// The reduced-motion answer the app forces ([`set_reduced_motion`]).
    pub reduced_motion: Option<bool>,
    /// The contrast preference the app forces ([`set_contrast`]).
    pub contrast: Option<ContrastPreference>,
    /// Forced colors as the app forces them ([`set_forced_colors`]): `Some(Some(palette))`
    /// turns them on with `palette`, `Some(None)` turns them off.
    pub forced_colors: Option<Option<SystemColors>>,
    /// The reduced-transparency answer the app forces ([`set_reduced_transparency`]).
    pub reduced_transparency: Option<bool>,
}

/// The settings as the platform last reported them, and the app's overrides.
#[derive(Default)]
struct SystemState {
    system: SystemSettings,
    overrides: SystemOverrides,
    /// Whether [`init`] ran.
    initialized: bool,
    /// Whether the platform is read: after [`init`], and not under GPUI's test platform,
    /// whose windows would read the machine's settings.
    reads_system: bool,
    /// The window last seen active, so a window that becomes active reads again.
    active_window: Cell<Option<WindowId>>,
}

impl Global for SystemState {}

/// Starts following the system: reads its settings now, listens for changes where
/// the platform reports them, and sets GPUI's reduce-motion flag to the answer.
/// `rustryx::init` calls it; a second call does nothing. Under GPUI's test platform
/// nothing is read.
pub fn init(cx: &mut App) {
    let reads_system = !cx.background_executor().is_test();
    let state = cx.default_global::<SystemState>();
    if state.initialized {
        return;
    }
    state.initialized = true;
    state.reads_system = reads_system;
    if reads_system {
        let wake = Waker {
            app: cx.to_async(),
            pending: Rc::new(Cell::new(false)),
        };
        WAKER.with(|slot| *slot.borrow_mut() = Some(wake));
        read_platform(cx);
        platform::watch();
    }
    let reduced = prefers_reduced_motion(cx);
    cx.set_reduce_motion(reduced);
}

/// Reads the system's settings again (where they are read) and redraws when an
/// answer changed. Platform notifications and windows becoming active call this; an
/// app may too.
pub fn refresh(cx: &mut App) {
    if cx
        .try_global::<SystemState>()
        .is_some_and(|state| state.reads_system)
    {
        read_platform(cx);
    }
}

/// Reads the platform and applies the reading. A reading that runs commands
/// (Linux) runs on the background executor and applies when it ends.
fn read_platform(cx: &mut App) {
    if platform::READ_BLOCKS {
        let read = cx
            .background_executor()
            .spawn(async { (platform::read(), platform::read_text_scale()) });
        cx.spawn(async move |cx| {
            let (settings, scale) = read.await;
            cx.update(|cx| {
                if let Some(settings) = settings {
                    set_system(settings, cx);
                }
                if scale.is_some() {
                    set_text_scale(scale, cx);
                }
            });
        })
        .detach();
    } else {
        if let Some(settings) = platform::read() {
            set_system(settings, cx);
        }
        if let Some(scale) = platform::read_text_scale() {
            set_text_scale(Some(scale), cx);
        }
    }
}

/// Notes whether `window` is active: a window that becomes active reads the system
/// again on the next turn of the event loop, so a setting changed in the system's
/// settings app holds when the user comes back. The theme's `current` calls this for
/// every window it draws (GPUI redraws a window whose activation changes).
pub fn note_window_activation(window: &Window, cx: &App) {
    let Some(state) = cx.try_global::<SystemState>() else {
        return;
    };
    if !state.reads_system {
        return;
    }
    let id = window.window_handle().window_id();
    if window.is_window_active() {
        if state.active_window.get() != Some(id) {
            state.active_window.set(Some(id));
            wake();
        }
    } else if state.active_window.get() == Some(id) {
        state.active_window.set(None);
    }
}

// ---------------------------------------------------------------------------
// Readers
// ---------------------------------------------------------------------------

/// The settings in effect: each override the app set, else the system's.
pub fn settings(cx: &App) -> SystemSettings {
    SystemSettings {
        reduced_motion: prefers_reduced_motion(cx),
        contrast: prefers_contrast(cx),
        forced_colors: forced_colors(cx).copied(),
        reduced_transparency: prefers_reduced_transparency(cx),
    }
}

/// The settings as the platform last reported them (or as [`simulate_system`] set
/// them), without the app's overrides.
pub fn system_settings(cx: &App) -> SystemSettings {
    cx.try_global::<SystemState>()
        .map(|state| state.system.clone())
        .unwrap_or_default()
}

/// The overrides the app set.
pub fn overrides(cx: &App) -> SystemOverrides {
    cx.try_global::<SystemState>()
        .map(|state| state.overrides.clone())
        .unwrap_or_default()
}

/// Whether motion should be reduced, CSS `prefers-reduced-motion: reduce`: press scale,
/// entrance transforms and non-essential animation drop. The app's override, else the
/// system's Reduce Motion.
pub fn prefers_reduced_motion(cx: &App) -> bool {
    cx.try_global::<SystemState>().is_some_and(|state| {
        state
            .overrides
            .reduced_motion
            .unwrap_or(state.system.reduced_motion)
    })
}

/// The contrast preference, CSS `prefers-contrast`: the app's override, else the
/// system's. While the app forces forced colors on with a palette and sets no contrast
/// of its own, the preference is the one that palette implies, as the system would
/// report it ([`ContrastPreference::of_forced_palette`]).
pub fn prefers_contrast(cx: &App) -> ContrastPreference {
    let Some(state) = cx.try_global::<SystemState>() else {
        return ContrastPreference::NoPreference;
    };
    if let Some(contrast) = state.overrides.contrast {
        return contrast;
    }
    match &state.overrides.forced_colors {
        Some(Some(colors)) => ContrastPreference::of_forced_palette(colors),
        _ => state.system.contrast,
    }
}

/// The forced palette while forced colors are on (CSS `forced-colors: active`), else
/// `None`: the app's override, else the system's. A component's forced-colors rule
/// reads its system colors from here (see the module's example).
pub fn forced_colors(cx: &App) -> Option<&SystemColors> {
    let state = cx.try_global::<SystemState>()?;
    match &state.overrides.forced_colors {
        Some(forced) => forced.as_ref(),
        None => state.system.forced_colors.as_ref(),
    }
}

/// Whether transparency should be reduced, CSS `prefers-reduced-transparency: reduce`:
/// a frosted or translucent surface draws solid. The app's override, else the
/// system's Reduce Transparency (macOS) or "Transparency effects" turned off (Windows).
pub fn prefers_reduced_transparency(cx: &App) -> bool {
    cx.try_global::<SystemState>().is_some_and(|state| {
        state
            .overrides
            .reduced_transparency
            .unwrap_or(state.system.reduced_transparency)
    })
}

// ---------------------------------------------------------------------------
// The app's overrides
// ---------------------------------------------------------------------------

/// Forces the reduced-motion answer, whatever the system says: `true` asks components
/// to drop motion (press scale, entrance transforms, non-essential animation) as
/// `prefers-reduced-motion: reduce` does upstream. [`follow_system_reduced_motion`]
/// undoes it.
pub fn set_reduced_motion(reduced: bool, cx: &mut App) {
    update(cx, |state| state.overrides.reduced_motion = Some(reduced));
}

/// Drops the reduced-motion answer the app forced: the system's Reduce Motion holds again.
pub fn follow_system_reduced_motion(cx: &mut App) {
    update(cx, |state| state.overrides.reduced_motion = None);
}

/// Forces the contrast preference, whatever the system says.
/// [`follow_system_contrast`] undoes it.
pub fn set_contrast(contrast: ContrastPreference, cx: &mut App) {
    update(cx, |state| state.overrides.contrast = Some(contrast));
}

/// Drops the contrast preference the app forced: the system's holds again.
pub fn follow_system_contrast(cx: &mut App) {
    update(cx, |state| state.overrides.contrast = None);
}

/// Forces forced colors on with `palette` (`Some`, a simulated contrast theme such as
/// [`SystemColors::night_sky`]) or off (`None`), whatever the system says.
/// [`follow_system_forced_colors`] undoes it.
pub fn set_forced_colors(palette: Option<SystemColors>, cx: &mut App) {
    update(cx, |state| state.overrides.forced_colors = Some(palette));
}

/// Drops the forced colors the app forced: the system's hold again.
pub fn follow_system_forced_colors(cx: &mut App) {
    update(cx, |state| state.overrides.forced_colors = None);
}

/// Forces the reduced-transparency answer, whatever the system says.
/// [`follow_system_reduced_transparency`] undoes it.
pub fn set_reduced_transparency(reduced: bool, cx: &mut App) {
    update(cx, |state| {
        state.overrides.reduced_transparency = Some(reduced)
    });
}

/// Drops the reduced-transparency answer the app forced: the system's holds again.
pub fn follow_system_reduced_transparency(cx: &mut App) {
    update(cx, |state| state.overrides.reduced_transparency = None);
}

/// Sets the system's reading as though the platform reported `settings`, and applies it
/// (redraws, GPUI's flag). Tests use it to drive the System path; outside tests the
/// next reading of the platform replaces it.
pub fn simulate_system(settings: SystemSettings, cx: &mut App) {
    set_system(settings, cx);
}

/// Records a reading of the platform.
fn set_system(settings: SystemSettings, cx: &mut App) {
    update(cx, |state| state.system = settings);
}

/// Changes the state; redraws every window when an answer changed, sets GPUI's
/// reduce-motion flag when the reduced-motion answer did, and GPUI's forced palette when
/// the forced colors did.
fn update(cx: &mut App, change: impl FnOnce(&mut SystemState)) {
    let before = settings(cx);
    change(cx.default_global::<SystemState>());
    let after = settings(cx);
    if after.reduced_motion != before.reduced_motion {
        cx.set_reduce_motion(after.reduced_motion);
    }
    if after.forced_colors != before.forced_colors {
        // Fork patch R25: every window forces what it paints with this palette.
        cx.set_forced_colors(
            after
                .forced_colors
                .as_ref()
                .map(SystemColors::to_forced_colors),
        );
    }
    if after != before {
        cx.refresh_windows();
    }
}

// ---------------------------------------------------------------------------
// The text scale
// ---------------------------------------------------------------------------

thread_local! {
    /// The system's text scale as last read, on the main thread.
    static TEXT_SCALE: Cell<Option<f64>> = const { Cell::new(None) };
    /// Who hears the text scale change ([`on_text_scale_change`]).
    static TEXT_SCALE_LISTENERS: RefCell<Vec<fn(&mut App)>> = const { RefCell::new(Vec::new()) };
}

/// The system's text scale, the factor the reader set for text size, as last read: GNOME's
/// `text-scaling-factor` on Linux (1 by default, 1.25 under Settings > Accessibility >
/// Large Text). The theme maps it to a Dynamic Type category
/// (`rustryx_theme::authoring::dynamic_type::text_size_category_for_scale`). `None` before
/// the first reading, under GPUI's test platform (unless [`simulate_text_scale`] set one)
/// and where this layer reads none: Windows' `UISettings::TextScaleFactor` is the theme's
/// own reading, macOS has no text size setting apps can read (Apple's guidelines: "macOS
/// doesn't support Dynamic Type"), and a browser exposes none to script.
pub fn text_scale_factor() -> Option<f64> {
    TEXT_SCALE.with(Cell::get)
}

/// Calls `listener` after a reading changes [`text_scale_factor`] (the theme's Dynamic Type
/// reads it again then). Every window redraws after the listeners run.
pub fn on_text_scale_change(listener: fn(&mut App)) {
    TEXT_SCALE_LISTENERS.with(|listeners| listeners.borrow_mut().push(listener));
}

/// Records `scale` as a reading of the platform would (a test, a simulated system); the
/// next reading replaces it. A scale that is not finite and positive reads as `None`.
pub fn simulate_text_scale(scale: Option<f64>, cx: &mut App) {
    set_text_scale(scale, cx);
}

/// Records a text scale reading; when it changed, tells the listeners and redraws.
fn set_text_scale(scale: Option<f64>, cx: &mut App) {
    let scale = scale.filter(|scale| scale.is_finite() && *scale > 0.0);
    if TEXT_SCALE.with(|slot| slot.replace(scale)) == scale {
        return;
    }
    let listeners = TEXT_SCALE_LISTENERS.with(|listeners| listeners.borrow().clone());
    for listener in listeners {
        listener(cx);
    }
    cx.refresh_windows();
}

// ---------------------------------------------------------------------------
// Waking from platform callbacks
// ---------------------------------------------------------------------------

/// Schedules [`refresh`] on the app's foreground executor from a platform callback
/// (a window procedure, an AppKit notification, a media query listener), which runs
/// outside GPUI's update and cannot reach the app itself.
struct Waker {
    app: AsyncApp,
    /// Whether a refresh is scheduled and has not run yet.
    pending: Rc<Cell<bool>>,
}

thread_local! {
    /// The app's waker, set by [`init`] on the main thread.
    static WAKER: RefCell<Option<Waker>> = const { RefCell::new(None) };
}

/// Schedules one [`refresh`] on the next turn of the event loop; a call while one is
/// scheduled does nothing.
pub(crate) fn wake() {
    WAKER.with(|slot| {
        let slot = slot.borrow();
        let Some(waker) = slot.as_ref() else {
            return;
        };
        if waker.pending.replace(true) {
            return;
        }
        let app = waker.app.clone();
        let pending = waker.pending.clone();
        waker
            .app
            .foreground_executor()
            .spawn(async move {
                pending.set(false);
                app.update(refresh);
            })
            .detach();
    });
}
