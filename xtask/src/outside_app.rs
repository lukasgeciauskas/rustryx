//! `cargo xtask outside-app [--dir <dir>] [--wasm] [--wasm-only] [--snap] [--web] [--webgl] [--split]`: an app outside
//! this workspace, depending on Rustryx as README tells one to (M24 stage 0, step 4).
//!
//! It writes the app `rustryx new` writes (the CLI's generator, `apps/cli/src/new.rs`, compiled
//! in here), with `--path` to this checkout, into a directory outside the repository (by default
//! `rustryx-outside-app` in the OS's temp directory, replaced on each run), and builds it there
//! as a workspace of its own, on its own toolchain file: `cargo build` and `cargo test`
//! natively; `cargo build --target wasm32-unknown-unknown` with `--wasm` (`--wasm-only` skips
//! the native steps); and with `--snap` its window drawn headless into
//! `target/headless/outside-app.png`. `--web` (which skips the native steps too) makes its release
//! web build through the CLI's own code (`rustryx web build --release`: `rustryx_web::cli`), with
//! the web template's page, into `target/web/<app>`, then opens the page in headless Chrome
//! (`tools/browser-check.mjs --host`, as a static host serves it): it fails on a panic, an
//! exception or a console error, or when the app never draws its first frame
//! (`tools/checks/first-frame.json`), and leaves the page's picture in
//! `target/headless/outside-app-web.png`. The browser draws with what it has (WebGPU, on CI's
//! Linux runners SwiftShader's); a page that reloads after a lost device is waited for.
//! `--webgl` opens it a second time as a browser without WebGPU does
//! (`tools/checks/no-webgpu-init.js`), so the WebGL2 path draws too
//! (`target/headless/outside-app-webgl.png`). `--graphics-lost` expects the browser to lose
//! the WebGPU device after the first frame, as headless Chrome on CI's Linux runners does, and
//! the page to have reloaded onto WebGL2 and drawn again (fork patch R72;
//! `tools/checks/graphics-lost.json`). `--split` writes the app
//! `rustryx new --split` writes, with its Details page in a lazy part; with `--web` the release
//! build splits it, and the page must not fetch the part until "Show details" is pressed, then
//! fetch it and draw the page from it (`tools/checks/split-details.json`). Every build uses this repository's target directory, so
//! the compiled dependencies are shared rather than built again. It fails when a step fails,
//! then reports how the app's Cargo.lock differs from ours (`lock_check`'s comparison, which
//! `cargo xtask lock-check <the app's lock>` fails on).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::workspace_root;

#[path = "../../apps/cli/src/new.rs"]
#[allow(dead_code)] // the CLI's own entry point is not called here
mod new;

const USAGE: &str = "usage: cargo xtask outside-app [--dir <dir>] [--wasm] [--wasm-only] [--snap] [--web] [--webgl] [--graphics-lost] [--split]";

