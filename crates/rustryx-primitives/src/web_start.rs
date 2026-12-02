//! A browser app's start: what it takes from the page it runs in, and what it tells it.
//!
//! The page an app is served from (`tools/web-template`) paints a shell at once, plain HTML
//! and CSS, and shows the download's progress in it. It takes the shell away when the app
//! has drawn its first frame, which only the app knows: [`announce_first_frame`] says so
//! with an event on the browser's `window`. The same moment is the page's
//! `rustryx:interactive` mark, which `tools/web-load.mjs` measures.
//!
//! The page also fetches the app's fonts, so they are files a browser caches apart from
//! An app also says here what the page should do with a phone's pinch
//! ([`zoom_page_on_pinch`]).
//!
//! A shell can be more than a picture: an app's `web/shell.html` that is its sign-in form
//! is usable at the first paint, a few kilobytes in, while the megabytes of the module
//! arrive. The app starts underneath, asks [`shell_holds`], and is told when the visitor
//! is through ([`when_shell_done`], [`shell_value`]).
//!
//! the module and not bytes in it (an app built without `bundled-fonts`): the faces the
//! first screen needs start downloading with the module ([`page_fonts`], which the app
//! registers before it opens its window), and the rest when the app asks, once it has
//! drawn ([`later_fonts`]). `web/app.json` lists both (`fonts`, `fonts_later`).

use gpui::{App, Window};

/// The event the host page waits for, dispatched on the browser's `window`.
pub const FIRST_FRAME_EVENT: &str = "rustryx:first-frame";

/// Tells the host page when `window` has drawn its first frame. Call it as the window
/// opens, in `open_window`'s build closure. Natively it does nothing.
pub fn announce_first_frame(window: &mut Window) {
    #[cfg(target_family = "wasm")]
    window.on_next_frame(|window, _| {
        // Frame callbacks run before their frame draws: by the one after this, the
        // window's first frame is on the canvas.
        window.on_next_frame(|_, _| {
            if let Some(page) = web_sys::window()
                && let Ok(event) = web_sys::Event::new(FIRST_FRAME_EVENT)
            {
                let _ = page.dispatch_event(&event);
            }
        });
    });
    #[cfg(not(target_family = "wasm"))]
    let _ = window;
}

/// The page's shell object (`window.rustryxShell`, which the web template defines).
#[cfg(target_family = "wasm")]
fn page_shell() -> Option<wasm_bindgen::JsValue> {
    let page = web_sys::window()?;
    js_sys::Reflect::get(&page, &"rustryxShell".into())
        .ok()
        .filter(|shell| shell.is_object())
}

/// Whether the page's shell still holds the page: an app's own `web/shell.html` that is a
/// form the visitor is using (a sign-in, usable at the first paint while the module
/// downloads; `rustryxShell.hold()` in the web template). The app runs underneath and
/// unseen until the shell is done: see [`when_shell_done`]. `false` natively, on a page
/// whose shell is only a picture, and once the shell has finished.
pub fn shell_holds() -> bool {
    #[cfg(target_family = "wasm")]
    {
        let flag = |name: &str| {
            page_shell()
                .and_then(|shell| js_sys::Reflect::get(&shell, &name.into()).ok())
                .is_some_and(|value| value.is_truthy())
        };
        flag("holding") && !flag("finished")
    }
    #[cfg(not(target_family = "wasm"))]
    {
        false
    }
}

/// A value the page's shell handed over when it finished (`rustryxShell.done({email: …})`):
/// what a sign-in form in the shell learned, such as who signed in or a session. `None`
/// natively and when the shell gave no such value.
pub fn shell_value(name: &str) -> Option<String> {
    #[cfg(target_family = "wasm")]
    {
        let values = js_sys::Reflect::get(&page_shell()?, &"values".into()).ok()?;
        js_sys::Reflect::get(&values, &name.into())
            .ok()?
            .as_string()
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = name;
        None
    }
}

