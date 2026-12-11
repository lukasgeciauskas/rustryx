//! `cargo xtask lock-check [<app's Cargo.lock, or its directory>] [--warn]`: what a lockfile
//! resolves (M24 stage 0, step 5).
//!
//! Without a path it checks our own Cargo.lock's invariants:
//! - each crate whose types GPUI and we share, or that Cargo.toml promises "at the version GPUI
//!   uses" ([`SHARED`]), resolves to one version for our crates and the fork's (Cargo builds
//!   two copies, whose types don't mix, when our requirement leaves GPUI's semver range);
//! - ICU's crates are each at one version;
//! - wasm-bindgen is the version CI installs wasm-bindgen-cli at (.github/workflows/ci.yml),
//!   and Cargo.toml asks for exactly it;
//! - no package resolves from a local path but this workspace's members.
//!
//! With a path it compares an app's lock with ours, as `outside-app` reports it, and fails
//! (unless `--warn`) on any package the app locks at a version or source ours lacks: the drift
//! that leaves an app building with crates Rustryx never tested. GPUI's graph comes first. A
//! crates.io package whose extra version is in a semver series none of ours is in is the app's
//! own, listed beside ours and not failed: our crates' requirements never resolve to it.
//! `outside-app` prints the same comparison ([`drift_report`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::gpui_fork::FORK_URL;
use crate::release::REPOSITORY;
use crate::workspace_root;

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

const USAGE: &str = "usage: cargo xtask lock-check [<app's Cargo.lock, or its directory>] [--warn]";

/// The crates our crates and GPUI's must each resolve to one version: GPUI's types in our API
/// (accesskit's tree, image's frames, the objc2 and windows objects we hand it), and the ones
/// Cargo.toml promises at GPUI's version.
pub const SHARED: [&str; 10] = [
    "accesskit",
    "image",
    "objc2",
    "objc2-app-kit",
    "objc2-core-foundation",
    "objc2-core-video",
    "objc2-foundation",
    "wasm-bindgen",
    "windows",
    "windows-core",
];

/// One `[[package]]` of a lockfile.
#[derive(Debug, PartialEq)]
pub struct Package<'a> {
    pub name: &'a str,
    pub version: &'a str,
    /// `None` for a package from a local path (a workspace member, or a `[patch]` path).
    pub source: Option<&'a str>,
    /// As the lock writes them: `name`, `name version` or `name version (source)`.
    pub dependencies: Vec<&'a str>,
}

/// Every package a lockfile holds, in its order.
pub fn packages(lock: &str) -> Vec<Package<'_>> {
    let mut out = Vec::new();
    for chunk in lock.split("[[package]]").skip(1) {
        // A table after the last package (`[[patch.unused]]`, `[metadata]`) is not its.
        let chunk = chunk.find("\n[").map_or(chunk, |end| &chunk[..end]);
        let field = |key: &str| {
            chunk.lines().find_map(|line| {
                line.strip_prefix(key)?
                    .strip_prefix(" = \"")?
                    .strip_suffix('"')
            })
        };
        let (Some(name), Some(version)) = (field("name"), field("version")) else {
            continue;
        };
        let dependencies = chunk
            .split_once("\ndependencies = [")
            .map(|(_, rest)| {
                rest.lines()
                    .take_while(|line| !line.starts_with(']'))
                    .filter_map(|line| {
                        let line = line.trim().trim_end_matches(',');
                        line.strip_prefix('"')?.strip_suffix('"')
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(Package {
            name,
            version,
            source: field("source"),
            dependencies,
        });
    }
    out
}

/// The package a dependency entry names (`name`, `name version`, `name version (source)`).
fn resolve<'p, 'a>(packages: &'p [Package<'a>], entry: &str) -> Option<&'p Package<'a>> {
    let mut parts = entry.splitn(3, ' ');
    let name = parts.next()?;
    let version = parts.next();
    let source = parts
        .next()
        .and_then(|s| s.strip_prefix('(')?.strip_suffix(')'));
    packages.iter().find(|p| {
        p.name == name
            && version.is_none_or(|v| p.version == v)
            && source.is_none_or(|s| p.source == Some(s))
    })
}

fn from_fork(package: &Package) -> bool {
    package
        .source
        .is_some_and(|source| source.starts_with(&format!("git+{FORK_URL}")))
}

/// The names of the packages in GPUI's graph: the fork's crates (or a `gpui` from a path) and
/// everything they depend on.
fn gpui_graph<'a>(packages: &[Package<'a>]) -> BTreeSet<&'a str> {
    let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut todo: Vec<&Package> = packages
        .iter()
        .filter(|p| from_fork(p) || p.name == "gpui")
        .collect();
    while let Some(package) = todo.pop() {
        if !seen.insert((package.name, package.version)) {
            continue;
        }
        todo.extend(
            package
                .dependencies
                .iter()
                .filter_map(|entry| resolve(packages, entry)),
        );
    }
    seen.into_iter().map(|(name, _)| name).collect()
}

