//! The browser build: cargo for `wasm32-unknown-unknown`, wasm-bindgen, the splitter when the
//! app's `web/app.json` asks, and `wasm-opt` when it is installed; then the web template's
//! page around the modules.
//!
//! `release` builds with the `wasm-release` profile (sized for phones), then runs `wasm-opt -O1`
//! over the module when Binaryen's `wasm-opt` is installed (on `PATH`, or named by `WASM_OPT`);
//! it isn't required. An app whose workspace has no `[profile.wasm-release]` gets Rustryx's,
//! passed to cargo as `--config`. A release build also writes the linker's map beside cargo's
//! module (`<bin>.map`), which `tools/wasm-size.mjs --map` reads to say what the module's
//! data is.
//!
//! An app whose `web/app.json` sets `"webgpu_module": true` is built twice in release: with
//! its default features (the module with the WebGL2 fallback) and with none (its
//! `<module>-webgpu` module, which draws with WebGPU only and is smaller: fork patch R50).
//! The template's page loads the second where the browser has a WebGPU adapter.
//!
//! `page_only` assembles the page again around the modules the last build left in the dist,
//! without building: for work on the template or an app's shell.
//!
//! An app's `web/app.json` may name features of its own that every browser build turns on
//! (`"features"`; the LAM ASM example's `browser-text`: text shaped and drawn by the page,
//! fork patch R59). `without` leaves some of them out, for comparison, and `features` adds
//! others.
//!
//! An app whose `web/app.json` sets `"split": true` has its pages built as lazy chunks in a
//! release build: the app's `split` feature marks its split points, and the splitter moves
//! each into a module of its own that the page fetches when the app first reaches it
//! ([`crate::split`]). `no_split` builds it as one module, for comparison; `force_split`
//! splits an app whose `app.json` does not ask for it.
//!
//! The build is single-threaded (`gpui_platform` without `multithreaded`), so it runs on
//! stable Rust and needs no cross-origin isolation headers.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::App;

/// The browser's target.
pub const TARGET: &str = "wasm32-unknown-unknown";
/// The size-tuned release profile.
pub const RELEASE_PROFILE: &str = "wasm-release";
/// The quick profile of `--check` (a build that checks the app builds and runs, never one to ship or measure): `release` without LTO, at
/// opt-level 1, in 16 incremental codegen units. After a one-line edit about 22 s where `--release` took about 180 s (LAM ASM's UI, 2026-12-17).
pub const CHECK_PROFILE: &str = "wasm-check";
/// What the WebGPU-only module's files are called after the app's: `<bin>-webgpu.js`.
pub const WEBGPU_SUFFIX: &str = "-webgpu";

/// Rustryx's workspace manifest, for its `[profile.wasm-release]`.
const RUSTRYX_WORKSPACE: &str = include_str!("../../../Cargo.toml");

/// How to build an app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildOptions {
    /// The `wasm-release` profile, `wasm-opt`, the WebGPU-only module and the split.
    pub release: bool,
    /// The quick `wasm-check` profile (`--check`): one module, no split, no `wasm-opt`, into
    /// `<target>/web-check/<package>`, so it is never taken for the build that ships.
    pub check: bool,
    /// Split an app whose `app.json` does not ask for it (`--split`).
    pub force_split: bool,
    /// Build an app whose `app.json` asks for a split as one module (`--no-split`).
    pub no_split: bool,
    /// Assemble the page around the modules already in the dist, without building.
    pub page_only: bool,
    /// Features of `app.json`'s list to leave out (`--without <feature>`, repeatable).
    pub without: Vec<String>,
    /// Features to add (`--features a,b`).
    pub features: Vec<String>,
    /// Where the page goes; `<target>/web/<package>` unless given.
    pub out: Option<PathBuf>,
}

