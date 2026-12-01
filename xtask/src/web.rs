//! Builds an app for `wasm32-unknown-unknown` and serves it: the gallery (the default), or
//! an example with a `web/app.json` (`--app lam-asm`), whose page is the web template's
//! (`tools/web-template`: a web app manifest and icons, a service worker for an offline start
//! and Web Push, a splash with the download's progress).
//!
//! `--release` builds with the `wasm-release` profile (sized for phones: see the workspace's
//! `Cargo.toml`), then runs `wasm-opt -Oz` over the module when Binaryen's `wasm-opt` is
//! installed (on `PATH`, or named by `WASM_OPT`); it isn't required. A release build also
//! writes the linker's map beside cargo's module (`<bin>.map`), which
//! `tools/wasm-size.mjs --map` reads to say what the module's data is.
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
}

impl App {
    fn gallery(root: &Path) -> App {
        App {
            package: "rustryx-gallery".into(),
            bin: "rustryx-gallery".into(),
            dist: root.join("apps/gallery/dist"),
            pwa: None,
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
            pwa: Some((web, config)),
        })
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let release = args.iter().any(|a| a == "--release");
    let serve = !args.iter().any(|a| a == "--no-serve");
    let port = value(args, "--port")
        .map(|p| p.parse::<u16>())
        .transpose()
        .context("--port takes a number")?
        .unwrap_or(8080);
    let root = workspace_root();
    let app = match value(args, "--app") {
        None | Some("gallery") => App::gallery(&root),
        Some(name) => App::example(&root, name)?,
    };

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

    let mut build = Command::new(env_or("CARGO", "cargo"));
    build.current_dir(&root).args([
        // `rustc`, not `build`: a release build passes the linker a flag of its own.
        "rustc",
        "-p",
        &app.package,
        "--bin",
        &app.bin,
        "--target",
        TARGET,
    ]);
    if release {
        build.args(["--profile", RELEASE_PROFILE]);
        // The link map: every piece of the module's data with its size and symbol, for
        // `tools/wasm-size.mjs --map`. Always written, so asking for a size report never
        // changes the build's flags (and so never links the module again).
        let mut map = std::ffi::OsString::from("link-arg=--Map=");
        map.push(wasm.with_extension("map"));
        build.arg("--").arg("-C").arg(map);
    }
    status(&mut build, "cargo rustc")?;

    fs::create_dir_all(&app.dist)?;
    let mut bindgen = Command::new("wasm-bindgen");
    bindgen
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&app.dist);
    if release {
        // The function names and the producers: what `strip` would take, once wasm-bindgen
        // has read the module's features.
        bindgen.args(["--remove-name-section", "--remove-producers-section"]);
    }
    bindgen.arg(&wasm);
    status(
        &mut bindgen,
        "wasm-bindgen (install: cargo install wasm-bindgen-cli --version <Cargo.lock version>)",
    )?;
    let module = app.dist.join(format!("{}_bg.wasm", app.bin));
    if release {
        optimize(&module)?;
    }
    match &app.pwa {
        Some((web, config)) => {
            crate::web_template::assemble(&root, web, config, &app.bin, &app.dist)?
        }
        None => {
            fs::copy(
                root.join("apps/gallery/web/index.html"),
                app.dist.join("index.html"),
            )?;
        }
    }
    let bytes = fs::metadata(&module)?.len();
    println!(
        "built {} ({:.2} MB of wasm, uncompressed)",
        app.dist.display(),
        bytes as f64 / 1_048_576.
    );

    if serve {
        serve_dir(&app.dist, port)?;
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
fn wasm_opt() -> Option<PathBuf> {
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

/// Shrinks the module in place with `wasm-opt -Oz` when it is installed, with the
/// WebAssembly features Rust's `wasm32-unknown-unknown` target emits.
fn optimize(module: &Path) -> Result<()> {
    let Some(wasm_opt) = wasm_opt() else {
        println!(
            "wasm-opt isn't installed (Binaryen; or set WASM_OPT): the module is left as rustc made it"
        );
        return Ok(());
    };
    let before = fs::metadata(module)?.len();
    let optimized = module.with_extension("opt.wasm");
    let mut command = Command::new(&wasm_opt);
    command
        .arg("-Oz")
        .args([
            "--enable-bulk-memory",
            "--enable-nontrapping-float-to-int",
            "--enable-sign-ext",
            "--enable-mutable-globals",
            "--enable-reference-types",
            "--enable-multivalue",
        ])
        .arg(module)
        .arg("-o")
        .arg(&optimized);
    status(&mut command, "wasm-opt")?;
    fs::rename(&optimized, module)?;
    let after = fs::metadata(module)?.len();
    println!(
        "wasm-opt -Oz: {:.2} MB to {:.2} MB",
        before as f64 / 1_048_576.,
        after as f64 / 1_048_576.
    );
    Ok(())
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
