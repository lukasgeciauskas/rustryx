//! The gallery's headless runs: `rustryx-gallery --snap shot.png --scene Buttons`, `--tree`,
//! `--script`, `--out`, `--strip`, `--video` (`rustryx-gallery --help-headless`). No window
//! opens; the platform's renderer draws into an offscreen texture on a virtual clock.

use std::sync::Arc;

use anyhow::Result;
use gpui::{App, AppContext as _, px, size};
use rustryx::headless::{Args, Headless, HeadlessApp};
use rustryx::theme::Theme;

use crate::gallery::{self, Gallery};
use crate::pages::Page;

/// Runs headless when the command line asks for it; `Some(exit code)` then, `None` to
/// open the window as usual.
pub fn main() -> Option<i32> {
    let args = match Args::from_env() {
        Ok(args) => args,
        Err(error) => {
            eprintln!("rustryx-gallery: {error:#}");
            return Some(2);
        }
    };
    if !args.is_headless() {
        return None;
    }
    let assets = rustryx::Assets::with_fallback(crate::templates::icons::TemplateIconAssets);
    let mut app = GalleryHeadless {
        themes: gallery::available_themes(),
    };
    match rustryx::headless::run(&args, assets, &mut app) {
        Ok(()) => Some(0),
        Err(error) => {
            eprintln!("rustryx-gallery: {error:#}");
            Some(1)
        }
    }
}

struct GalleryHeadless {
    themes: Vec<Arc<Theme>>,
}

impl HeadlessApp for GalleryHeadless {
    fn setup(&mut self, cx: &mut App, args: &Args) -> Result<()> {
        rustryx::init(cx);
        for theme in &self.themes {
            rustryx::theme::register_fonts(theme, cx);
        }
        let wanted = args.theme.as_deref().unwrap_or("neutral");
        let Some(theme) = self
            .themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(wanted))
            .cloned()
        else {
            let names: Vec<_> = self.themes.iter().map(|t| t.name.to_string()).collect();
            anyhow::bail!("--theme takes one of {}, not {wanted:?}", names.join(", "));
        };
        rustryx::theme::set_theme(theme, cx);
        Ok(())
    }

    fn open(&mut self, headless: &mut Headless, window: (f32, f32), args: &Args) -> Result<()> {
        let scene = args.scene.clone().unwrap_or_default();
        let (page, section) = match scene.split_once('/') {
            Some((page, section)) => (page.to_string(), Some(section.to_string())),
            None => (scene, None),
        };
        if !page.is_empty()
            && !Page::ALL
                .iter()
                .any(|p| p.title().eq_ignore_ascii_case(&page))
        {
            anyhow::bail!("no page {page:?}; --list-scenes lists them");
        }
        let themes = self.themes.clone();
        let scroll = args.scroll.unwrap_or(0.0);
        headless.open(
            size(px(window.0), px(window.1)),
            args.scale,
            move |_, cx| {
                cx.new(|_| {
                    Gallery::new(
                        themes,
                        (!page.is_empty()).then_some(page.as_str()),
                        section.as_deref(),
                        scroll,
                    )
                })
            },
        )
    }

    fn scenes(&self) -> Vec<String> {
        let mut scenes = Vec::new();
        for page in Page::ALL {
            scenes.push(page.title().to_string());
            for (section, _) in page.sections() {
                scenes.push(format!("{}/{section}", page.title()));
            }
        }
        scenes
    }

    fn default_size(&self) -> (f32, f32) {
        (1280.0, 860.0)
    }
}
