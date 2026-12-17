//! Repository tasks: `cargo xtask <task>`.
//!
//! - `check [--base <rev>] [--full] [--dry-run]`: CLAUDE.md's "Before you finish" list for what the change touches (its crates and every
//!   crate that depends on them); `--full` is the whole list, as CI runs it.
//! - `codegen [--check]`: generate Rust sources from `spec/`.
//! - `dev`: run the gallery with hot-patching (needs `dx` 0.7.10).
//! - `gpui-src`: print where the pinned GPUI source is checked out.
//! - `gpui-local on|off`: build against the local GPUI fork checkout.
//! - `bump-gpui <rev>`: pin a new GPUI fork revision (Cargo.toml, README.md, UPSTREAM.md).
//! - `check-pins`: fail when those name different revisions, or a `gpui-local` block is in
//!   Cargo.toml.
//! - `fork-reach`: fail when a fork revision Rustryx has ever pinned is held by no branch or
//!   tag of the fork on GitHub (reads and fetches `../zed-astryx`).
//! - `patch-check`: fail when our `[patch.crates-io]` (and README's for apps) misses a patch of
//!   Zed's workspace that our graph needs, or points elsewhere.
//! - `release <X.Y.Z>`: a release apps can pin: the version, CHANGELOG, README's snippet, a
//!   commit and an annotated tag, once CI has passed for HEAD (docs/MAINTENANCE.md, step 5).
//! - `lock-check [<app's Cargo.lock>] [--warn]`: fail when our Cargo.lock breaks its invariants
//!   (GPUI's shared crates at one version, wasm-bindgen as CI installs it, nothing from a local
//!   path), or with a path when an app's lock has a package at a version or source ours lacks.
//! - `outside-app [--dir <dir>] [--wasm] [--wasm-only] [--snap] [--web]`: write the app `rustryx
//!   new` writes, with a path to this checkout, outside the repository, and build it there as
//!   README says an app depends on Rustryx: natively with its test, for the browser, a headless
//!   picture, and with `--web` its release web build through the CLI's code (`rustryx web
//!   build`) opened in headless Chrome; then report how its Cargo.lock differs from ours.
//! - `install-dx`: install Dioxus CLI 0.7.10 with our Windows hot-patch fix.
//! - `web [--release | --check] [--split|--no-split] [--no-serve] [--page-only] [--port N] [--app <example>]`: build the gallery (or an
//!   example with a `web/app.json`, into `target/web/<example>` with the web template's
//!   page, by `crates/rustryx-web`, the code of the CLI's `rustryx web`) for the browser and
//!   serve it on localhost; `--release` builds the size-tuned
//!   `wasm-release` profile and runs `wasm-opt` when it is installed; an example whose
//!   `app.json` sets `"split": true` has its pages built as lazy chunks (`--no-split` builds
//!   it whole; `--split` splits one that does not ask); the server forwards the paths of the
//!   app's `"dev_proxy"` to its backend (`--proxy <url>`, `--proxy-paths /a,/b`,
//!   `--no-proxy`).
//! - `deploy --scope <team> [--preview] [--app <example>] [--no-deploy]`: publish the browser
//!   gallery (or an example's web build, for testing on real devices) to Vercel;
//!   `--no-deploy` only assembles the site and lists it.

mod check;
mod codegen;
mod deploy;
mod dev;
mod gpui_fork;
mod gpui_src;
mod install_dx;
mod licenses;
mod lock_check;
mod outside_app;
mod release;
mod web;

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((task, rest)) = args.split_first() else {
        bail!(
            "usage: cargo xtask <check|codegen|dev|deploy|gpui-src|gpui-local|bump-gpui|check-pins|fork-reach|patch-check|install-dx|licenses|lock-check|outside-app|release|web> [options]"
        );
    };
    match task.as_str() {
        "check" => check::run(rest),
        "codegen" => codegen::run(rest),
        "deploy" => deploy::run(rest),
        "dev" => dev::run(rest),
        "gpui-src" => gpui_src::run(rest),
        "gpui-local" => gpui_fork::local(rest),
        "bump-gpui" => gpui_fork::bump(rest),
        "check-pins" => gpui_fork::check_pins(rest),
        "patch-check" => gpui_fork::patch_check(rest),
        "fork-reach" => gpui_fork::fork_reach(rest),
        "install-dx" => install_dx::run(rest),
        "licenses" => licenses::run(rest),
        "lock-check" => lock_check::run(rest),
        "outside-app" => outside_app::run(rest),
        "release" => release::run(rest),
        "web" => web::run(rest),
        other => bail!("unknown task `{other}`"),
    }
}

/// The workspace root, one level above this crate.
pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the workspace")
        .to_path_buf()
}
