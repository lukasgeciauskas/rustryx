#![cfg_attr(target_family = "wasm", no_main)]

mod dev_state;
mod gallery;
#[cfg(not(target_family = "wasm"))]
mod headless;
mod live_themes;
#[cfg(all(windows, feature = "hot-reload"))]
mod overflow_probe;
mod pages;
mod templates;

use gpui::{App, Bounds, WindowBounds, WindowOptions, point, prelude::*, px, size};

use dev_state::DevState;

fn run() {
    #[cfg(all(windows, feature = "hot-reload"))]
    overflow_probe::install();
    application()
        .with_assets(rustryx::Assets::with_fallback(
            templates::icons::TemplateIconAssets,
        ))
        .run(|cx: &mut App| {
            rustryx::init(cx);
            // In the browser the address bar follows the page (`?page=..&section=..`, the
            // rest of the query kept) and Back and Forward move between pages; natively the
            // route is a plain value. The gallery keeps whatever path it is served at.
            rustryx::primitives::route::init_router(
                rustryx::primitives::route::RouteStyle::Path { base: "".into() },
                rustryx::primitives::route::Route::default(),
                cx,
            );
            let themes = gallery::available_themes();
            // Every theme's fonts load up front so switching never reflows
            // through a fallback face.
            for theme in &themes {
                rustryx::theme::register_fonts(theme, cx);
            }
            // Under `cargo xtask dev` the saved state reopens the gallery in
            // place. Otherwise GALLERY_THEME, GALLERY_MODE, GALLERY_PAGE,
            // GALLERY_SECTION (on the Lab and 3D pages) and GALLERY_SCROLL (pixels
            // down the page) pick the start, for screenshots; the default is neutral
            // in system mode. GALLERY_CONTRAST (more, less), GALLERY_MOTION (reduce,
            // no-preference) and GALLERY_FORCED_COLORS (off, on, night-sky, aquatic,
            // desert, dusk) simulate the reader's settings; unset, each follows the
            // system.
            let state = DevState::load();
            let wanted = state
                .as_ref()
                .map(|s| s.theme.clone())
                .filter(|t| !t.is_empty())
                .or_else(|| env("GALLERY_THEME"))
                .unwrap_or_else(|| "neutral".into());
            let start = themes
                .iter()
                .find(|t| t.name == wanted.as_str())
                .cloned()
                .unwrap_or_else(|| themes[0].clone());
            rustryx::theme::set_theme(start, cx);
            live_themes::watch(themes.clone(), cx);
            let mode = state
                .as_ref()
                .map(|s| s.mode.clone())
                .filter(|m| !m.is_empty())
                .or_else(|| env("GALLERY_MODE"));
            match mode.as_deref() {
                Some("light") => rustryx::theme::set_mode(rustryx::theme::ThemeMode::Light, cx),
                Some("dark") => rustryx::theme::set_mode(rustryx::theme::ThemeMode::Dark, cx),
                _ => {}
            }
            let saved = |field: fn(&dev_state::DevState) -> &String| {
                state
                    .as_ref()
                    .map(|s| field(s).clone())
                    .filter(|v| !v.is_empty())
            };
            gallery::apply_direction_start(
                saved(|s| &s.dir).or_else(|| env("GALLERY_DIR")).as_deref(),
                cx,
            );
            gallery::apply_accessibility_start(
                saved(|s| &s.contrast)
                    .or_else(|| env("GALLERY_CONTRAST"))
                    .as_deref(),
                saved(|s| &s.motion)
                    .or_else(|| env("GALLERY_MOTION"))
                    .as_deref(),
                saved(|s| &s.forced)
                    .or_else(|| env("GALLERY_FORCED_COLORS"))
                    .as_deref(),
                cx,
            );

            let bounds = match state.as_ref().and_then(|s| s.bounds) {
                Some([x, y, w, h]) => Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
                None => Bounds::centered(None, size(px(1280.), px(860.)), cx),
            };
            let page = state
                .as_ref()
                .map(|s| s.page.clone())
                .filter(|p| !p.is_empty())
                .or_else(|| env("GALLERY_PAGE"));
            let section = state
                .as_ref()
                .map(|s| s.section.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| env("GALLERY_SECTION"));
            let scroll_y = state
                .as_ref()
                .map(|s| s.scroll_y)
                .or_else(|| env("GALLERY_SCROLL").and_then(|y| y.parse().ok()))
                .unwrap_or(0.0);
            // GALLERY_HEADLESS=1, for screenshot automation: the window never takes focus,
            // and on Windows it opens off every display and out of the taskbar (GPUI's
            // `offscreen`), so nothing appears on screen; tools/capture-window.ps1 reads its
            // content all the same.
            let headless = env("GALLERY_HEADLESS").is_some_and(|v| v != "0" && !v.is_empty());
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    focus: !headless,
                    offscreen: headless,
                    ..Default::default()
                },
                |_, cx| {
                    cx.new(|_| {
                        gallery::Gallery::new(themes, page.as_deref(), section.as_deref(), scroll_y)
                    })
                },
            )
            .expect("failed to open the gallery window");
            if !headless {
                cx.activate(true);
            }
        });
}

fn env(name: &str) -> Option<String> {
    #[cfg(not(target_family = "wasm"))]
    {
        std::env::var(name).ok()
    }
    // In the browser the start state comes from the query instead:
    // `?page=dates&theme=butter&mode=light&scroll=400`, or `?page=lab&section=schedule`;
    // `&contrast=more&motion=reduce&forced_colors=night-sky` simulate the reader's
    // settings.
    #[cfg(target_family = "wasm")]
    {
        let key = name.trim_start_matches("GALLERY_").to_ascii_lowercase();
        let search = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .unwrap_or_default();
        // Decoded: `?page=Rich%20text` names the "Rich text" page.
        rustryx::primitives::route::Route::parse(&search)
            .query(&key)
            .map(str::to_string)
    }
}

#[cfg(not(target_family = "wasm"))]
fn application() -> gpui::Application {
    gpui_platform::application()
}

/// `?backend=webgl` or `?backend=webgpu` forces a browser graphics backend.
#[cfg(target_family = "wasm")]
fn application() -> gpui::Application {
    let search = web_sys::window()
        .and_then(|window| window.location().search().ok())
        .unwrap_or_default();
    let has = |param: &str| {
        search
            .trim_start_matches('?')
            .split('&')
            .any(|p| p == param)
    };
    let backend = if has("backend=webgl") {
        gpui_platform::WebBackendPreference::WebGl
    } else if has("backend=webgpu") {
        gpui_platform::WebBackendPreference::WebGpu
    } else {
        gpui_platform::WebBackendPreference::Auto
    };
    gpui_platform::application_with_web_backend(backend)
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    // `--snap`, `--tree`, `--script` and the rest run headless, with no window.
    if let Some(code) = headless::main() {
        std::process::exit(code);
    }
    run();
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    run();
}
