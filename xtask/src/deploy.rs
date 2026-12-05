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
//!   so a phone takes a new version on its next load (`rustryx_web::deploy`, which the CLI's
//!   `rustryx web deploy` runs for an app in another repository).
//!
//! `--preview` makes a preview deployment instead of production. `--no-deploy` assembles the
//! site and prints what would be deployed, without the CLI (and without `--scope`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rustryx_web::deploy::{assemble_site, describe, files, is_project_name, vercel};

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
            && !is_project_name(app)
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
        return describe(&site, options.scope.as_deref(), options.production);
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
    assemble_site(&dist, &site)?;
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
}
