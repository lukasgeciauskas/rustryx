//! Our GPUI fork: github.com/lukasgeciauskas/zed, branch `astryx` (Zed main
//! plus our renderer patches; see docs/gpui-fork.md).
//!
//! - `gpui-local on|off`: build against the local checkout at `../zed-astryx`
//!   while writing renderer patches, through a marked `[patch]` block in the
//!   workspace Cargo.toml. Turn it off before committing.
//! - `bump-gpui <rev>`: pin the fork revision everywhere the workspace names
//!   it, after pushing the fork: the manifest, README and UPSTREAM's table.
//! - `check-pins`: fail when those disagree or a `gpui-local` block is in the manifest
//!   (CI runs it). README's snippet for apps names no revision (apps take GPUI through
//!   `rustryx::gpui`), but any README names must be the pinned one.
//! - `fork-reach`: fail when a fork revision Rustryx has ever pinned is held by no branch or
//!   tag of the fork (`bump-gpui` runs it when the clone is there).
//! - `patch-check`: fail when Zed's workspace patches a crate our graph has and we don't
//!   (patches apply only at a workspace root, so ours and every app's must repeat Zed's),
//!   when ours point elsewhere, or when README's snippet for apps differs (CI runs it).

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
    // The pins before this one must stay fetchable too (a rebase's force-push drops what no
    // branch or tag holds): checked here when the clone is at hand.
    if root.join("../zed-astryx/.git").exists() {
        fork_reach(&[])?;
    } else {
        println!("no clone at ../zed-astryx: run `cargo xtask fork-reach` where there is one");
    }
    Ok(())
}

