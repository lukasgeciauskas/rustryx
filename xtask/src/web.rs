//! Builds an app for `wasm32-unknown-unknown` and serves it: the gallery (the default), or
//! an example with a `web/app.json` (`--app lam-asm`), whose build and page are rustryx-web's
//! (`crates/rustryx-web`, the code of the CLI's `rustryx web`, which builds an app in another
//! repository the same way): the web template's page (`tools/web-template`: a web app manifest
//! and icons, a service worker for an offline start and Web Push, a splash with the download's
//! progress), into `target/web/<example>`.
//!
//! `--release` builds with the `wasm-release` profile (sized for phones: see the workspace's
//! `Cargo.toml`), then runs `wasm-opt -O1` over the module when Binaryen's `wasm-opt` is
//! installed (on `PATH`, or named by `WASM_OPT`); it isn't required. A release build also
//! writes the linker's map beside cargo's module (`<bin>.map`), which
//! `tools/wasm-size.mjs --map` reads to say what the module's data is.
//!
//! An app whose `web/app.json` sets `"webgpu_module": true` is built twice in release: with
//! its default features (the module with the WebGL2 fallback) and with none (its
//! `<module>-webgpu` module, which draws with WebGPU only and is smaller: fork patch R50).
//! The template's page loads the second where the browser has a WebGPU adapter.
//!
//! `--page-only` assembles the page again around the modules the last build left in the
//! dist, without building: for work on the template or an app's shell.
//!
//! An app's `web/app.json` may name features of its own that every browser build turns on
//! (`"features"`; the LAM ASM example's `browser-text`: text shaped and drawn by the page,
//! fork patch R59). `--without <feature>` leaves one of them out, for comparison, and
//! `--features <a,b>` adds others (`--features gpui_platform/browser-text` on the gallery).
//!
//! An app whose `web/app.json` sets `"split": true` has its pages built as lazy chunks in a
//! release build (`rustryx_web::split`). `--no-split` builds it as one module, for
//! comparison; `--split` splits an app whose `app.json` does not ask for it. The gallery is
//! never split.
//!
//! The dev server (for local testing only) serves the built files, and can forward an app's
//! server paths to its backend running locally (`rustryx_web::serve`): `web/app.json`'s
//! `"dev_proxy"`, `--proxy <url>`, `--proxy-paths /a,/b`, `--no-proxy`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rustryx_web::build::{self, CHECK_PROFILE, Module, RELEASE_PROFILE, TARGET};
use rustryx_web::{App, BuildOptions, serve, value};

use crate::workspace_root;

/// The gallery's package and binary.
const GALLERY: &str = "rustryx-gallery";

pub fn run(args: &[String]) -> Result<()> {
    let serve = !args.iter().any(|a| a == "--no-serve");
    let port = value(args, "--port")
        .map(|p| p.parse::<u16>())
        .transpose()
        .context("--port takes a number")?
        .unwrap_or(8080);
    let root = workspace_root();
    let options = BuildOptions::from_args(args);
    match value(args, "--app") {
        None | Some("gallery") => gallery(&root, &options, args, serve.then_some(port)),
        Some(name) => example(&root, name, options, args, serve.then_some(port)),
    }
}

/// An example with a `web/app.json`, `examples/<name>`: rustryx-web's build into
/// `target/web/<name>`.
fn example(
    root: &Path,
    name: &str,
    mut options: BuildOptions,
    args: &[String],
    serve_on: Option<u16>,
) -> Result<()> {
    let dir = root.join("examples").join(name);
    let config_path = dir.join("web").join("app.json");
    if !config_path.is_file() {
        bail!(
            "no {} (--app takes an example with one)",
            config_path.display()
        );
    }
    let app = App::load(&dir.join("Cargo.toml"))?;
    options.out = Some(root.join("target/web").join(name));
    // Settled before the build, so a wrong setting does not wait for one.
    let proxy = match serve_on {
        Some(_) => serve::proxy_settings(args, Some(&app.config))?,
        None => None,
    };
    let built = rustryx_web::build(&app, &options)?;
    if let Some(port) = serve_on {
        serve::serve_dir(&built.dist, port, proxy)?;
    }
    Ok(())
}

/// The gallery, into `apps/gallery/dist` with its own page (`apps/gallery/web/index.html`).
fn gallery(
    root: &Path,
    options: &BuildOptions,
    args: &[String],
    serve_on: Option<u16>,
) -> Result<()> {
    if options.force_split {
        bail!(
            "--split takes --release (the splitter reads the whole-program LTO build) and an --app, and not --no-split"
        );
    }
    let proxy = match serve_on {
        Some(_) => serve::proxy_settings(args, None)?,
        None => None,
    };
    if options.check && options.release {
        bail!("--check is the quick build for checks: it does not take --release");
    }
    let profile = if options.release {
        RELEASE_PROFILE
    } else if options.check {
        CHECK_PROFILE
    } else {
        "debug"
    };
    let check_config = if options.check {
        build::check_config(&fs::read_to_string(root.join("Cargo.toml"))?)
    } else {
        Vec::new()
    };
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .map(|dir| {
            if dir.is_absolute() {
                dir
            } else {
                root.join(dir)
            }
        })
        .unwrap_or_else(|| root.join("target"));
    let wasm = target_dir
        .join(TARGET)
        .join(profile)
        .join(format!("{GALLERY}.wasm"));
    let dist = root.join("apps/gallery/dist");
    fs::create_dir_all(&dist)?;
    if !options.page_only {
        build::check_wasm_bindgen(&root.join("Cargo.lock"))?;
        build::build_module(&Module {
            workspace_root: root,
            package: GALLERY,
            bin: GALLERY,
            features: &options.features,
            default_features: true,
            release: options.release,
            check: options.check,
            split: false,
            wasm: &wasm,
            dist: &dist,
            name: GALLERY.to_string(),
            config: &check_config,
        })?;
    }
    let gpui_web = crate::gpui_src::package_dir("gpui_wgpu")?.map(|dir| dir.join("web"));
    build::copy_webgl_prewarm(&dist, gpui_web.as_deref())?;
    fs::copy(
        root.join("apps/gallery/web/index.html"),
        dist.join("index.html"),
    )?;
    build::report(&dist, &[GALLERY.to_string()])?;
    if let Some(port) = serve_on {
        serve::serve_dir(&dist, port, proxy)?;
    }
    Ok(())
}