/// Each package a lockfile holds: its name, and every version and source it is locked at
/// (`path` for a package with none).
fn locked<'a>(packages: &[Package<'a>]) -> BTreeMap<&'a str, BTreeSet<(&'a str, &'a str)>> {
    let mut out: BTreeMap<&str, BTreeSet<(&str, &str)>> = BTreeMap::new();
    for p in packages {
        out.entry(p.name)
            .or_default()
            .insert((p.version, p.source.unwrap_or("path")));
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

/// Whether the app's source of a package is ours: the same, or, for one of our crates (a
/// path in our lock), Rustryx's repository, which an app that depends on a tag locks.
fn same_source(ours: &str, app: &str) -> bool {
    if ours == app {
        return true;
    }
    let rest = app
        .strip_prefix("git+")
        .and_then(|url| url.strip_prefix(REPOSITORY))
        .map(|rest| rest.strip_prefix(".git").unwrap_or(rest));
    ours == "path" && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['?', '#']))
}

/// A package the app locks at a version or source ours lacks.
#[derive(Debug)]
pub struct Drift<'a> {
    pub name: &'a str,
    pub ours: BTreeSet<(&'a str, &'a str)>,
    pub app: BTreeSet<(&'a str, &'a str)>,
    /// In GPUI's graph (in either lock).
    pub in_gpui: bool,
}

/// How an app's lock differs from ours.
#[derive(Debug)]
pub struct Comparison<'a> {
    /// The packages the app locks, and how many of them ours locks too.
    pub app_packages: usize,
    pub shared: usize,
    /// GPUI's graph first, then by name.
    pub drift: Vec<Drift<'a>>,
    /// The app's own versions beside ours: in a semver series none of ours is in, so our crates
    /// and GPUI's never resolve to them (Cargo keeps both); only the app's crates use them.
    pub beside: Vec<Drift<'a>>,
    /// Locked at fewer of our versions (the others are this workspace's): not drift.
    pub fewer: Vec<&'a str>,
    pub only_app: Vec<&'a str>,
    pub only_ours: usize,
}

/// The app's lock against ours. Drift is a package the app locks at a version or source ours
/// lacks. A package ours locks at more versions than the app's (an older one only this
/// workspace's other members use) is not drift: every version the app has, ours has.
pub fn compare<'a>(ours: &'a str, app: &'a str) -> Comparison<'a> {
    let (our_packages, app_packages) = (packages(ours), packages(app));
    let mut gpui = gpui_graph(&our_packages);
    gpui.extend(gpui_graph(&app_packages));
    let (ours, app) = (locked(&our_packages), locked(&app_packages));
    let (mut drift, mut beside, mut fewer, mut only_app) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (name, versions) in &app {
        let Some(locked) = ours.get(name) else {
            only_app.push(*name);
            continue;
        };
        let matched = |(version, source): &(&str, &str)| {
            locked
                .iter()
                .filter(|(v, s)| v == version && same_source(s, source))
                .count()
        };
        if versions.iter().all(|entry| matched(entry) > 0) {
            if versions.len() < locked.len() {
                fewer.push(*name);
            }
        } else {
            let entry = Drift {
                name,
                ours: locked.clone(),
                app: versions.clone(),
                in_gpui: gpui.contains(name),
            };
            // A crates.io package whose every version ours lacks is in a series none of ours is
            // in: the app's own. Our crates' and GPUI's requirements lie in the series ours locks,
            // so they never resolve to it (and when the app's lock lacks ours, the app's graph
            // holds none of the crates that need ours: an optional feature it leaves off).
            // Rustryx's own crates and the fork's come from git or a path: never the app's own.
            let crates_io = |set: &BTreeSet<(&str, &str)>| set.iter().all(|(_, s)| *s == CRATES_IO);
            let own = crates_io(versions)
                && crates_io(locked)
                && versions
                    .iter()
                    .filter(|e| matched(e) == 0)
                    .all(|(version, _)| {
                        locked
                            .iter()
                            .all(|(ours, _)| series(ours) != series(version))
                    });
            if own {
                beside.push(entry);
            } else {
                drift.push(entry);
            }
        }
    }
    drift.sort_by_key(|d| (!d.in_gpui, d.name));
    let shared = app.len() - only_app.len();
    Comparison {
        app_packages: app.len(),
        shared,
        drift,
        beside,
        fewer,
        only_app,
        only_ours: ours.len() - shared,
    }
}

