//! `cargo xtask licenses [--check]`: writes `licenses/THIRD_PARTY_LICENSES.md`, the
//! license texts of every third-party crate the workspace can build with (every platform's
//! dependencies), each text once with the crates that ship it, read from the crates' own
//! license files where Cargo unpacked them. `--check` fails when the file is out of date,
//! as `codegen --check` does. `THIRD_PARTY_NOTICES.md` covers what is not a crate
//! (Astryx, the fonts, the icons, Lexical, V8).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::workspace_root;

const OUT: &str = "licenses/THIRD_PARTY_LICENSES.md";

/// A license text's users: the license expressions and the crates (name and version).
type Users = (BTreeSet<String>, BTreeSet<String>);

/// The file names a crate's license text goes by.
fn is_license_file(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [
        "LICENSE",
        "LICENCE",
        "COPYING",
        "COPYRIGHT",
        "NOTICE",
        "UNLICENSE",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

/// A license file's text. A checkout without symlinks (Zed's crates on Windows) keeps a
/// symlinked license as a short file holding the target's relative path: that is followed.
fn read_text(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let trimmed = text.trim();
    if !trimmed.is_empty()
        && trimmed.len() < 200
        && !trimmed.contains('\n')
        && (trimmed.starts_with("../") || trimmed.starts_with("./"))
    {
        let target = path.parent()?.join(trimmed);
        return read_text(&target);
    }
    Some(text.replace("\r\n", "\n").trim().to_string())
}

/// A package's license texts by file name: its `license-file`, else the license files
/// in its directory.
fn license_texts(dir: &Path, license_file: Option<&str>) -> Vec<(String, String)> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(file) = license_file {
        paths.push(dir.join(file));
    } else if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_license_file(&name) && entry.path().is_file() {
                paths.push(entry.path());
            }
        }
    }
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            let text = read_text(&path)?;
            (!text.is_empty()).then_some((name, text))
        })
        .collect()
}

fn render() -> Result<String> {
    let root = workspace_root();
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        // Every feature: a crate only an optional feature links (`net`'s clients, the
        // profiler's histogram) is still one an app can ship.
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--all-features",
        ])
        .current_dir(&root)
        .output()
        .context("running cargo metadata")?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let meta: Value = serde_json::from_slice(&output.stdout)?;
    // Each distinct text: the license expressions and the crates that ship it.
    let mut texts: BTreeMap<String, Users> = BTreeMap::new();
    let mut without: BTreeSet<String> = BTreeSet::new();
    for package in meta["packages"].as_array().context("packages")? {
        // The workspace's own crates have no source; a crate vendored into it (under a
        // `vendor` directory: the splitter) is still a third party's.
        let vendored = package["manifest_path"]
            .as_str()
            .is_some_and(|path| path.replace('\\', "/").contains("/vendor/"));
        if package["source"].is_null() && !vendored {
            continue;
        }
        let name = package["name"].as_str().unwrap_or_default();
        let version = package["version"].as_str().unwrap_or_default();
        let license = package["license"]
            .as_str()
            .unwrap_or("a license file")
            .to_string();
        let manifest = PathBuf::from(package["manifest_path"].as_str().unwrap_or_default());
        let dir = manifest.parent().context("a manifest's directory")?;
        let found = license_texts(dir, package["license_file"].as_str());
        if found.is_empty() {
            without.insert(format!("{name} {version} ({license})"));
            continue;
        }
        for (_, text) in found {
            let entry = texts.entry(text).or_default();
            entry.0.insert(license.clone());
            entry.1.insert(format!("{name} {version}"));
        }
    }
    let mut groups: Vec<(&String, &Users)> = texts.iter().collect();
    groups.sort_by(|a, b| a.1.1.iter().next().cmp(&b.1.1.iter().next()));
    let mut out = String::from(
        "# Third-party licenses\n\n\
         Generated by `cargo xtask licenses` from each crate's own license files; do not edit.\n\
         `THIRD_PARTY_NOTICES.md` covers what is not a crate (Astryx, fonts, icons, Lexical,\n\
         V8). GStreamer and GTK are system libraries on Linux, linked dynamically.\n\n",
    );
    if !without.is_empty() {
        out.push_str(
            "## Crates that ship no license file\n\nTheir license is the one their manifest names.\n\n",
        );
        for line in &without {
            out.push_str(&format!("- {line}\n"));
        }
        out.push('\n');
    }
    out.push_str("## License texts\n");
    for (text, (licenses, crates)) in groups {
        let licenses: Vec<&str> = licenses.iter().map(String::as_str).collect();
        let crates: Vec<&str> = crates.iter().map(String::as_str).collect();
        out.push_str(&format!(
            "\n### {}\n\nUsed by: {}.\n\n```text\n{}\n```\n",
            licenses.join("; "),
            crates.join(", "),
            text.replace("```", "'''")
        ));
    }
    Ok(out)
}

pub fn run(args: &[String]) -> Result<()> {
    let check = args.iter().any(|arg| arg == "--check");
    let path = workspace_root().join(OUT);
    let text = render()?;
    if check {
        let current = fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if current != text {
            bail!("{OUT} is out of date: run `cargo xtask licenses`");
        }
        println!("{OUT} is up to date");
        return Ok(());
    }
    fs::create_dir_all(path.parent().context("the licenses directory")?)?;
    fs::write(&path, &text)?;
    println!("wrote {OUT} ({} bytes)", text.len());
    Ok(())
}
