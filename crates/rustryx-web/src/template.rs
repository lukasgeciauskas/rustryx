//! Assembles an app's web page from the template (`tools/web-template`, embedded in this crate,
//! so a binary that uses it needs no checkout): the host page, the web app manifest, the
//! service worker and the icons, with the app's `web/app.json` (its
//! name, description, language, colors and module) written into their `{{...}}` fields, and
//! the diagnostics readout (`diag.js`), which the page loads only when its address has
//! `diag`.
//! An app's own `web/icons` replaces the template's, and its `web/shell.html` (the app's
//! frame as plain HTML and CSS, painted while the module downloads) the template's shell.
//!
//! `web/app.json` can list font files, as paths from the app's folder: `fonts`, which the
//! page fetches beside the module (the faces the first screen draws with), and
//! `fonts_later`, which it fetches when the app asks, once it has drawn
//! (`rustryx_primitives::web_start`). They are copied to the page's `fonts/`.
//!
//! `network_only` lists the paths under the app's base that are its server rather than its
//! files (an API, sign-in, sockets, downloads: `["/api", "/auth", "/ws"]`). The service
//! worker leaves them to the network: it never answers them from its cache nor keeps them,
//! and a page there gets no offline fallback. Each takes the path and everything under it.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::Value;

/// The template's files, as `tools/web-template` has them.
const INDEX: &str = include_str!("../../../tools/web-template/index.html");
const MANIFEST: &str = include_str!("../../../tools/web-template/manifest.webmanifest");
const WORKER: &str = include_str!("../../../tools/web-template/sw.js");
const SHELL: &str = include_str!("../../../tools/web-template/shell.html");
const DIAG: &[u8] = include_bytes!("../../../tools/web-template/diag.js");
/// The template's icons (`tools/web-template/make-icons.mjs` draws them), for an app without
/// a `web/icons` of its own.
const ICONS: [(&str, &[u8]); 4] = [
    (
        "icon-192.png",
        include_bytes!("../../../tools/web-template/icons/icon-192.png"),
    ),
    (
        "icon-512.png",
        include_bytes!("../../../tools/web-template/icons/icon-512.png"),
    ),
    (
        "icon.svg",
        include_bytes!("../../../tools/web-template/icons/icon.svg"),
    ),
    (
        "maskable-512.png",
        include_bytes!("../../../tools/web-template/icons/maskable-512.png"),
    ),
];