/// A version's semver series, which Cargo resolves a requirement within: its major, or for a
/// 0.x version its minor too (0.28 and 0.29 never stand in for each other).
fn series(version: &str) -> (u64, u64) {
    let mut parts = version.split('.').map(|part| {
        part.split(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    });
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    if major == 0 { (0, minor) } else { (major, 0) }
}

fn describe(set: &BTreeSet<(&str, &str)>) -> String {
    set.iter()
        .map(|(version, source)| format!("{version} ({})", short(source)))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Comparison<'_> {
    pub fn report(&self) -> String {
        let list = |names: &[&str]| {
            if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            }
        };
        let drift: String = self
            .drift
            .iter()
            .map(|d| {
                format!(
                    "  {}{}: ours {}, the app's {}\n",
                    d.name,
                    if d.in_gpui { " (GPUI's graph)" } else { "" },
                    describe(&d.ours),
                    describe(&d.app)
                )
            })
            .collect();
        let beside: String = self
            .beside
            .iter()
            .map(|d| {
                format!(
                    "    {}: the app's {}, ours {}\n",
                    d.name,
                    describe(&d.app),
                    describe(&d.ours)
                )
            })
            .collect();
        let beside = if beside.is_empty() {
            String::new()
        } else {
            format!(
                "  beside ours (another semver series, which our crates and GPUI's never resolve to; the app's own):\n{beside}"
            )
        };
        format!(
            "Cargo.lock: the app locks {} packages, {} of them ours too; {} at a version or source ours lacks{}\n{drift}{beside}  \
             at fewer of our versions (the others are this workspace's): {}\n  \
             only in the app's: {}\n  \
             only in ours (this workspace's other members and theirs): {}\n",
            self.app_packages,
            self.shared,
            self.drift.len(),
            if self.drift.is_empty() { "" } else { ":" },
            list(&self.fewer),
            list(&self.only_app),
            self.only_ours
        )
    }

    /// How to bring the app's lock back to ours: `cargo update --precise` for each drift that
    /// is one crates.io version against one of ours.
    fn fixes(&self) -> Vec<String> {
        self.drift
            .iter()
            .filter(|d| d.ours.len() == 1 && d.app.len() == 1)
            .filter_map(|d| {
                let (ours, our_source) = *d.ours.first()?;
                let (app, app_source) = *d.app.first()?;
                (our_source == CRATES_IO && app_source == CRATES_IO)
                    .then(|| format!("cargo update -p {}@{app} --precise {ours}", d.name))
            })
            .collect()
    }
}

/// How the app's lock differs from ours, as text (`outside-app` prints it).
pub fn drift_report(ours: &str, app: &str) -> String {
    compare(ours, app).report()
}

/// The workspace members' directories, from the root manifest's `members = [...]`.
fn member_dirs(cargo: &str) -> Vec<&str> {
    let Some((_, rest)) = cargo.split_once("\nmembers = [") else {
        return Vec::new();
    };
    rest[..rest.find(']').unwrap_or(rest.len())]
        .split(',')
        .filter_map(|item| item.trim().strip_prefix('"')?.strip_suffix('"'))
        .collect()
}

