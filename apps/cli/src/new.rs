//! `rustryx new <dir> [--path <rustryx checkout>] [--split]`: a starter app outside this
//! repository, set up as README's "Using Rustryx in your app" says. `--split` adds a second page
//! in a lazy part of its own (`src/details.rs`, `wasm_split::lazy_loader!`), which a release
//! browser build fetches when the page first opens.
//!
//! Every pin comes from this repository as the CLI was built, embedded at build time, so each
//! has one source of truth: the `rustryx` dependency and `[patch.crates-io]` from README's
//! snippet (which `cargo xtask release` points at each tag, and `patch-check` holds to the
//! workspace's), the toolchain from `rust-toolchain.toml`, the build profiles from
//! `Cargo.toml` and the lock from `Cargo.lock`.
//!
//! The lock is embedded, not copied from a checkout: the CLI needs none, and the lock it
//! writes is the one its own commit was built and tested with, whatever directory it runs in.
//! With `--path` the dependency names that checkout instead of the tag; the lock is the same.
//!
//! `cargo xtask outside-app` builds what this writes, outside the repository (it compiles
//! this file into xtask too, with `#[path]`).

use std::fs;
use std::path::{Path, PathBuf};

const README: &str = include_str!("../../../README.md");
const TOOLCHAIN: &str = include_str!("../../../rust-toolchain.toml");
const WORKSPACE: &str = include_str!("../../../Cargo.toml");
const LOCK: &str = include_str!("../../../Cargo.lock");
const MAIN: &str = include_str!("../starter/main.rs");
const CI: &str = include_str!("../starter/ci.yml");
const APP_JSON: &str = include_str!("../starter/app.json");
const DETAILS: &str = include_str!("../starter/details.rs");

/// The first line of every manifest this writes: how `cargo xtask outside-app` knows a
/// directory it may replace.
pub const MARKER: &str = "# Made by `rustryx new`";

/// Crates of our `[profile.dev.package]` that only this repository's tools build (the splitter
/// of a split browser build, rustryx-web's). An app's graph has none of them, and Cargo warns about a
/// profile entry that matches no package.
const TOOLS_ONLY: [&str; 4] = ["walrus", "wasmparser", "wasm-encoder", "wasm-split-cli"];

/// README's snippet for apps: the `rustryx` dependency's table (`{ git = …, tag = … }`) and the
/// `[patch.crates-io]` block, without comments.
struct Snippet {
    rustryx: &'static str,
    patches: String,
}

fn snippet() -> Snippet {
    let section = README
        .find("## Using Rustryx in your app")
        .map(|start| &README[start..])
        .expect("README has a \"Using Rustryx in your app\" section");
    let start = section
        .find("```toml\n")
        .expect("the section has a TOML snippet")
        + 8;
    let block = &section[start..];
    let block = &block[..block.find("```").expect("the snippet ends")];
    let line = block
        .lines()
        .find(|line| line.starts_with("rustryx = { "))
        .expect("the snippet has a `rustryx = { … }` line");
    let close = line.find('}').expect("the rustryx line's table closes");
    let patches = &block[block
        .find("[patch.crates-io]")
        .expect("the snippet has [patch.crates-io]")..];
    let patches = patches
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    Snippet {
        rustryx: &line["rustryx = ".len()..=close],
        patches: patches.trim().to_string(),
    }
}

/// The `rustryx` dependency's table: README's (the tag), or a path to a checkout's facade; with
/// `headless`, which gives the app `--snap` and its test (and nothing in a browser build).
fn rustryx_table(checkout: Option<&Path>) -> String {
    let source = match checkout {
        Some(checkout) => format!(
            "path = \"{}\"",
            toml_path(&checkout.join("crates").join("rustryx"))
        ),
        None => {
            let table = snippet().rustryx;
            table[1..table.len() - 1].trim().to_string()
        }
    };
    format!("{{ {source}, features = [\"headless\"] }}")
}

/// A path as a TOML string's contents: forward slashes, without Windows' verbatim prefix
/// (`\\?\`, which `canonicalize` gives).
fn toml_path(path: &Path) -> String {
    let text = path.display().to_string().replace('\\', "/");
    text.strip_prefix("//?/").unwrap_or(&text).to_string()
}

