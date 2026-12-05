//! Publishing a web build to Vercel with the Vercel CLI (installed and logged in), for testing
//! on real devices: the build copied to a site folder (whose name is the Vercel project's) with
//! a `vercel.json` that serves `.wasm` as `application/wasm` and has the page and the service
//! worker revalidated on every load, so a phone takes a new version on its next load.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Copies the web build `dist` to `site` (emptied first) and writes its `vercel.json`.
pub fn assemble_site(dist: &Path, site: &Path) -> Result<()> {
    if !dist.join("index.html").is_file() {
        bail!(
            "{} has no index.html: the web build did not finish",
            dist.display()
        );
    }
    if site.exists() {
        fs::remove_dir_all(site)?;
    }
    copy_dir(dist, site)?;
    fs::write(site.join("vercel.json"), site_headers())?;
    Ok(())
}

/// The headers of an app's site. Vercel revalidates every file by its ETag
/// (`max-age=0, must-revalidate`), which the modules need (their names stay the same from
/// one version to the next) and the service worker's install relies on (it downloads
/// nothing twice). The page and the worker are `no-cache` on top, so a browser always asks
/// for them and moves to a new version on its next load.
pub fn site_headers() -> &'static str {
    r#"{
  "headers": [
    {
      "source": "/(.*)\\.wasm",
      "headers": [
        { "key": "Content-Type", "value": "application/wasm" },
        { "key": "Cache-Control", "value": "public, max-age=0, must-revalidate" }
      ]
    },
    { "source": "/", "headers": [{ "key": "Cache-Control", "value": "no-cache" }] },
    { "source": "/index.html", "headers": [{ "key": "Cache-Control", "value": "no-cache" }] },
    { "source": "/sw.js", "headers": [{ "key": "Cache-Control", "value": "no-cache" }] }
  ]
}
"#
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Every file under `dir`, by its path from there (with `/`), and its size; sorted.
pub fn files(dir: &Path) -> Result<Vec<(String, u64)>> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, u64)>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), &format!("{name}/"), out)?;
            } else {
                out.push((name, entry.metadata()?.len()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// The Vercel project a site goes to: its folder's name.
pub fn project_of(site: &Path) -> String {
    site.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether `name` can name a Vercel project (and the site's folder): lowercase letters,
/// digits, `-` and `_`.
pub fn is_project_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// What `--no-deploy` says: the site, its project and files, and the command that would
/// deploy it.
pub fn describe(site: &Path, scope: Option<&str>, production: bool) -> Result<()> {
    println!(
        "--no-deploy: nothing deployed. {} would go to the Vercel project {}:",
        site.display(),
        project_of(site)
    );
    for (file, bytes) in files(site)? {
        println!("  {file}  ({:.1} KB)", bytes as f64 / 1024.);
    }
    println!(
        "with: vercel deploy --yes --scope {}{}, run there",
        scope.unwrap_or("<team>"),
        if production { " --prod" } else { "" }
    );
    Ok(())
}

/// Deploys `site` with the Vercel CLI.
pub fn vercel(site: &Path, scope: &str, production: bool) -> Result<()> {
    // `vercel` is a .cmd shim on Windows.
    let mut deploy = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", "vercel"]);
        c
    } else {
        Command::new("vercel")
    };
    deploy
        .current_dir(site)
        .args(["deploy", "--yes", "--scope", scope]);
    if production {
        deploy.arg("--prod");
    }
    let status = deploy
        .status()
        .context("failed to start the Vercel CLI (install: npm i -g vercel, then vercel login)")?;
    if !status.success() {
        bail!("vercel deploy exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_the_web_build_with_the_headers() {
        let dir = std::env::temp_dir().join(format!("rustryx-deploy-{}", std::process::id()));
        let (dist, site) = (dir.join("dist"), dir.join("site/rustryx-app"));
        fs::create_dir_all(dist.join("icons")).unwrap();
        fs::write(dist.join("index.html"), "<!doctype html>").unwrap();
        fs::write(dist.join("app_bg.wasm"), b"\0asm").unwrap();
        fs::write(dist.join("icons/icon.svg"), "<svg/>").unwrap();
        // A file left from an older assembly goes.
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("old.wasm"), b"old").unwrap();
        assemble_site(&dist, &site).unwrap();
        let listed: Vec<String> = files(&site).unwrap().into_iter().map(|(f, _)| f).collect();
        assert_eq!(
            listed,
            ["app_bg.wasm", "icons/icon.svg", "index.html", "vercel.json"]
        );
        assert_eq!(project_of(&site), "rustryx-app");

        let config: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(site.join("vercel.json")).unwrap()).unwrap();
        let headers = |source: &str| -> Vec<(String, String)> {
            config["headers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|rule| rule["source"] == source)
                .unwrap_or_else(|| panic!("no rule for {source}"))["headers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| {
                    (
                        h["key"].as_str().unwrap().to_string(),
                        h["value"].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        };
        let wasm = headers("/(.*)\\.wasm");
        assert!(wasm.contains(&("Content-Type".into(), "application/wasm".into())));
        assert!(wasm.contains(&(
            "Cache-Control".into(),
            "public, max-age=0, must-revalidate".into()
        )));
        for page in ["/", "/index.html", "/sw.js"] {
            assert_eq!(
                headers(page),
                [("Cache-Control".to_string(), "no-cache".to_string())]
            );
        }

        // An unfinished build is not deployed.
        fs::remove_file(dist.join("index.html")).unwrap();
        assert!(assemble_site(&dist, &site).is_err());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn project_names_are_vercels() {
        assert!(is_project_name("rustryx-lam-asm") && is_project_name("my_app2"));
        for bad in ["", "My App", "../x", "app.v2"] {
            assert!(!is_project_name(bad), "{bad}");
        }
    }
}
