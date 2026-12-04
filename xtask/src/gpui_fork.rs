//! Our GPUI fork: github.com/lukasgeciauskas/zed, branch `astryx` (Zed main
//! plus our renderer patches; see docs/gpui-fork.md).
//!
//! - `gpui-local on|off`: build against the local checkout at `../zed-astryx`
//!   while writing renderer patches, through a marked `[patch]` block in the
//!   workspace Cargo.toml. Turn it off before committing.
//! - `bump-gpui <rev>`: pin the fork revision everywhere the workspace names
//!   it, after pushing the fork: the manifest, README's snippet and UPSTREAM's table.
//! - `check-pins`: fail when those disagree or a `gpui-local` block is in the manifest
//!   (CI runs it).

use std::fs;

use anyhow::{Context, Result, bail};

use crate::workspace_root;

pub const FORK_URL: &str = "https://github.com/lukasgeciauskas/zed";
const BEGIN: &str = "# BEGIN gpui-local (cargo xtask gpui-local; never commit)";
const END: &str = "# END gpui-local";

fn local_block() -> String {
    format!(
        "{BEGIN}\n[patch.\"{FORK_URL}\"]\ngpui = {{ path = \"../zed-astryx/crates/gpui\" }}\ngpui_platform = {{ path = \"../zed-astryx/crates/gpui_platform\" }}\ngpui_web = {{ path = \"../zed-astryx/crates/gpui_web\" }}\nreqwest_client = {{ path = \"../zed-astryx/crates/reqwest_client\" }}\nhttp_client_tls = {{ path = \"../zed-astryx/crates/http_client_tls\" }}\n{END}\n"
    )
}

fn strip_block(text: &str) -> String {
    match (text.find(BEGIN), text.find(END)) {
        (Some(start), Some(end)) => {
            let end = end + END.len();
            let end = text[end..].find('\n').map_or(text.len(), |n| end + n + 1);
            format!("{}{}", &text[..start], &text[end..])
        }
        _ => text.to_string(),
    }
}

pub fn local(args: &[String]) -> Result<()> {
    let root = workspace_root();
    let manifest = root.join("Cargo.toml");
    let text = fs::read_to_string(&manifest)?;
    let stripped = strip_block(&text);
    match args.first().map(String::as_str) {
        Some("on") => {
            let checkout = root.join("../zed-astryx/crates/gpui");
            if !checkout.exists() {
                bail!(
                    "no local fork checkout at {}: git clone --branch astryx {FORK_URL} ../zed-astryx",
                    checkout.display()
                );
            }
            fs::write(
                &manifest,
                format!("{}\n{}", stripped.trim_end(), "\n") + &local_block(),
            )?;
            println!(
                "building against ../zed-astryx; run `cargo xtask gpui-local off` before committing"
            );
        }
        Some("off") => {
            fs::write(&manifest, format!("{}\n", stripped.trim_end()))?;
            println!("building against the pinned fork revision");
        }
        _ => bail!("usage: cargo xtask gpui-local on|off"),
    }
    Ok(())
}

pub fn bump(args: &[String]) -> Result<()> {
    let rev = args.first().context("usage: cargo xtask bump-gpui <rev>")?;
    if !is_rev(rev) {
        bail!("give the full 40-character commit hash");
    }
    let root = workspace_root();
    for file in PIN_FILES {
        let path = root.join(file);
        let text = fs::read_to_string(&path)?;
        fs::write(&path, repin(&text, rev))?;
    }
    println!("pinned the GPUI fork at {rev}; run `cargo update -p gpui` and the full test suite");
    Ok(())
}

/// The files that name the fork's revision: the manifest, README's snippet for apps and
/// UPSTREAM's table.
const PIN_FILES: [&str; 3] = ["Cargo.toml", "README.md", "UPSTREAM.md"];
/// How UPSTREAM.md's GPUI row names the fork's revision.
const UPSTREAM_ROW: &str = "| GPUI |";
const UPSTREAM_AT: &str = "`lukasgeciauskas/zed` at `";