/// Our build profiles, without their comments or the tools' crates: GPUI's proc macros and
/// layout optimized in debug builds, and releases as Rustryx builds them. The same settings
/// also let a build share compiled crates with Rustryx's in one target directory.
fn profiles() -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in WORKSPACE.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            inside = trimmed.starts_with("[profile.");
            if inside && !out.is_empty() {
                out.push('\n');
            }
        }
        let tool = TOOLS_ONLY
            .iter()
            .any(|name| trimmed.starts_with(&format!("{name} = ")));
        if inside && !trimmed.is_empty() && !trimmed.starts_with('#') && !tool {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// What `--split` adds to the manifest: the `split` feature a split browser build turns on,
/// and Dioxus's wasm-split at the version Rustryx's splitter reads.
const SPLIT_MANIFEST: &str = "
# Lazy pages in a release browser build (`rustryx web build --release`, web/app.json's
# \"split\"): src/details.rs is a part of its own, fetched when the page first opens. Natively,
# and without the feature, it is a plain call.
[features]
split = [\"dep:wasm-split\"]
";

/// The app's manifest.
fn manifest(name: &str, checkout: Option<&Path>, split: bool) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let patches = snippet().patches;
    let rustryx = rustryx_table(checkout);
    let profiles = profiles();
    let (features, wasm_split) = if split {
        (
            SPLIT_MANIFEST,
            "\n# The split points' runtime (src/details.rs), at the version Rustryx's splitter reads.\nwasm-split = { package = \"wasm-splitter\", version = \"=0.7.10\", optional = true }\n",
        )
    } else {
        ("", "")
    };
    format!(
        "{MARKER} from Rustryx {version}: README's \"Using Rustryx in your app\" says why each part is here.
[package]
name = \"{name}\"
version = \"0.1.0\"
edition = \"2024\"
publish = false
{features}
# A workspace of its own: Cargo looks no further up, and applies [patch.crates-io] only at a
# workspace's root.
[workspace]

[dependencies]
# GPUI comes with Rustryx (`rustryx::gpui`, `rustryx::gpui_platform`), at the revision Rustryx is
# built on: name no GPUI crate here. `headless` gives `--snap` and the test a window-less app
# (native targets; nothing in a browser build). Features: README's \"Using Rustryx in your app\".
rustryx = {rustryx}
{wasm_split}
# Zed patches these crates for GPUI, and patches apply only at a workspace's root: Rustryx's
# README lists them for each release.
{patches}

# Rustryx's build profiles (its Cargo.toml says why each is set).
{profiles}"
    )
}

/// The toolchain file, Rustryx's own with a comment for the app.
fn toolchain() -> String {
    let settings: Vec<&str> = TOOLCHAIN
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect();
    format!(
        "# Rustryx's toolchain at the release this app pins: move it only with a new Rustryx tag.\n{}\n",
        settings.join("\n").trim()
    )
}

/// The starter's `main.rs` with the Details page (`--split`): a button that opens it, and the
/// page drawn from its module. Each anchor is the plain starter's; a test holds them.
fn split_main() -> String {
    let edits = [
        (
            "/// The window's size, logical pixels.",
            "mod details;\n\n/// The window's size, logical pixels.",
        ),
        (
            "struct Home {\n    presses: usize,\n}",
            "struct Home {\n    presses: usize,\n    /// Whether the Details page is open: in a split browser build its code arrives then.\n    details: bool,\n}",
        ),
        (
            "        // Components read the theme themselves;",
            "        let details = self.details.then(|| details::draw(cx));\n        // Components read the theme themselves;",
        ),
        (
            "                                .on_click(cx.listener(|this, _, _, cx| {\n                                    this.presses += 1;\n                                    cx.notify();\n                                })),\n                        ),",
            "                                .on_click(cx.listener(|this, _, _, cx| {\n                                    this.presses += 1;\n                                    cx.notify();\n                                })),\n                        )\n                        .child(\n                            Button::new(\"details\", if self.details { \"Hide details\" } else { \"Show details\" })\n                                .on_click(cx.listener(|this, _, _, cx| {\n                                    this.details = !this.details;\n                                    cx.notify();\n                                })),\n                        )\n                        .children(details),",
        ),
        (
            "        assert!(app.elements().find(\"Pressed once\").is_some());",
            "        assert!(app.elements().find(\"Pressed once\").is_some());\n        app.click(\"Show details\")?;\n        app.frame(1.0 / 60.0);\n        assert!(app.elements().find(\"Details\").is_some());",
        ),
    ];
    let mut main = MAIN.to_string();
    for (anchor, with) in edits {
        assert_eq!(
            main.matches(anchor).count(),
            1,
            "the starter's main.rs has {anchor:?} once"
        );
        main = main.replacen(anchor, with, 1);
    }
    main
}

/// Every file of the starter app: its path inside the app's directory, and its text. With
/// `split`, a second page in a lazy part of its own (`src/details.rs`).
pub fn files(name: &str, checkout: Option<&Path>, split: bool) -> Vec<(&'static str, String)> {
    let app_json = APP_JSON.replace("{{NAME}}", name);
    let mut files = vec![
        ("Cargo.toml", manifest(name, checkout, split)),
        ("rust-toolchain.toml", toolchain()),
        ("Cargo.lock", LOCK.to_string()),
        (".gitignore", "/target\n".to_string()),
        (
            "src/main.rs",
            if split {
                split_main()
            } else {
                MAIN.to_string()
            },
        ),
        // The browser build's page (`rustryx web`): the package and binary are the manifest's.
        (
            "web/app.json",
            if split {
                app_json.replacen("\n}", ",\n  \"split\": true\n}", 1)
            } else {
                app_json
            },
        ),
        (".github/workflows/ci.yml", CI.to_string()),
    ];
    if split {
        files.push(("src/details.rs", DETAILS.to_string()));
    }
    files
}

/// The package's name: the directory's, as Cargo takes one (lowercase letters, digits, `-` and
/// `_`, not starting with a digit).
pub fn package_name(dir: &Path) -> Result<String, String> {
    let base = dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            format!(
                "{} names no directory to take the app's name from",
                dir.display()
            )
        })?;
    let name: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(format!(
            "{base:?} makes no package name: give the directory a name that starts with a letter"
        ));
    }
    Ok(name.to_string())
}

