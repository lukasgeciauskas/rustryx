//! The LAM ASM-like example as an app: a window natively, the page's canvas in a browser.
//! Natively it also runs headless (`lam-asm-example --snap shot.png --scene stats`,
//! `--tree`, `--a11y`, `--script`; `--list-scenes`), as the gallery does.

#![cfg_attr(target_family = "wasm", no_main)]

use gpui::{App, Bounds, WindowBounds, WindowOptions, px, size};
use rustryx_lam_asm_example::{LamAsm, assets, init};

fn run() {
    application().with_assets(assets()).run(|cx: &mut App| {
        init(cx);
        start_switches(cx);
        // Natively the fonts are in the binary and the window opens at once.
        #[cfg(not(target_family = "wasm"))]
        open(cx);
        // In a browser the page fetched the first screen's fonts beside the module: the
        // window opens when they are registered (they are a thirtieth of the module, so
        // they are there first), and the rest are fetched once it has.
        #[cfg(target_family = "wasm")]
        cx.spawn(async move |cx| {
            use rustryx::primitives::web_start;
            use rustryx_lam_asm_example::fonts;

            let first = web_start::page_fonts().await;
            cx.update(|cx| {
                fonts::add(first, cx);
                sign_in_from_the_shell(cx);
                open(cx);
            });
            let rest = web_start::later_fonts().await;
            cx.update(|cx| {
                fonts::add(rest, cx);
                // A split build's pages, fetched in the background once the page is idle
                // (with the first frame drawn too: the other call is in `open`).
                #[cfg(feature = "split")]
                rustryx_lam_asm_example::prefetch_when_ready(cx);
            });
        })
        .detach();
    });
}

/// The page's shell is this app's sign-in form (`web/shell.html`): usable at the first
/// paint, while the module was still on its way. If the visitor is still in it, the app
/// waits signed out underneath, and goes where it was headed when the form is through.
#[cfg(target_family = "wasm")]
fn sign_in_from_the_shell(cx: &mut App) {
    use rustryx::primitives::route::{self, Route};
    use rustryx::primitives::web_start;

    if !web_start::shell_holds() {
        return;
    }
    let wanted = route::route(cx);
    route::navigate(Route::parse("/sign-in"), cx);
    web_start::when_shell_done(cx, move |cx| {
        let home = wanted.segment(0) == Some("sign-in");
        route::navigate(if home { Route::default() } else { wanted }, cx);
    });
}