/// The package names of the workspace's members.
fn member_names(root: &Path, cargo: &str) -> Result<Vec<String>> {
    member_dirs(cargo)
        .into_iter()
        .map(|dir| {
            let manifest = root.join(dir).join("Cargo.toml");
            let text = fs::read_to_string(&manifest)
                .with_context(|| format!("reading {}", manifest.display()))?;
            text.lines()
                .find_map(|line| {
                    line.strip_prefix("name = \"")?
                        .strip_suffix('"')
                        .map(str::to_string)
                })
                .with_context(|| format!("{} names no package", manifest.display()))
        })
        .collect()
}

/// Every version a text names on a line that mentions `tool`: three numbers, dot-separated.
fn versions_named<'a>(text: &'a str, tool: &str) -> Vec<&'a str> {
    text.lines()
        .filter(|line| line.contains(tool))
        .flat_map(|line| line.split(|c: char| !c.is_ascii_digit() && c != '.'))
        .filter(|word| {
            let parts: Vec<&str> = word.split('.').collect();
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty())
        })
        .collect()
}

/// What is wrong with our own lock (see the module's doc). `shared` is [`SHARED`] outside
/// tests; `members` the workspace's package names; `ci` and `cargo` the CI workflow and
/// the root manifest.
fn own_problems(
    lock: &str,
    members: &[&str],
    shared: &[&str],
    ci: &str,
    cargo: &str,
) -> Vec<String> {
    let all = packages(lock);
    let mut problems = Vec::new();

    let ours = |p: &Package| p.source.is_none() && members.contains(&p.name);
    for name in shared {
        // Who depends on which version: our crates, and the fork's.
        let mut users: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
        for user in all.iter().filter(|p| ours(p) || from_fork(p)) {
            for entry in &user.dependencies {
                if entry.split(' ').next() != Some(*name) {
                    continue;
                }
                let Some(dep) = resolve(&all, entry) else {
                    continue;
                };
                let (by_us, by_fork) = users.entry(dep.version).or_default();
                if ours(user) {
                    by_us.insert(user.name);
                } else {
                    by_fork.insert(user.name);
                }
            }
        }
        if users.is_empty() {
            if all.iter().any(|p| p.name == *name) {
                continue;
            }
            problems.push(format!(
                "Cargo.lock has no {name}: drop it from lock-check's list (xtask/src/lock_check.rs) and Cargo.toml's promise"
            ));
            continue;
        }
        if users.values().all(|(_, by_fork)| by_fork.is_empty()) {
            problems.push(format!(
                "no crate of the GPUI fork depends on {name} any more: drop it from lock-check's list (xtask/src/lock_check.rs) and Cargo.toml's \"GPUI's version\""
            ));
        }
        if users.len() > 1 {
            let each = users
                .iter()
                .map(|(version, (by_us, by_fork))| {
                    let who: Vec<&str> = by_us.iter().chain(by_fork).copied().collect();
                    format!("{version} for {}", who.join(", "))
                })
                .collect::<Vec<_>>()
                .join("; ");
            problems.push(format!(
                "{name} resolves to more than one version for our crates and GPUI's ({each}): keep Cargo.toml's requirement in the fork's semver range"
            ));
        }
    }

    let mut icu: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for p in all.iter().filter(|p| p.name.starts_with("icu_")) {
        icu.entry(p.name).or_default().insert(p.version);
    }
    for (name, versions) in icu.iter().filter(|(_, v)| v.len() > 1) {
        let versions: Vec<&str> = versions.iter().copied().collect();
        problems.push(format!(
            "Cargo.lock has {name} at {}: ICU's crates must be one version (GPUI's), or their data is built in twice",
            versions.join(" and ")
        ));
    }

    let bindgen: Vec<&str> = all
        .iter()
        .filter(|p| p.name == "wasm-bindgen")
        .map(|p| p.version)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    match bindgen[..] {
        [] => problems.push("Cargo.lock has no wasm-bindgen".to_string()),
        [version] => {
            let named = versions_named(ci, "wasm-bindgen");
            if named.is_empty() {
                problems.push(
                    ".github/workflows/ci.yml names no version of wasm-bindgen-cli".to_string(),
                );
            }
            for other in named.into_iter().filter(|v| *v != version) {
                problems.push(format!(
                    ".github/workflows/ci.yml installs wasm-bindgen-cli {other}, Cargo.lock has wasm-bindgen {version}: they must be equal"
                ));
            }
            let requirement = cargo
                .lines()
                .find_map(|line| line.strip_prefix("wasm-bindgen = \"")?.strip_suffix('"'));
            if requirement != Some(&format!("={version}")) {
                problems.push(format!(
                    "Cargo.toml asks for wasm-bindgen {}, not exactly =\"{version}\" (the version CI's wasm-bindgen-cli is)",
                    requirement.map_or("nothing".to_string(), |r| format!("\"{r}\""))
                ));
            }
        }
        _ => problems.push(format!(
            "Cargo.lock has wasm-bindgen at {}: one version, the CLI's",
            bindgen.join(" and ")
        )),
    }

    for p in all
        .iter()
        .filter(|p| p.source.is_none() && !members.contains(&p.name))
    {
        problems.push(format!(
            "Cargo.lock resolves {} {} from a local path, and it is no member of this workspace (a [patch] with a path, or gpui-local left on): remove it, `git checkout Cargo.lock`, then `cargo update -p <crate>`",
            p.name, p.version
        ));
    }
    problems
}

