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
//!
//! The dev server (for local testing only) serves the built files, and can forward an app's
//! server paths to its backend running locally: `web/app.json`'s `"dev_proxy": {"target":
//! "http://127.0.0.1:8787", "paths": ["/api", "/auth", "/ws"]}` (the target is wrangler dev's
//! address unless it names one; `--proxy <url>` names another, `--proxy-paths /a,/b` other
//! paths, `--no-proxy` turns it off). Every method is forwarded with its headers and body,
//! `Host` becoming the target's (the page's in `X-Forwarded-Host`); answers stream back as
//! they arrive, and a WebSocket passes through once upgraded. Each connection carries one
//! request, so none mixes a forwarded request with a served file.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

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
    // Settled before the build, so a wrong setting does not wait for one.
    let proxy = if serve {
        proxy_settings(args, app.pwa.as_ref().map(|(_, config)| config))?
    } else {
        None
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
    copy_webgl_prewarm(&app.dist)?;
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
        serve_dir(&app.dist, port, proxy)?;
    }
    Ok(())
}

/// GPUI's WebGL2 programs and what compiles them ahead (fork patch R67, gpui_wgpu's `web/`):
/// a page about to load a module with the WebGL2 fallback compiles the programs while it
/// downloads (`gpui-webgl-prewarm.js` with `gpui-webgl-programs.json`), and the renderer
/// finds them in the browser's program cache. A GPUI without the files leaves the page's
/// prewarm nothing to fetch, which it lets pass.
fn copy_webgl_prewarm(dist: &Path) -> Result<()> {
    let dir = crate::gpui_src::package_dir("gpui_wgpu")?.map(|dir| dir.join("web"));
    for (from, to) in [
        ("webgl_prewarm.js", "gpui-webgl-prewarm.js"),
        ("webgl_programs.json", "gpui-webgl-programs.json"),
    ] {
        match dir
            .as_ref()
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

/// wrangler dev's address: where the dev server forwards an app's server paths unless
/// `web/app.json`'s `dev_proxy` or `--proxy` says otherwise.
const DEFAULT_PROXY_TARGET: &str = "http://127.0.0.1:8787";

/// What the dev server forwards to another server, and where: an app's API, sign-in and
/// sockets while its backend runs locally (`web/app.json`'s `dev_proxy`, `--proxy`).
#[derive(Clone, Debug, PartialEq)]
struct Proxy {
    /// The target's `host:port`, which a forwarded request's `Host` becomes.
    authority: String,
    /// The paths it takes, each with one leading slash and none at the end: `/api` takes
    /// `/api` and everything under it, not `/apiary`.
    paths: Vec<String>,
}

impl Proxy {
    fn new(target: &str, paths: &[String]) -> Result<Proxy> {
        let rest = target.trim().strip_prefix("http://").with_context(|| {
            format!(
                "the dev proxy's target {target:?} is not an http:// address (the proxy speaks plain HTTP, as `wrangler dev` serves it)"
            )
        })?;
        let authority = rest.trim_end_matches('/');
        if authority.is_empty() || authority.contains(['/', '?', '#', '@', ' ']) {
            bail!(
                "the dev proxy's target {target:?} is a server's address with no path, such as {DEFAULT_PROXY_TARGET}"
            );
        }
        let authority = match authority.rsplit_once(':') {
            Some((_, port)) if port.parse::<u16>().is_ok() => authority.to_string(),
            _ => format!("{authority}:80"),
        };
        let mut normalized = Vec::new();
        for path in paths {
            let trimmed = path.trim().trim_matches('/');
            if trimmed.is_empty() || trimmed.contains(['?', '#', '*', ' ']) {
                bail!(
                    "the dev proxy takes paths such as \"/api\" (and everything under them), not {path:?}"
                );
            }
            normalized.push(format!("/{trimmed}"));
        }
        Ok(Proxy {
            authority,
            paths: normalized,
        })
    }

    /// Whether it takes a request for `path` (without its query).
    fn takes(&self, path: &str) -> bool {
        self.paths.iter().any(|prefix| {
            path.strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}

/// The dev server's proxy: `web/app.json`'s `dev_proxy` (`{"target": .., "paths": [..]}`,
/// the target wrangler dev's address unless it names one), `--proxy <url>` for another
/// target, `--proxy-paths /a,/b` for other paths, `--no-proxy` for none.
fn proxy_settings(args: &[String], config: Option<&serde_json::Value>) -> Result<Option<Proxy>> {
    if args.iter().any(|a| a == "--no-proxy") {
        return Ok(None);
    }
    let configured = config
        .map(|config| &config["dev_proxy"])
        .filter(|setting| !setting.is_null());
    let paths: Vec<String> = match (value(args, "--proxy-paths"), configured) {
        (Some(list), _) => list.split(',').map(str::to_string).collect(),
        (None, Some(setting)) => setting["paths"]
            .as_array()
            .context("`dev_proxy` in app.json has a list of \"paths\"")?
            .iter()
            .map(|path| {
                path.as_str()
                    .map(str::to_string)
                    .context("`dev_proxy`'s paths in app.json are strings")
            })
            .collect::<Result<_>>()?,
        (None, None) => Vec::new(),
    };
    let configured_target = match configured.map(|setting| &setting["target"]) {
        None | Some(serde_json::Value::Null) => None,
        Some(target) => Some(
            target
                .as_str()
                .context("`dev_proxy`'s target in app.json is an address, as a string")?,
        ),
    };
    let target = value(args, "--proxy").or(configured_target);
    if paths.is_empty() {
        if value(args, "--proxy").is_some() {
            bail!(
                "--proxy forwards the paths web/app.json's dev_proxy lists, or --proxy-paths /api,/auth: there are none"
            );
        }
        return Ok(None);
    }
    Proxy::new(target.unwrap_or(DEFAULT_PROXY_TARGET), &paths).map(Some)
}

/// A small dev server for local testing only: the built files, and with a [`Proxy`] the
/// app's server paths forwarded to its backend. Each connection is one request on a thread
/// of its own, and every answer closes its connection, so a browser never sends a file's
/// request down a forwarded connection, or the other way round.
fn serve_dir(dir: &Path, port: u16, proxy: Option<Proxy>) -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .with_context(|| format!("port {port} is in use; pass --port"))?;
    println!("serving http://127.0.0.1:{port}/ (Ctrl+C to stop)");
    if let Some(proxy) = &proxy {
        println!(
            "forwarding {} to http://{}/ (--proxy <url> for another server, --no-proxy for none)",
            proxy.paths.join(", "),
            proxy.authority
        );
    }
    serve(listener, dir.to_path_buf(), proxy);
    Ok(())
}

fn serve(listener: TcpListener, dir: PathBuf, proxy: Option<Proxy>) {
    let shared = Arc::new((dir, proxy));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || {
            let (dir, proxy) = &*shared;
            if let Err(error) = handle(dir, proxy.as_ref(), stream) {
                eprintln!("request failed: {error:#}");
            }
        });
    }
}

/// A message's headers, by name as sent and value, in order.
type Headers = Vec<(String, String)>;

/// A request's method, target (its path and query) and headers.
struct Head {
    method: String,
    target: String,
    headers: Headers,
}

/// A header's value (the first, by a name in any case).
fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Whether a header's comma-separated tokens include `token` (`Connection: keep-alive,
/// Upgrade`).
fn has_token(headers: &[(String, String)], name: &str, token: &str) -> bool {
    headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case(name))
        .flat_map(|(_, value)| value.split(','))
        .any(|item| item.trim().eq_ignore_ascii_case(token))
}

/// The headers that concern one connection, not the request: a forwarded one sets its own.
const HOP_BY_HOP: [&str; 4] = ["connection", "keep-alive", "proxy-connection", "host"];

/// Reads a request's or an answer's head: its first line and its headers, up to the blank
/// line. `None` when the connection closed before a byte arrived.
fn read_head(reader: &mut impl BufRead) -> Result<Option<(String, Headers)>> {
    let mut first = String::new();
    if reader.read_line(&mut first)? == 0 {
        return Ok(None);
    }
    let mut size = first.len();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            bail!("the connection closed inside a head");
        }
        size += read;
        if size > 64 * 1024 {
            bail!("a head of more than 64 KB");
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .with_context(|| format!("a header without a colon: {line:?}"))?;
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    Ok(Some((first.trim_end().to_string(), headers)))
}

fn handle(dir: &Path, proxy: Option<&Proxy>, stream: TcpStream) -> Result<()> {
    // A connection a browser opened ahead and never used is let go.
    stream.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let (first, headers) = match read_head(&mut reader) {
        Ok(Some(head)) => head,
        Ok(None) => return Ok(()),
        Err(error)
            if error.downcast_ref::<io::Error>().is_some_and(|error| {
                matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                )
            }) =>
        {
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    let mut words = first.split_whitespace();
    let (Some(method), Some(target)) = (words.next(), words.next()) else {
        bail!("a request line without a method and a path: {first:?}");
    };
    let head = Head {
        method: method.to_string(),
        target: target.to_string(),
        headers,
    };
    let path = head.target.split(['?', '#']).next().unwrap_or("/");
    match proxy {
        Some(proxy) if proxy.takes(path) => forward(proxy, &head, reader, stream),
        _ => respond(dir, path, stream),
    }
}

/// Forwards one request to the proxy's target and its answer back: the method, the path,
/// the headers (`Host` the target's, the visitor's in `X-Forwarded-Host`) and the body as
/// it arrives; the answer streams back as the target sends it, and closes the connection. A
/// WebSocket's upgrade instead passes bytes both ways until either side closes.
fn forward(
    proxy: &Proxy,
    head: &Head,
    mut from_client: BufReader<TcpStream>,
    mut client: TcpStream,
) -> Result<()> {
    let upgrade = header(&head.headers, "upgrade").is_some()
        && has_token(&head.headers, "connection", "upgrade");
    let mut target = match TcpStream::connect(&proxy.authority) {
        Ok(target) => target,
        Err(error) => {
            let message = format!(
                "The dev server could not reach http://{}/ for {} ({error}). Is the app's server running (wrangler dev)?",
                proxy.authority, head.target
            );
            return write_response(
                &mut client,
                "502 Bad Gateway",
                "text/plain; charset=utf-8",
                message.as_bytes(),
            );
        }
    };
    // A forwarded body or answer can be slow (a stream, a socket that waits): no timeout.
    client.set_read_timeout(None)?;
    let mut out = format!("{} {} HTTP/1.1\r\n", head.method, head.target);
    for (name, value) in &head.headers {
        let skip = HOP_BY_HOP
            .iter()
            .chain(&["expect"])
            .any(|hop| name.eq_ignore_ascii_case(hop))
            || (!upgrade && name.eq_ignore_ascii_case("upgrade"));
        if !skip {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    out.push_str(&format!("Host: {}\r\n", proxy.authority));
    if let Some(host) = header(&head.headers, "host")
        && header(&head.headers, "x-forwarded-host").is_none()
    {
        out.push_str(&format!(
            "X-Forwarded-Host: {host}\r\nX-Forwarded-Proto: http\r\n"
        ));
    }
    out.push_str(if upgrade {
        "Connection: Upgrade\r\n\r\n"
    } else {
        "Connection: close\r\n\r\n"
    });
    target.write_all(out.as_bytes())?;
    if upgrade {
        tunnel(from_client, client, target);
        return Ok(());
    }
    // A visitor that waits to be told to send its body is told here; the target gets the
    // body without asking (its `Expect` was not forwarded).
    if has_token(&head.headers, "expect", "100-continue") {
        client.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    copy_body(&head.headers, &mut from_client, &mut target, false)?;

    let mut from_target = BufReader::new(target);
    let (status, headers) = loop {
        let Some((status, headers)) = read_head(&mut from_target)? else {
            bail!("{} closed without an answer", proxy.authority);
        };
        // An interim answer (103 Early Hints) is the target's business.
        if !status
            .split_whitespace()
            .nth(1)
            .is_some_and(|code| code.starts_with('1'))
        {
            break (status, headers);
        }
    };
    let mut answer = format!("{status}\r\n");
    for (name, value) in &headers {
        if !HOP_BY_HOP[..3]
            .iter()
            .any(|hop| name.eq_ignore_ascii_case(hop))
        {
            answer.push_str(&format!("{name}: {value}\r\n"));
        }
    }
    answer.push_str("Connection: close\r\n\r\n");
    client.write_all(answer.as_bytes())?;
    let code = status.split_whitespace().nth(1).unwrap_or("");
    if head.method.eq_ignore_ascii_case("HEAD") || code == "204" || code == "304" {
        return Ok(());
    }
    copy_body(&headers, &mut from_target, &mut client, true)
}

/// Copies a message's body as it arrives, framed as its headers say: chunked (copied with
/// its framing), by `Content-Length`, or for an answer (`to_close`) everything until the
/// sender closes; a request with neither has none.
fn copy_body(
    headers: &[(String, String)],
    from: &mut impl BufRead,
    to: &mut impl Write,
    to_close: bool,
) -> Result<()> {
    if header(headers, "transfer-encoding")
        .is_some_and(|coding| coding.to_ascii_lowercase().contains("chunked"))
    {
        loop {
            let mut size_line = String::new();
            if from.read_line(&mut size_line)? == 0 {
                bail!("the body ended inside a chunk");
            }
            to.write_all(size_line.as_bytes())?;
            let size = size_line.split(';').next().unwrap_or("").trim();
            let size = u64::from_str_radix(size, 16)
                .with_context(|| format!("a chunk's size: {size_line:?}"))?;
            if size == 0 {
                // The trailers, up to the blank line.
                loop {
                    let mut line = String::new();
                    if from.read_line(&mut line)? == 0 || line.trim_end().is_empty() {
                        to.write_all(line.as_bytes())?;
                        to.flush()?;
                        return Ok(());
                    }
                    to.write_all(line.as_bytes())?;
                }
            }
            // The chunk and the line end after it.
            if io::copy(&mut Read::take(&mut *from, size + 2), to)? < size + 2 {
                bail!("the body ended inside a chunk");
            }
            to.flush()?;
        }
    }
    if let Some(length) = header(headers, "content-length") {
        let length: u64 = length
            .parse()
            .with_context(|| format!("a Content-Length of {length:?}"))?;
        let copied = io::copy(&mut Read::take(&mut *from, length), to)?;
        if copied < length {
            bail!("the body ended {} bytes short", length - copied);
        }
        return Ok(());
    }
    if to_close {
        io::copy(from, to)?;
    }
    Ok(())
}

/// Passes bytes both ways between the visitor and the target (a WebSocket, once the target
/// has answered its upgrade) until either side closes, then closes both.
fn tunnel(mut from_client: BufReader<TcpStream>, client: TcpStream, target: TcpStream) {
    let (Ok(mut to_target), Ok(client_side), Ok(target_side)) =
        (target.try_clone(), client.try_clone(), target.try_clone())
    else {
        return;
    };
    // The visitor's bytes (with any the head's reader already held) on a thread of their own.
    std::thread::spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_target);
        let _ = to_target.shutdown(Shutdown::Both);
        let _ = client_side.shutdown(Shutdown::Both);
    });
    let (mut from_target, mut to_client) = (target, client);
    let _ = io::copy(&mut from_target, &mut to_client);
    let _ = to_client.shutdown(Shutdown::Both);
    let _ = target_side.shutdown(Shutdown::Both);
}

fn respond(dir: &Path, path: &str, mut stream: TcpStream) -> Result<()> {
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

/// An answer of the dev server's own. `no-cache`: the browser asks again each time (there is
/// no validator, so it downloads again), and the app's service worker may still keep a
/// file, as it keeps one a static host serves; it keeps nothing marked `no-store`.
fn write_response(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8]) -> Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(10);

    /// A backend for the proxy to reach, on a free port: it answers each request with what
    /// it received, streams `/api/stream` in two chunks (the second when `release` says),
    /// and after a WebSocket's upgrade echoes every byte until the visitor closes, then says
    /// so on the returned channel.
    fn backend(release: mpsc::Receiver<()>) -> (String, mpsc::Receiver<&'static str>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let (said, events) = mpsc::channel();
        let release = Arc::new(std::sync::Mutex::new(release));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (mut stream, said, release) =
                    (stream.unwrap(), said.clone(), Arc::clone(&release));
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let Some((first, headers)) = read_head(&mut reader).unwrap() else {
                        return;
                    };
                    if header(&headers, "upgrade") == Some("websocket") {
                        stream
                            .write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n")
                            .unwrap();
                        let _ = io::copy(&mut reader, &mut stream);
                        said.send("socket closed").unwrap();
                        return;
                    }
                    let mut body = Vec::new();
                    copy_body(&headers, &mut reader, &mut body, false).unwrap();
                    if first.starts_with("GET /api/stream ") {
                        stream
                            .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nfirst\r\n")
                            .unwrap();
                        release.lock().unwrap().recv_timeout(WAIT).unwrap();
                        stream.write_all(b"6\r\nsecond\r\n0\r\n\r\n").unwrap();
                        return;
                    }
                    let seen = format!(
                        "{first}\nhost: {}\nforwarded: {}\nconnection: {}\nbody: {}",
                        header(&headers, "host").unwrap_or(""),
                        header(&headers, "x-forwarded-host").unwrap_or(""),
                        header(&headers, "connection").unwrap_or(""),
                        String::from_utf8_lossy(&body)
                    );
                    // A server that would keep the connection: the proxy's visitor is told
                    // to close it all the same.
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: keep-alive\r\nKeep-Alive: timeout=5\r\n\r\n{seen}",
                        seen.len()
                    )
                    .unwrap();
                    // Open until the proxy lets go, which it does once the body is through.
                    let _ = reader.read(&mut [0; 1]);
                });
            }
        });
        (address, events)
    }

    /// The dev server over `dir` on a free port, with `proxy`.
    fn dev_server(dir: &Path, proxy: Option<Proxy>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let dir = dir.to_path_buf();
        std::thread::spawn(move || serve(listener, dir, proxy));
        address
    }

    fn connect(address: &str) -> TcpStream {
        let stream = TcpStream::connect(address).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        stream
    }

    /// Sends `request` and reads the answer to the end (the server closes).
    fn exchange(address: &str, request: &[u8]) -> String {
        let mut stream = connect(address);
        stream.write_all(request).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    /// Reads until `text` has arrived.
    fn read_until(stream: &mut TcpStream, text: &str) -> String {
        let mut seen = Vec::new();
        let mut buffer = [0; 1024];
        while !String::from_utf8_lossy(&seen).contains(text) {
            let read = stream.read(&mut buffer).unwrap();
            assert!(
                read > 0,
                "closed before {text:?}: {}",
                String::from_utf8_lossy(&seen)
            );
            seen.extend_from_slice(&buffer[..read]);
        }
        String::from_utf8_lossy(&seen).into_owned()
    }

    #[test]
    fn the_proxy_forwards_requests_streams_answers_and_passes_sockets() {
        let (release_tx, release) = mpsc::channel();
        let (target, events) = backend(release);
        let dir = std::env::temp_dir().join(format!("rustryx-dev-proxy-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.html"), "<p>the page</p>").unwrap();
        let proxy = Proxy::new(&format!("http://{target}"), &["/api".into(), "ws/".into()]);
        let server = dev_server(&dir, Some(proxy.unwrap()));

        // A file: served here, and the connection closes.
        let page = exchange(&server, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
        assert!(page.contains("Connection: close") && page.ends_with("<p>the page</p>"));
        // Not a proxied path, though it starts like one.
        let near = exchange(&server, b"GET /apiary HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(near.starts_with("HTTP/1.1 404"), "{near}");

        // Any method, with its body; Host the target's; the answer closes the connection
        // whatever the target said.
        let request = format!(
            "POST /api/echo?x=1 HTTP/1.1\r\nHost: {server}\r\nConnection: keep-alive\r\nContent-Type: text/plain\r\nContent-Length: 5\r\n\r\nhello"
        );
        let answer = exchange(&server, request.as_bytes());
        assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
        assert!(answer.contains("Connection: close") && !answer.contains("keep-alive"));
        assert!(!answer.contains("Keep-Alive"), "{answer}");
        for seen in [
            "POST /api/echo?x=1 HTTP/1.1".to_string(),
            format!("host: {target}"),
            format!("forwarded: {server}"),
            "connection: close".into(),
            "body: hello".into(),
        ] {
            assert!(answer.contains(&seen), "{seen:?} in {answer}");
        }
        // A chunked body arrives whole, framing and all.
        let chunked = exchange(
            &server,
            b"PUT /api HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
        );
        assert!(chunked.contains("PUT /api HTTP/1.1"), "{chunked}");
        assert!(chunked.contains("hello\r\n6\r\n world"), "{chunked}");

        // An answer streams: its first chunk is through before the target sends the second.
        let mut stream = connect(&server);
        stream
            .write_all(b"GET /api/stream HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        read_until(&mut stream, "first");
        release_tx.send(()).unwrap();
        let mut rest = String::new();
        stream.read_to_string(&mut rest).unwrap();
        assert!(
            rest.contains("second") && rest.ends_with("0\r\n\r\n"),
            "{rest}"
        );

        // A WebSocket: upgraded, then bytes both ways until the visitor closes.
        let mut socket = connect(&server);
        socket
            .write_all(b"GET /ws/live HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n")
            .unwrap();
        let upgraded = read_until(&mut socket, "\r\n\r\n");
        assert!(upgraded.starts_with("HTTP/1.1 101"), "{upgraded}");
        for message in ["ping", "and again"] {
            socket.write_all(message.as_bytes()).unwrap();
            read_until(&mut socket, message);
        }
        socket.shutdown(Shutdown::Write).unwrap();
        assert_eq!(events.recv_timeout(WAIT), Ok("socket closed"));
        assert_eq!(
            socket.read(&mut [0; 16]).unwrap(),
            0,
            "the proxy closes its side"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_backend_that_is_not_running_is_a_bad_gateway() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = free.local_addr().unwrap();
        drop(free);
        let proxy = Proxy::new(&format!("http://{address}"), &["/api".into()]).unwrap();
        let server = dev_server(&std::env::temp_dir(), Some(proxy));
        let answer = exchange(&server, b"GET /api/accounts HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(answer.starts_with("HTTP/1.1 502 Bad Gateway"), "{answer}");
        assert!(answer.contains("wrangler dev"), "{answer}");
    }

    #[test]
    fn the_proxy_comes_from_app_json_and_the_flags() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let config = serde_json::json!({"dev_proxy": {"paths": ["/api", "auth/"]}});
        // wrangler dev's address unless one is named.
        let proxy = proxy_settings(&[], Some(&config)).unwrap().unwrap();
        assert_eq!(proxy.authority, "127.0.0.1:8787");
        assert_eq!(proxy.paths, ["/api", "/auth"]);
        assert!(proxy.takes("/api") && proxy.takes("/api/accounts") && proxy.takes("/auth/"));
        assert!(!proxy.takes("/apiary") && !proxy.takes("/") && !proxy.takes("/index.html"));
        let other = proxy_settings(&args(&["--proxy", "http://localhost:9000/"]), Some(&config));
        assert_eq!(other.unwrap().unwrap().authority, "localhost:9000");
        let paths = args(&["--proxy-paths", "/x, y/"]);
        assert_eq!(
            proxy_settings(&paths, None).unwrap().unwrap().paths,
            ["/x", "/y"]
        );
        assert_eq!(
            proxy_settings(&args(&["--no-proxy"]), Some(&config)).unwrap(),
            None
        );
        assert_eq!(proxy_settings(&[], None).unwrap(), None);
        // Asked for, with nothing to forward; another scheme; a path in the address.
        assert!(proxy_settings(&args(&["--proxy", "http://127.0.0.1:1"]), None).is_err());
        assert!(proxy_settings(&args(&["--proxy", "https://example.com"]), Some(&config)).is_err());
        assert!(proxy_settings(&args(&["--proxy", "http://h:1/base"]), Some(&config)).is_err());
        assert_eq!(
            Proxy::new("http://example.test", &[]).unwrap().authority,
            "example.test:80"
        );

        // The LAM ASM example forwards what LAM ASM's development needs to wrangler dev
        // (bridge B-08).
        let path = crate::workspace_root().join("examples/lam-asm/web/app.json");
        let example: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            proxy_settings(&[], Some(&example)).unwrap(),
            Some(Proxy {
                authority: "127.0.0.1:8787".into(),
                paths: ["/api", "/auth", "/billing", "/push", "/ws"]
                    .map(String::from)
                    .into(),
            })
        );
    }
}
