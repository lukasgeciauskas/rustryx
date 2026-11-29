//! Headless runs of a Rustryx app, for agents and tests: the app runs with no window, on
//! the platform's real renderer (DirectX, Metal or wgpu, drawing into an offscreen texture)
//! and its real text system, on a virtual clock that only moves when the run says so. It
//! takes scripted input (clicks, keys, typing, wheel, drags, by point or by an element's
//! accessible name or debug selector) and writes pictures, frame sequences, strips, videos,
//! and element trees.
//!
//! What it gives an agent is what [rune](https://github.com/anomalyco/rune)'s headless
//! tooling gives its apps (MIT): see `rustryx docs headless`.
//!
//! - [`Headless`]: the harness, for `cargo test` and for tools of your own.
//! - [`Args`] and [`run`]: the command line (`--snap`, `--tree`, `--script`, `--frames`,
//!   `--strip`, `--video`, …) any Rustryx app takes, with [`flags`] listing them.
//! - [`Script`]: timed input events read from JSON.
//!
//! ```ignore
//! let mut h = Headless::new(rustryx::Assets::default());
//! h.update(|cx| rustryx::init(cx));
//! h.open(size(px(800.), px(600.)), 2.0, |_, cx| cx.new(|_| MyView::default()))?;
//! h.click("Save")?; // the button whose accessible name is "Save"
//! h.frame(1.0 / 60.0);
//! h.snapshot()?.save("after-save.png")?;
//! ```
#![cfg(not(target_family = "wasm"))]
#![deny(missing_docs)]

mod args;
mod harness;
mod output;
mod presets;
mod run;
mod script;
mod tree;

pub use args::{Args, Flag, FlagValue, flags};
pub use harness::{Headless, Target};
pub use presets::Presets;
pub use run::{HeadlessApp, HeadlessRun, headless_run, run};
pub use script::{Script, ScriptEvent, ScriptStep, ScriptTarget};
pub use tree::{Node, Tree};
