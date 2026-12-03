//! Builds an app for `wasm32-unknown-unknown` and serves it: the gallery (the default), or
//! an example with a `web/app.json` (`--app lam-asm`), whose page is the web template's
//! (`tools/web-template`: a web app manifest and icons, a service worker for an offline start
//! and Web Push, a splash with the download's progress).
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
//! release build: the app's `split` feature marks its split points, and the splitter moves
//! each into a module of its own that the page fetches when the app first reaches it
//! (`web_split`). `--no-split` builds it as one module, for comparison; `--split` splits an
//! app whose `app.json` does not ask for it. The gallery is never split.
//!
//! The build is single-threaded (`gpui_platform` without `multithreaded`), so it runs on
//! stable Rust and needs no cross-origin isolation headers.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::workspace_root;

const TARGET: &str = "wasm32-unknown-unknown";
/// The size-tuned release profile.
pub const RELEASE_PROFILE: &str = "wasm-release";

/// What to build and where its page comes from.
struct App {
    package: String,
    bin: String,
    dist: PathBuf,
    /// The app's web template settings (`web/app.json`); the gallery has its own page.
    pwa: Option<(PathBuf, serde_json::Value)>,
    /// Whether a release build also makes the WebGPU-only module (`"webgpu_module": true`).
    webgpu_module: bool,
    /// Whether a release build splits the app's pages into lazy chunks (`"split": true`).
    split: bool,
    /// Features every browser build of the app turns on (`"features"`).
    features: Vec<String>,
}

impl App {
    fn gallery(root: &Path) -> App {
        App {
            package: "rustryx-gallery".into(),
            bin: "rustryx-gallery".into(),
            dist: root.join("apps/gallery/dist"),
            pwa: None,
            webgpu_module: false,
            split: false,
            features: Vec::new(),
        }
    }

