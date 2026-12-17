//! `cargo xtask check [--base <rev>] [--full] [--dry-run]`: CLAUDE.md's "Before you finish" list for what a change touches, so a
//! one-crate change does not build and test the whole workspace.
//!
//! The change is every file that differs from `--base` (by default where this branch left `origin/main`), in the working tree too, and every
//! new file git does not ignore. A file in a crate's folder touches that crate; the docs and the root's markdown touch the CLI, which compiles
//! them in (`rustryx docs`, `rustryx new`); any other file outside the crates (`Cargo.toml`, `Cargo.lock`, `spec/`, `tools/`, the toolchain,
//! CI) makes it the full list. The crates checked are the ones touched and every workspace crate that depends on them, directly or not.
//!
//! For them: `cargo fmt --all --check`, clippy (`-D warnings`) and the tests; the optional features' clippy and the network clients' tests when
//! their crates are in; the gallery's browser build when a crate it builds on is in; and always the quick checks of the generated code, the
//! fork's pins and patches and the lockfile. `--full` (and any change outside the crates) is the whole list, as CI runs it, the release build and
//! cargo-deny included; without it those two are left to CI, which runs them on every pull request: they read only what a change outside the
//! crates changes, except the release build's optimiser, which a crate's change can reach and CI's Windows release job builds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use serde_json::Value;

const USAGE: &str = "usage: cargo xtask check [--base <rev>] [--full] [--dry-run]";
/// The CLI's folder: it compiles the guide (`docs/guide/*.md`) and the README in.
const CLI_DIR: &str = "apps/cli";
const GALLERY: &str = "rustryx-gallery";
const NET: &str = "rustryx-primitives";
const EXAMPLE: &str = "rustryx-lam-asm-example";

/// A workspace crate: its package name, its folder from the root (`/`-separated) and the workspace crates it depends on (any kind).
#[derive(Clone, Debug)]
struct Member {
    name: String,
    dir: String,
    deps: Vec<String>,
}

#[derive(Debug, PartialEq)]
enum Scope {
    /// The whole list, and why.
    Full(String),
    /// The crates touched and every crate that depends on them.
    Crates(BTreeSet<String>),
}

pub fn run(args: &[String]) -> Result<()> {
    let (mut full, mut dry, mut base) = (false, false, None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--full" => full = true,
            "--dry-run" => dry = true,
            "--base" => base = Some(it.next().context("--base needs a revision")?.clone()),
            other => bail!("unknown argument `{other}`\n{USAGE}"),
        }
    }
    let root = crate::workspace_root();
    let members = members(&root)?;
    let scope = if full {
        Scope::Full("--full".into())
    } else {
        match base.map(Ok).unwrap_or_else(|| merge_base(&root)) {
            Ok(base) => scope_of(&changed_files(&root, &base)?, &members),
            Err(error) => Scope::Full(format!("no base to compare with ({error:#})")),
        }
    };
    match &scope {
        Scope::Full(why) => println!("check: the full list ({why})"),
        Scope::Crates(set) if set.is_empty() => {
            println!("check: no crate changed; the quick checks only")
        }
        Scope::Crates(set) => println!(
            "check: {} crate(s): {}",
            set.len(),
            set.iter().cloned().collect::<Vec<_>>().join(", ")
        ),
    }
    let steps = steps(&scope, &members);
    for step in &steps {
        println!("  - {}", step.name);
    }
    if dry {
        return Ok(());
    }
    let mut times = Vec::new();
    for step in &steps {
        println!("\n== {}", step.name);
        let began = Instant::now();
        let result = match &step.run {
            Run::Cargo(args) => {
                let mut cargo = rustryx_web::build::cargo(&root);
                cargo.args(args);
                let status = cargo
                    .status()
                    .with_context(|| format!("running cargo {}", args.join(" ")))?;
                if status.success() {
                    Ok(())
                } else {
                    Err(anyhow::anyhow!("{status}"))
                }
            }
            Run::Task(task) => task(),
        };
        times.push((step.name.clone(), began.elapsed().as_secs_f64()));
        if let Err(error) = result {
            bail!(
                "check: {} failed ({error:#}); the steps after it did not run",
                step.name
            );
        }
    }
    println!("\ncheck: every step passed");
    for (name, seconds) in times {
        println!("  {seconds:7.1} s  {name}");
    }
    Ok(())
}

