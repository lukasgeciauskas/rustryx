//! `cargo xtask release <X.Y.Z>`: a release apps can pin (docs/MAINTENANCE.md, step 5).
//!
//! It refuses a dirty tree, a tag that exists, a HEAD that CI has not passed, and pins that
//! disagree (`check-pins`, `patch-check`). Then it sets the workspace version, moves
//! CHANGELOG.md's Unreleased notes under the version with what the release is built on (the
//! GPUI fork's revision, Zed's base, the toolchain, upstream Astryx's commit), points README's
//! snippet at the tag, commits, and makes an annotated tag. Pushing is left to a person:
//! `git push origin main vX.Y.Z`.

use std::fs;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::workspace_root;

/// Rustryx's repository, as README's snippet names it.
pub const REPOSITORY: &str = "https://github.com/lukasgeciauskas/rustryx";

fn git(args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .current_dir(workspace_root())
        .args(args)
        .output()
        .with_context(|| format!("failed to run git {}", args.join(" ")))?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Whether `text` is a version Cargo takes: three numbers.
fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// The workspace's version (`[workspace.package]`).
pub fn workspace_version(cargo: &str) -> Option<&str> {
    let section = &cargo[cargo.find("[workspace.package]")?..];
    let line = section
        .lines()
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find(|line| line.trim_start().starts_with("version = \""))?;
    line.split('"').nth(1)
}

/// `cargo` with the workspace's version set to `version`.
fn set_workspace_version(cargo: &str, version: &str) -> Result<String> {
    let old = workspace_version(cargo).context("Cargo.toml has no [workspace.package] version")?;
    let old = format!("version = \"{old}\"");
    let start = cargo.find("[workspace.package]").unwrap();
    let at = start + cargo[start..].find(&old).unwrap();
    Ok(format!(
        "{}version = \"{version}\"{}",
        &cargo[..at],
        &cargo[at + old.len()..]
    ))
}

/// The Unreleased notes moved under `## [version] - date`, after what the release is built
/// on; an empty Unreleased section stays at the top. Returns the new CHANGELOG and the
/// release's own section (the tag's message).
fn release_changelog(
    changelog: &str,
    version: &str,
    date: &str,
    built_on: &str,
) -> Result<(String, String)> {
    const UNRELEASED: &str = "## [Unreleased]";
    let start = changelog
        .find(UNRELEASED)
        .context("CHANGELOG.md has no \"## [Unreleased]\" section")?;
    let body_start = start + UNRELEASED.len();
    let body_end = changelog[body_start..]
        .find("\n## [")
        .map_or(changelog.len(), |n| body_start + n + 1);
    let notes = changelog[body_start..body_end].trim();
    if notes.is_empty() {
        bail!("CHANGELOG.md's Unreleased section is empty: write what this release changes first");
    }
    let section = format!("## [{version}] - {date}\n\n{built_on}\n\n{notes}\n");
    let text = format!(
        "{}{UNRELEASED}\n\n{section}\n{}",
        &changelog[..start],
        &changelog[body_end..]
    );
    Ok((text.trim_end().to_string() + "\n", section))
}

/// README with its snippet's `rustryx` dependency at `tag`, whatever it named before.
fn readme_with_tag(readme: &str, tag: &str) -> Result<String> {
    let mut out = String::with_capacity(readme.len());
    let mut found = false;
    for line in readme.split_inclusive('\n') {
        if line.starts_with("rustryx = { ") {
            let close = line
                .find('}')
                .context("README's rustryx line has no closing brace")?;
            out.push_str(&format!(
                "rustryx = {{ git = \"{REPOSITORY}\", tag = \"{tag}\" }}"
            ));
            out.push_str(&line[close + 1..]);
            found = true;
        } else {
            out.push_str(line);
        }
    }
    if !found {
        bail!("README's snippet has no line that starts with \"rustryx = {{\"");
    }
    Ok(out)
}

/// What is wrong with README's snippet against the workspace: a tag other than the
/// workspace's version (`check-pins` runs it). A snippet on a branch or a path passes.
pub fn tag_problems(cargo: &str, readme: &str) -> Vec<String> {
    let Some(version) = workspace_version(cargo) else {
        return vec!["Cargo.toml has no [workspace.package] version".to_string()];
    };
    readme
        .lines()
        .filter(|line| line.starts_with("rustryx = { "))
        .filter_map(|line| line.split("tag = \"").nth(1)?.split('"').next())
        .filter(|tag| *tag != format!("v{version}"))
        .map(|tag| {
            format!(
                "README's snippet pins rustryx at {tag}, but the workspace is {version}: release with `cargo xtask release`, which sets both"
            )
        })
        .collect()
}

/// What a release is built on, from Cargo.toml, UPSTREAM.md and rust-toolchain.toml.
fn built_on(cargo: &str, upstream: &str, toolchain: &str) -> String {
    let after = |text: &str, marker: &str| {
        let start = text.find(marker)? + marker.len();
        Some(text[start..start + text[start..].find('`')?].to_string())
    };
    let rev = cargo
        .lines()
        .find(|l| l.starts_with("gpui = ") && l.contains("rev = \""))
        .and_then(|l| l.split("rev = \"").nth(1))
        .and_then(|l| l.split('"').next())
        .unwrap_or("?")
        .to_string();
    let base = after(upstream, "based on Zed `").unwrap_or_else(|| "?".into());
    let astryx = after(upstream, "| Upstream commit | `").unwrap_or_else(|| "?".into());
    let channel = toolchain
        .lines()
        .find_map(|l| l.trim().strip_prefix("channel = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap_or("?");
    format!(
        "Built on: the GPUI fork (`lukasgeciauskas/zed`) at `{rev}` on Zed `{}`; Rust {channel}; upstream Astryx `{}`. Apps take GPUI through `rustryx::gpui` (one that names it pins this revision), copy `rust-toolchain.toml` and repeat README's `[patch.crates-io]` block.",
        &base[..base.len().min(7)],
        &astryx[..astryx.len().min(7)]
    )
}

pub fn run(args: &[String]) -> Result<()> {
    let version = args
        .first()
        .context("usage: cargo xtask release <X.Y.Z> (see docs/MAINTENANCE.md, step 5)")?;
    let version = version.trim_start_matches('v');
    if !is_version(version) {
        bail!("give the version as three numbers, such as 0.1.0");
    }
    let tag = format!("v{version}");
    let root = workspace_root();

    if !git(&["status", "--porcelain"])?.is_empty() {
        bail!("the working tree has changes: commit or stash them first");
    }
    if !git(&["tag", "-l", &tag])?.is_empty() {
        bail!("{tag} exists already");
    }
    let head = git(&["rev-parse", "HEAD"])?;
    let runs = Command::new("gh")
        .current_dir(&root)
        .args([
            "run",
            "list",
            "--commit",
            &head,
            "--workflow",
            "CI",
            "--json",
            "status,conclusion",
            "--jq",
            ".[] | .status + \" \" + .conclusion",
        ])
        .output()
        .context("failed to run gh (GitHub's CLI) to read CI's result for HEAD")?;
    let runs = String::from_utf8_lossy(&runs.stdout).to_string();
    if runs.trim().is_empty() || runs.lines().any(|l| l.trim() != "completed success") {
        bail!(
            "CI has not passed for HEAD ({}): push, wait for it, then release ({:?})",
            &head[..7],
            runs.trim()
        );
    }
    crate::gpui_fork::check_pins(&[])?;
    crate::gpui_fork::patch_check(&[])?;

    let read =
        |file: &str| fs::read_to_string(root.join(file)).with_context(|| format!("reading {file}"));
    let cargo = read("Cargo.toml")?;
    let date = git(&["log", "-1", "--format=%cs", "HEAD"])?;
    let built = built_on(&cargo, &read("UPSTREAM.md")?, &read("rust-toolchain.toml")?);
    let (changelog, section) = release_changelog(&read("CHANGELOG.md")?, version, &date, &built)?;
    fs::write(
        root.join("Cargo.toml"),
        set_workspace_version(&cargo, version)?,
    )?;
    fs::write(root.join("CHANGELOG.md"), changelog)?;
    fs::write(
        root.join("README.md"),
        readme_with_tag(&read("README.md")?, &tag)?,
    )?;
    // The workspace's own packages carry the version in the lockfile.
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(&root)
        .args(["metadata", "--format-version", "1", "--offline"])
        .stdout(std::process::Stdio::null())
        .status()?;
    if !status.success() {
        bail!("cargo metadata failed after setting the version");
    }
    git(&[
        "add",
        "Cargo.toml",
        "Cargo.lock",
        "CHANGELOG.md",
        "README.md",
    ])?;
    git(&["commit", "-q", "-m", &format!("Release {tag}\n\n{section}")])?;
    git(&[
        "tag",
        "-a",
        &tag,
        "-m",
        &format!("Rustryx {tag}\n\n{section}"),
    ])?;
    println!("committed and tagged {tag}; publish with: git push origin main {tag}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_three_numbers() {
        assert!(is_version("0.1.0") && is_version("12.3.45"));
        for bad in ["0.1", "v0.1.0", "0.1.0-rc1", "0..1", "a.b.c"] {
            assert!(!is_version(bad), "{bad}");
        }
    }

    #[test]
    fn the_workspace_version_is_set_in_place() {
        let cargo = "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\nfoo = { version = \"0.1.0\" }\n";
        let set = set_workspace_version(cargo, "0.2.0").unwrap();
        assert_eq!(workspace_version(&set), Some("0.2.0"));
        assert!(set.contains("foo = { version = \"0.1.0\" }"));
    }

    #[test]
    fn unreleased_notes_move_under_the_version() {
        let changelog = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Added\n- A thing.\n\n## [0.0.9] - 2026-11-01\n\nOld.\n";
        let (text, section) =
            release_changelog(changelog, "0.1.0", "2026-12-04", "Built on: x.").unwrap();
        assert_eq!(
            text,
            "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n## [0.1.0] - 2026-12-04\n\nBuilt on: x.\n\n### Added\n- A thing.\n\n## [0.0.9] - 2026-11-01\n\nOld.\n"
        );
        assert_eq!(
            section,
            "## [0.1.0] - 2026-12-04\n\nBuilt on: x.\n\n### Added\n- A thing.\n"
        );
        // Nothing to release: refused.
        assert!(
            release_changelog("## [Unreleased]\n\n## [0.1.0] - x\n", "0.2.0", "d", "b").is_err()
        );
    }

    #[test]
    fn readme_points_at_the_tag() {
        let readme = "```toml\n[dependencies]\nrustryx = { git = \"<this repository>\", branch = \"main\" } # or path = \"../x\"\n```\n";
        let out = readme_with_tag(readme, "v0.1.0").unwrap();
        assert!(out.contains(&format!(
            "rustryx = {{ git = \"{REPOSITORY}\", tag = \"v0.1.0\" }} # or path = \"../x\"\n"
        )));
        // Again, from a tag.
        let again = readme_with_tag(&out, "v0.2.0").unwrap();
        assert!(again.contains("tag = \"v0.2.0\" }"));
        assert!(readme_with_tag("no snippet\n", "v1.0.0").is_err());
    }

    #[test]
    fn readme_tag_follows_the_workspace_version() {
        let cargo = "[workspace.package]\nversion = \"0.2.0\"\n";
        let at = |tag: &str| format!("rustryx = {{ git = \"{REPOSITORY}\", tag = \"{tag}\" }}\n");
        assert_eq!(tag_problems(cargo, &at("v0.2.0")), Vec::<String>::new());
        let stale = tag_problems(cargo, &at("v0.1.0"));
        assert_eq!(stale.len(), 1);
        assert!(stale[0].contains("v0.1.0") && stale[0].contains("0.2.0"));
        let branch = "rustryx = { git = \"x\", branch = \"main\" }\n";
        assert_eq!(tag_problems(cargo, branch), Vec::<String>::new());
    }

    #[test]
    fn built_on_names_every_pin() {
        let cargo = "gpui = { git = \"https://github.com/lukasgeciauskas/zed\", rev = \"ceb7972ffba77eb0638f5834c0add0a718eb58b7\", default-features = false }\n";
        let upstream = "| Upstream commit | `5d3a6526840f6dbc99ce97221df7502a26e5dd41` (2026-11-29) |\n| GPUI | the fork `lukasgeciauskas/zed` at `ceb7972ffba77eb0638f5834c0add0a718eb58b7`, based on Zed `06e8349f72605d35a4f21557638fe28c657a7e83` (2026-11-29) |\n";
        let toolchain = "[toolchain]\nchannel = \"1.100.0\"\n";
        let text = built_on(cargo, upstream, toolchain);
        assert!(
            text.contains("`ceb7972ffba77eb0638f5834c0add0a718eb58b7` on Zed `06e8349`"),
            "{text}"
        );
        assert!(
            text.contains("Rust 1.100.0") && text.contains("Astryx `5d3a652`"),
            "{text}"
        );
    }
}