/// Writes the page around the module `<module>.js` / `<module>_bg.wasm` in `dist`, and
/// around `webgpu_module` beside it when there is one: the same app drawing with WebGPU
/// only, which the page loads where the browser has an adapter.
pub fn assemble(
    web: &Path,
    config: &Value,
    module: &str,
    webgpu_module: Option<&str>,
    dist: &Path,
) -> Result<()> {
    let text = |key: &str, fallback: &str| -> String {
        config[key].as_str().unwrap_or(fallback).to_string()
    };
    let name = text("name", module);
    let dark = text("color_scheme", "dark") != "light";
    let wasm = fs::read(dist.join(format!("{module}_bg.wasm")))
        .context("the module to assemble the page around")?;
    let js = fs::read(dist.join(format!("{module}.js")))?;
    let (webgpu_wasm, webgpu_js) = match webgpu_module {
        Some(name) => (
            fs::read(dist.join(format!("{name}_bg.wasm"))).context("the WebGPU-only module")?,
            fs::read(dist.join(format!("{name}.js")))?,
        ),
        None => Default::default(),
    };
    // A split build's loaders and lazy parts ([`crate::split`]), by module.
    let mut split = Vec::new();
    let mut split_bytes = Vec::new();
    for name in std::iter::once(module).chain(webgpu_module) {
        if !dist.join(format!("{name}.split.js")).is_file() {
            continue;
        }
        split.push(name.to_string());
        let prefix = format!("{name}.");
        let mut files: Vec<_> = fs::read_dir(dist)?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter(|file| {
                file.starts_with(&prefix)
                    && (file.ends_with(".wasm") || file.ends_with(".split.js"))
            })
            .collect();
        files.sort();
        for file in files {
            split_bytes.push(fs::read(dist.join(file))?);
        }
    }
    // The diagnostics readout, copied as it is. The worker keeps it once a page with `diag`
    // fetched it, so a new readout is a new version too.
    fs::write(dist.join("diag.js"), DIAG)?;
    // The service worker's cache follows the build: a new module is a new version.
    let mut parts: Vec<&[u8]> = vec![&wasm, &js, &webgpu_wasm, &webgpu_js, DIAG];
    parts.extend(split_bytes.iter().map(Vec::as_slice));
    let version = format!("{:016x}", fnv1a(&parts));
    let fields: Vec<(&str, String)> = vec![
        ("NAME", name.clone()),
        ("SHORT_NAME", text("short_name", &name)),
        ("DESCRIPTION", text("description", "")),
        ("LANG", text("lang", "en")),
        ("THEME_COLOR", text("theme_color", "#1b1b1b")),
        ("BACKGROUND_COLOR", text("background_color", "#1b1b1b")),
        ("THEME_ACCENT", text("accent", "#22d3ee")),
        (
            "COLOR_SCHEME",
            if dark { "dark".into() } else { "light".into() },
        ),
        (
            "SPLASH_TEXT",
            if dark {
                "#e8e8e8".into()
            } else {
                "#1b1b1b".into()
            },
        ),
        ("MODULE", module.to_string()),
        (
            "MODULE_WEBGPU",
            webgpu_module.unwrap_or_default().to_string(),
        ),
        ("CACHE_PREFIX", module.to_string()),
        ("WASM_BYTES", wasm.len().to_string()),
        ("WASM_BYTES_WEBGPU", webgpu_wasm.len().to_string()),
        ("VERSION", version),
    ];
    // The app's fonts, copied beside the page; the page's script gets their addresses.
    let app_dir = web.parent().unwrap_or(web);
    let mut font_lists = Vec::new();
    for key in ["fonts", "fonts_later"] {
        let mut urls = Vec::new();
        for path in config[key].as_array().into_iter().flatten() {
            let path = path
                .as_str()
                .with_context(|| format!("`{key}` in app.json lists paths"))?;
            let source = app_dir.join(path);
            let name = source
                .file_name()
                .and_then(|name| name.to_str())
                .with_context(|| format!("`{key}` in app.json: {path} names no file"))?;
            let fonts = dist.join("fonts");
            fs::create_dir_all(&fonts)?;
            fs::copy(&source, fonts.join(name))
                .with_context(|| format!("copying the font {}", source.display()))?;
            urls.push(format!("./fonts/{name}"));
        }
        // JSON is JavaScript; a less-than sign is escaped so no name can close the script.
        font_lists.push(serde_json::to_string(&urls)?.replace('<', "\\u003c"));
    }

    let network_only = network_only(config)?;

    // The shell is HTML of the app's own (or the template's): it goes in as written, before
    // the fields, so it can use them too.
    let own_shell = web.join("shell.html");
    let shell = if own_shell.is_file() {
        fs::read_to_string(&own_shell)
            .with_context(|| format!("reading {}", own_shell.display()))?
    } else {
        SHELL.to_string()
    };
    for (file, template, escape) in [
        ("index.html", INDEX, html as fn(&str) -> String),
        ("manifest.webmanifest", MANIFEST, json),
        ("sw.js", WORKER, js_string),
    ] {
        let mut page = template.to_string();
        if file == "index.html" {
            page = page
                .replace("{{SHELL}}", shell.trim_end())
                .replace(
                    "{{SPLIT}}",
                    &serde_json::to_string(&split)?.replace('<', "\\u003c"),
                )
                .replace("{{FONTS}}", &font_lists[0])
                .replace("{{FONTS_LATER}}", &font_lists[1]);
        }
        if file == "sw.js" {
            page = page.replace(
                "{{NETWORK_ONLY}}",
                &serde_json::to_string(&network_only)?.replace('<', "\\u003c"),
            );
        }
        for (key, value) in &fields {
            page = page.replace(&format!("{{{{{key}}}}}"), &escape(value));
        }
        fs::write(dist.join(file), page)?;
    }
    let out = dist.join("icons");
    fs::create_dir_all(&out)?;
    let icons = web.join("icons");
    if icons.is_dir() {
        for entry in fs::read_dir(&icons)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(entry.path(), out.join(entry.file_name()))?;
            }
        }
    } else {
        for (name, bytes) in ICONS {
            fs::write(out.join(name), bytes)?;
        }
    }
    println!("assembled the web template's page, manifest, service worker and icons");
    Ok(())
}

