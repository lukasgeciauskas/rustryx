//! `rustryx web build|serve|deploy`: an app's browser build, run in the app's directory (or with
//! `--manifest-path`). The `rustryx` CLI's `web` command is this function, and `cargo xtask
//! outside-app --web` calls it too, so the app outside the repository is built by the CLI's
//! own code.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use crate::{App, BuildOptions, build, deploy, serve, value};

/// The `web` command's help.
pub const USAGE: &str = "rustryx web: an app's browser build with the web template's page (an app's web/app.json;
docs/guide/desktop.md, \"The web\"). Run it in the app's directory, or give --manifest-path.

  rustryx web build [--release | --check] [--split|--no-split] [--manifest-path <Cargo.toml>] [--out <dir>]
        cargo for wasm32-unknown-unknown, wasm-bindgen (the version the app's Cargo.lock has),
        the splitter (web/app.json's \"split\"), wasm-opt when installed (or WASM_OPT), and the
        page: index.html, sw.js, diag.js, the manifest and icons, GPUI's WebGL prewarm, fonts.
        Into <target>/web/<package> unless --out names a folder. --check: the quick build for checks
        (the wasm-check profile: no LTO, opt-level 1; one module) into <target>/web-check/<package>,
        never one to ship or measure.
  rustryx web serve [the build's options] [--port <n>] [--proxy <url>] [--proxy-paths /a,/b] [--proxy-change-host] [--no-proxy]
        builds, then serves it on http://127.0.0.1:8080 (local testing only), forwarding
        web/app.json's \"dev_proxy\" paths to the app's backend.
  rustryx web deploy --scope <team> [--preview] [--no-deploy] [--project <name>] [the build's options]
        a release build, published to Vercel with the Vercel CLI (the project: the package's
        name, or --project); --no-deploy assembles <target>/site/<project> and lists it.

  Also: --page-only (the page again around the last build's modules), --features <a,b> (more of
  the app's features), --without <feature> (one of app.json's \"features\" left out).
";

const BUILD_FLAGS: [&str; 5] = [
    "--release",
    "--check",
    "--split",
    "--no-split",
    "--page-only",
];
const BUILD_VALUES: [&str; 4] = ["--manifest-path", "--out", "--features", "--without"];

/// Runs `rustryx web <args>`.
pub fn run(args: &[String]) -> Result<()> {
    let Some((command, rest)) = args.split_first() else {
        bail!("web needs a command: build, serve or deploy\n\n{USAGE}");
    };
    let (flags, values): (&[&str], &[&str]) = match command.as_str() {
        "build" => (&[], &[]),
        "serve" => (
            &["--no-proxy", "--proxy-change-host"],
            &["--port", "--proxy", "--proxy-paths"],
        ),
        "deploy" => (&["--preview", "--no-deploy"], &["--scope", "--project"]),
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            return Ok(());
        }
        other => bail!("unknown web command `{other}`\n\n{USAGE}"),
    };
    check(rest, flags, values)?;
    let manifest = PathBuf::from(value(rest, "--manifest-path").unwrap_or("Cargo.toml"));
    let mut options = BuildOptions::from_args(rest);
    options.out = value(rest, "--out").map(std::path::absolute).transpose()?;
    match command.as_str() {
        "build" => {
            build(&App::load(&manifest)?, &options)?;
        }
        "serve" => {
            let port = value(rest, "--port")
                .map(str::parse::<u16>)
                .transpose()
                .context("--port takes a number")?
                .unwrap_or(8080);
            let app = App::load(&manifest)?;
            // Settled before the build, so a wrong setting does not wait for one.
            let proxy = serve::proxy_settings(rest, Some(&app.config))?;
            let built = build(&app, &options)?;
            serve::serve_dir(&built.dist, port, proxy)?;
        }
        _ => {
            let scope = value(rest, "--scope");
            let send = !rest.iter().any(|a| a == "--no-deploy");
            let production = !rest.iter().any(|a| a == "--preview");
            if send && scope.is_none() {
                bail!(
                    "--scope <team> is required: the Vercel team that hosts the app (--no-deploy only assembles the site)"
                );
            }
            let app = App::load(&manifest)?;
            let project = value(rest, "--project").unwrap_or(&app.package).to_string();
            if !deploy::is_project_name(&project) {
                bail!(
                    "{project:?} cannot name a Vercel project (lowercase letters, digits, - and _): give --project <name>"
                );
            }
            options.release = true;
            let built = build(&app, &options)?;
            // The folder's name is the Vercel project's.
            let site = app.target_dir.join("site").join(&project);
            deploy::assemble_site(&built.dist, &site)?;
            let listed = deploy::files(&site)?;
            println!(
                "assembled {} ({} files, {:.1} MB)",
                site.display(),
                listed.len(),
                listed.iter().map(|(_, bytes)| bytes).sum::<u64>() as f64 / 1_048_576.
            );
            match scope {
                Some(scope) if send => deploy::vercel(&site, scope, production)?,
                _ => deploy::describe(&site, scope, production)?,
            }
        }
    }
    Ok(())
}

/// Fails on an option the command does not take, or one without its value: a mistyped
/// `--no-deploy` must not deploy.
fn check(args: &[String], flags: &[&str], values: &[&str]) -> Result<()> {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if BUILD_VALUES.contains(&arg) || values.contains(&arg) {
            match args.get(i + 1) {
                Some(value) if !value.starts_with("--") => i += 1,
                _ => bail!("{arg} takes a value\n\n{USAGE}"),
            }
        } else if !BUILD_FLAGS.contains(&arg) && !flags.contains(&arg) {
            bail!("unknown option {arg:?}\n\n{USAGE}");
        }
        i += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn each_command_takes_its_options_only() {
        let build = (&[][..], &[][..]);
        assert!(
            check(
                &args(&["--release", "--no-split", "--out", "dist"]),
                build.0,
                build.1
            )
            .is_ok()
        );
        assert!(
            check(
                &args(&["--manifest-path", "../app/Cargo.toml", "--split"]),
                build.0,
                build.1
            )
            .is_ok()
        );
        // The server's and the deploy's options are theirs.
        assert!(check(&args(&["--port", "9000"]), build.0, build.1).is_err());
        assert!(
            check(
                &args(&["--port", "9000", "--no-proxy"]),
                &["--no-proxy"],
                &["--port"]
            )
            .is_ok()
        );
        for wrong in [
            &["--no-deplyo"][..],
            &["--scope"],
            &["--scope", "--preview"],
            &["--out"],
            &["extra"],
        ] {
            assert!(
                check(
                    &args(wrong),
                    &["--preview", "--no-deploy"],
                    &["--scope", "--project"]
                )
                .is_err(),
                "{wrong:?}"
            );
        }
    }

    #[test]
    fn mistakes_are_refused_before_anything_builds() {
        // No command, an unknown one, no team: nothing runs cargo.
        assert!(run(&[]).is_err());
        assert!(run(&args(&["bulid"])).is_err());
        let team = run(&args(&["deploy", "--preview"]))
            .unwrap_err()
            .to_string();
        assert!(team.contains("--scope <team> is required"), "{team}");
        let missing = run(&args(&["build", "--manifest-path", "no/such/Cargo.toml"]))
            .unwrap_err()
            .to_string();
        assert!(missing.contains("give --manifest-path"), "{missing}");
    }
}
