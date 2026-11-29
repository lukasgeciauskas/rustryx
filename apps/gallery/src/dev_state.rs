//! Where the gallery is: page and section, theme, mode, direction, the contrast, motion
//! and forced colors it simulates, window bounds and scroll. When
//! `cargo xtask dev` relaunches the gallery after a rebuild, it passes a
//! state file in `GALLERY_STATE_FILE`, and the gallery reopens in place.

use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DevState {
    pub page: String,
    /// The page's section, for pages that show one at a time.
    pub section: String,
    pub theme: String,
    pub mode: String,
    /// The text direction, `ltr` or `rtl`.
    pub dir: String,
    /// The simulated contrast preference as a CSS keyword; empty follows the system.
    pub contrast: String,
    /// `reduce` or `no-preference`; empty follows the system.
    pub motion: String,
    /// `off` or a forced palette's key; empty follows the system.
    pub forced: String,
    /// x, y, width, height in logical pixels.
    pub bounds: Option<[f32; 4]>,
    pub scroll_y: f32,
}

fn path() -> Option<PathBuf> {
    std::env::var_os("GALLERY_STATE_FILE").map(PathBuf::from)
}

impl DevState {
    /// The saved state, when the gallery runs under `cargo xtask dev`.
    pub fn load() -> Option<Self> {
        let text = std::fs::read_to_string(path()?).ok()?;
        let mut state = DevState::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "page" => state.page = value.to_string(),
                "section" => state.section = value.to_string(),
                "theme" => state.theme = value.to_string(),
                "mode" => state.mode = value.to_string(),
                "dir" => state.dir = value.to_string(),
                "contrast" => state.contrast = value.to_string(),
                "motion" => state.motion = value.to_string(),
                "forced" => state.forced = value.to_string(),
                "scroll_y" => state.scroll_y = value.parse().unwrap_or(0.0),
                "bounds" => {
                    let parts: Vec<f32> = value.split(',').filter_map(|v| v.parse().ok()).collect();
                    if let [x, y, w, h] = parts[..] {
                        state.bounds = Some([x, y, w, h]);
                    }
                }
                _ => {}
            }
        }
        Some(state)
    }

    /// Writes the state, if the gallery runs under `cargo xtask dev`.
    pub fn save(&self) {
        let Some(path) = path() else { return };
        let bounds = self
            .bounds
            .map(|[x, y, w, h]| format!("{x},{y},{w},{h}"))
            .unwrap_or_default();
        let text = format!(
            "page={}\nsection={}\ntheme={}\nmode={}\ndir={}\ncontrast={}\nmotion={}\nforced={}\nbounds={bounds}\nscroll_y={}\n",
            self.page,
            self.section,
            self.theme,
            self.mode,
            self.dir,
            self.contrast,
            self.motion,
            self.forced,
            self.scroll_y
        );
        let _ = std::fs::write(path, text);
    }
}