impl BuildOptions {
    /// The build's flags in a command line: `--release`, `--split`, `--no-split`,
    /// `--page-only`, `--without <feature>` and `--features <a,b>` (`--out` is the caller's
    /// to read, relative to its own directory).
    pub fn from_args(args: &[String]) -> BuildOptions {
        let flag = |name: &str| args.iter().any(|a| a == name);
        BuildOptions {
            release: flag("--release"),
            check: flag("--check"),
            force_split: flag("--split"),
            no_split: flag("--no-split"),
            page_only: flag("--page-only"),
            without: args
                .windows(2)
                .filter(|pair| pair[0] == "--without")
                .map(|pair| pair[1].clone())
                .collect(),
            features: crate::value(args, "--features")
                .map(|list| {
                    list.split(',')
                        .map(str::trim)
                        .filter(|feature| !feature.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            out: None,
        }
    }

    /// Whether a release build of `app` is split, and a `--split` that cannot be.
    fn split(&self, app_asks: bool) -> Result<bool> {
        if self.force_split && (!self.release || self.no_split) {
            bail!(
                "--split takes --release (the splitter reads the whole-program LTO build), and not --no-split"
            );
        }
        Ok(self.release && !self.no_split && (app_asks || self.force_split))
    }
}

/// What a build wrote.
#[derive(Clone, Debug)]
pub struct Built {
    /// The page and its files.
    pub dist: PathBuf,
    /// The modules in it (`<name>.js` and `<name>_bg.wasm`), the WebGPU-only one first.
    pub modules: Vec<String>,
}

/// Builds `app` for the browser and writes its page around the modules in the dist.
pub fn build(app: &App, options: &BuildOptions) -> Result<Built> {
    let mut features = app.features.clone();
    features.retain(|feature| !options.without.contains(feature));
    features.extend(options.features.iter().cloned());
    if options.check && (options.release || options.force_split) {
        bail!(
            "--check is the quick build for checks (one module, never shipped or measured): it takes neither --release nor --split"
        );
    }
    let split = options.split(app.split)?;
    let dist = options.out.clone().unwrap_or_else(|| {
        app.target_dir
            .join(if options.check { "web-check" } else { "web" })
            .join(&app.package)
    });
    let profile = if options.release {
        RELEASE_PROFILE
    } else if options.check {
        CHECK_PROFILE
    } else {
        "debug"
    };
    let wasm = app
        .target_dir
        .join(TARGET)
        .join(profile)
        .join(format!("{}.wasm", app.bin));
    if !options.page_only {
        // Before the build, so a CLI of another version does not wait for one.
        check_wasm_bindgen(&app.workspace_root.join("Cargo.lock"))?;
    }
    let config = if options.release && !options.page_only {
        wasm_release_config(&app.workspace_root.join("Cargo.toml"))?
    } else if options.check && !options.page_only {
        check_config(&fs::read_to_string(app.workspace_root.join("Cargo.toml"))?)
    } else {
        Vec::new()
    };

    fs::create_dir_all(&dist)?;
    // The WebGPU-only module first, so cargo's own output (`<bin>.wasm`, `<bin>.map`) ends
    // as the default build's, which is what CI and `tools/wasm-size.mjs` read.
    let webgpu = options.release && app.webgpu_module;
    let webgpu_name = format!("{}{WEBGPU_SUFFIX}", app.bin);
    let mut modules = Vec::new();
    if webgpu {
        modules.push(webgpu_name.clone());
    }
    modules.push(app.bin.clone());
    if !options.page_only {
        let module = |name: &'_ str, default_features: bool| Module {
            workspace_root: &app.workspace_root,
            package: &app.package,
            bin: &app.bin,
            features: &features,
            default_features,
            release: options.release,
            check: options.check,
            split,
            wasm: &wasm,
            dist: &dist,
            name: name.to_string(),
            config: &config,
        };
        if webgpu {
            build_module(&module(&webgpu_name, false))?;
            // Kept beside cargo's output for the size report.
            fs::copy(&wasm, wasm.with_file_name(format!("{webgpu_name}.wasm")))?;
        }
        build_module(&module(&app.bin, true))?;
    }
    copy_webgl_prewarm(&dist, app.gpui_web.as_deref())?;
    crate::template::assemble(
        &app.web,
        &app.config,
        &app.bin,
        webgpu.then_some(webgpu_name.as_str()),
        &dist,
    )?;
    report(&dist, &modules)?;
    Ok(Built { dist, modules })
}

/// Prints each module's size.
pub fn report(dist: &Path, modules: &[String]) -> Result<()> {
    for name in modules {
        let bytes = fs::metadata(dist.join(format!("{name}_bg.wasm")))?.len();
        println!(
            "built {}: {name}_bg.wasm, {:.2} MB uncompressed",
            dist.display(),
            bytes as f64 / 1_048_576.
        );
    }
    Ok(())
}

/// GPUI's WebGL2 programs and what compiles them ahead (fork patch R67, gpui_wgpu's `web/`):
/// a page about to load a module with the WebGL2 fallback compiles the programs while it
/// downloads (`gpui-webgl-prewarm.js` with `gpui-webgl-programs.json`), and the renderer
/// finds them in the browser's program cache. `gpui_web` is gpui_wgpu's `web/` folder in the
/// app's graph; a GPUI without the files leaves the page's prewarm nothing to fetch, which it
/// lets pass.
pub fn copy_webgl_prewarm(dist: &Path, gpui_web: Option<&Path>) -> Result<()> {
    for (from, to) in [
        ("webgl_prewarm.js", "gpui-webgl-prewarm.js"),
        ("webgl_programs.json", "gpui-webgl-programs.json"),
    ] {
        match gpui_web
            .map(|dir| dir.join(from))
            .filter(|path| path.exists())
        {
            Some(source) => {
                fs::copy(&source, dist.join(to))?;
            }
            None => {
                let _ = fs::remove_file(dist.join(to));
            }
        }
    }
    Ok(())
}

/// One module of a build: the package's binary built with its default features (or none),
/// and wasm-bindgen's output named `name` in `dist`.
#[derive(Clone, Debug)]
pub struct Module<'a> {
    /// Where cargo runs: the workspace's root.
    pub workspace_root: &'a Path,
    pub package: &'a str,
    pub bin: &'a str,
    pub features: &'a [String],
    pub default_features: bool,
    pub release: bool,
    /// The quick `wasm-check` profile ([`CHECK_PROFILE`]).
    pub check: bool,
    pub split: bool,
    /// Cargo's output, `<target>/wasm32-unknown-unknown/<profile>/<bin>.wasm`.
    pub wasm: &'a Path,
    pub dist: &'a Path,
    pub name: String,
    /// Settings for cargo's `--config` (the `wasm-release` profile of an app without one).
    pub config: &'a [String],
}

/// Builds the module and writes wasm-bindgen's `<name>.js` and `<name>_bg.wasm` into the
/// dist; split, also the split modules and their loader ([`crate::split`]).
pub fn build_module(module: &Module) -> Result<()> {
    let Module {
        workspace_root,
        package,
        bin,
        features,
        default_features,
        release,
        check,
        split,
        wasm,
        dist,
        ref name,
        config,
    } = *module;
    let mut build = cargo(workspace_root);
    build.args([
        // `rustc`, not `build`: a release build passes the linker a flag of its own.
        "rustc", "-p", package, "--bin", bin, "--target", TARGET,
    ]);
    if !default_features {
        build.arg("--no-default-features");
    }
    let mut features = features.to_vec();
    if split {
        features.push("split".into());
    }
    if !features.is_empty() {
        build.args(["--features", &features.join(",")]);
    }
    for setting in config {
        build.args(["--config", setting]);
    }
    if release {
        build.args(["--profile", RELEASE_PROFILE]);
        // The link map: every piece of the module's data with its size and symbol, for
        // `tools/wasm-size.mjs --map`. Always written, so asking for a size report never
        // changes the build's flags (and so never links the module again).
        let mut map = std::ffi::OsString::from("link-arg=--Map=");
        map.push(wasm.with_file_name(format!("{name}.map")));
        build.arg("--").arg("-C").arg(map);
        if split {
            // The relocations: the splitter's call graph, which wasm-opt drops afterwards.
            // And no string merging (wasm-ld's `-O0`; rustc passes `-O2`): a merged string
            // serves symbols on both sides of a split, and the splitter, which zeroes in the
            // main module what only split modules use, would zero bytes the main module
            // reads until the split module loads (measured: 62 bytes of 12 strings, which
            // broke naga's GLSL in the WebGL2 module).
            build.args(["-C", "link-arg=--emit-relocs", "-C", "link-arg=-O0"]);
        }
    }
    if check {
        build.args(["--profile", CHECK_PROFILE]);
    }
    status(&mut build, "cargo rustc")?;

    let mut bindgen = Command::new("wasm-bindgen");
    bindgen
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(dist)
        .arg("--out-name")
        .arg(name);
    if split {
        // The splitter matches functions by name across wasm-bindgen (so they stay as rustc
        // mangled them: wasm-bindgen would demangle the copy it writes), and finds the split
        // points by the exports lld made; wasm-opt drops the names afterwards.
        bindgen.args([
            "--keep-lld-exports",
            "--no-demangle",
            "--remove-producers-section",
        ]);
    } else if release {
        // The function names and the producers: what `strip` would take, once wasm-bindgen
        // has read the module's features.
        bindgen.args(["--remove-name-section", "--remove-producers-section"]);
    }
    bindgen.arg(wasm);
    status(
        &mut bindgen,
        "wasm-bindgen (install: cargo install wasm-bindgen-cli --version <Cargo.lock version>)",
    )?;
    // A split build's modules from before, which this build replaces or drops.
    crate::split::remove_outputs(dist, name)?;
    if split {
        crate::split::split(wasm, dist, name)?;
    } else if release {
        optimize(&dist.join(format!("{name}_bg.wasm")))?;
    }
    Ok(())
}

/// Cargo, run in `dir` on the toolchain that directory's `rust-toolchain.toml` names (not the
/// one this program was started on, which a `cargo run` names in `RUSTUP_TOOLCHAIN`).
pub fn cargo(dir: &Path) -> Command {
    let mut command = Command::new("cargo");
    command.current_dir(dir).env_remove("RUSTUP_TOOLCHAIN");
    command
}

/// The versions of a package in a `Cargo.lock`.
pub fn locked_versions(lock: &str, package: &str) -> Vec<String> {
    let mut versions = Vec::new();
    let mut name = None;
    for line in lock.lines().map(str::trim) {
        if line == "[[package]]" {
            name = None;
        } else if let Some(value) = line.strip_prefix("name = ") {
            name = Some(value.trim_matches('"').to_string());
        } else if let Some(value) = line.strip_prefix("version = ")
            && name.as_deref() == Some(package)
        {
            versions.push(value.trim_matches('"').to_string());
        }
    }
    versions
}

/// Fails unless the wasm-bindgen CLI on `PATH` is the version of the wasm-bindgen library in
/// `lock`: the CLI reads what the library wrote into the module, and another version cannot.
pub fn check_wasm_bindgen(lock: &Path) -> Result<()> {
    let text = fs::read_to_string(lock).with_context(|| {
        format!(
            "reading {} (the wasm-bindgen CLI must be the version it locks)",
            lock.display()
        )
    })?;
    let locked = match locked_versions(&text, "wasm-bindgen").as_slice() {
        [] => bail!(
            "{} has no wasm-bindgen: the app does not build for the browser (is rustryx one of its dependencies?)",
            lock.display()
        ),
        [one] => one.clone(),
        many => bail!(
            "{} has wasm-bindgen at {}: it needs one version, which the wasm-bindgen CLI must equal",
            lock.display(),
            many.join(" and ")
        ),
    };
    let install = format!("cargo install wasm-bindgen-cli --version {locked} --locked");
    let installed = match Command::new("wasm-bindgen").arg("--version").output() {
        Ok(output) if output.status.success() => {
            installed_version(&String::from_utf8_lossy(&output.stdout))
        }
        _ => bail!(
            "the wasm-bindgen CLI is not installed (or not on PATH); {} has wasm-bindgen {locked}, so install that version: {install}",
            lock.display()
        ),
    };
    if installed.as_deref() != Some(locked.as_str()) {
        bail!(
            "the wasm-bindgen CLI is {}, and {} has wasm-bindgen {locked}: they must be the same version (the CLI reads what the library wrote into the module). Install the lock's: {install}",
            installed.as_deref().unwrap_or("of an unknown version"),
            lock.display()
        );
    }
    Ok(())
}

/// The version in `wasm-bindgen --version`'s answer (`wasm-bindgen 0.2.130`).
fn installed_version(answer: &str) -> Option<String> {
    let mut words = answer.split_whitespace();
    (words.next() == Some("wasm-bindgen"))
        .then(|| words.next())
        .flatten()
        .map(str::to_string)
}

/// Cargo's `--config` settings for the `wasm-release` profile when the workspace's manifest
/// has none: Rustryx's (its `Cargo.toml` says why each is set). None when it has its own.
pub fn wasm_release_config(manifest: &Path) -> Result<Vec<String>> {
    let text =
        fs::read_to_string(manifest).with_context(|| format!("reading {}", manifest.display()))?;
    let settings = profile_settings(&text, RUSTRYX_WORKSPACE);
    if !settings.is_empty() {
        println!(
            "{} has no [profile.{RELEASE_PROFILE}]: building with Rustryx's ({}); copy the section from Rustryx's Cargo.toml to change it",
            manifest.display(),
            settings
                .iter()
                .map(|setting| setting.trim_start_matches("profile.wasm-release."))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    Ok(settings)
}

/// Cargo's `--config` settings for the `wasm-check` profile ([`CHECK_PROFILE`]) when the workspace's manifest has none: `release` without
/// LTO, at opt-level 1, in 16 incremental codegen units, no debug info.
pub fn check_config(manifest: &str) -> Vec<String> {
    let header = format!("[profile.{CHECK_PROFILE}]");
    if manifest.lines().any(|line| line.trim() == header) {
        return Vec::new();
    }
    [
        "inherits=\"release\"",
        "opt-level=1",
        "lto=false",
        "codegen-units=16",
        "incremental=true",
        "debug=false",
        "panic=\"abort\"",
    ]
    .iter()
    .map(|setting| format!("profile.{CHECK_PROFILE}.{setting}"))
    .collect()
}

/// `ours`'s `[profile.wasm-release]` as `--config` settings, unless `manifest` has the section.
fn profile_settings(manifest: &str, ours: &str) -> Vec<String> {
    let header = format!("[profile.{RELEASE_PROFILE}]");
    if manifest.lines().any(|line| line.trim() == header) {
        return Vec::new();
    }
    let mut settings = Vec::new();
    let mut inside = false;
    for line in ours.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
        } else if inside
            && !line.is_empty()
            && !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            settings.push(format!(
                "profile.{RELEASE_PROFILE}.{}={}",
                key.trim(),
                value.trim()
            ));
        }
    }
    settings
}