/// What the app was started with: `LAM_ASM_LIVE=40` (in a browser `?live=40`) makes the
/// fleet forty accounts that report every second (`LAM_ASM_LIVE_MS`, `&live_ms=`), and
/// natively `LAM_ASM_ROUTE=mt-stats` opens on a page, as the address does in a browser.
/// A build with the `profiler` feature logs its frames' cost to `LAM_ASM_FRAMES=<file>`.
fn start_switches(cx: &mut App) {
    use rustryx_lam_asm_example::live::{self, Feed};

    // `LAM_ASM_NET_RECORD=tape.json`: the app's HTTP exchanges and WebSocket sessions are
    // written to the file as they happen. `LAM_ASM_NET_REPLAY=tape.json`: they are
    // answered from it, with no backend (a headless run takes `--net-replay` instead).
    #[cfg(not(target_family = "wasm"))]
    {
        use rustryx::primitives::net::tape;
        if let Ok(path) = std::env::var("LAM_ASM_NET_REPLAY") {
            match tape::Tape::load(&path) {
                Ok(recorded) => drop(tape::replay(recorded, cx)),
                Err(error) => eprintln!("lam-asm-example: {error:#}"),
            }
        } else if let Ok(path) = std::env::var("LAM_ASM_NET_RECORD") {
            drop(tape::record(Some(path.into()), cx));
        }
    }
    // `LAM_ASM_API=https://host` (`?api=` in a browser): the fleet is what
    // `GET {api}/api/accounts` answers, asked every `LAM_ASM_LIVE_MS` (a second).
    if let Some(api) = switch("LAM_ASM_API", "api") {
        let millis = switch("LAM_ASM_LIVE_MS", "live_ms").and_then(|v| v.parse().ok());
        live::start_from_api(&api, Feed::new(1, millis), cx);
    } else if let Some(rows) = switch("LAM_ASM_LIVE", "live").and_then(|v| v.parse().ok()) {
        let millis = switch("LAM_ASM_LIVE_MS", "live_ms").and_then(|v| v.parse().ok());
        // `LAM_ASM_LIVE_MOVING=4`: four accounts move with each answer, not all of them.
        // `LAM_ASM_LIVE_KEEP=0`: the fleet's table draws every row each time, to measure
        // what keeping them saves.
        let moving = switch("LAM_ASM_LIVE_MOVING", "live_moving").and_then(|v| v.parse().ok());
        // `LAM_ASM_LIVE_BOXED=0`: its numbers are ordinary text, which lays a row out again
        // when one changes, to measure what a value in a box saves.
        let keep = switch("LAM_ASM_LIVE_KEEP", "live_keep").is_none_or(|v| v != "0");
        let boxed = switch("LAM_ASM_LIVE_BOXED", "live_boxed").is_none_or(|v| v != "0");
        live::start(
            Feed::new(rows, millis)
                .moving(moving)
                .keep_rows(keep)
                .boxed(boxed),
            cx,
        );
    }
    #[cfg(all(feature = "profiler", not(target_family = "wasm")))]
    if let Ok(path) = std::env::var("LAM_ASM_FRAMES") {
        rustryx::primitives::frame_times::log_to(
            path.into(),
            std::time::Duration::from_secs(5),
            cx,
        );
    }
    #[cfg(not(target_family = "wasm"))]
    if let Ok(route) = std::env::var("LAM_ASM_ROUTE") {
        rustryx::primitives::route::navigate(rustryx::primitives::route::Route::parse(&route), cx);
    }
}

/// A start switch: an environment variable natively, a parameter of the address in a
/// browser.
fn switch(variable: &str, parameter: &str) -> Option<String> {
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = parameter;
        std::env::var(variable).ok().filter(|v| !v.is_empty())
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = variable;
        rustryx::primitives::web_start::page_query(parameter)
    }
}