/// The files that name the fork's revision: the manifest, README (which may name none: its
/// snippet for apps takes GPUI through `rustryx`) and UPSTREAM's table.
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
/// at different revisions, README or UPSTREAM's table naming another one (or UPSTREAM's
/// naming none; README may, since apps take GPUI through `rustryx::gpui`), or the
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
    for (file, text, required) in [
        ("README.md", readme, false),
        ("UPSTREAM.md", upstream, true),
    ] {
        let named = revs(text);
        if required && named.is_empty() {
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
    let (cargo, readme) = (read("Cargo.toml")?, read("README.md")?);
    let mut problems = pin_problems(&cargo, &readme, &read("UPSTREAM.md")?, &read("Cargo.lock")?);
    problems.extend(crate::release::tag_problems(&cargo, &readme));
    if problems.is_empty() {
        println!("the fork's pins agree in Cargo.toml, Cargo.lock, README.md and UPSTREAM.md");
        return Ok(());
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    bail!("{} problem(s) with the GPUI fork's pins", problems.len())
}

/// Every revision of the fork that Rustryx's Cargo.toml has ever pinned, from the
/// manifest's history (`git log -p`), each once.
fn history_revs(log: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in log.lines() {
        let line = line.strip_prefix(['+', '-', ' ']).unwrap_or(line);
        if let Some((start, end)) = rev_span(line) {
            let rev = &line[start..end];
            if is_rev(rev) && !out.iter().any(|r| r == rev) {
                out.push(rev.to_string());
            }
        }
    }
    out
}

fn git_in(dir: &std::path::Path, args: &[&str]) -> Result<std::process::Output> {
    std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .with_context(|| format!("failed to run git {}", args.join(" ")))
}

/// `fork-reach`: every fork revision Rustryx has pinned must still be fetchable, held by a
/// branch or a tag of the fork on GitHub (a rebase's force-push drops what no ref holds, so
/// MAINTENANCE.md tags the old tip first). Reads the clone at `../zed-astryx` after fetching
/// its branches and tags.
pub fn fork_reach(_args: &[String]) -> Result<()> {
    let root = workspace_root();
    let clone = root.join("../zed-astryx");
    if !clone.join(".git").exists() {
        bail!(
            "no fork clone at {}: git clone --branch astryx {FORK_URL} ../zed-astryx",
            clone.display()
        );
    }
    let fetched = git_in(&clone, &["fetch", "-q", "origin", "--tags"])?;
    if !fetched.status.success() {
        bail!(
            "git fetch in ../zed-astryx failed: {}",
            String::from_utf8_lossy(&fetched.stderr).trim()
        );
    }
    let log = git_in(&root, &["log", "-p", "--format=", "--", "Cargo.toml"])?;
    let revs = history_revs(&String::from_utf8_lossy(&log.stdout));
    let mut unreachable = Vec::new();
    let mut by_ref: Vec<(String, usize)> = Vec::new();
    for rev in &revs {
        let refs = git_in(
            &clone,
            &[
                "for-each-ref",
                "--contains",
                rev,
                "--format=%(refname:short)",
                "refs/remotes/origin",
                "refs/tags",
            ],
        )?;
        let refs = String::from_utf8_lossy(&refs.stdout)
            .trim()
            .replace('\n', ", ");
        if refs.is_empty() {
            unreachable.push(rev.clone());
        } else if let Some(entry) = by_ref.iter_mut().find(|(r, _)| *r == refs) {
            entry.1 += 1;
        } else {
            by_ref.push((refs, 1));
        }
    }
    for (refs, count) in &by_ref {
        println!("{count:>3} held by {refs}");
    }
    if !unreachable.is_empty() {
        for rev in &unreachable {
            eprintln!("{rev}: no branch or tag of the fork holds it (or the clone lacks it)");
        }
        bail!(
            "{} of {} pinned revisions are not held by the fork: tag them (git tag astryx-<date> <rev>) and push the tag",
            unreachable.len(),
            revs.len()
        );
    }
    println!(
        "all {} fork revisions Rustryx has pinned are held by a branch or tag",
        revs.len()
    );
    Ok(())
}

/// The `[patch.crates-io]` entries of a manifest (or of the TOML in README's snippet): each
/// crate's name and where it comes from (`git@rev`, the URL without a trailing `.git`).
fn patches(manifest: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') || line.starts_with("```") {
            inside = line == "[patch.crates-io]";
            continue;
        }
        if !inside || line.starts_with('#') {
            continue;
        }
        let value = |key: &str| {
            let start = line.find(&format!("{key} = \""))? + key.len() + 4;
            Some(&line[start..start + line[start..].find('"')?])
        };
        let (Some((name, _)), Some(git)) = (line.split_once(" = "), value("git")) else {
            continue;
        };
        let source = format!(
            "{}@{}",
            git.trim_end_matches(".git"),
            value("rev").unwrap_or("HEAD")
        );
        out.push((name.trim().to_string(), source));
    }
    out
}

/// The names of the packages a lockfile holds.
fn locked_names(lock: &str) -> Vec<&str> {
    lock.lines()
        .filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
        .collect()
}