/// Binaryen's `wasm-opt`, if installed: `WASM_OPT`, else on `PATH`.
pub fn wasm_opt() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("WASM_OPT").map(PathBuf::from) {
        return path.is_file().then_some(path);
    }
    let name = if cfg!(windows) {
        "wasm-opt.exe"
    } else {
        "wasm-opt"
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

/// Shrinks the module in place with `wasm-opt -O1` when it is installed, with the
/// WebAssembly features Rust's `wasm32-unknown-unknown` target emits. `-O1`, not `-Oz`:
/// what a visitor downloads is the brotli of the module, and rustc's `opt-level = "z"` with
/// whole-program LTO already did what shows there. Measured on the LAM ASM example's
/// modules (2026-12-03, Binaryen 133): `-Oz` cut 0.7 MB raw but added 11 and 19 KB with
/// brotli; `-Os` and `-O2` added 3 to 7 KB; `-O1` took 8 and 9 KB off and 0.3 MB raw.
pub fn optimize(module: &Path) -> Result<()> {
    let Some(wasm_opt) = wasm_opt() else {
        println!(
            "wasm-opt isn't installed (Binaryen; or set WASM_OPT): the module is left as rustc made it"
        );
        return Ok(());
    };
    let before = fs::metadata(module)?.len();
    let optimized = module.with_extension("opt.wasm");
    run_wasm_opt(&wasm_opt, module, &optimized, &[])?;
    fs::rename(&optimized, module)?;
    let after = fs::metadata(module)?.len();
    println!(
        "wasm-opt -O1: {:.2} MB to {:.2} MB",
        before as f64 / 1_048_576.,
        after as f64 / 1_048_576.
    );
    Ok(())
}

/// `wasm-opt -O1` from `input` to `output`, with the WebAssembly features Rust's
/// `wasm32-unknown-unknown` target emits, and `extra` arguments (`-g` keeps the names).
pub fn run_wasm_opt(wasm_opt: &Path, input: &Path, output: &Path, extra: &[&str]) -> Result<()> {
    let mut command = Command::new(wasm_opt);
    command
        .arg("-O1")
        .args([
            "--enable-bulk-memory",
            "--enable-nontrapping-float-to-int",
            "--enable-sign-ext",
            "--enable-mutable-globals",
            "--enable-reference-types",
            "--enable-multivalue",
        ])
        .args(extra)
        .arg(input)
        .arg("-o")
        .arg(output);
    status(&mut command, "wasm-opt")
}

/// Runs `command`, failing with `what` when it fails.
pub fn status(command: &mut Command, what: &str) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("failed to start {what}"))?;
    if !status.success() {
        bail!("{what} failed with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    /// `--check`: its own flag, never split, and a profile of its own unless the app's workspace defines one.
    #[test]
    fn the_check_build_is_its_own() {
        let check = BuildOptions::from_args(&args(&["--check"]));
        assert!(check.check && !check.release);
        assert!(!check.split(true).unwrap(), "a check build is one module");
        let settings = check_config("[workspace]\n");
        assert!(settings.contains(&"profile.wasm-check.lto=false".to_string()));
        assert!(settings.contains(&"profile.wasm-check.inherits=\"release\"".to_string()));
        assert!(check_config("[profile.wasm-check]\nopt-level = 2\n").is_empty());
    }

    #[test]
    fn the_flags_make_the_options() {
        let options = BuildOptions::from_args(&args(&[
            "--release",
            "--without",
            "browser-text",
            "--features",
            "a, b,",
            "--no-split",
        ]));
        assert_eq!(
            options,
            BuildOptions {
                release: true,
                no_split: true,
                without: vec!["browser-text".into()],
                features: vec!["a".into(), "b".into()],
                ..BuildOptions::default()
            }
        );
        // A split is a release build's, asked for by the app or the flag, and --no-split wins.
        assert!(options.split(true).is_ok_and(|split| !split));
        let release = BuildOptions::from_args(&args(&["--release"]));
        assert!(release.split(true).unwrap() && !release.split(false).unwrap());
        assert!(!BuildOptions::default().split(true).unwrap());
        let forced = BuildOptions::from_args(&args(&["--release", "--split"]));
        assert!(forced.split(false).unwrap());
        assert!(
            BuildOptions::from_args(&args(&["--split"]))
                .split(false)
                .is_err()
        );
        assert!(
            BuildOptions::from_args(&args(&["--release", "--split", "--no-split"]))
                .split(true)
                .is_err()
        );
    }

    #[test]
    fn the_locks_wasm_bindgen_is_read() {
        let lock = "version = 4\n\n[[package]]\nname = \"wasm-bindgen\"\nversion = \"0.2.130\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n[[package]]\nname = \"wasm-bindgen-macro\"\nversion = \"0.2.130\"\n";
        assert_eq!(locked_versions(lock, "wasm-bindgen"), ["0.2.130"]);
        assert_eq!(
            locked_versions(&lock.replace('\n', "\r\n"), "wasm-bindgen"),
            ["0.2.130"]
        );
        assert!(locked_versions(lock, "wasm-bindgen-cli").is_empty());
        // Ours: one version, the CLI's, as Cargo.toml pins it.
        let ours = include_str!("../../../Cargo.lock");
        let pinned = RUSTRYX_WORKSPACE
            .lines()
            .find_map(|line| line.strip_prefix("wasm-bindgen = \"=")?.strip_suffix('"'))
            .unwrap();
        assert_eq!(locked_versions(ours, "wasm-bindgen"), [pinned]);
        assert_eq!(
            installed_version("wasm-bindgen 0.2.130\n").as_deref(),
            Some("0.2.130")
        );
        assert_eq!(installed_version("something else 1.0"), None);
    }

    #[test]
    fn an_app_without_the_profile_gets_ours() {
        let settings = profile_settings("[package]\nname = \"app\"\n", RUSTRYX_WORKSPACE);
        for setting in [
            "profile.wasm-release.inherits=\"release\"",
            "profile.wasm-release.opt-level=\"z\"",
            "profile.wasm-release.lto=\"fat\"",
            "profile.wasm-release.codegen-units=1",
            "profile.wasm-release.panic=\"abort\"",
        ] {
            assert!(
                settings.iter().any(|s| s == setting),
                "{setting} in {settings:?}"
            );
        }
        assert!(settings.iter().all(|s| !s.contains('#')));
        // Ours has the section, and so does an app with its own.
        assert!(profile_settings(RUSTRYX_WORKSPACE, RUSTRYX_WORKSPACE).is_empty());
        assert!(
            profile_settings(
                "[profile.wasm-release]\ninherits = \"release\"\n",
                RUSTRYX_WORKSPACE
            )
            .is_empty()
        );
    }
}