/// Opens the app's window.
fn open(cx: &mut App) {
    // LAM_ASM_HEADLESS=1, for measurements and captures (tools/measure-native.ps1): the
    // window never takes focus, on Windows it opens off every display and out of the
    // taskbar (GPUI's `offscreen`), and the app adds no tray icon and registers nothing,
    // so nothing appears on screen.
    let headless = offscreen();
    // Natively, before the window opens: the app's identity, the tray and the alerts
    // (closing the window hides the app in the tray).
    #[cfg(not(target_family = "wasm"))]
    if !headless {
        rustryx_lam_asm_example::desktop::start(cx);
    }
    let bounds = Bounds::centered(None, size(px(1400.), px(900.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            focus: !headless,
            offscreen: headless,
            ..Default::default()
        },
        |window, cx| {
            // In a browser: the page takes its shell away when this frame is drawn.
            rustryx::primitives::web_start::announce_first_frame(window);
            // The app's HTTP client, for anything fetched (remote images, a backend): the
            // browser's fetch on the web, reqwest natively in a build with the `net`
            // feature, else none. Made once the first frame is drawn: natively it loads the
            // system's certificates and starts its threads, about 15 ms the window need
            // not wait for.
            window.on_next_frame(|window, _| {
                window.on_next_frame(|_, cx| {
                    rustryx::primitives::net::install_http_client(
                        concat!("lam-asm-example/", env!("CARGO_PKG_VERSION")),
                        cx,
                    );
                    // A split build's pages, fetched in the background once the later fonts
                    // are in too (the other call is in `run`).
                    #[cfg(all(feature = "split", target_family = "wasm"))]
                    rustryx_lam_asm_example::prefetch_when_ready(cx);
                });
            });
            LamAsm::view(cx)
        },
    )
    .expect("failed to open the window");
    if !headless {
        cx.activate(true);
    }
}

/// Whether `LAM_ASM_HEADLESS` asks for a window nobody sees (never in a browser).
fn offscreen() -> bool {
    #[cfg(not(target_family = "wasm"))]
    {
        std::env::var("LAM_ASM_HEADLESS").is_ok_and(|v| v != "0" && !v.is_empty())
    }
    #[cfg(target_family = "wasm")]
    {
        false
    }
}

#[cfg(not(target_family = "wasm"))]
fn application() -> gpui::Application {
    gpui_platform::application()
}

#[cfg(target_family = "wasm")]
fn application() -> gpui::Application {
    gpui_platform::application_with_web_backend(gpui_platform::WebBackendPreference::Auto)
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    if let Some(code) = headless::main() {
        std::process::exit(code);
    }
    run();
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    // The owner's choice for phones: two fingers zoom the page, as on any website, so a
    // dense table can be read.
    rustryx::primitives::web_start::zoom_page_on_pinch();
    run();
}

/// The anchor of wasm-split's splitter (`cargo xtask web --split`): it gives what wasm-bindgen
/// generated to a function named `main` in the main module, and an app started by
/// `#[wasm_bindgen(start)]` has none. Nothing calls it: wasm-bindgen runs only a C `main(argc,
/// argv)` at start.
#[cfg(all(target_family = "wasm", feature = "split"))]
#[unsafe(no_mangle)]
pub extern "C" fn main() {
    // A body of its own: an empty one is folded into another empty function, whose name
    // the linker keeps instead.
    std::hint::black_box("rustryx: the splitter's anchor");
}

#[cfg(not(target_family = "wasm"))]
mod headless {
    use anyhow::Result;
    use gpui::{App, px, size};
    use rustryx::headless::{Args, Headless, HeadlessApp};
    use rustryx_lam_asm_example::{LamAsm, SCENES, assets, init, scene_route};

    /// Runs headless when the command line asks for it: `Some(exit code)` then.
    pub fn main() -> Option<i32> {
        let args = match Args::from_env() {
            Ok(args) => args,
            Err(error) => {
                eprintln!("lam-asm-example: {error:#}");
                return Some(2);
            }
        };
        if !args.is_headless() {
            return None;
        }
        match rustryx::headless::run(&args, assets(), &mut Scenes) {
            Ok(()) => Some(0),
            Err(error) => {
                eprintln!("lam-asm-example: {error:#}");
                Some(1)
            }
        }
    }

    struct Scenes;

    impl HeadlessApp for Scenes {
        fn setup(&mut self, cx: &mut App, _args: &Args) -> Result<()> {
            init(cx);
            // Headless runs picture the desktop app: no DOM elements over the window (GPUI's
            // test platform would record them as the web shows them).
            rustryx::primitives::set_dom_overlays_supported(Some(false), cx);
            // The window's start switches: a live fleet, or one from a backend, which
            // `--net-replay` answers from a tape.
            super::start_switches(cx);
            Ok(())
        }

        fn open(&mut self, headless: &mut Headless, window: (f32, f32), args: &Args) -> Result<()> {
            let scene = args.scene.clone().unwrap_or_else(|| "home".into());
            let Some(route) = scene_route(&scene) else {
                anyhow::bail!(
                    "no scene {scene:?}; --list-scenes lists them, or give a route (/mt-stats)"
                );
            };
            headless.update(|cx| rustryx::primitives::route::navigate(route, cx));
            headless.open(size(px(window.0), px(window.1)), args.scale, |_, cx| {
                LamAsm::view(cx)
            })
        }

        fn scenes(&self) -> Vec<String> {
            SCENES
                .iter()
                .map(|(name, route)| format!("{name}  ({route})"))
                .collect()
        }

        fn default_size(&self) -> (f32, f32) {
            (1400.0, 900.0)
        }
    }
}
