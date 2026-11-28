//! The Markdown layer against upstream under Node: the golden files in
//! tests/markdown/golden were written by tests/markdown/gen/build.cjs, which
//! runs upstream's markdownToEditorStateJSON / editorStateJSONToMarkdown and a
//! headless Lexical editor on the conformance corpus (tests/markdown/corpus.json),
//! on generated documents, and on documents with Markdown plugins. Each
//! document's state JSON (importId normalized; whole for the corpus, hashed
//! for generated documents), its no-edit export and its exports after ten
//! scripted edits must match byte for byte. The record format is described in
//! gen.ts.

use rustryx_richtext::lexical::rich_text::register_rich_text;
use rustryx_richtext::lexical::{
    Cx, Editor, EditorConfig, KEY_ENTER_COMMAND, KeyEvent, TextFormatType, UpdateOptions,
};
use rustryx_richtext::markdown::lexical_markdown::register_markdown_shortcuts;
use rustryx_richtext::markdown::serializers::{
    MarkdownSerializerOptions, editor_state_json_to_markdown, markdown_to_editor_state_json,
    rich_text_default_nodes,
};
use rustryx_richtext::markdown::source::export_markdown_keeping_source;
use rustryx_richtext::markdown::table::default_transformers;
use rustryx_richtext::markdown::util::NodeKinds;
use serde_json::Value;

#[path = "markdown/plugins.rs"]
mod plugins;

fn golden(name: &str) -> Vec<Value> {
    let path = format!(
        "{}/tests/markdown/golden/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str::<Value>(&text)
        .expect("golden JSON")
        .as_array()
        .expect("an array")
        .clone()
}

fn normalize(json: &str) -> String {
    let Some(start) = json.find("\"importId\":\"") else {
        return json.to_string();
    };
    let rest = &json[start + 12..];
    let id = &rest[..rest.find('"').expect("closing quote")];
    json.replace(id, "IMPORT")
}

/// FNV-1a 64 over the UTF-8 bytes, its low 48 bits as 12 hex digits.
fn fnv(text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:012x}", h & 0xffff_ffff_ffff)
}

fn apply_op(cx: &mut Cx, op: &[Value]) {
    let root = cx.get_root();
    let children = cx.get_children(root);
    let code = op[0].as_str().unwrap_or("");
    let has_block = !matches!(code, "p");
    let block = if has_block {
        op.get(1)
            .and_then(Value::as_i64)
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| children.get(i).copied())
    } else {
        None
    };
    let text = op
        .get(if has_block { 2 } else { 1 })
        .and_then(Value::as_str)
        .unwrap_or("");
    match code {
        "a" => {
            if let Some(b) = block.filter(|b| cx.is_element_node(Some(*b)))
                && let Some(&t) = cx.get_all_text_nodes(b).first()
            {
                let next = format!("{}{text}", cx.get_text_content(t));
                cx.set_text_content(t, &next);
            }
        }
        "i" => {
            if let Some(b) = block {
                let p = cx.create_paragraph_node();
                let t = cx.create_text_node(text);
                cx.append(p, &[t]);
                cx.insert_after(b, p);
            }
        }
        "r" => {
            if let Some(b) = block {
                cx.remove(b);
            }
        }
        "m" => {
            if let Some(b) = block {
                cx.append(root, &[b]);
            }
        }
        "t" => {
            if let Some(b) = block
                && (cx.is_paragraph_node(Some(b))
                    || cx.is_heading_node(Some(b))
                    || cx.is_quote_node(Some(b)))
            {
                cx.clear(b);
                let t = cx.create_text_node(text);
                cx.append(b, &[t]);
            }
        }
        "p" => {
            let p = cx.create_paragraph_node();
            let t = cx.create_text_node(text);
            cx.append(p, &[t]);
            cx.append(root, &[p]);
        }
        "b" => {
            if let Some(b) = block.filter(|b| cx.is_element_node(Some(*b)))
                && let Some(&t) = cx.get_all_text_nodes(b).first()
            {
                cx.text_toggle_format(t, TextFormatType::Bold);
            }
        }
        other => panic!("unknown op {other}"),
    }
}

