//! `cargo xtask deploy --scope <team> [--preview] [--app <example>] [--no-deploy]`: builds a
//! browser build in release and publishes it to Vercel with the Vercel CLI, which must be
//! installed and logged in.
//!
//! - Without `--app`, the gallery (project `rustryx-gallery`). The site is
//!   `apps/gallery/web/deploy/` (a loading page and the headers) around the wasm-bindgen
//!   output, assembled in `target/site/rustryx-gallery`.
//! - With `--app <example>`, an example with a `web/app.json` (project `rustryx-<example>`),
//!   for testing it on real devices: its release web build (`cargo xtask web --app <example>
//!   --release`: the web template's page, service worker, modules and lazy parts), copied to
//!   `target/site/rustryx-<example>` with a `vercel.json` that serves `.wasm` as
//!   `application/wasm` and has the page and the service worker revalidated on every load,
//!   so a phone takes a new version on its next load.
//!
//! `--preview` makes a preview deployment instead of production. `--no-deploy` assembles the
//! site and prints what would be deployed, without the CLI (and without `--scope`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::workspace_root;

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    /// The example to deploy; `None` is the gallery.
    app: Option<String>,
    /// The Vercel team (`--scope`).
    scope: Option<String>,
    /// Production, unless `--preview`.
    production: bool,
    /// False with `--no-deploy`: assemble and say what would go.
    deploy: bool,
}

impl Options {
    fn parse(args: &[String]) -> Result<Options> {
        const FLAGS: [&str; 2] = ["--preview", "--no-deploy"];
        const VALUES: [&str; 2] = ["--scope", "--app"];
        let mut i = 0;
        while i < args.len() {
            let arg = args[i].as_str();
            if VALUES.contains(&arg) {
                i += 1;
            } else if !FLAGS.contains(&arg) {
                // A mistyped --no-deploy must not deploy.
                bail!(
                    "unknown option {arg:?} (deploy takes --scope <team>, --app <example>, --preview and --no-deploy)"
                );
            }
            i += 1;
        }
        let value = |flag: &str| -> Result<Option<String>> {
            match args.iter().position(|a| a == flag) {
                None => Ok(None),
                Some(i) => args
                    .get(i + 1)
                    .filter(|value| !value.starts_with("--") && !value.is_empty())
                    .cloned()
                    .map(Some)
                    .with_context(|| format!("{flag} takes a value")),
            }
        };
        let app = value("--app")?.filter(|app| app != "gallery");
        if let Some(app) = &app
            && !app
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            bail!(
                "--app {app:?}: an example's folder name (lowercase letters, digits, - and _), which names the Vercel project"
            );
        }
        let scope = value("--scope")?;
        let deploy = !args.iter().any(|a| a == "--no-deploy");
        if deploy && scope.is_none() {
            bail!(
                "--scope <team> is required: the Vercel team that hosts the {}",
                app.as_deref().unwrap_or("gallery")
            );
        }
        Ok(Options {
            app,
            scope,
            production: !args.iter().any(|a| a == "--preview"),
            deploy,
        })
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let options = Options::parse(args)?;
    let root = workspace_root();
    let site = match &options.app {
        None => gallery(&root)?,
        Some(app) => example(&root, app)?,
    };
    if !options.deploy {
        println!(
            "--no-deploy: nothing deployed. {} would go to the Vercel project {}:",
            site.display(),
            project_of(&site)
        );
        for (file, bytes) in files(&site)? {
            println!("  {file}  ({:.1} KB)", bytes as f64 / 1024.);
        }
        println!(
            "with: vercel deploy --yes --scope {}{}, run there",
            options.scope.as_deref().unwrap_or("<team>"),
            if options.production { " --prod" } else { "" }
        );
        return Ok(());
    }
    let scope = options
        .scope
        .as_deref()
        .context("--scope <team> is required to deploy")?;
    vercel(&site, scope, options.production)
}

/// The gallery's site, in `target/site/rustryx-gallery`.
fn gallery(root: &Path) -> Result<PathBuf> {
    crate::web::run(&["--release".to_string(), "--no-serve".to_string()])?;

    let dist = root.join("apps/gallery/dist");
    // The folder's name is the Vercel project's.
    let site = root.join("target/site/rustryx-gallery");
    if site.exists() {
        fs::remove_dir_all(&site)?;
    }
    fs::create_dir_all(&site)?;
    for name in ["rustryx-gallery.js", "rustryx-gallery_bg.wasm"] {
        fs::copy(dist.join(name), site.join(name)).with_context(|| format!("copying {name}"))?;
    }
    let template = root.join("apps/gallery/web/deploy");
    let wasm_bytes = fs::metadata(site.join("rustryx-gallery_bg.wasm"))?.len();
    let index = fs::read_to_string(template.join("index.html"))?
        .replace("__WASM_BYTES__", &wasm_bytes.to_string());
    fs::write(site.join("index.html"), index)?;
    fs::copy(template.join("vercel.json"), site.join("vercel.json"))?;
    println!(
        "assembled {} ({:.1} MB of wasm)",
        site.display(),
        wasm_bytes as f64 / 1_048_576.
    );
    Ok(site)
}

