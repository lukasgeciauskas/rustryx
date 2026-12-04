//! `cargo xtask outside-app [--dir <dir>] [--wasm] [--wasm-only] [--snap]`: an app outside this
//! workspace, depending on Rustryx as README tells one to (M24 stage 0, step 4).
//!
//! It writes the app `rustryx new` writes (the CLI's generator, `apps/cli/src/new.rs`, compiled
//! in here), with `--path` to this checkout, into a directory outside the repository (by default
//! `rustryx-outside-app` in the OS's temp directory, replaced on each run), and builds it there
//! as a workspace of its own, on its own toolchain file: `cargo build` and `cargo test`
//! natively; `cargo build --target wasm32-unknown-unknown` with `--wasm` (`--wasm-only` skips
//! the native steps); and with `--snap` its window drawn headless into
//! `target/headless/outside-app.png`. Every build uses this repository's target directory, so
//! the compiled dependencies are shared rather than built again. It fails when a step fails,
//! then reports how the app's Cargo.lock differs from ours: the drift a lock check polices.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::workspace_root;

#[path = "../../apps/cli/src/new.rs"]
#[allow(dead_code)] // the CLI's own entry point is not called here
mod new;

const USAGE: &str = "usage: cargo xtask outside-app [--dir <dir>] [--wasm] [--wasm-only] [--snap]";

