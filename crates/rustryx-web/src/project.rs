//! An app to build for the browser: its package and binary as cargo resolves them, and its
//! `web/app.json`.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// An app with a `web/app.json` beside its `Cargo.toml`, as `cargo metadata` describes it.
#[derive(Clone, Debug)]
pub struct App {
    /// The package (cargo's `-p`): `app.json`'s `"package"`, else the manifest's own.
    pub package: String,
    /// Its binary (`--bin`): `app.json`'s `"bin"`, else the package's one binary.
    pub bin: String,
    /// The workspace's root, where cargo runs and `Cargo.lock` is.
    pub workspace_root: PathBuf,
    /// The target directory (`CARGO_TARGET_DIR`, or the workspace's `target`).
    pub target_dir: PathBuf,
    /// The app's `web/` folder (its `app.json`, and an optional `shell.html` and `icons/`).
    pub web: PathBuf,
    /// `web/app.json`.
    pub config: Value,
    /// Whether a release build also makes the WebGPU-only module (`"webgpu_module": true`).
    pub webgpu_module: bool,
    /// Whether a release build splits the app's pages into lazy chunks (`"split": true`).
    pub split: bool,
    /// Features every browser build of the app turns on (`"features"`).
    pub features: Vec<String>,
    /// gpui_wgpu's `web/` folder in the app's graph (GPUI's WebGL2 programs and their
    /// prewarm, fork patch R67), when it has the crate.
    pub gpui_web: Option<PathBuf>,
}

impl App {
    /// The app whose manifest is `manifest` (its `Cargo.toml`), with `web/app.json` beside it.
    pub fn load(manifest: &Path) -> Result<App> {
        let manifest = std::path::absolute(manifest)?;
        if !manifest.is_file() {
            bail!(
                "no {}: run in the app's directory, or give --manifest-path its Cargo.toml",
                manifest.display()
            );
        }
        let dir = manifest.parent().context("the manifest's directory")?;
        let web = dir.join("web");
        let config_path = web.join("app.json");
        let text = fs::read_to_string(&config_path).with_context(|| {
            format!(
                "no {}: the browser build takes the app's name, colors and modules from web/app.json beside its Cargo.toml (`rustryx new` writes one; docs/guide/desktop.md, \"The web\")",
                config_path.display()
            )
        })?;
        let config: Value = serde_json::from_str(&text)
            .with_context(|| format!("{} isn't JSON", config_path.display()))?;
        let metadata = metadata(&manifest)?;
        App::from_metadata(&manifest, web, config, &metadata)
    }

    /// The app from `cargo metadata`'s answer for its manifest.
    fn from_metadata(
        manifest: &Path,
        web: PathBuf,
        config: Value,
        metadata: &Value,
    ) -> Result<App> {
        let text = |key: &str| -> Result<Option<String>> {
            match &config[key] {
                Value::Null => Ok(None),
                Value::String(value) => Ok(Some(value.clone())),
                _ => bail!("`{key}` in app.json is a string"),
            }
        };
        let path = |key: &str| -> Result<PathBuf> {
            metadata[key]
                .as_str()
                .map(PathBuf::from)
                .with_context(|| format!("cargo metadata gave no {key}"))
        };
        let packages = metadata["packages"]
            .as_array()
            .context("cargo metadata gave no packages")?;
        let members: Vec<&str> = metadata["workspace_members"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let is_member = |package: &&Value| {
            package["id"]
                .as_str()
                .is_some_and(|id| members.contains(&id))
        };
        let package = match text("package")? {
            Some(name) => packages
                .iter()
                .filter(is_member)
                .find(|package| package["name"] == name.as_str())
                .with_context(|| {
                    format!("app.json names the package {name:?}, which is no member of the app's workspace")
                })?,
            None => packages
                .iter()
                .filter(is_member)
                .find(|package| {
                    package["manifest_path"]
                        .as_str()
                        .is_some_and(|path| same_file(Path::new(path), manifest))
                })
                .with_context(|| {
                    format!(
                        "{} has no package (a workspace's manifest?): give --manifest-path the app's own Cargo.toml, or name its \"package\" in web/app.json",
                        manifest.display()
                    )
                })?,
        };
        let name = package["name"].as_str().unwrap_or_default().to_string();
        let bins: Vec<&str> = package["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|target| {
                target["kind"]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
            })
            .filter_map(|target| target["name"].as_str())
            .collect();
        let bin = match (text("bin")?, bins.as_slice()) {
            (Some(bin), _) if bins.contains(&bin.as_str()) => bin,
            (Some(bin), _) => bail!(
                "app.json names the binary {bin:?}, and {name} has {}",
                if bins.is_empty() {
                    "none".to_string()
                } else {
                    bins.join(", ")
                }
            ),
            (None, [one]) => one.to_string(),
            (None, []) => bail!("{name} has no binary to build for the browser (src/main.rs)"),
            (None, many) => bail!(
                "{name} has the binaries {}: name the browser's in web/app.json (\"bin\")",
                many.join(", ")
            ),
        };
        let flag = |key: &str| -> Result<bool> {
            match &config[key] {
                Value::Null => Ok(false),
                Value::Bool(on) => Ok(*on),
                _ => bail!("`{key}` in app.json is true or false"),
            }
        };
        let features = match &config["features"] {
            Value::Null => Vec::new(),
            Value::Array(list) => list
                .iter()
                .map(|feature| {
                    feature
                        .as_str()
                        .map(str::to_string)
                        .context("`features` in app.json lists features, as strings")
                })
                .collect::<Result<_>>()?,
            _ => bail!("`features` in app.json is a list of features"),
        };
        let gpui_web = packages
            .iter()
            .find(|package| package["name"] == "gpui_wgpu")
            .and_then(|package| package["manifest_path"].as_str())
            .and_then(|manifest| Path::new(manifest).parent())
            .map(|dir| dir.join("web"));
        Ok(App {
            package: name,
            bin,
            workspace_root: path("workspace_root")?,
            target_dir: path("target_directory")?,
            webgpu_module: flag("webgpu_module")?,
            split: flag("split")?,
            features,
            gpui_web,
            web,
            config,
        })
    }
}