/// The lock a path names: the file, or the `Cargo.lock` in a directory.
fn lock_path(path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    if path.is_dir() {
        path.join("Cargo.lock")
    } else {
        path
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let (mut app, mut warn) = (None, false);
    for arg in args {
        match arg.as_str() {
            "--warn" => warn = true,
            other if other.starts_with('-') => bail!("unknown option `{other}`\n{USAGE}"),
            path if app.is_none() => app = Some(lock_path(path)),
            _ => bail!("{USAGE}"),
        }
    }
    let root = workspace_root();
    let read = |path: &Path| {
        fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
    };
    let ours = read(&root.join("Cargo.lock"))?;

    let Some(app) = app else {
        let cargo = read(&root.join("Cargo.toml"))?;
        let ci = read(&root.join(".github/workflows/ci.yml"))?;
        let members = member_names(&root, &cargo)?;
        let members: Vec<&str> = members.iter().map(String::as_str).collect();
        let problems = own_problems(&ours, &members, &SHARED, &ci, &cargo);
        if problems.is_empty() {
            let bindgen = packages(&ours)
                .into_iter()
                .find(|p| p.name == "wasm-bindgen")
                .map_or("?", |p| p.version);
            println!(
                "Cargo.lock: {} at one version each for our crates and GPUI's; ICU's crates at one version; wasm-bindgen {bindgen}, as CI installs wasm-bindgen-cli; nothing from a local path but our {} crates",
                SHARED.join(", "),
                members.len()
            );
            return Ok(());
        }
        for problem in &problems {
            eprintln!("{problem}");
        }
        if warn {
            eprintln!(
                "lock-check: {} problem(s), reported only (--warn)",
                problems.len()
            );
            return Ok(());
        }
        bail!("{} problem(s) with Cargo.lock", problems.len());
    };

    let text = read(&app)?;
    let comparison = compare(&ours, &text);
    print!("{}", comparison.report());
    if comparison.drift.is_empty() {
        println!(
            "lock-check: every package {} shares with Rustryx's lock is at a version and source Rustryx's has",
            app.display()
        );
        return Ok(());
    }
    eprintln!(
        "To match Rustryx's lock: seed the app's from it (Rustryx's Cargo.lock at the app's tag copied over the app's, then `cargo build`: Cargo keeps every entry it can and adds the app's own), or move each package back:"
    );
    for fix in comparison.fixes() {
        eprintln!("  {fix}");
    }
    let n = comparison.drift.len();
    if warn {
        eprintln!("lock-check: {n} package(s) drifted, reported only (--warn)");
        return Ok(());
    }
    bail!(
        "{n} package(s) in {} at a version or source Rustryx's lock lacks ({} in GPUI's graph); `--warn` reports without failing",
        app.display(),
        comparison.drift.iter().filter(|d| d.in_gpui).count()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const CRATES: &str = "registry+https://github.com/rust-lang/crates.io-index";
    const FORK: &str = "git+https://github.com/lukasgeciauskas/zed?rev=ceb7972ffba77eb0638f5834c0add0a718eb58b7#ceb7972ffba77eb0638f5834c0add0a718eb58b7";

    fn with_deps(name: &str, version: &str, source: Option<&str>, deps: &[&str]) -> String {
        let source = source.map_or(String::new(), |s| format!("source = \"{s}\"\n"));
        let deps = if deps.is_empty() {
            String::new()
        } else {
            let lines: String = deps.iter().map(|d| format!(" \"{d}\",\n")).collect();
            format!("dependencies = [\n{lines}]\n")
        };
        format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n{source}{deps}\n")
    }
    fn package(name: &str, version: &str, source: Option<&str>) -> String {
        with_deps(name, version, source, &[])
    }

    #[test]
    fn packages_reads_each_entry_and_stops_at_the_lock_end() {
        let lock = [
            "version = 4\n\n".to_string(),
            package("anyhow", "1.0.98", Some(CRATES)),
            with_deps("gpui", "0.2.2", Some(FORK), &["anyhow", "windows 0.62.2"]),
            "[[patch.unused]]\nname = \"khronos-egl\"\nversion = \"5.0.0\"\n".to_string(),
        ]
        .concat();
        let all = packages(&lock);
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!(
            all[1],
            Package {
                name: "gpui",
                version: "0.2.2",
                source: Some(FORK),
                dependencies: vec!["anyhow", "windows 0.62.2"],
            }
        );
        assert_eq!(resolve(&all, "anyhow").map(|p| p.version), Some("1.0.98"));
        assert!(resolve(&all, "anyhow 1.0.99").is_none());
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
    fn each_drift_is_named_gpuis_graph_first() {
        let ours = [
            package("anyhow", "1.0.98", Some(CRATES)),
            with_deps("gpui", "0.2.2", Some(FORK), &["wgpu"]),
            package("syn", "1.0.109", Some(CRATES)),
            package("syn", "2.0.100", Some(CRATES)),
            package("wgpu", "29.0.0", Some(CRATES)),
        ]
        .concat();
        let app = [
            package("anyhow", "1.0.99", Some(CRATES)),
            with_deps("gpui", "0.2.2", None, &["wgpu"]),
            package("syn", "2.0.100", Some(CRATES)),
            package("wgpu", "29.0.1", Some(CRATES)),
        ]
        .concat();
        let comparison = compare(&ours, &app);
        let report = comparison.report();
        assert!(
            report.contains("3 at a version or source ours lacks:\n  gpui (GPUI's graph): ours 0.2.2 (https://github.com/lukasgeciauskas/zed@ceb7972), the app's 0.2.2 (path)\n  wgpu (GPUI's graph): ours 29.0.0 (crates.io), the app's 29.0.1 (crates.io)\n  anyhow: ours 1.0.98 (crates.io), the app's 1.0.99 (crates.io)\n"),
            "{report}"
        );
        // One of our two versions left out is no drift: the app's version is ours.
        assert!(!report.contains("  syn: "), "{report}");
        assert!(
            report.contains("at fewer of our versions (the others are this workspace's): syn\n"),
            "{report}"
        );
        // A crates.io version against one of ours can be moved back; a source cannot.
        assert_eq!(
            comparison.fixes(),
            vec![
                "cargo update -p wgpu@29.0.1 --precise 29.0.0",
                "cargo update -p anyhow@1.0.99 --precise 1.0.98",
            ]
        );
    }

    #[test]
    fn rustryx_from_its_repository_is_ours() {
        let ours = package("rustryx", "0.2.0", None);
        let tagged = |tag: &str, version: &str| {
            package(
                "rustryx",
                version,
                Some(&format!(
                    "git+{REPOSITORY}?tag={tag}#e4ba6d2aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                )),
            )
        };
        assert!(compare(&ours, &tagged("v0.2.0", "0.2.0")).drift.is_empty());
        let dot_git = package(
            "rustryx",
            "0.2.0",
            Some(&format!("git+{REPOSITORY}.git?tag=v0.2.0#e4ba6d2")),
        );
        assert!(compare(&ours, &dot_git).drift.is_empty());
        // Another tag than this checkout's version, or another repository, is drift.
        assert_eq!(compare(&ours, &tagged("v0.1.0", "0.1.0")).drift.len(), 1);
        let elsewhere = package(
            "rustryx",
            "0.2.0",
            Some("git+https://github.com/someone/rustryx-fork?tag=v0.2.0#e4ba6d2"),
        );
        assert_eq!(compare(&ours, &elsewhere).drift.len(), 1);
    }

    const CI: &str = "      - name: Install wasm-bindgen's test runner\n        run: |\n          if ! wasm-bindgen-test-runner --version 2>/dev/null | grep -q \" 0.2.130\"; then\n            cargo install wasm-bindgen-cli --version 0.2.130 --locked\n          fi\n";
    const CARGO: &str = "[workspace.dependencies]\nwasm-bindgen = \"=0.2.130\"\n";

    fn own_lock(ours_accesskit: &str, fork_deps: &[&str], extra: &[String]) -> String {
        let mut lock = vec![
            with_deps(
                "rustryx-primitives",
                "0.2.0",
                None,
                &[ours_accesskit, "icu_locale", "wasm-bindgen"],
            ),
            with_deps("gpui", "0.2.2", Some(FORK), fork_deps),
            package("accesskit", "0.24.1", Some(CRATES)),
            package("icu_locale", "2.4.0", Some(CRATES)),
            package("icu_segmenter", "2.4.0", Some(CRATES)),
            package("wasm-bindgen", "0.2.130", Some(CRATES)),
        ];
        lock.extend_from_slice(extra);
        lock.concat()
    }
    const MEMBERS: [&str; 1] = ["rustryx-primitives"];
    const LIST: [&str; 2] = ["accesskit", "wasm-bindgen"];
    const FORK_DEPS: [&str; 3] = ["accesskit", "icu_segmenter", "wasm-bindgen"];

    #[test]
    fn our_lock_that_holds_passes() {
        let lock = own_lock("accesskit", &FORK_DEPS, &[]);
        assert_eq!(
            own_problems(&lock, &MEMBERS, &LIST, CI, CARGO),
            Vec::<String>::new()
        );
    }

    #[test]
    fn each_broken_invariant_is_named() {
        // Our crate on a newer accesskit than GPUI's: two copies.
        let split = own_lock(
            "accesskit 0.25.0",
            &["accesskit 0.24.1", "icu_segmenter", "wasm-bindgen"],
            &[package("accesskit", "0.25.0", Some(CRATES))],
        );
        let split = own_problems(&split, &MEMBERS, &LIST, CI, CARGO);
        assert_eq!(split.len(), 1, "{split:?}");
        assert!(
            split[0].starts_with("accesskit resolves to more than one version for our crates and GPUI's (0.24.1 for gpui; 0.25.0 for rustryx-primitives)"),
            "{split:?}"
        );

        // GPUI no longer uses one: the promise is stale.
        let gone = own_lock("accesskit", &["icu_segmenter", "wasm-bindgen"], &[]);
        let gone = own_problems(&gone, &MEMBERS, &LIST, CI, CARGO);
        assert_eq!(gone.len(), 1, "{gone:?}");
        assert!(gone[0].contains("no crate of the GPUI fork depends on accesskit"));

        // ICU twice.
        let icu = own_lock(
            "accesskit",
            &FORK_DEPS,
            &[package("icu_locale", "1.5.0", Some(CRATES))],
        );
        let icu = own_problems(&icu, &MEMBERS, &LIST, CI, CARGO);
        assert_eq!(icu.len(), 1, "{icu:?}");
        assert!(icu[0].contains("icu_locale at 1.5.0 and 2.4.0"), "{icu:?}");

        // CI's CLI and Cargo.toml's requirement against the lock's wasm-bindgen.
        let lock = own_lock("accesskit", &FORK_DEPS, &[]);
        let ci = own_problems(
            &lock,
            &MEMBERS,
            &LIST,
            &CI.replace("0.2.130", "0.2.129"),
            CARGO,
        );
        assert_eq!(ci.len(), 2, "{ci:?}");
        assert!(
            ci.iter()
                .all(|p| p.contains("installs wasm-bindgen-cli 0.2.129"))
        );
        let loose = own_problems(&lock, &MEMBERS, &LIST, CI, "wasm-bindgen = \"0.2.120\"\n");
        assert_eq!(loose.len(), 1, "{loose:?}");
        assert!(loose[0].contains("not exactly =\"0.2.130\""), "{loose:?}");
        let none = own_problems(&lock, &MEMBERS, &LIST, "jobs:\n", CARGO);
        assert!(
            none[0].contains("names no version of wasm-bindgen-cli"),
            "{none:?}"
        );

        // A local path that is no member of ours.
        let local = own_lock(
            "accesskit",
            &FORK_DEPS,
            &[package("gpui_macros", "0.1.0", None)],
        );
        let local = own_problems(&local, &MEMBERS, &LIST, CI, CARGO);
        assert_eq!(local.len(), 1, "{local:?}");
        assert!(local[0].starts_with("Cargo.lock resolves gpui_macros 0.1.0 from a local path"));
    }

    #[test]
    fn versions_and_members_are_read() {
        assert_eq!(
            versions_named(CI, "wasm-bindgen"),
            vec!["0.2.130", "0.2.130"]
        );
        assert_eq!(
            member_dirs(
                "[workspace]\nresolver = \"3\"\nmembers = [\n    \"crates/a\",\n    \"xtask\",\n]\n"
            ),
            vec!["crates/a", "xtask"]
        );
        let root = workspace_root();
        let cargo = fs::read_to_string(root.join("Cargo.toml")).unwrap();
        let names = member_names(&root, &cargo).unwrap();
        for name in ["rustryx", "rustryx-gallery", "xtask"] {
            assert!(names.iter().any(|n| n == name), "{names:?}");
        }
    }

    #[test]
    fn an_apps_own_version_in_another_series_sits_beside_ours() {
        let ours = [
            package("tungstenite", "0.28.0", Some(CRATES)),
            package("rustls", "0.23.46", Some(CRATES)),
        ]
        .concat();
        // the app keeps GPUI's 0.28 and adds its own 0.29: beside, not drift
        let app = [
            package("tungstenite", "0.28.0", Some(CRATES)),
            package("tungstenite", "0.29.0", Some(CRATES)),
            package("rustls", "0.23.46", Some(CRATES)),
        ]
        .concat();
        let c = compare(&ours, &app);
        assert!(c.drift.is_empty(), "{:?}", c.drift);
        assert_eq!(
            c.beside.iter().map(|d| d.name).collect::<Vec<_>>(),
            ["tungstenite"]
        );
        assert!(c.report().contains("beside ours"), "{}", c.report());
        // a newer version in the same series is drift: our crates would build against it
        let bumped = [
            package("tungstenite", "0.28.0", Some(CRATES)),
            package("rustls", "0.23.49", Some(CRATES)),
        ]
        .concat();
        let c = compare(&ours, &bumped);
        assert_eq!(
            c.drift.iter().map(|d| d.name).collect::<Vec<_>>(),
            ["rustls"]
        );
        assert!(c.beside.is_empty());
        // and the same version from another source is drift too
        let other = package("tungstenite", "0.28.0", Some("git+https://example.com/t#1"));
        assert_eq!(compare(&ours, &other).drift.len(), 1);
        // the app's own in place of ours (the feature of ours that needs ours left off) too
        let replaced = package("tungstenite", "0.29.0", Some(CRATES));
        let c = compare(&ours, &replaced);
        assert!(c.drift.is_empty() && c.beside.len() == 1, "{c:?}");
        // but only on crates.io: another series from git is drift
        let git = package("tungstenite", "0.29.0", Some("git+https://example.com/t#1"));
        assert_eq!(compare(&ours, &git).drift.len(), 1);
        assert_eq!(series("0.28.3"), (0, 28));
        assert_eq!(series("1.4.0"), series("1.9.2"));
        assert_ne!(series("2.0.0"), series("1.0.0"));
    }
}
