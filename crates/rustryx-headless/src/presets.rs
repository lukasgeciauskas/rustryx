//! The reader's settings a run simulates: light or dark, contrast, reduced motion, forced
//! colors and the reading direction, applied as the system would report them.

use anyhow::{Result, bail};
use gpui::App;
use rustryx_primitives::system::{self, ContrastPreference, SystemColors};

/// The settings a run simulates; `None` follows what the app would read itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Presets {
    /// `light` or `dark`.
    pub mode: Option<String>,
    /// A CSS `prefers-contrast` keyword: `more`, `less`, `no-preference` or `custom`.
    pub contrast: Option<String>,
    /// `reduce` or `no-preference`.
    pub motion: Option<String>,
    /// `off`, `on` (Night sky) or one of Windows 11's contrast themes: `night-sky`,
    /// `aquatic`, `desert`, `dusk`.
    pub forced_colors: Option<String>,
    /// `ltr` or `rtl`.
    pub dir: Option<String>,
}

impl Presets {
    /// Applies the settings: each as the system would report it, so the app reacts as it
    /// does to the real setting.
    pub fn apply(&self, cx: &mut App) -> Result<()> {
        match self.mode.as_deref().map(str::trim) {
            None | Some("" | "system") => {}
            Some("light") => rustryx_theme::set_mode(rustryx_theme::ThemeMode::Light, cx),
            Some("dark") => rustryx_theme::set_mode(rustryx_theme::ThemeMode::Dark, cx),
            Some(other) => bail!("--mode takes light or dark, not {other:?}"),
        }
        if let Some(contrast) = self.contrast.as_deref().map(str::trim)
            && !matches!(contrast, "" | "system")
        {
            let Some(preference) = ContrastPreference::from_css_name(contrast) else {
                bail!("--contrast takes more, less, no-preference or custom, not {contrast:?}");
            };
            system::set_contrast(preference, cx);
        }
        match self.motion.as_deref().map(str::trim) {
            None | Some("" | "system") => {}
            Some("reduce") => system::set_reduced_motion(true, cx),
            Some("no-preference") => system::set_reduced_motion(false, cx),
            Some(other) => bail!("--motion takes reduce or no-preference, not {other:?}"),
        }
        match self
            .forced_colors
            .as_deref()
            .map(|f| f.trim().to_ascii_lowercase())
            .as_deref()
        {
            None | Some("" | "system") => {}
            Some("off" | "none") => system::set_forced_colors(None, cx),
            Some("on" | "active" | "night-sky") => {
                system::set_forced_colors(Some(SystemColors::night_sky()), cx)
            }
            Some("aquatic") => system::set_forced_colors(Some(SystemColors::aquatic()), cx),
            Some("desert") => system::set_forced_colors(Some(SystemColors::desert()), cx),
            Some("dusk") => system::set_forced_colors(Some(SystemColors::dusk()), cx),
            Some(other) => bail!(
                "--forced-colors takes off, on, night-sky, aquatic, desert or dusk, not {other:?}"
            ),
        }
        match self
            .dir
            .as_deref()
            .map(|d| d.trim().to_ascii_lowercase())
            .as_deref()
        {
            None | Some("") => {}
            Some("rtl") => set_direction(rustryx_i18n::Direction::Rtl, cx),
            Some("ltr") => set_direction(rustryx_i18n::Direction::Ltr, cx),
            Some(other) => bail!("--dir takes ltr or rtl, not {other:?}"),
        }
        Ok(())
    }
}

fn set_direction(direction: rustryx_i18n::Direction, cx: &mut App) {
    let i18n = rustryx_i18n::current(cx).dir(direction);
    rustryx_i18n::set_i18n(i18n, cx);
}