pub fn run(args: &[String]) -> Result<()> {
    let mut dir = None;
    let (mut wasm, mut wasm_only, mut snap) = (false, false, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--dir" => dir = Some(PathBuf::from(rest.next().context(USAGE)?)),
            "--wasm" => wasm = true,
            "--wasm-only" => (wasm, wasm_only) = (true, true),
            "--snap" => snap = true,
            other => bail!("unknown option `{other}`\n{USAGE}"),
        }
    }
    if wasm_only && snap {
        bail!("--snap draws the native build, which --wasm-only leaves out");
    }

    let root = fs::canonicalize(workspace_root())?;
    let dir = outside_dir(
        &root,
        &dir.unwrap_or_else(|| std::env::temp_dir().join("rustryx-outside-app")),
    )?;
    let name = new::write(&dir, Some(&root)).map_err(anyhow::Error::msg)?;
    println!(
        "wrote {name} in {} (rustryx from this checkout)",
        dir.display()
    );

    let target = workspace_root().join("target");
    let mut times = Vec::new();
    let mut step = |label: &str, command: &mut Command| -> Result<()> {
        println!("outside-app: {label}");
        let started = Instant::now();
        let status = command
            .status()
            .with_context(|| format!("failed to start {label}"))?;
        times.push((label.to_string(), started.elapsed()));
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
    if !wasm_only {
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
    for (label, time) in &times {
        println!("outside-app: {label}: {}", seconds(*time));
    }
    println!(
        "outside-app: every step passed in {}",
        seconds(times.iter().map(|(_, time)| *time).sum())
    );

    let ours = fs::read_to_string(root.join("Cargo.lock"))?;
    let app = fs::read_to_string(dir.join("Cargo.lock"))?;
    print!("{}", drift_report(&ours, &app));
    Ok(())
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

/// Each package a lockfile holds: its name, and every version and source it is locked at
/// (`path` for a package with none).
fn locked(lock: &str) -> BTreeMap<&str, BTreeSet<(&str, &str)>> {
    let mut out: BTreeMap<&str, BTreeSet<(&str, &str)>> = BTreeMap::new();
    for package in lock.split("[[package]]").skip(1) {
        let field = |key: &str| {
            package.lines().find_map(|line| {
                line.strip_prefix(key)?
                    .strip_prefix(" = \"")?
                    .strip_suffix('"')
            })
        };
        let (Some(name), Some(version)) = (field("name"), field("version")) else {
            continue;
        };
        out.entry(name)
            .or_default()
            .insert((version, field("source").unwrap_or("path")));
    }
    out
}

/// A lock source, short: `crates.io`, `path`, or a git URL and the commit's first 7.
fn short(source: &str) -> String {
    if source.starts_with("registry+https://github.com/rust-lang/crates.io-index") {
        return "crates.io".into();
    }
    match source.strip_prefix("git+").and_then(|s| s.split_once('#')) {
        Some((url, commit)) => format!(
            "{}@{}",
            url.split('?').next().unwrap_or(url),
            &commit[..commit.len().min(7)]
        ),
        None => source.to_string(),
    }
}

/// How the app's lock differs from ours. Drift is a package the app locks at a version or
/// source ours lacks. A package ours locks at more versions than the app's (an older one only
/// this workspace's other members use) is not drift: every version the app has, ours has.
fn drift_report(ours: &str, app: &str) -> String {
    let (ours, app) = (locked(ours), locked(app));
    let describe = |set: &BTreeSet<(&str, &str)>| {
        set.iter()
            .map(|(version, source)| format!("{version} ({})", short(source)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let (mut drift, mut fewer, mut only_app) = (Vec::new(), Vec::new(), Vec::new());
    for (name, versions) in &app {
        match ours.get(name) {
            None => only_app.push(*name),
            Some(locked) if versions.is_subset(locked) => {
                if versions != locked {
                    fewer.push(*name);
                }
            }
            Some(locked) => drift.push(format!(
                "  {name}: ours {}, the app's {}\n",
                describe(locked),
                describe(versions)
            )),
        }
    }
    let list = |names: &[&str]| {
        if names.is_empty() {
            "none".to_string()
        } else {
            names.join(", ")
        }
    };
    let shared = app.len() - only_app.len();
    format!(
        "Cargo.lock: the app locks {} packages, {shared} of them ours too; {} at a version or source ours lacks{}\n{}  \
         at fewer of our versions (the others are this workspace's): {}\n  \
         only in the app's: {}\n  \
         only in ours (this workspace's other members and theirs): {}\n",
        app.len(),
        drift.len(),
        if drift.is_empty() { "" } else { ":" },
        drift.concat(),
        list(&fewer),
        list(&only_app),
        ours.len() - shared
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRATES: &str = "registry+https://github.com/rust-lang/crates.io-index";

    fn package(name: &str, version: &str, source: Option<&str>) -> String {
        let source = source.map_or(String::new(), |s| format!("source = \"{s}\"\n"));
        format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n{source}\n")
    }

    #[test]
    fn locks_that_agree_report_no_drift() {
        let ours = [
            package("anyhow", "1.0.98", Some(CRATES)),
            package("rustryx", "0.1.0", None),
            package("xtask", "0.1.0", None),
        ]
        .concat();
        let app = [
            package("anyhow", "1.0.98", Some(CRATES)),
            package("my-app", "0.1.0", None),
            package("rustryx", "0.1.0", None),
        ]
        .concat();
        let report = drift_report(&ours, &app);
        assert!(
            report.starts_with("Cargo.lock: the app locks 3 packages, 2 of them ours too; 0 at a version or source ours lacks\n"),
            "{report}"
        );
        assert!(report.contains("only in the app's: my-app\n"), "{report}");
        assert!(
            report.contains("only in ours (this workspace's other members and theirs): 1\n"),
            "{report}"
        );
    }

    #[test]
    fn each_drift_is_named() {
        let git = "git+https://github.com/lukasgeciauskas/zed?rev=ceb7972ffba7#ceb7972ffba77eb0638f5834c0add0a718eb58b7";
        let ours = [
            package("anyhow", "1.0.98", Some(CRATES)),
            package("gpui", "0.2.2", Some(git)),
            package("syn", "1.0.109", Some(CRATES)),
            package("syn", "2.0.100", Some(CRATES)),
        ]
        .concat();
        let app = [
            package("anyhow", "1.0.99", Some(CRATES)),
            package("gpui", "0.2.2", None),
            package("syn", "2.0.100", Some(CRATES)),
        ]
        .concat();
        let report = drift_report(&ours, &app);
        assert!(
            report.contains("2 at a version or source ours lacks:\n"),
            "{report}"
        );
        assert!(
            report.contains("  anyhow: ours 1.0.98 (crates.io), the app's 1.0.99 (crates.io)\n"),
            "{report}"
        );
        assert!(
            report.contains("  gpui: ours 0.2.2 (https://github.com/lukasgeciauskas/zed@ceb7972), the app's 0.2.2 (path)\n"),
            "{report}"
        );
        // One of our two versions left out is no drift: the app's version is ours.
        assert!(!report.contains("  syn: "), "{report}");
        assert!(
            report.contains("at fewer of our versions (the others are this workspace's): syn\n"),
            "{report}"
        );
    }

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