    /// An example with a `web/app.json`: `examples/<name>`.
    fn example(root: &Path, name: &str) -> Result<App> {
        let web = root.join("examples").join(name).join("web");
        let config_path = web.join("app.json");
        let text = fs::read_to_string(&config_path).with_context(|| {
            format!(
                "no {} (--app takes an example with one)",
                config_path.display()
            )
        })?;
        let config: serde_json::Value = serde_json::from_str(&text)
            .with_context(|| format!("{} isn't JSON", config_path.display()))?;
        let field = |key: &str| {
            config[key]
                .as_str()
                .map(str::to_string)
                .with_context(|| format!("{} has no \"{key}\"", config_path.display()))
        };
        Ok(App {
            package: field("package")?,
            bin: field("bin")?,
            dist: root.join("target/web").join(name),
            webgpu_module: config["webgpu_module"].as_bool().unwrap_or(false),
            split: config["split"].as_bool().unwrap_or(false),
            features: config["features"]
                .as_array()
                .map(|features| {
                    features
                        .iter()
                        .filter_map(|feature| feature.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            pwa: Some((web, config)),
        })
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let release = args.iter().any(|a| a == "--release");
    let force_split = args.iter().any(|a| a == "--split");
    let no_split = args.iter().any(|a| a == "--no-split");
    let serve = !args.iter().any(|a| a == "--no-serve");
    let port = value(args, "--port")
        .map(|p| p.parse::<u16>())
        .transpose()
        .context("--port takes a number")?
        .unwrap_or(8080);
    let root = workspace_root();
    let mut app = match value(args, "--app") {
        None | Some("gallery") => App::gallery(&root),
        Some(name) => App::example(&root, name)?,
    };
    let without: Vec<&str> = args
        .windows(2)
        .filter(|pair| pair[0] == "--without")
        .map(|pair| pair[1].as_str())
        .collect();
    app.features
        .retain(|feature| !without.contains(&feature.as_str()));
    if let Some(extra) = value(args, "--features") {
        app.features.extend(
            extra
                .split(',')
                .map(str::trim)
                .filter(|feature| !feature.is_empty())
                .map(str::to_string),
        );
    }
    if force_split && (!release || app.pwa.is_none() || no_split) {
        bail!(
            "--split takes --release (the splitter reads the whole-program LTO build) and an --app, and not --no-split"
        );
    }
    let split = release && !no_split && (app.split || force_split);

    let profile = if release { RELEASE_PROFILE } else { "debug" };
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
        .join(format!("{}.wasm", app.bin));

    fs::create_dir_all(&app.dist)?;
    // The WebGPU-only module first, so cargo's own output (`<bin>.wasm`, `<bin>.map`) ends
    // as the default build's, which is what CI and `tools/wasm-size.mjs` read.
    let webgpu = release && app.webgpu_module;
    let page_only = args.iter().any(|a| a == "--page-only");
    let mut modules = Vec::new();
    if page_only {
        if webgpu {
            modules.push(format!("{}{WEBGPU_SUFFIX}", app.bin));
        }
        modules.push(app.bin.clone());
    } else {
        if webgpu {
            let name = format!("{}{WEBGPU_SUFFIX}", app.bin);
            build_module(&root, &app, &wasm, release, split, false, &name)?;
            // Kept beside cargo's output for the size report.
            fs::copy(&wasm, wasm.with_file_name(format!("{name}.wasm")))?;
            modules.push(name);
        }
        build_module(&root, &app, &wasm, release, split, true, &app.bin)?;
        modules.push(app.bin.clone());
    }
    match &app.pwa {
        Some((web, config)) => crate::web_template::assemble(
            &root,
            web,
            config,
            &app.bin,
            webgpu
                .then(|| format!("{}{WEBGPU_SUFFIX}", app.bin))
                .as_deref(),
            &app.dist,
        )?,
        None => {
            fs::copy(
                root.join("apps/gallery/web/index.html"),
                app.dist.join("index.html"),
            )?;
        }
    }
    for name in &modules {
        let bytes = fs::metadata(app.dist.join(format!("{name}_bg.wasm")))?.len();
        println!(
            "built {}: {name}_bg.wasm, {:.2} MB uncompressed",
            app.dist.display(),
            bytes as f64 / 1_048_576.
        );
    }

    if serve {
        serve_dir(&app.dist, port)?;
    }
    Ok(())
}

/// What the WebGPU-only module's files are called after the app's: `<bin>-webgpu.js`.
const WEBGPU_SUFFIX: &str = "-webgpu";

/// Builds the app (with its default features, or with none) and writes wasm-bindgen's
/// `<name>.js` and `<name>_bg.wasm` into its dist; split, also the split modules and their
/// loader (`web_split`).
fn build_module(
    root: &Path,
    app: &App,
    wasm: &Path,
    release: bool,
    split: bool,
    default_features: bool,
    name: &str,
) -> Result<()> {
    let mut build = Command::new(env_or("CARGO", "cargo"));
    build.current_dir(root).args([
        // `rustc`, not `build`: a release build passes the linker a flag of its own.
        "rustc",
        "-p",
        &app.package,
        "--bin",
        &app.bin,
        "--target",
        TARGET,
    ]);
    if !default_features {
        build.arg("--no-default-features");
    }
    let mut features = app.features.clone();
    if split {
        features.push("split".into());
    }
    if !features.is_empty() {
        build.args(["--features", &features.join(",")]);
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
    status(&mut build, "cargo rustc")?;

    let mut bindgen = Command::new("wasm-bindgen");
    bindgen
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&app.dist)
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
    crate::web_split::remove_outputs(&app.dist, name)?;
    if split {
        crate::web_split::split(wasm, &app.dist, name)?;
    } else if release {
        optimize(&app.dist.join(format!("{name}_bg.wasm")))?;
    }
    Ok(())
}

fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// Binaryen's `wasm-opt`, if installed: `WASM_OPT`, else on `PATH`.
pub(crate) fn wasm_opt() -> Option<PathBuf> {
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
fn optimize(module: &Path) -> Result<()> {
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
pub(crate) fn run_wasm_opt(
    wasm_opt: &Path,
    input: &Path,
    output: &Path,
    extra: &[&str],
) -> Result<()> {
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

fn env_or(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_string())
}

fn status(command: &mut Command, what: &str) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("failed to start {what}"))?;
    if !status.success() {
        bail!("{what} failed with {status}");
    }
    Ok(())
}

/// A minimal static file server for local testing only.
fn serve_dir(dir: &Path, port: u16) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .with_context(|| format!("port {port} is in use; pass --port"))?;
    println!("serving http://127.0.0.1:{port}/ (Ctrl+C to stop)");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if let Err(error) = respond(dir, stream) {
            eprintln!("request failed: {error:#}");
        }
    }
    Ok(())
}

fn respond(dir: &Path, mut stream: TcpStream) -> Result<()> {
    let mut request_line = String::new();
    BufReader::new(&stream).read_line(&mut request_line)?;
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    let relative = path.trim_start_matches('/');
    let relative = if relative.is_empty() {
        "index.html"
    } else {
        relative
    };
    if relative.split('/').any(|part| part == "..") {
        return write_response(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
    }
    let file: PathBuf = dir.join(relative);
    match fs::read(&file) {
        Ok(body) => write_response(&mut stream, "200 OK", mime(&file), &body),
        Err(_) => write_response(&mut stream, "404 Not Found", "text/plain", b"not found"),
    }
}

fn mime(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("json") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    }
}

fn write_response(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    Ok(())
}