/// An example's site, in `target/site/rustryx-<example>`: its release web build as
/// `cargo xtask web --app <example> --release` leaves it, and the headers.
fn example(root: &Path, app: &str) -> Result<PathBuf> {
    crate::web::run(&[
        "--app".to_string(),
        app.to_string(),
        "--release".to_string(),
        "--no-serve".to_string(),
    ])?;
    let dist = root.join("target/web").join(app);
    // The folder's name is the Vercel project's.
    let site = root.join("target/site").join(format!("rustryx-{app}"));
    assemble_example(&dist, &site)?;
    let listed = files(&site)?;
    let bytes: u64 = listed.iter().map(|(_, bytes)| bytes).sum();
    println!(
        "assembled {} ({} files, {:.1} MB)",
        site.display(),
        listed.len(),
        bytes as f64 / 1_048_576.
    );
    Ok(site)
}

/// Copies the web build `dist` to `site` (emptied first) and writes its `vercel.json`.
fn assemble_example(dist: &Path, site: &Path) -> Result<()> {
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
    fs::write(site.join("vercel.json"), example_headers())?;
    Ok(())
}

/// The headers of an example's site. Vercel revalidates every file by its ETag
/// (`max-age=0, must-revalidate`), which the modules need (their names stay the same from
/// one version to the next) and the service worker's install relies on (it downloads
/// nothing twice). The page and the worker are `no-cache` on top, so a browser always asks
/// for them and moves to a new version on its next load.
fn example_headers() -> &'static str {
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
fn files(dir: &Path) -> Result<Vec<(String, u64)>> {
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
fn project_of(site: &Path) -> String {
    site.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Deploys `site` with the Vercel CLI.
fn vercel(site: &Path, scope: &str, production: bool) -> Result<()> {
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

    fn parse(args: &[&str]) -> Result<Options> {
        Options::parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_gallery_deploys_as_before() {
        assert_eq!(
            parse(&["--scope", "team"]).unwrap(),
            Options {
                app: None,
                scope: Some("team".into()),
                production: true,
                deploy: true,
            }
        );
        let preview = parse(&["--preview", "--scope", "team"]).unwrap();
        assert!(!preview.production && preview.app.is_none());
        assert_eq!(
            parse(&["--app", "gallery", "--scope", "t"]).unwrap().app,
            None
        );
        let missing = parse(&[]).unwrap_err().to_string();
        assert!(missing.contains("hosts the gallery"), "{missing}");
    }

    #[test]
    fn an_example_deploys_by_name_and_no_deploy_only_assembles() {
        let options = parse(&["--app", "lam-asm", "--preview", "--scope", "lamit"]).unwrap();
        assert_eq!(options.app.as_deref(), Some("lam-asm"));
        assert!(!options.production && options.deploy);
        let missing = parse(&["--app", "lam-asm"]).unwrap_err().to_string();
        assert!(missing.contains("hosts the lam-asm"), "{missing}");
        // Assembling needs no team.
        let dry = parse(&["--app", "lam-asm", "--no-deploy"]).unwrap();
        assert!(!dry.deploy && dry.scope.is_none());
        let dry = parse(&[
            "--app",
            "lam-asm",
            "--preview",
            "--scope",
            "lamit",
            "--no-deploy",
        ])
        .unwrap();
        assert!(!dry.deploy && dry.scope.as_deref() == Some("lamit"));
    }

    #[test]
    fn mistakes_are_refused_before_anything_builds() {
        for args in [
            &["--scope"][..],
            &["--scope", "--preview"],
            &["--app", "--scope", "t"],
            &["--app", "Lam ASM", "--scope", "t"],
            &["--app", "../x", "--scope", "t"],
            // A mistyped --no-deploy would deploy.
            &["--app", "lam-asm", "--scope", "t", "--no-deplyo"],
            &["--scope", "t", "extra"],
        ] {
            assert!(parse(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn an_examples_site_is_its_web_build_with_the_headers() {
        let dir = std::env::temp_dir().join(format!("rustryx-deploy-{}", std::process::id()));
        let (dist, site) = (dir.join("dist"), dir.join("site/rustryx-app"));
        fs::create_dir_all(dist.join("icons")).unwrap();
        fs::write(dist.join("index.html"), "<!doctype html>").unwrap();
        fs::write(dist.join("app_bg.wasm"), b"\0asm").unwrap();
        fs::write(dist.join("icons/icon.svg"), "<svg/>").unwrap();
        // A file left from an older assembly goes.
        fs::create_dir_all(&site).unwrap();
        fs::write(site.join("old.wasm"), b"old").unwrap();
        assemble_example(&dist, &site).unwrap();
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
        assert!(assemble_example(&dist, &site).is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