pub fn run(args: &[String]) -> Result<()> {
    let mut dir = None;
    let (mut wasm, mut wasm_only, mut snap, mut web, mut webgl, mut split) =
        (false, false, false, false, false, false);
    let mut graphics_lost = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--dir" => dir = Some(PathBuf::from(rest.next().context(USAGE)?)),
            "--wasm" => wasm = true,
            "--wasm-only" => (wasm, wasm_only) = (true, true),
            "--snap" => snap = true,
            "--web" => web = true,
            "--webgl" => webgl = true,
            "--graphics-lost" => graphics_lost = true,
            "--split" => split = true,
            other => bail!("unknown option `{other}`\n{USAGE}"),
        }
    }
    if (webgl || graphics_lost) && !web {
        bail!("--webgl and --graphics-lost open the web build, which only --web makes");
    }
    if (wasm_only || web) && snap {
        bail!("--snap draws the native build, which --wasm-only and --web leave out");
    }

    let root = fs::canonicalize(workspace_root())?;
    let dir = outside_dir(
        &root,
        &dir.unwrap_or_else(|| std::env::temp_dir().join("rustryx-outside-app")),
    )?;
    let name = new::write(&dir, Some(&root), split).map_err(anyhow::Error::msg)?;
    println!(
        "wrote {name} in {} (rustryx from this checkout{})",
        dir.display(),
        if split { ", a lazy Details page" } else { "" }
    );

    let target = workspace_root().join("target");
    // Each step's time; shared, since the CLI's build is timed outside `step`.
    let times = std::cell::RefCell::new(Vec::new());
    let step = |label: &str, command: &mut Command| -> Result<()> {
        println!("outside-app: {label}");
        let started = Instant::now();
        let status = command
            .status()
            .with_context(|| format!("failed to start {label}"))?;
        times
            .borrow_mut()
            .push((label.to_string(), started.elapsed()));
        if !status.success() {
            bail!("{label} failed ({status}) in {}", dir.display());
        }
        Ok(())
    };
    let cargo = |args: &[&str]| {
        let mut command = Command::new("cargo");
        // The app's own rust-toolchain.toml picks the toolchain, not the one xtask runs on.
        command
            .current_dir(&dir)
            .env("CARGO_TARGET_DIR", &target)
            .env_remove("RUSTUP_TOOLCHAIN")
            .args(args);
        command
    };
    if !wasm_only && !web {
        step("cargo build", &mut cargo(&["build"]))?;
        step("cargo test", &mut cargo(&["test"]))?;
    }
    if snap {
        let exe = target
            .join("debug")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let png = target.join("headless").join("outside-app.png");
        fs::create_dir_all(png.parent().unwrap())?;
        step(
            "--snap",
            Command::new(&exe).current_dir(&dir).arg("--snap").arg(&png),
        )?;
        println!("outside-app: drew {}", png.display());
    }
    if wasm {
        step(
            "cargo build --target wasm32-unknown-unknown",
            &mut cargo(&["build", "--target", "wasm32-unknown-unknown"]),
        )?;
    }
    if web {
        let label = "rustryx web build --release";
        println!("outside-app: {label} (the CLI's code)");
        let started = Instant::now();
        // The CLI's cargo runs build on this repository's target directory too.
        // SAFETY: xtask runs no other thread, so nothing reads the environment meanwhile.
        unsafe { std::env::set_var("CARGO_TARGET_DIR", &target) };
        let manifest = dir.join("Cargo.toml").display().to_string();
        rustryx_web::cli::run(
            &["build", "--release", "--manifest-path", &manifest].map(String::from),
        )
        .with_context(|| format!("{label} failed in {}", dir.display()))?;
        times
            .borrow_mut()
            .push((label.to_string(), started.elapsed()));
        let dist = target.join("web").join(&name);
        let tools = workspace_root().join("tools");
        let read_steps = |file: &str| -> Result<Vec<serde_json::Value>> {
            Ok(serde_json::from_str(&fs::read_to_string(
                tools.join("checks").join(file),
            )?)?)
        };
        // The page as the browser is (WebGPU where it has it), then with --webgl as a browser
        // without WebGPU: each a fresh profile.
        let mut runs = vec![("outside-app-web", "headless Chrome on the page", false)];
        if webgl {
            runs.push((
                "outside-app-webgl",
                "headless Chrome on the page, without WebGPU",
                true,
            ));
        }
        for (file, label, without_webgpu) in runs {
            let png = target.join("headless").join(format!("{file}.png"));
            fs::create_dir_all(png.parent().unwrap())?;
            // The first frame; after a lost device, the page drawn again (--graphics-lost);
            // then with --split the lazy page.
            let mut steps = read_steps("first-frame.json")?;
            if graphics_lost && !without_webgpu {
                steps.extend(read_steps("graphics-lost.json")?);
            }
            if split {
                steps.extend(read_steps("split-details.json")?);
            }
            let steps_file = png.with_file_name(format!("{file}-steps.json"));
            fs::write(&steps_file, serde_json::to_string_pretty(&steps)?)?;
            let port = free_port()?;
            let mut chrome = Command::new("node");
            chrome.arg(tools.join("browser-check.mjs"));
            if without_webgpu {
                chrome
                    .arg("--init")
                    .arg(tools.join("checks/no-webgpu-init.js"));
            }
            step(
                label,
                chrome
                    .arg("--host")
                    .arg(&dist)
                    .args(["--port", &port.to_string()])
                    .args(["--url", &format!("http://127.0.0.1:{port}/")])
                    .arg("--init")
                    .arg(tools.join("checks/first-frame-init.js"))
                    .arg("--steps")
                    .arg(&steps_file)
                    .args(["--wait", "500", "--sample", "1000", "--no-console-errors"])
                    .arg("--json")
                    .arg(png.with_extension("json"))
                    .arg("--out")
                    .arg(&png),
            )?;
            println!("outside-app: the page drew {}", png.display());
        }
    }
    let times = times.into_inner();
    for (label, time) in &times {
        println!("outside-app: {label}: {}", seconds(*time));
    }
    println!(
        "outside-app: every step passed in {}",
        seconds(times.iter().map(|(_, time)| *time).sum())
    );

    let ours = fs::read_to_string(root.join("Cargo.lock"))?;
    let app = fs::read_to_string(dir.join("Cargo.lock"))?;
    print!("{}", crate::lock_check::drift_report(&ours, &app));
    Ok(())
}

/// A port nothing listens on now, for the page's server.
fn free_port() -> Result<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    Ok(listener.local_addr()?.port())
}

fn seconds(time: Duration) -> String {
    format!("{:.0} s", time.as_secs_f64())
}

/// `dir`, absolute, made ready for the generator: outside the repository (an app inside would
/// test nothing about apps outside), and gone if a run before wrote it. Anything else there is
/// refused, never removed.
fn outside_dir(root: &Path, dir: &Path) -> Result<PathBuf> {
    let dir = std::path::absolute(dir)?;
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else {
        bail!("{} names no directory", dir.display());
    };
    fs::create_dir_all(parent)?;
    // Compared as canonical paths (verbatim `\\?\` ones on Windows, as `root` is); used as
    // given, which keeps that prefix out of the app's paths.
    if fs::canonicalize(parent)?.join(name).starts_with(root) {
        bail!(
            "{} is inside the repository: the check is of an app outside it",
            dir.display()
        );
    }
    if dir.exists() {
        let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
        if !manifest.starts_with(new::MARKER) {
            bail!(
                "{} exists and is not an app `rustryx new` wrote: give --dir a new directory",
                dir.display()
            );
        }
        fs::remove_dir_all(&dir).with_context(|| format!("removing {}", dir.display()))?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_must_be_outside_the_repository() {
        let root = fs::canonicalize(workspace_root()).unwrap();
        let inside = outside_dir(&root, &workspace_root().join("target").join("outside-app"));
        assert!(
            inside
                .unwrap_err()
                .to_string()
                .contains("inside the repository")
        );
        // A directory `rustryx new` did not write is left alone.
        let foreign =
            std::env::temp_dir().join(format!("rustryx-outside-test-{}", std::process::id()));
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("Cargo.toml"), "[package]\n").unwrap();
        let refused = outside_dir(&root, &foreign).unwrap_err().to_string();
        assert!(refused.contains("not an app"), "{refused}");
        assert!(foreign.join("Cargo.toml").exists());
        fs::remove_dir_all(&foreign).unwrap();
    }
}
