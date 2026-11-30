//! The published Astryx themes: butter, chocolate, gothic, matcha, neutral,
//! stone and y2k. Each is a cargo feature (all are on by default) and brings
//! its fonts. Generated from upstream by `cargo xtask codegen`.
//!
//! ```
//! # fn example(cx: &mut gpui::App) {
//! rustryx_theme::set_theme(rustryx_themes::neutral::theme(), cx);
//! # }
//! ```

#![deny(missing_docs)]

#[rustfmt::skip]
mod generated;

pub use generated::*;
