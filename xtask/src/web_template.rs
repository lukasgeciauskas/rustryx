//! Assembles an app's web page from the template (`tools/web-template`): the host page, the
//! web app manifest, the service worker and the icons, with the app's `web/app.json` (its
//! name, description, language, colors and module) written into their `{{...}}` fields.
//! An app's own `web/icons` replaces the template's.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

/// Writes the page around the module `<module>.js` / `<module>_bg.wasm` in `dist`.
pub fn assemble(root: &Path, web: &Path, config: &Value, module: &str, dist: &Path) -> Result<()> {
    let template = root.join("tools/web-template");
    let text = |key: &str, fallback: &str| -> String {
        config[key].as_str().unwrap_or(fallback).to_string()
    };
    let name = text("name", module);
    let dark = text("color_scheme", "dark") != "light";
    let wasm = fs::read(dist.join(format!("{module}_bg.wasm")))
        .context("the module to assemble the page around")?;
    let js = fs::read(dist.join(format!("{module}.js")))?;
    // The service worker's cache follows the build: a new module is a new version.
    let version = format!("{:016x}", fnv1a(&[&wasm, &js]));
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
        ("CACHE_PREFIX", module.to_string()),
        ("WASM_BYTES", wasm.len().to_string()),
        ("VERSION", version),
    ];
    for (file, escape) in [
        ("index.html", html as fn(&str) -> String),
        ("manifest.webmanifest", json),
        ("sw.js", js_string),
    ] {
        let mut page = fs::read_to_string(template.join(file))
            .with_context(|| format!("the template's {file}"))?;
        for (key, value) in &fields {
            page = page.replace(&format!("{{{{{key}}}}}"), &escape(value));
        }
        fs::write(dist.join(file), page)?;
    }
    let icons = if web.join("icons").is_dir() {
        web.join("icons")
    } else {
        template.join("icons")
    };
    let out = dist.join("icons");
    fs::create_dir_all(&out)?;
    for entry in fs::read_dir(&icons)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::copy(entry.path(), out.join(entry.file_name()))?;
        }
    }
    println!("assembled the web template's page, manifest, service worker and icons");
    Ok(())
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

    #[test]
    fn versions_follow_the_content() {
        assert_eq!(fnv1a(&[b"a"]), fnv1a(&[b"a"]));
        assert_ne!(fnv1a(&[b"a"]), fnv1a(&[b"b"]));
    }
}