fn is_rev(text: &str) -> bool {
    text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// Where a line names the fork's revision: a dependency on the fork (`rev = "…"`), or
/// UPSTREAM's GPUI row (the first revision after "at"; the Zed base after it stays).
fn rev_span(line: &str) -> Option<(usize, usize)> {
    let start = if line.contains(FORK_URL) && line.contains("rev = \"") {
        line.find("rev = \"")? + 7
    } else if line.starts_with(UPSTREAM_ROW) {
        line.find(UPSTREAM_AT)? + UPSTREAM_AT.len()
    } else {
        return None;
    };
    let end = start + line[start..].find(['"', '`'])?;
    Some((start, end))
}

/// `text` with every revision of the fork it names set to `rev`, whatever each was.
fn repin(text: &str, rev: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match rev_span(line) {
            Some((start, end)) => {
                out.push_str(&line[..start]);
                out.push_str(rev);
                out.push_str(&line[end..]);
            }
            None => out.push_str(line),
        }
    }
    out
}

/// Every revision of the fork a text names, in order.
fn revs(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| rev_span(line).map(|(start, end)| &line[start..end]))
        .collect()
}

/// The crates the workspace takes from the fork, as `local_block` lists them.
const FORK_CRATES: [&str; 5] = [
    "gpui",
    "gpui_platform",
    "gpui_web",
    "reqwest_client",
    "http_client_tls",
];

/// What is wrong with the lockfile's fork crates: one resolved from a local path (no
/// `source`, which `gpui-local on` leaves behind until the lock is checked out again), or
/// from a revision other than `pin`.
fn lock_problems(lock: &str, pin: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let expected = format!("git+{FORK_URL}?rev={pin}#{pin}");
    for package in lock.split("[[package]]").skip(1) {
        let field = |key: &str| {
            package.lines().find_map(|line| {
                line.strip_prefix(key)?
                    .strip_prefix(" = \"")?
                    .strip_suffix('"')
            })
        };
        let Some(name) = field("name") else { continue };
        let source = field("source");
        let from_fork = source.is_some_and(|source| source.contains("lukasgeciauskas/zed"));
        if !FORK_CRATES.contains(&name) && !from_fork {
            continue;
        }
        match source {
            None => problems.push(format!(
                "Cargo.lock resolves {name} from a local path (left by gpui-local): run `git checkout Cargo.lock`, then `cargo update -p gpui`"
            )),
            Some(source) if source != expected => problems.push(format!(
                "Cargo.lock takes {name} from {source}, not the pinned {pin}: run `cargo update -p gpui`"
            )),
            Some(_) => {}
        }
    }
    problems
}

/// What is wrong with the pins: a committed `gpui-local` block, the manifest's fork crates
/// at different revisions, README's snippet or UPSTREAM's table naming another one, or the
/// lockfile's fork crates from a local path or another revision.
fn pin_problems(cargo: &str, readme: &str, upstream: &str, lock: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if cargo.contains(BEGIN) || cargo.contains("../zed-astryx") {
        problems.push(
            "Cargo.toml builds against the local fork checkout (a gpui-local [patch] block): run `cargo xtask gpui-local off`"
                .to_string(),
        );
    }
    // The manifest without a gpui-local block, whose paths name no revision anyway.
    let manifest = strip_block(cargo);
    let pinned = revs(&manifest);
    let Some(&pin) = pinned.first() else {
        problems.push(format!("Cargo.toml names no revision of {FORK_URL}"));
        return problems;
    };
    if let Some(other) = pinned.iter().find(|rev| **rev != pin || !is_rev(rev)) {
        problems.push(format!(
            "Cargo.toml pins the fork's crates at different revisions ({pin} and {other}): use `cargo xtask bump-gpui <rev>`"
        ));
    }
    problems.extend(lock_problems(lock, pin));
    for (file, text) in [("README.md", readme), ("UPSTREAM.md", upstream)] {
        let named = revs(text);
        if named.is_empty() {
            problems.push(format!("{file} names no revision of the fork"));
        }
        for rev in named.into_iter().filter(|rev| *rev != pin) {
            problems.push(format!(
                "{file} names the fork at {rev}, Cargo.toml at {pin}: run `cargo xtask bump-gpui {pin}`"
            ));
        }
    }
    problems
}