enum Run {
    Cargo(Vec<String>),
    Task(fn() -> Result<()>),
}

struct Step {
    name: String,
    run: Run,
}

fn cargo(name: &str, args: &[&str]) -> Step {
    Step {
        name: name.into(),
        run: Run::Cargo(args.iter().map(|arg| arg.to_string()).collect()),
    }
}

fn steps(scope: &Scope, members: &[Member]) -> Vec<Step> {
    let mut steps = vec![cargo(
        "cargo fmt --all --check",
        &["fmt", "--all", "--check"],
    )];
    let (full, set) = match scope {
        Scope::Full(_) => (true, BTreeSet::new()),
        Scope::Crates(set) => (false, set.clone()),
    };
    let packages: Vec<String> = set
        .iter()
        .flat_map(|name| ["-p".to_string(), name.clone()])
        .collect();
    let packages: Vec<&str> = packages.iter().map(String::as_str).collect();
    if full || !set.is_empty() {
        let mut clippy = vec!["clippy"];
        let mut test = vec!["test"];
        if full {
            clippy.push("--workspace");
            test.push("--workspace");
        } else {
            clippy.extend(&packages);
            test.extend(&packages);
        }
        clippy.extend(["--all-targets", "--", "-D", "warnings"]);
        steps.push(cargo(&format!("cargo {}", clippy.join(" ")), &clippy));
        if full || set.contains(NET) || set.contains(EXAMPLE) {
            let features = format!("{NET}/profiler,{NET}/net,{EXAMPLE}/profiler,{EXAMPLE}/net");
            let args = [
                "clippy",
                "-p",
                NET,
                "-p",
                EXAMPLE,
                "--features",
                &features,
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ];
            steps.push(cargo("clippy, the optional features", &args));
        }
        if full || set.contains(NET) {
            steps.push(cargo(
                "test, the native network clients",
                &["test", "-p", NET, "--features", "net", "--lib", "net::"],
            ));
        }
        steps.push(cargo(&format!("cargo {}", test.join(" ")), &test));
    }
    steps.push(Step {
        name: "cargo xtask codegen --check".into(),
        run: Run::Task(|| crate::codegen::run(&["--check".into()])),
    });
    steps.push(Step {
        name: "cargo xtask check-pins".into(),
        run: Run::Task(|| crate::gpui_fork::check_pins(&[])),
    });
    steps.push(Step {
        name: "cargo xtask patch-check".into(),
        run: Run::Task(|| crate::gpui_fork::patch_check(&[])),
    });
    steps.push(Step {
        name: "cargo xtask lock-check".into(),
        run: Run::Task(|| crate::lock_check::run(&[])),
    });
    if full {
        steps.push(Step {
            name: "cargo xtask licenses --check".into(),
            run: Run::Task(|| crate::licenses::run(&["--check".into()])),
        });
        steps.push(cargo(
            "cargo deny check",
            &["deny", "--locked", "check", "--hide-inclusion-graph"],
        ));
    }
    if full || set.iter().any(|name| depends_on(members, GALLERY, name)) {
        steps.push(cargo(
            "the gallery for the browser",
            &["build", "-p", GALLERY, "--target", "wasm32-unknown-unknown"],
        ));
    }
    if full {
        steps.push(cargo(
            "the LAM ASM example in release",
            &["build", "--release", "-p", EXAMPLE],
        ));
    }
    steps
}