/// What is wrong with our `[patch.crates-io]` against Zed's: a crate Zed patches that our
/// lockfile holds and we don't patch the same way, a patch of ours Zed no longer has, or
/// README's snippet for apps out of step with ours.
fn patch_problems(ours: &str, readme: &str, zeds: &str, lock: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let ours = patches(ours);
    let zeds = patches(zeds);
    let locked = locked_names(lock);
    let find = |list: &[(String, String)], name: &str| {
        list.iter().find(|(n, _)| n == name).map(|(_, s)| s.clone())
    };
    for (name, source) in &zeds {
        if !locked.contains(&name.as_str()) {
            continue;
        }
        match find(&ours, name) {
            None => problems.push(format!(
                "Zed patches {name} ({source}) and Cargo.lock has it: add it to [patch.crates-io] in Cargo.toml and README"
            )),
            Some(mine) if mine != *source => problems.push(format!(
                "Cargo.toml patches {name} from {mine}, Zed from {source}: use Zed's"
            )),
            Some(_) => {}
        }
    }
    for (name, _) in &ours {
        if find(&zeds, name).is_none() {
            problems.push(format!(
                "Cargo.toml patches {name}, which Zed's workspace no longer does: drop it"
            ));
        }
    }
    // A patch whose version no locked requirement accepts is left out, with a warning, and
    // the crate stays crates.io's: what happened to windows-capture until `cargo update -p`.
    if let Some((_, unused)) = lock.split_once("[[patch.unused]]") {
        for name in locked_names(unused) {
            problems.push(format!(
                "Cargo.lock lists the patch of {name} as unused (crates.io's is locked instead): run `cargo update -p {name}`"
            ));
        }
    }
    let snippet = patches(readme);
    if snippet != ours {
        let names = |list: &[(String, String)]| {
            list.iter()
                .map(|(n, _)| n.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        problems.push(format!(
            "README's snippet patches [{}], Cargo.toml [{}]: apps must repeat exactly ours",
            names(&snippet),
            names(&ours)
        ));
    }
    problems
}

/// `patch-check`: compares our `[patch.crates-io]` with the one at the root of the fork's
/// workspace, at the pinned revision (or `../zed-astryx` with `gpui-local on`).
pub fn patch_check(_args: &[String]) -> Result<()> {
    let root = workspace_root();
    let read = |path: &std::path::Path| {
        fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
    };
    let gpui =
        crate::gpui_src::package_dir("gpui")?.context("gpui is not in the dependency graph")?;
    let zed_manifest = gpui
        .parent()
        .and_then(std::path::Path::parent)
        .context("gpui is not inside a Zed checkout")?
        .join("Cargo.toml");
    let problems = patch_problems(
        &read(&root.join("Cargo.toml"))?,
        &read(&root.join("README.md"))?,
        &read(&zed_manifest)?,
        &read(&root.join("Cargo.lock"))?,
    );
    if problems.is_empty() {
        println!(
            "[patch.crates-io] repeats every patch of Zed's ({}) that our graph needs, and README matches",
            zed_manifest.display()
        );
        return Ok(());
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    bail!("{} problem(s) with [patch.crates-io]", problems.len())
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

    const ZED: &str = "[workspace]\n\n[patch.crates-io]\n# A comment.\nasync-task = { git = \"https://github.com/smol-rs/async-task\", rev = \"41fd\" }\nkhronos-egl = { git = \"https://github.com/zed-industries/khronos-egl\", rev = \"4221\" }\ncpal = { git = \"https://github.com/RustAudio/cpal\", rev = \"e161\" }\n\n[profile.dev]\n";
    const LOCK: &str =
        "[[package]]\nname = \"async-task\"\n\n[[package]]\nname = \"khronos-egl\"\n";

    fn ours(entries: &[&str]) -> String {
        format!(
            "[workspace]\n\n[patch.crates-io]\n{}\n\n[profile.dev]\n",
            entries.join("\n")
        )
    }
    fn snippet(entries: &[&str]) -> String {
        format!(
            "```toml\n[dependencies]\ngpui = {{ git = \"x\" }}\n\n[patch.crates-io]\n{}\n```\n",
            entries.join("\n")
        )
    }
    const TASK: &str =
        "async-task = { git = \"https://github.com/smol-rs/async-task\", rev = \"41fd\" }";
    const EGL: &str = "khronos-egl = { git = \"https://github.com/zed-industries/khronos-egl.git\", rev = \"4221\" }";

    #[test]
    fn patches_read_each_entry_and_stop_at_the_section_end() {
        assert_eq!(
            patches(ZED),
            vec![
                (
                    "async-task".to_string(),
                    "https://github.com/smol-rs/async-task@41fd".to_string()
                ),
                (
                    "khronos-egl".to_string(),
                    "https://github.com/zed-industries/khronos-egl@4221".to_string()
                ),
                (
                    "cpal".to_string(),
                    "https://github.com/RustAudio/cpal@e161".to_string()
                ),
            ]
        );
        assert_eq!(patches(&snippet(&[TASK])).len(), 1);
    }

    #[test]
    fn zeds_patches_our_graph_needs_must_be_repeated() {
        // cpal is not in our lock: no need to repeat it. The .git suffix doesn't matter.
        let good = patch_problems(&ours(&[TASK, EGL]), &snippet(&[TASK, EGL]), ZED, LOCK);
        assert_eq!(good, Vec::<String>::new());

        let missing = patch_problems(&ours(&[TASK]), &snippet(&[TASK]), ZED, LOCK);
        assert_eq!(missing.len(), 1, "{missing:?}");
        assert!(missing[0].starts_with("Zed patches khronos-egl"));

        let elsewhere = EGL.replace("4221", "9999");
        let elsewhere = patch_problems(
            &ours(&[TASK, &elsewhere]),
            &snippet(&[TASK, &elsewhere]),
            ZED,
            LOCK,
        );
        assert!(elsewhere[0].contains("use Zed's"), "{elsewhere:?}");

        let stale =
            "calloop = { git = \"https://github.com/zed-industries/calloop\", rev = \"3759\" }";
        let stale = patch_problems(
            &ours(&[TASK, EGL, stale]),
            &snippet(&[TASK, EGL, stale]),
            ZED,
            LOCK,
        );
        assert!(stale[0].contains("no longer does"), "{stale:?}");

        let unused =
            format!("{LOCK}\n[[patch.unused]]\nname = \"khronos-egl\"\nversion = \"5.0.0\"\n");
        let unused = patch_problems(&ours(&[TASK, EGL]), &snippet(&[TASK, EGL]), ZED, &unused);
        assert_eq!(unused.len(), 1, "{unused:?}");
        assert!(unused[0].contains("as unused"));

        let readme = patch_problems(&ours(&[TASK, EGL]), &snippet(&[TASK]), ZED, LOCK);
        assert_eq!(readme.len(), 1, "{readme:?}");
        assert!(readme[0].starts_with("README's snippet"));
    }

    #[test]
    fn history_revs_lists_each_pin_once() {
        let log = format!(
            "diff --git a/Cargo.toml b/Cargo.toml\n-gpui = {{ git = \"{FORK_URL}\", rev = \"{A}\" }}\n+gpui = {{ git = \"{FORK_URL}\", rev = \"{B}\" }}\n+gpui_web = {{ git = \"{FORK_URL}\", rev = \"{B}\" }}\ndiff --git a/Cargo.toml b/Cargo.toml\n+gpui = {{ git = \"{FORK_URL}\", rev = \"{A}\" }}\n+url = \"2.5\"\n"
        );
        let mut revs = history_revs(&log);
        revs.sort();
        assert_eq!(revs, vec![A.to_string(), B.to_string()]);
    }

    #[test]
    fn pins_that_agree_pass() {
        assert_eq!(
            pin_problems(&cargo(A), &readme(A), &upstream(A), &lock(A)),
            Vec::<String>::new()
        );
        // README's snippet for apps names no revision: they take GPUI through `rustryx`.
        let snippet = "```toml\n[dependencies]\nrustryx = { git = \"x\", tag = \"v0.1.0\" }\n```\n";
        assert_eq!(
            pin_problems(&cargo(A), snippet, &upstream(A), &lock(A)),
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

        // UPSTREAM's table must name the revision; README's snippet need not (apps take GPUI
        // through `rustryx::gpui`), but one it names must agree.
        let no_upstream = pin_problems(&cargo(A), &readme(A), "| GPUI | the fork |\n", &lock(A));
        assert_eq!(no_upstream.len(), 1, "{no_upstream:?}");
        assert!(no_upstream[0].starts_with("UPSTREAM.md names no revision"));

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
