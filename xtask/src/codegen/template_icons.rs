//! The icons of `@astryxdesign/template-icons` (upstream `packages/template-icons`, generated
//! from `packages/cli/assets/icons/template-icons.json`), from `spec/template-icons.json`,
//! into `apps/gallery/src/templates/generated/icons.rs`: every exported SVG file, embedded
//! by asset path, and one module per look (24 outline, 24 solid, 20 solid, 16 solid,
//! lucide) naming each meaning's asset path, as the package exports `<Meaning>Icon`.

use anyhow::{Context, Result};
use serde_json::Value;

/// The Rust module that holds a look's constants, and the import path upstream names it by.
const LOOKS: &[(&str, &str, &str)] = &[
    ("24/outline", "outline", "@astryxdesign/template-icons"),
    (
        "24/solid",
        "solid24",
        "@astryxdesign/template-icons/24/solid",
    ),
    (
        "20/solid",
        "solid20",
        "@astryxdesign/template-icons/20/solid",
    ),
    (
        "16/solid",
        "solid16",
        "@astryxdesign/template-icons/16/solid",
    ),
    ("lucide", "lucide", "@astryxdesign/template-icons/lucide"),
];

/// `arrowsUpDown` → `ARROWS_UP_DOWN`.
fn constant(meaning: &str) -> String {
    let mut out = String::new();
    for (i, c) in meaning.chars().enumerate() {
        if i > 0 && c.is_ascii_uppercase() {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

/// `arrowsUpDown` → `ArrowsUpDownIcon`, upstream's export name.
fn export_name(meaning: &str) -> String {
    let mut chars = meaning.chars();
    let first = chars
        .next()
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or_default();
    format!("{first}{}Icon", chars.as_str())
}

pub fn render(spec: &Value) -> Result<String> {
    let files: Vec<&str> = spec["files"]
        .as_array()
        .context("template-icons.files")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let looks = spec["looks"].as_object().context("template-icons.looks")?;
    let meanings = spec["meanings"]
        .as_object()
        .context("template-icons.meanings")?;
    let mut out = String::from(
        "/// Every template icon file, by asset path (`template-icons/<look>/<icon>.svg`), sorted.\npub const FILES: &[(&str, &[u8])] = &[\n",
    );
    let mut paths: Vec<String> = files
        .iter()
        .map(|f| format!("template-icons/{f}"))
        .collect();
    paths.sort();
    for path in &paths {
        out.push_str(&format!(
            "    ({path:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/assets/{path}\"))),\n"
        ));
    }
    out.push_str("];\n");
    for (look, module, import) in LOOKS {
        let library = looks
            .get(*look)
            .and_then(Value::as_str)
            .with_context(|| format!("template-icons.looks has no {look}"))?;
        out.push_str(&format!(
            "\n/// `{import}`: each meaning's icon, drawn with `{library}`, as an asset path.\npub mod {module} {{\n"
        ));
        for (meaning, entry) in meanings {
            let key = if *look == "lucide" {
                "lucide"
            } else {
                "heroicons"
            };
            let Some(icon) = entry[key].as_str() else {
                continue;
            };
            let file = format!("{look}/{icon}.svg");
            if !files.contains(&file.as_str()) {
                continue;
            }
            out.push_str(&format!(
                "    /// `{}`: `{icon}`.\n    pub const {}: &str = {:?};\n",
                export_name(meaning),
                constant(meaning),
                format!("template-icons/{file}")
            ));
        }
        out.push_str("}\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_upstream_exports() {
        assert_eq!(constant("arrowsUpDown"), "ARROWS_UP_DOWN");
        assert_eq!(constant("add"), "ADD");
        assert_eq!(export_name("arrowsUpDown"), "ArrowsUpDownIcon");
    }
}