/// Whether `from` is `to` or depends on it through workspace crates.
fn depends_on(members: &[Member], from: &str, to: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from.to_string()];
    while let Some(name) = stack.pop() {
        if name == to {
            return true;
        }
        if seen.insert(name.clone())
            && let Some(member) = members.iter().find(|member| member.name == name)
        {
            stack.extend(member.deps.iter().cloned());
        }
    }
    false
}

fn scope_of(files: &[String], members: &[Member]) -> Scope {
    let cli = members
        .iter()
        .find(|member| member.dir == CLI_DIR)
        .map(|member| member.name.clone());
    let mut touched = BTreeSet::new();
    for file in files {
        let owner = members
            .iter()
            .filter(|member| {
                !member.dir.is_empty() && file.starts_with(&format!("{}/", member.dir))
            })
            .max_by_key(|member| member.dir.len());
        if let Some(member) = owner {
            touched.insert(member.name.clone());
        } else if (file.starts_with("docs/") || (!file.contains('/') && file.ends_with(".md")))
            && let Some(cli) = &cli
        {
            touched.insert(cli.clone());
        } else {
            return Scope::Full(format!("{file} is outside the crates"));
        }
    }
    let mut set = BTreeSet::new();
    for member in members {
        if touched
            .iter()
            .any(|name| depends_on(members, &member.name, name))
        {
            set.insert(member.name.clone());
        }
    }
    Scope::Crates(set)
}