/// The ops applied in one discrete update of a headless editor; the state
/// (normalized) and its export.
fn edited(json: &str, ops: &[Value]) -> (String, String) {
    let editor = Editor::new(EditorConfig {
        namespace: "rustryx-markdown-test".into(),
        nodes: rich_text_default_nodes(),
        ..EditorConfig::default()
    });
    let state = editor.parse_editor_state_str(json).expect("state");
    editor.set_editor_state(state, None);
    let ops: Vec<Vec<Value>> = ops
        .iter()
        .map(|o| o.as_array().cloned().unwrap_or_default())
        .collect();
    editor.update_with(
        move |cx| {
            for op in &ops {
                apply_op(cx, op);
            }
        },
        UpdateOptions::discrete(),
    );
    let state = editor.get_editor_state().to_json_string();
    let markdown = editor_state_json_to_markdown(&state, &MarkdownSerializerOptions::default())
        .expect("export");
    (normalize(&state), markdown)
}

/// Compares one golden record; returns its mismatches.
fn check(entry: &Value, index: usize) -> Vec<String> {
    let mut out = Vec::new();
    let name = entry["n"]
        .as_str()
        .map_or_else(|| format!("generated-{index}"), str::to_string);
    let markdown = entry["m"].as_str().expect("markdown");
    let options = MarkdownSerializerOptions {
        extensions: if name.starts_with("extension-") {
            plugins::extensions()
        } else {
            Vec::new()
        },
        ..MarkdownSerializerOptions::default()
    };
    let json = match markdown_to_editor_state_json(markdown, &options) {
        Ok(json) => json,
        Err(e) => {
            if entry.get("err").is_none() {
                out.push(format!("{name}: import failed: {e}"));
            }
            return out;
        }
    };
    if let Some(error) = entry.get("err") {
        out.push(format!(
            "{name}: upstream failed ({error}) but Rust imported"
        ));
        return out;
    }
    let state = normalize(&json);
    if let Some(expected) = entry.get("s").and_then(Value::as_str) {
        if state != expected {
            out.push(format!("{name}: state differs\n  md:       {markdown:?}\n  expected: {expected}\n  actual:   {state}"));
        }
    } else if Some(fnv(&state).as_str()) != entry["h"].as_str() {
        out.push(format!(
            "{name}: state hash differs\n  md: {markdown:?}\n  actual: {state}"
        ));
    }
    let export = editor_state_json_to_markdown(&json, &options).expect("export");
    let expected_export = entry.get("x").and_then(Value::as_str).unwrap_or(markdown);
    if export != expected_export {
        out.push(format!("{name}: export differs\n  md:       {markdown:?}\n  expected: {expected_export:?}\n  actual:   {export:?}"));
    }
    for edit in entry["E"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let parts = edit.as_array().cloned().unwrap_or_default();
        if parts.len() > 3 {
            // The edit threw upstream.
            continue;
        }
        let ops = parts[0].as_array().cloned().unwrap_or_default();
        let (state, md) = edited(&json, &ops);
        let ops_text = Value::Array(ops).to_string();
        if Some(fnv(&state).as_str()) != parts[1].as_str() {
            out.push(format!(
                "{name}: edited state differs {ops_text}\n  md: {markdown:?}\n  actual: {state}"
            ));
        }
        let expected = parts[2].as_str().unwrap_or("");
        let matches = if entry.get("s").is_some() {
            md == expected
        } else {
            fnv(&md) == expected
        };
        if !matches {
            out.push(format!(
                "{name}: edited export differs {ops_text}\n  md:       {markdown:?}\n  expected: {expected:?}\n  actual:   {md:?}"
            ));
        }
    }
    out
}