/// A Rustryx checkout's root, absolute, when it has the facade.
fn checkout_root(path: &Path) -> Result<PathBuf, String> {
    let root =
        fs::canonicalize(path).map_err(|error| format!("--path {}: {error}", path.display()))?;
    if !root.join("crates/rustryx/Cargo.toml").is_file() {
        return Err(format!(
            "--path {} is not a Rustryx checkout (no crates/rustryx/Cargo.toml)",
            path.display()
        ));
    }
    Ok(root)
}

/// Writes the starter app into `dir` (new, or empty), with `rustryx` from README's tag or,
/// with `checkout`, from that Rustryx checkout; with `split`, its lazy Details page. Returns
/// the package's name.
pub fn write(dir: &Path, checkout: Option<&Path>, split: bool) -> Result<String, String> {
    let checkout = checkout.map(checkout_root).transpose()?;
    let absolute =
        std::path::absolute(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let name = package_name(&absolute)?;
    if fs::read_dir(&absolute).is_ok_and(|mut entries| entries.next().is_some()) {
        return Err(format!("{} is not empty", absolute.display()));
    }
    for (path, text) in files(&name, checkout.as_deref(), split) {
        let path = absolute.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("creating {}: {error}", parent.display()))?;
        }
        fs::write(&path, text).map_err(|error| format!("writing {}: {error}", path.display()))?;
    }
    Ok(name)
}