fn members(root: &Path) -> Result<Vec<Member>> {
    let output = rustryx_web::build::cargo(root)
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .output()
        .context("running cargo metadata")?;
    if !output.status.success() {
        bail!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let root = Path::new(
        metadata["workspace_root"]
            .as_str()
            .context("cargo metadata: no workspace_root")?,
    )
    .to_path_buf();
    let packages = metadata["packages"]
        .as_array()
        .context("cargo metadata: no packages")?;
    let names: BTreeSet<&str> = packages
        .iter()
        .filter_map(|package| package["name"].as_str())
        .collect();
    let mut members = Vec::new();
    for package in packages {
        let manifest = Path::new(package["manifest_path"].as_str().unwrap_or_default());
        let dir = manifest
            .parent()
            .and_then(|dir| dir.strip_prefix(&root).ok())
            .map(|dir| {
                dir.components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_default();
        let deps: BTreeMap<String, ()> = package["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|dep| dep["name"].as_str())
            .filter(|name| names.contains(name))
            .map(|name| (name.to_string(), ()))
            .collect();
        members.push(Member {
            name: package["name"].as_str().unwrap_or_default().to_string(),
            dir,
            deps: deps.into_keys().collect(),
        });
    }
    Ok(members)
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .context("running git")?;
    if !output.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn merge_base(root: &Path) -> Result<String> {
    Ok(git(root, &["merge-base", "HEAD", "origin/main"])?
        .trim()
        .to_string())
}

fn changed_files(root: &Path, base: &str) -> Result<Vec<String>> {
    let mut files: BTreeSet<String> = git(root, &["diff", "--name-only", base])?
        .lines()
        .map(str::to_string)
        .collect();
    files.extend(
        git(root, &["ls-files", "--others", "--exclude-standard"])?
            .lines()
            .map(str::to_string),
    );
    Ok(files.into_iter().filter(|file| !file.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(name: &str, dir: &str, deps: &[&str]) -> Member {
        Member {
            name: name.into(),
            dir: dir.into(),
            deps: deps.iter().map(|dep| dep.to_string()).collect(),
        }
    }

    fn workspace() -> Vec<Member> {
        vec![
            member("rustryx-theme", "crates/rustryx-theme", &[]),
            member(
                "rustryx-components",
                "crates/rustryx-components",
                &["rustryx-theme"],
            ),
            member("rustryx-web", "crates/rustryx-web", &[]),
            member("rustryx-cli", "apps/cli", &["rustryx-web"]),
            member("rustryx-gallery", "apps/gallery", &["rustryx-components"]),
        ]
    }

    fn crates(names: &[&str]) -> Scope {
        Scope::Crates(names.iter().map(|name| name.to_string()).collect())
    }

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|file| file.to_string()).collect()
    }

    #[test]
    fn a_crate_brings_every_crate_that_depends_on_it() {
        let members = workspace();
        assert_eq!(
            scope_of(&files(&["crates/rustryx-theme/src/lib.rs"]), &members),
            crates(&["rustryx-components", "rustryx-gallery", "rustryx-theme"])
        );
        assert_eq!(
            scope_of(&files(&["crates/rustryx-web/src/build.rs"]), &members),
            crates(&["rustryx-cli", "rustryx-web"])
        );
        assert_eq!(scope_of(&files(&[]), &members), crates(&[]));
    }

    #[test]
    fn the_docs_are_the_clis_and_anything_else_is_the_full_list() {
        let members = workspace();
        assert_eq!(
            scope_of(&files(&["docs/guide/gpui.md", "README.md"]), &members),
            crates(&["rustryx-cli"])
        );
        for file in [
            "Cargo.lock",
            "Cargo.toml",
            "spec/code/fixtures.json",
            "tools/ci-macos.sh",
            ".github/workflows/ci.yml",
            "rust-toolchain.toml",
        ] {
            assert!(
                matches!(scope_of(&files(&[file]), &members), Scope::Full(_)),
                "{file}"
            );
        }
    }

    #[test]
    fn the_steps_follow_the_scope() {
        let members = workspace();
        let names = |scope: &Scope| {
            steps(scope, &members)
                .into_iter()
                .map(|step| step.name)
                .collect::<Vec<_>>()
        };
        let web = names(&crates(&["rustryx-cli", "rustryx-web"]));
        assert!(
            web.iter().any(|name| name
                == "cargo clippy -p rustryx-cli -p rustryx-web --all-targets -- -D warnings"),
            "{web:?}"
        );
        assert!(
            !web.iter().any(|name| name.contains("browser")
                || name.contains("release")
                || name.contains("deny")),
            "{web:?}"
        );
        let theme = names(&crates(&[
            "rustryx-components",
            "rustryx-gallery",
            "rustryx-theme",
        ]));
        assert!(
            theme
                .iter()
                .any(|name| name == "the gallery for the browser"),
            "{theme:?}"
        );
        let full = names(&Scope::Full("--full".into()));
        for wanted in [
            "cargo test --workspace",
            "cargo deny check",
            "the LAM ASM example in release",
            "cargo xtask licenses --check",
        ] {
            assert!(full.iter().any(|name| name == wanted), "{wanted}: {full:?}");
        }
        assert_eq!(
            names(&crates(&[])).len(),
            5,
            "the format and the four quick checks"
        );
    }

    /// The docs rule holds only while the CLI is the one crate that compiles a file of the docs or the root's markdown in.
    #[test]
    fn only_the_cli_compiles_the_docs_in() {
        let root = crate::workspace_root();
        let mut stack = vec![
            root.join("crates"),
            root.join("apps"),
            root.join("examples"),
        ];
        let mut found = Vec::new();
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    if name != "target" && name != "vendor" && name != "node_modules" {
                        stack.push(path);
                    }
                } else if name.ends_with(".rs") {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for part in text
                        .split("include_str!(\"")
                        .skip(1)
                        .chain(text.split("include_bytes!(\"").skip(1))
                    {
                        let target = part.split('"').next().unwrap_or_default();
                        let outside = target.trim_start_matches("../");
                        if target.starts_with("../")
                            && (outside.starts_with("docs/")
                                || (!outside.contains('/') && outside.ends_with(".md")))
                        {
                            found.push(
                                path.strip_prefix(&root)
                                    .unwrap()
                                    .to_string_lossy()
                                    .replace('\\', "/"),
                            );
                        }
                    }
                }
            }
        }
        assert!(!found.is_empty(), "the CLI compiles the guide in");
        for file in found {
            assert!(
                file.starts_with(&format!("{CLI_DIR}/")),
                "{file} compiles a doc in: map the docs to its crate too"
            );
        }
    }
}
