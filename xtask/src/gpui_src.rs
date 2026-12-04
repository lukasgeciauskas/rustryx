//! `cargo xtask gpui-src`: prints where Cargo checked out the pinned GPUI, so
//! an agent can grep the real source (`crates/gpui/src`, `crates/gpui/examples`)
//! instead of guessing at an API that changes often.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::workspace_root;

pub fn run(_args: &[String]) -> Result<()> {
    let crate_dir = package_dir("gpui")?.context("gpui is not in the dependency graph")?;
    let crate_dir = crate_dir.as_path();
    let zed_root = crate_dir
        .parent()
        .and_then(Path::parent)
        .context("gpui is not inside a Zed checkout")?;
    println!("gpui crate:     {}", crate_dir.display());
    println!("gpui examples:  {}", crate_dir.join("examples").display());
    println!("zed checkout:   {}", zed_root.display());
    Ok(())
}

/// Where a package of the workspace's dependency graph is (its manifest's directory), as
/// cargo resolves it: the pinned checkout, or `../zed-astryx` with `gpui-local on`.
pub fn package_dir(name: &str) -> Result<Option<PathBuf>> {
    let output = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(workspace_root())
        .args(["metadata", "--format-version", "1"])
        .output()
        .context("failed to run cargo metadata")?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    Ok(metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == name)
        .and_then(|p| p["manifest_path"].as_str())
        .and_then(|manifest| Path::new(manifest).parent())
        .map(Path::to_path_buf))
}
