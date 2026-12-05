//! The browser build of an app on Rustryx: cargo for `wasm32-unknown-unknown`, wasm-bindgen,
//! the splitter, `wasm-opt`, and the web template's page around the modules (an app's
//! `web/app.json`: its name, colors, modules, fonts, shell and server paths); a dev server that
//! forwards the app's server paths to its backend; and a Vercel deploy.
//!
//! The `rustryx` CLI runs it for an app in any repository (`rustryx web build|serve|deploy`,
//! [`cli`]), and `cargo xtask web --app <example>` and `deploy --app` for this repository's
//! examples. The template's files are embedded ([`template`]), so a CLI built from a tag needs
//! no checkout.
//!
//! - [`App::load`]: the app's package, binary and target directory from `cargo metadata`, and
//!   its `web/app.json`.
//! - [`build()`]: the modules and the page ([`build`], [`split`], [`template`]).
//! - [`serve`]: the dev server; [`deploy`]: the Vercel site.

pub mod build;
pub mod cli;
pub mod deploy;
mod project;
pub mod serve;
pub mod split;
pub mod template;

pub use build::{BuildOptions, Built, build};
pub use project::App;

/// The value after `name` in a command line.
pub fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}