/// Calls `on_done` with the app when the page's shell lets go of the page: at once when it
/// holds nothing (natively, a shell that is only a picture, a shell that finished before
/// the app started), and otherwise when its form is done. The page takes the shell away
/// two frames later, so what `on_done` navigates to is what the visitor sees next.
pub fn when_shell_done(cx: &mut App, on_done: impl FnOnce(&mut App) + 'static) {
    #[cfg(target_family = "wasm")]
    if shell_holds()
        && let Some(page) = web_sys::window()
    {
        use wasm_bindgen::JsCast as _;
        let (done, heard) = futures::channel::oneshot::channel::<()>();
        let listener = wasm_bindgen::closure::Closure::once(move || {
            done.send(()).ok();
        });
        if page
            .add_event_listener_with_callback(
                "rustryx:shell-done",
                listener.as_ref().unchecked_ref(),
            )
            .is_ok()
        {
            // The page calls it once; it lives until then.
            listener.forget();
            cx.spawn(async move |cx| {
                if heard.await.is_ok() {
                    cx.update(on_done);
                }
            })
            .detach();
            return;
        }
    }
    on_done(cx);
}

/// Lets a touchscreen's two-finger pinch zoom the page, as on any website, instead of
/// going to the app's own pinch gestures (GPUI fork patch R56). A browser gives one canvas
/// one of the two: by default the app gets the fingers, so a lightbox or a chart can be
/// pinched and the page can never be magnified. An app whose users read dense tables on a
/// phone calls this before it opens its window; one finger still scrolls and presses in
/// the app, and zoom from the keyboard, the wheel and a trackpad works either way.
/// Natively it does nothing.
pub fn zoom_page_on_pinch() {
    #[cfg(target_family = "wasm")]
    gpui_web::set_touch_zoom(gpui_web::TouchZoom::Page);
}

/// A parameter of the page's address (`live` in `?live=40#/mt-stats`), for a switch a page
/// is opened with: a demo's mode, a measurement's. `None` when the address has none of that
/// name, and natively, where an environment variable does the same job.
pub fn page_query(name: &str) -> Option<String> {
    #[cfg(target_family = "wasm")]
    {
        let search = web_sys::window()?.location().search().ok()?;
        search
            .trim_start_matches('?')
            .split('&')
            .filter_map(|pair| pair.split_once('=').or(Some((pair, ""))))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| {
                js_sys::decode_uri_component(value)
                    .ok()
                    .and_then(|decoded| decoded.as_string())
                    .unwrap_or_else(|| value.to_string())
            })
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = name;
        None
    }
}

/// The font files the page fetched beside the module (`web/app.json`'s `fonts`): the
/// faces the first screen draws with. Register them
/// (`rustryx_theme::fonts::add_fonts`) before opening the window. Empty natively, on a
/// page that lists none, and for a file that failed to download.
pub async fn page_fonts() -> Vec<Vec<u8>> {
    #[cfg(target_family = "wasm")]
    {
        fonts_from("__rustryxFonts").await
    }
    #[cfg(not(target_family = "wasm"))]
    {
        Vec::new()
    }
}

/// The font files the first screen can draw without (`web/app.json`'s `fonts_later`:
/// other scripts, other weights, the code font), fetched now. Call it once the app has
/// drawn, and register what arrives: text that waited for a face is laid out again.
pub async fn later_fonts() -> Vec<Vec<u8>> {
    #[cfg(target_family = "wasm")]
    {
        fonts_from("__rustryxFontsLater").await
    }
    #[cfg(not(target_family = "wasm"))]
    {
        Vec::new()
    }
}

/// The byte arrays of a promise the page keeps on `window` under `name` (or of the
/// promise a function there returns).
#[cfg(target_family = "wasm")]
async fn fonts_from(name: &str) -> Vec<Vec<u8>> {
    use wasm_bindgen::JsCast as _;

    let Some(page) = web_sys::window() else {
        return Vec::new();
    };
    let Ok(mut value) = js_sys::Reflect::get(&page, &name.into()) else {
        return Vec::new();
    };
    if let Some(start) = value.dyn_ref::<js_sys::Function>() {
        match start.call0(&page) {
            Ok(started) => value = started,
            Err(_) => return Vec::new(),
        }
    }
    let Ok(promise) = value.dyn_into::<js_sys::Promise>() else {
        return Vec::new();
    };
    let Ok(files) = wasm_bindgen_futures::JsFuture::from(promise).await else {
        return Vec::new();
    };
    js_sys::Array::from(&files)
        .iter()
        .filter(|file| file.is_instance_of::<js_sys::ArrayBuffer>())
        .map(|file| js_sys::Uint8Array::new(&file).to_vec())
        .collect()
}
