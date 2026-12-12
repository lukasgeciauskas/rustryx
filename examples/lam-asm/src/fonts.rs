//! LAM ASM's typefaces: Inter for text and JetBrains Mono for code, covering Latin, Greek
//! and Cyrillic (the owner's choice; `docs/LAM_ASM.md`).
//!
//! The app brings them itself: it builds `rustryx` without `bundled-fonts`, so no font is
//! part of Rustryx's code. Each weight is one file holding Latin, Greek and Cyrillic and
//! nothing else, cut from the full font (`tools/fetch-fonts.mjs --full`, 0.6): Inter with
//! its single-storey a, open digits and round quotes (cv11, ss01, ss03) as the default
//! glyphs and its numeric features kept, and JetBrains Mono with a 450 weight for numbers.
//!
//! - Natively every file is in the binary ([`register`]): Inter's four weights and JetBrains
//!   Mono's five (450 among them) as static files, which GPUI on the desktop reads.
//! - In the browser none is: the page fetches them (`web/app.json`). Inter is one variable
//!   file for 400 to 700 (`fonts/inter/Inter-400-700.ttf`, `tools/fetch-fonts.mjs
//!   --variable`; the browser's text draws each weight from its axis, fork patch R73): 59 KB
//!   with brotli where the three static weights of the first screen were 118 KB, and it
//!   downloads beside the module. JetBrains Mono, one variable file for 400 to 700 too,
//!   comes once the app has drawn, and text that waited for a face is laid out again when it
//!   arrives.

use std::borrow::Cow;

use gpui::App;
use rustryx::theme::types::FontStack;
use rustryx::theme::{Theme, fonts};

/// The family text draws in.
pub const SANS: &str = "Inter";
/// The family code draws in.
pub const MONO: &str = "JetBrains Mono";

/// Every font file, natively.
#[cfg(not(target_family = "wasm"))]
const FILES: &[&[u8]] = &[
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/inter/Inter-400.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/inter/Inter-500.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/inter/Inter-600.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/inter/Inter-700.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/jetbrains-mono/JetBrainsMono-400.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/jetbrains-mono/JetBrainsMono-450.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/jetbrains-mono/JetBrainsMono-500.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/jetbrains-mono/JetBrainsMono-600.ttf"
    )),
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fonts/jetbrains-mono/JetBrainsMono-700.ttf"
    )),
];

/// Names the app's families as the ones every font stack ends in. Call it before
/// `rustryx::init`.
pub fn declare() {
    fonts::set_fallback_families(SANS, MONO);
}

/// Registers the fonts the binary holds: all of them natively, none in a browser, where
/// the page fetches them ([`add`]).
pub fn register(cx: &mut App) {
    #[cfg(not(target_family = "wasm"))]
    fonts::add_fonts(FILES.iter().map(|file| Cow::Borrowed(*file)).collect(), cx);
    #[cfg(target_family = "wasm")]
    let _ = cx;
}

/// Registers font files that arrived (the page's, in a browser).
pub fn add(files: Vec<Vec<u8>>, cx: &mut App) {
    fonts::add_fonts(files.into_iter().map(Cow::Owned).collect(), cx);
}

/// `theme` in LAM ASM's typefaces: Inter leads every stack for text and JetBrains Mono
/// every stack for code, in place of the theme's own face.
pub fn in_lam_asm_faces(mut theme: Theme) -> Theme {
    // The theme's own text face, which this app doesn't ship.
    const THEME_FACE: &str = "Figtree";
    fonts::map_stacks(&mut theme, |stack| {
        let face = if stack.is_monospace() { MONO } else { SANS };
        let rest = stack
            .0
            .iter()
            .filter(|family| family.as_ref() != face && family.as_ref() != THEME_FACE)
            .cloned();
        FontStack(Cow::Owned(
            std::iter::once(Cow::Borrowed(face)).chain(rest).collect(),
        ))
    });
    theme
}