fn run(file: &str) {
    let entries = golden(file);
    let from: usize = std::env::var("MD_FROM")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let to: usize = std::env::var("MD_TO")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);
    let mut failures: Vec<String> = Vec::new();
    let mut failed_entries = 0;
    let mut compared = 0;
    for (index, entry) in entries.iter().enumerate() {
        if index < from || index >= to {
            continue;
        }
        compared += 1;
        let result = std::panic::catch_unwind(|| check(entry, index));
        let problems = match result {
            Ok(p) => p,
            Err(e) => {
                let message = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                vec![format!(
                    "{index}: panicked: {message}\n  md: {:?}",
                    entry["m"]
                )]
            }
        };
        if !problems.is_empty() {
            failed_entries += 1;
        }
        failures.extend(problems);
    }
    assert!(compared > 0, "no records in {file}");
    if !failures.is_empty() {
        let shown: Vec<&String> = failures.iter().take(12).collect();
        panic!(
            "{failed_entries} of {compared} documents differ from upstream ({} mismatches):\n{}",
            failures.len(),
            shown
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("\n\n")
        );
    }
}

/// The AST-062 conformance corpus: unchanged, and with one block edited
/// (first, middle, last), a block inserted, deleted, moved, retyped.
#[test]
fn corpus_matches_upstream() {
    run("corpus.json");
}

/// 1,500 generated documents: random mixes of every construct, malformed
/// input, Unicode, CRLF, byte order marks.
#[test]
fn generated_documents_match_upstream() {
    run("generated.json");
}

/// Documents with the mentions, notes and asides plugins (spec AST-064),
/// and the same documents without them.
#[test]
fn markdown_plugin_documents_match_upstream() {
    run("extensions.json");
}

/// Types text as the generator does: one character per discrete update,
/// "\n" as KEY_ENTER_COMMAND; the state JSON and its export.
fn typed(text: &str) -> (String, String) {
    let editor = Editor::new(EditorConfig {
        namespace: "rustryx-markdown-shortcuts".into(),
        nodes: rich_text_default_nodes(),
        ..EditorConfig::default()
    });
    let _rich_text = register_rich_text(&editor);
    let _shortcuts = register_markdown_shortcuts(&editor, &default_transformers());
    editor.update_with(
        |cx| {
            let root = cx.get_root();
            cx.clear(root);
            let p = cx.create_paragraph_node();
            cx.append(root, &[p]);
            cx.select(p, None, None);
        },
        UpdateOptions::discrete(),
    );
    for c in text.chars() {
        if c == '\n' {
            editor.dispatch_command(&KEY_ENTER_COMMAND, &None::<KeyEvent>);
            editor.update_with(|_| {}, UpdateOptions::discrete());
            continue;
        }
        let s = c.to_string();
        editor.update_with(
            move |cx| {
                if cx.range_selection().is_some() {
                    cx.selection_insert_text(&s);
                }
            },
            UpdateOptions::discrete(),
        );
    }
    editor.update_with(|_| {}, UpdateOptions::discrete());
    let state = editor.get_editor_state().to_json_string();
    let markdown = editor.read(|cx| export_markdown_keeping_source(cx, &default_transformers()));
    (state, markdown)
}

/// registerMarkdownShortcuts with DEFAULT_TRANSFORMERS: curated and
/// generated typing sequences, each typed into an empty paragraph.
#[test]
fn typing_shortcuts_match_upstream() {
    let entries = golden("shortcuts.json");
    let mut failures = Vec::new();
    for entry in &entries {
        let parts = entry.as_array().expect("a record");
        let text = parts[0].as_str().unwrap_or("");
        let (state, markdown) = typed(text);
        if Some(markdown.as_str()) != parts[1].as_str()
            || Some(fnv(&state).as_str()) != parts[2].as_str()
        {
            failures.push(format!(
                "{text:?}: expected {:?}, got {markdown:?}\n  state: {state}",
                parts[1].as_str().unwrap_or("")
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} typings differ:\n{}",
        failures.len(),
        entries.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