/// The paths the service worker leaves to the network (`network_only` in app.json), as it
/// matches them: each under the app's base, with one leading slash and none at the end.
fn network_only(config: &Value) -> Result<Vec<String>> {
    let list = &config["network_only"];
    if list.is_null() {
        return Ok(Vec::new());
    }
    let entries = list
        .as_array()
        .context("`network_only` in app.json is a list of paths")?;
    let mut paths = Vec::new();
    for entry in entries {
        let path = entry
            .as_str()
            .context("`network_only` in app.json lists paths, as strings")?;
        let trimmed = path.trim().trim_matches('/');
        if trimmed.is_empty() {
            bail!(
                "`network_only` in app.json lists {path:?}: the whole app would never be cached (list the server's paths, such as \"/api\")"
            );
        }
        if trimmed.contains(['?', '#', '*', ' ', '\\']) {
            bail!(
                "`network_only` in app.json lists {path:?}: a path, without a query, a fragment or a wildcard (\"/api\" takes everything under it)"
            );
        }
        paths.push(format!("/{trimmed}"));
    }
    Ok(paths)
}

/// FNV-1a over the parts, for a short version string.
fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.iter() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    hash
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The inside of a JSON string.
fn json(text: &str) -> String {
    let quoted = serde_json::to_string(text).unwrap_or_default();
    quoted[1..quoted.len() - 1].to_string()
}