/// `cargo metadata` for the manifest's workspace, on the toolchain its directory names.
fn metadata(manifest: &Path) -> Result<Value> {
    let dir = manifest.parent().context("the manifest's directory")?;
    let output = crate::build::cargo(dir)
        .args(["metadata", "--format-version", "1", "--manifest-path"])
        .arg(manifest)
        .output()
        .context("failed to run cargo metadata")?;
    if !output.status.success() {
        bail!(
            "cargo metadata failed for {}: {}",
            manifest.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    serde_json::from_slice(&output.stdout).context("cargo metadata's answer isn't JSON")
}

/// Whether two paths name one file (compared canonical: Windows' verbatim prefix and a
/// path's case don't matter).
fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `cargo metadata`'s answer for a workspace with an app and a library.
    fn metadata(dir: &Path) -> Value {
        let manifest = |name: &str| dir.join(name).join("Cargo.toml").display().to_string();
        json!({
            "packages": [
                {
                    "id": "app 0.1.0",
                    "name": "app",
                    "manifest_path": manifest("app"),
                    "targets": [
                        {"name": "app", "kind": ["bin"]},
                        {"name": "app", "kind": ["lib"]}
                    ]
                },
                {
                    "id": "tools 0.1.0",
                    "name": "tools",
                    "manifest_path": manifest("tools"),
                    "targets": [
                        {"name": "one", "kind": ["bin"]},
                        {"name": "two", "kind": ["bin"]}
                    ]
                },
                {
                    "id": "gpui_wgpu 0.1.0 (git+https://example.test/zed)",
                    "name": "gpui_wgpu",
                    "manifest_path": manifest("zed/crates/gpui_wgpu"),
                    "targets": []
                }
            ],
            "workspace_members": ["app 0.1.0", "tools 0.1.0"],
            "workspace_root": dir.display().to_string(),
            "target_directory": dir.join("target").display().to_string()
        })
    }

    #[test]
    fn the_package_and_binary_come_from_the_manifest_unless_app_json_names_them() {
        let dir = std::env::temp_dir().join(format!("rustryx-web-app-{}", std::process::id()));
        for name in ["app", "tools"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("Cargo.toml"), "[package]\n").unwrap();
        }
        let metadata = metadata(&dir);
        let load = |manifest: &str, config: Value| {
            let manifest = dir.join(manifest).join("Cargo.toml");
            let web = manifest.parent().unwrap().join("web");
            App::from_metadata(&manifest, web, config, &metadata)
        };

        let app = load(
            "app",
            json!({"name": "App", "split": true, "features": ["x"]}),
        )
        .unwrap();
        assert_eq!((app.package.as_str(), app.bin.as_str()), ("app", "app"));
        assert!(app.split && !app.webgpu_module);
        assert_eq!(app.features, ["x"]);
        assert_eq!(app.target_dir, dir.join("target"));
        assert_eq!(app.web, dir.join("app").join("web"));
        assert_eq!(
            app.gpui_web,
            Some(dir.join("zed/crates/gpui_wgpu").join("web"))
        );

        // Two binaries: app.json says which.
        let two = load("tools", json!({})).unwrap_err().to_string();
        assert!(two.contains("one, two") && two.contains("\"bin\""), "{two}");
        let named = load("tools", json!({"bin": "two"})).unwrap();
        assert_eq!(
            (named.package.as_str(), named.bin.as_str()),
            ("tools", "two")
        );
        assert!(load("tools", json!({"bin": "three"})).is_err());
        // A package named in app.json, built from another manifest's folder.
        let other = load("app", json!({"package": "tools", "bin": "one"})).unwrap();
        assert_eq!(other.package, "tools");
        assert!(load("app", json!({"package": "gpui_wgpu"})).is_err());
        // Settings of the wrong type are refused, not ignored.
        assert!(load("app", json!({"split": "yes"})).is_err());
        assert!(load("app", json!({"features": "x"})).is_err());
        assert!(load("app", json!({"bin": 1})).is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