/// `check-pins`: fails when the pins disagree or a `gpui-local` block is in the manifest
/// (CI runs it; see [`pin_problems`]).
pub fn check_pins(_args: &[String]) -> Result<()> {
    let root = workspace_root();
    let read =
        |file: &str| fs::read_to_string(root.join(file)).with_context(|| format!("reading {file}"));
    let problems = pin_problems(
        &read("Cargo.toml")?,
        &read("README.md")?,
        &read("UPSTREAM.md")?,
        &read("Cargo.lock")?,
    );
    if problems.is_empty() {
        println!("the fork's pins agree in Cargo.toml, Cargo.lock, README.md and UPSTREAM.md");
        return Ok(());
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    bail!("{} problem(s) with the GPUI fork's pins", problems.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const BASE: &str = "0000000000000000000000000000000000000000";

    fn cargo(rev: &str) -> String {
        format!(
            "[workspace.dependencies]\ngpui = {{ git = \"{FORK_URL}\", rev = \"{rev}\", default-features = false }}\ngpui_web = {{ git = \"{FORK_URL}\", rev = \"{rev}\" }}\nurl = \"2.5\"\n"
        )
    }
    fn readme(rev: &str) -> String {
        format!("```toml\ngpui = {{ git = \"{FORK_URL}\", rev = \"{rev}\" }}\n```\n")
    }
    fn lock(rev: &str) -> String {
        format!(
            "version = 4\n\n[[package]]\nname = \"gpui\"\nversion = \"0.2.2\"\nsource = \"git+{FORK_URL}?rev={rev}#{rev}\"\n\n[[package]]\nname = \"gpui_wgpu\"\nversion = \"0.1.0\"\nsource = \"git+{FORK_URL}?rev={rev}#{rev}\"\n\n[[package]]\nname = \"url\"\nversion = \"2.5.4\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
        )
    }
    fn upstream(rev: &str) -> String {
        format!(
            "| What | Value |\n|---|---|\n| GPUI | the fork `lukasgeciauskas/zed` at `{rev}`, based on Zed `{BASE}` (2026-11-29) |\n"
        )
    }

    #[test]
    fn repin_rewrites_every_pin_whatever_it_was() {
        // UPSTREAM's row names neither the fork's URL nor `rev = "`: it was never rewritten
        // before, and stayed at an old revision.
        assert_eq!(repin(&upstream(A), B), upstream(B));
        assert_eq!(repin(&cargo(A), B), cargo(B));
        assert_eq!(repin(&readme(A), B), readme(B));
        // The Zed base beside it is left alone.
        assert!(repin(&upstream(A), B).contains(BASE));
        // Mixed revisions all end at the new one.
        let mixed = cargo(A).replacen(A, B, 1);
        assert_eq!(repin(&mixed, A), cargo(A));
    }

    #[test]
    fn pins_that_agree_pass() {
        assert_eq!(
            pin_problems(&cargo(A), &readme(A), &upstream(A), &lock(A)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn each_drift_is_named() {
        let stale_upstream = pin_problems(&cargo(A), &readme(A), &upstream(B), &lock(A));
        assert_eq!(stale_upstream.len(), 1);
        assert!(stale_upstream[0].starts_with("UPSTREAM.md names the fork at bbbb"));

        let stale_readme = pin_problems(&cargo(A), &readme(B), &upstream(A), &lock(A));
        assert!(stale_readme[0].starts_with("README.md names the fork at bbbb"));

        let split = pin_problems(
            &cargo(A).replacen(A, B, 1),
            &readme(B),
            &upstream(B),
            &lock(A),
        );
        assert!(
            split.iter().any(|p| p.contains("different revisions")),
            "{split:?}"
        );

        let local = format!("{}\n{}", cargo(A), local_block());
        let local = pin_problems(&local, &readme(A), &upstream(A), &lock(A));
        assert_eq!(local.len(), 1, "{local:?}");
        assert!(local[0].contains("gpui-local"));

        let none = pin_problems("[workspace]\n", &readme(A), &upstream(A), &lock(A));
        assert!(none[0].contains("names no revision"));

        // The lock: fork crates from another revision, or one from a local path.
        let old_lock = pin_problems(&cargo(A), &readme(A), &upstream(A), &lock(B));
        assert_eq!(old_lock.len(), 2, "{old_lock:?}");
        assert!(old_lock.iter().all(|p| p.contains("not the pinned")));
        let git_source = format!("source = \"git+{FORK_URL}?rev={A}#{A}\"\n");
        let path_lock = lock(A).replacen(&git_source, "", 1);
        let path_lock = pin_problems(&cargo(A), &readme(A), &upstream(A), &path_lock);
        assert_eq!(path_lock.len(), 1, "{path_lock:?}");
        assert!(path_lock[0].contains("local path"));
    }
}