/// `rustryx new <dir> [--path <checkout>] [--split]`.
pub fn run(dir: Option<&str>, checkout: Option<&str>, split: bool) -> Result<(), String> {
    let dir = dir
        .ok_or("new needs a directory: rustryx new <dir> [--path <rustryx checkout>] [--split]")?;
    let name = write(Path::new(dir), checkout.map(Path::new), split)?;
    let from = match checkout {
        Some(checkout) => format!("rustryx from the checkout at {checkout}"),
        None => format!("rustryx at {}", snippet().rustryx),
    };
    println!(
        "wrote {name} in {dir} ({from})

next:
  cd {dir}
  cargo run                      # opens its window; the first build settles Cargo.lock: commit it
  cargo run -- --snap shot.png   # the window drawn headless, with nothing on screen
  cargo test
  cargo build --target wasm32-unknown-unknown
  rustryx web serve              # the browser build with its page (web/app.json), on localhost{}",
        if split {
            "\n  rustryx web build --release    # src/details.rs in a lazy part of its own (<app>.details.wasm)"
        } else {
            ""
        }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file<'a>(files: &'a [(&str, String)], path: &str) -> &'a str {
        &files.iter().find(|(p, _)| *p == path).unwrap().1
    }

    #[test]
    fn the_manifest_takes_readmes_snippet() {
        let files = files("my-app", None, false);
        let manifest = file(&files, "Cargo.toml");
        assert!(manifest.starts_with(MARKER));
        assert!(manifest.contains("name = \"my-app\""));
        assert!(manifest.contains("\n[workspace]\n"));
        // README's dependency line, at its tag, with `headless`; no GPUI crate of the app's own.
        let rustryx = snippet().rustryx;
        assert!(rustryx.contains("tag = \"v"), "{rustryx}");
        let table = &rustryx[..rustryx.len() - 1];
        assert!(
            manifest.contains(&format!(
                "rustryx = {}, features = [\"headless\"] }}",
                table.trim_end()
            )),
            "{manifest}"
        );
        for gpui in ["gpui", "gpui_platform", "gpui_web"] {
            assert!(!manifest.contains(&format!("\n{gpui} = {{")), "{manifest}");
        }
        // Every patch of README's snippet, as written there.
        let patches = snippet().patches;
        assert!(patches.starts_with("[patch.crates-io]\n"));
        for line in patches.lines().skip(1) {
            assert!(README.contains(line) && manifest.contains(line), "{line}");
        }
        assert!(patches.lines().count() > 1, "{patches}");
    }

    #[test]
    fn a_path_replaces_the_tag() {
        let files = files("my-app", Some(Path::new("/src/rustryx")), false);
        let manifest = file(&files, "Cargo.toml");
        assert!(
            manifest.contains(
                "rustryx = { path = \"/src/rustryx/crates/rustryx\", features = [\"headless\"] }"
            ),
            "{manifest}"
        );
        assert!(!manifest.contains("tag = "));
        assert_eq!(
            toml_path(Path::new(r"\\?\C:\src\rustryx")),
            "C:/src/rustryx"
        );
    }

    #[test]
    fn profiles_are_ours_without_the_tools_crates() {
        let profiles = profiles();
        for section in [
            "[profile.dev]",
            "[profile.dev.package]",
            "[profile.release]",
        ] {
            assert!(profiles.contains(section), "{section}");
        }
        assert!(profiles.contains("gpui_macros = { opt-level = 3 }"));
        assert!(!profiles.contains('#'));
        for tool in TOOLS_ONLY {
            assert!(
                WORKSPACE.contains(&format!("\n{tool} = ")),
                "{tool} is ours"
            );
            assert!(
                !profiles.contains(&format!("\n{tool} = ")),
                "{tool} left out"
            );
        }
        // Nothing but profiles: no workspace table, dependencies or patches.
        assert!(
            profiles
                .lines()
                .all(|line| !line.starts_with('[') || line.starts_with("[profile."))
        );
    }

    #[test]
    fn the_other_files_are_this_repositorys() {
        let files = files("my-app", None, false);
        assert_eq!(file(&files, "Cargo.lock"), LOCK);
        let toolchain = file(&files, "rust-toolchain.toml");
        let channel = TOOLCHAIN
            .lines()
            .find(|line| line.starts_with("channel = "))
            .unwrap();
        assert!(toolchain.contains(channel), "{toolchain}");
        assert!(toolchain.contains("wasm32-unknown-unknown"));
        assert!(file(&files, "src/main.rs").contains("rustryx::gpui_platform::application()"));
        assert_eq!(file(&files, ".gitignore"), "/target\n");
    }

    /// The browser build's settings: the app's name, and no package or binary, which the CLI
    /// takes from the manifest.
    #[test]
    fn the_web_page_takes_the_apps_name() {
        let files = files("my-app", None, false);
        let config: serde_json::Value = serde_json::from_str(file(&files, "web/app.json")).unwrap();
        assert_eq!(config["name"], "my-app");
        assert_eq!(config["short_name"], "my-app");
        assert!(config["package"].is_null() && config["bin"].is_null());
        assert!(!file(&files, "web/app.json").contains("{{"));
        // The page takes its shell away at the app's first frame.
        assert!(file(&files, "src/main.rs").contains("announce_first_frame(window)"));
    }

    /// `--split`: the feature and wasm-split in the manifest, the page's module, its button in
    /// `main.rs` and the split in `app.json`; without it, none of them.
    #[test]
    fn split_adds_a_lazy_page() {
        let split = files("my-app", None, true);
        let s = &split;
        let manifest = file(s, "Cargo.toml");
        assert!(
            manifest.contains("[features]\nsplit = [\"dep:wasm-split\"]"),
            "{manifest}"
        );
        assert!(manifest.contains(
            "wasm-split = { package = \"wasm-splitter\", version = \"=0.7.10\", optional = true }"
        ));
        // The version Rustryx's splitter reads, and the lock holds.
        assert!(
            WORKSPACE
                .contains("wasm-split = { package = \"wasm-splitter\", version = \"=0.7.10\" }")
        );
        assert!(LOCK.contains("name = \"wasm-splitter\"\nversion = \"0.7.10\""));
        let main = file(s, "src/main.rs");
        assert!(main.contains("mod details;") && main.contains("details::draw(cx)"));
        assert!(main.contains("app.click(\"Show details\")"));
        assert!(file(s, "src/details.rs").contains("lazy_loader!(extern \"details\""));
        let config: serde_json::Value = serde_json::from_str(file(s, "web/app.json")).unwrap();
        assert_eq!(config["split"], true);
        assert_eq!(config["name"], "my-app");

        let plain = files("my-app", None, false);
        assert!(!file(&plain, "Cargo.toml").contains("wasm-split"));
        assert!(!file(&plain, "src/main.rs").contains("details"));
        assert!(plain.iter().all(|(path, _)| *path != "src/details.rs"));
    }

    /// The app's CI installs only what ours does on Linux (ours adds GTK 4 and ffmpeg).
    #[test]
    fn the_apps_ci_installs_what_ours_does() {
        const OURS: &str = include_str!("../../../.github/workflows/ci.yml");
        // The words of the install command, over its continued lines.
        let packages = |ci: &str| -> Vec<String> {
            let start = ci.find("apt-get install -y").unwrap() + "apt-get install -y".len();
            let mut words = Vec::new();
            for line in ci[start..].lines() {
                words.extend(
                    line.split_whitespace()
                        .filter(|word| *word != "\\")
                        .map(str::to_string),
                );
                if !line.trim_end().ends_with('\\') {
                    break;
                }
            }
            words
        };
        let ours = packages(OURS);
        let apps = packages(CI);
        assert!(apps.len() > 10, "{apps:?}");
        for package in &apps {
            assert!(ours.contains(package), "{package} is not in our CI's list");
        }
        for step in [
            "cargo build --locked",
            "cargo test --locked",
            "--snap",
            "--target wasm32-unknown-unknown",
        ] {
            assert!(CI.contains(step), "{step}");
        }
    }

    #[test]
    fn package_names_follow_the_directory() {
        assert_eq!(package_name(Path::new("/tmp/My App")).unwrap(), "my-app");
        assert_eq!(
            package_name(Path::new("../hello_world")).unwrap(),
            "hello_world"
        );
        assert!(package_name(Path::new("/tmp/1st")).is_err());
        assert!(package_name(Path::new("/tmp/---")).is_err());
    }

    #[test]
    fn it_writes_into_an_empty_directory_only() {
        let dir = std::env::temp_dir().join(format!("rustryx-new-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let name = write(&dir, None, false).unwrap();
        assert_eq!(name, package_name(&dir).unwrap());
        for (path, text) in files(&name, None, false) {
            assert_eq!(fs::read_to_string(dir.join(path)).unwrap(), text, "{path}");
        }
        let again = write(&dir, None, false).unwrap_err();
        assert!(again.contains("not empty"), "{again}");
        let checkout = write(&dir.join("other"), Some(&dir), false).unwrap_err();
        assert!(checkout.contains("not a Rustryx checkout"), "{checkout}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
