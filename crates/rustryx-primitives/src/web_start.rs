//! A browser app's start: telling the page it runs in when it has drawn.
//!
//! The page an app is served from (`tools/web-template`) paints a shell at once, plain HTML
//! and CSS, and shows the download's progress in it. It takes the shell away when the app
//! has drawn its first frame, which only the app knows: [`announce_first_frame`] says so
//! with an event on the browser's `window`. The same moment is the page's
//! `rustryx:interactive` mark, which `tools/web-load.mjs` measures.

use gpui::Window;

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