/// The inside of a single-quoted JavaScript string.
fn js_string(text: &str) -> String {
    json(text).replace('\'', "\\'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_escaped_for_each_file() {
        assert_eq!(html("A & <B> \"c\""), "A &amp; &lt;B&gt; &quot;c&quot;");
        assert_eq!(json("say \"hi\"\n"), "say \\\"hi\\\"\\n");
        assert_eq!(js_string("it's"), "it\\'s");
    }

    /// A `{{FIELD}}` nothing filled (the files' own comments write `{{...}}`).
    fn unfilled(text: &str) -> Option<&str> {
        let mut rest = text;
        while let Some(at) = rest.find("{{") {
            let after = &rest[at + 2..];
            let end = after.find("}}")?;
            let name = &after[..end];
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                return Some(&rest[at..at + end + 4]);
            }
            rest = after;
        }
        None
    }

    #[test]
    fn the_page_takes_the_apps_shell_and_fills_every_field() {
        let dir = std::env::temp_dir().join(format!("rustryx-web-template-{}", std::process::id()));
        let (web, dist) = (dir.join("web"), dir.join("dist"));
        fs::create_dir_all(&web).unwrap();
        fs::create_dir_all(&dist).unwrap();
        fs::write(dist.join("app_bg.wasm"), b"\0asm").unwrap();
        fs::write(dist.join("app.js"), b"export default function init() {}").unwrap();
        let config = serde_json::json!({"name": "Test & App"});

        // The app's own shell goes in as written, and its fields are filled too.
        fs::write(
            web.join("shell.html"),
            "<p id=\"status\">{{NAME}} is loading</p>",
        )
        .unwrap();
        assemble(&web, &config, "app", None, &dist).unwrap();
        let page = fs::read_to_string(dist.join("index.html")).unwrap();
        assert!(page.contains("<p id=\"status\">Test &amp; App is loading</p>"));
        // One module: the page's script has no second to choose, and nothing is split.
        assert!(page.contains("const fallback = 'app';") && page.contains("const webgpu = '';"));
        assert!(page.contains("const split = [];"));
        // No `network_only`: the worker leaves nothing of the site to the network.
        let worker = fs::read_to_string(dist.join("sw.js")).unwrap();
        assert!(worker.contains("const NETWORK_ONLY = [];"));
        for file in ["index.html", "sw.js", "manifest.webmanifest"] {
            let text = fs::read_to_string(dist.join(file)).unwrap();
            assert_eq!(unfilled(&text), None, "{file}");
        }
        // The diagnostics readout is beside the page, which loads it only with `diag`.
        assert!(dist.join("diag.js").is_file());
        assert!(page.contains("has('diag')") && page.contains("import('./diag.js')"));

        // Fonts: copied beside the page, and their addresses in its script.
        fs::create_dir_all(dir.join("fonts")).unwrap();
        fs::write(dir.join("fonts/First.ttf"), b"first").unwrap();
        fs::write(dir.join("fonts/Later.ttf"), b"later").unwrap();
        let with_fonts = serde_json::json!({
            "name": "Test & App",
            "fonts": ["fonts/First.ttf"],
            "fonts_later": ["fonts/Later.ttf"],
        });
        assemble(&web, &with_fonts, "app", None, &dist).unwrap();
        let page = fs::read_to_string(dist.join("index.html")).unwrap();
        assert!(page.contains("const first = [\"./fonts/First.ttf\"];"));
        assert!(page.contains("const later = [\"./fonts/Later.ttf\"];"));
        assert_eq!(fs::read(dist.join("fonts/Later.ttf")).unwrap(), b"later");
        assert_eq!(unfilled(&page), None);

        // Two modules: the page knows both, and the size of each for its bar.
        fs::write(dist.join("app-webgpu_bg.wasm"), b"\0asm\x01").unwrap();
        fs::write(
            dist.join("app-webgpu.js"),
            b"export default function init() {}",
        )
        .unwrap();
        assemble(&web, &config, "app", Some("app-webgpu"), &dist).unwrap();
        let page = fs::read_to_string(dist.join("index.html")).unwrap();
        assert!(page.contains("const webgpu = 'app-webgpu';"));
        assert!(page.contains("const EXPECTED = WEBGPU_ONLY ? 5 : 4;"));
        assert_eq!(unfilled(&page), None);

        // A split build (`web --split`): the page preloads the module's loader, and a new
        // lazy part is a new version for the service worker.
        let version = |page: &str| {
            let cache = "const CACHE = 'app-";
            let at = page.find(cache).unwrap() + cache.len();
            page[at..at + 16].to_string()
        };
        let before = version(&page);
        fs::write(dist.join("app-webgpu.split.js"), b"export {};").unwrap();
        fs::write(dist.join("app-webgpu.page.wasm"), b"\0asm\x02").unwrap();
        assemble(&web, &config, "app", Some("app-webgpu"), &dist).unwrap();
        let page = fs::read_to_string(dist.join("index.html")).unwrap();
        assert!(page.contains("const split = [\"app-webgpu\"];"));
        let first = version(&page);
        assert_ne!(first, before);
        fs::write(dist.join("app-webgpu.page.wasm"), b"\0asm\x03").unwrap();
        assemble(&web, &config, "app", Some("app-webgpu"), &dist).unwrap();
        let page = fs::read_to_string(dist.join("index.html")).unwrap();
        assert_ne!(version(&page), first);
        assert_eq!(unfilled(&page), None);
        crate::split::remove_outputs(&dist, "app-webgpu").unwrap();
        assert!(!dist.join("app-webgpu.split.js").exists());
        assert!(!dist.join("app-webgpu.page.wasm").exists());
        assert!(dist.join("app-webgpu_bg.wasm").exists());

        // An app without one gets the template's: the bar and the status line.
        fs::remove_file(web.join("shell.html")).unwrap();
        assemble(&web, &config, "app", None, &dist).unwrap();
        let page = fs::read_to_string(dist.join("index.html")).unwrap();
        assert!(page.contains("id=\"fill\"") && page.contains("id=\"status\""));
        assert_eq!(unfilled(&page), None);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_worker_carries_the_apps_network_only_paths() {
        let dir = std::env::temp_dir().join(format!(
            "rustryx-web-template-network-{}",
            std::process::id()
        ));
        let (web, dist) = (dir.join("web"), dir.join("dist"));
        fs::create_dir_all(&web).unwrap();
        fs::create_dir_all(&dist).unwrap();
        fs::write(dist.join("app_bg.wasm"), b"\0asm").unwrap();
        fs::write(dist.join("app.js"), b"export default function init() {}").unwrap();
        // Written as an app might: each becomes one leading slash and none at the end.
        let config = serde_json::json!({
            "name": "App",
            "network_only": ["/api", "auth/", "/download/", " /ws "],
        });
        assemble(&web, &config, "app", None, &dist).unwrap();
        let worker = fs::read_to_string(dist.join("sw.js")).unwrap();
        assert!(
            worker.contains(r#"const NETWORK_ONLY = ["/api","/auth","/download","/ws"];"#),
            "{worker}"
        );
        // The fetch handler leaves those paths alone, and keeps no private response.
        assert!(worker.contains("if (networkOnly(url.pathname)) return;"));
        assert!(worker.contains("&& keepable(response)) cache.put("));
        assert_eq!(unfilled(&worker), None);

        // The whole app, a pattern or a non-list is refused rather than half applied.
        for bad in [
            serde_json::json!({"network_only": ["/"]}),
            serde_json::json!({"network_only": ["/api/*"]}),
            serde_json::json!({"network_only": ["/api?x"]}),
            serde_json::json!({"network_only": "/api"}),
            serde_json::json!({"network_only": [42]}),
        ] {
            assert!(network_only(&bad).is_err(), "{bad}");
        }
        fs::remove_dir_all(&dir).ok();
    }

    /// The LAM ASM example lists what LAM ASM's own worker keeps off its cache
    /// (`frontend/public/sw.js`: bridge B-10).
    #[test]
    fn the_example_keeps_lam_asms_server_off_the_cache() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lam-asm/web/app.json");
        let config: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(
            network_only(&config).unwrap(),
            [
                "/api",
                "/auth",
                "/ws",
                "/_internal",
                "/push",
                "/billing",
                "/download",
                "/device",
                "/stripe"
            ]
        );
    }

    /// Every icon of the template's folder is embedded, and the template's other files are
    /// the ones the page is made of.
    #[test]
    fn the_embedded_template_is_the_folders() {
        let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/web-template");
        let mut on_disk: Vec<String> = fs::read_dir(template.join("icons"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        on_disk.sort();
        let embedded: Vec<&str> = ICONS.iter().map(|(name, _)| *name).collect();
        assert_eq!(on_disk, embedded, "tools/web-template/icons and ICONS");
        for (name, bytes) in ICONS {
            assert_eq!(fs::read(template.join("icons").join(name)).unwrap(), bytes);
        }
        let mut files: Vec<String> = fs::read_dir(&template)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "icons")
            .collect();
        files.sort();
        // make-icons.mjs draws the icons; it is no part of the page.
        assert_eq!(
            files,
            [
                "diag.js",
                "index.html",
                "make-icons.mjs",
                "manifest.webmanifest",
                "shell.html",
                "sw.js"
            ]
        );
    }

    #[test]
    fn versions_follow_the_content() {
        assert_eq!(fnv1a(&[b"a"]), fnv1a(&[b"a"]));
        assert_ne!(fnv1a(&[b"a"]), fnv1a(&[b"b"]));
    }
}
