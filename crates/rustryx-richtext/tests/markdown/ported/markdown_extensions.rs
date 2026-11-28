//! Upstream: markdownExtensions.test.ts (spec AST-064).

use super::plugins::{asides, extensions, mentions, notes, plugins};
use super::support::*;
use rustryx_markdown::plugins::{PluginDefinition, Transform, create_markdown_plugin};
use rustryx_markdown::{ParseOptions, parse_markdown_ast};
use rustryx_richtext::lexical::{Cx, TextFormatType, UpdateOptions};
use rustryx_richtext::markdown::extension_node::{
    extension_facts, extension_format, extension_set_format_flag, is_rich_text_extension_node,
};
use rustryx_richtext::markdown::extensions::{RichTextExtensionError, create_rich_text_extension};
use rustryx_richtext::markdown::js::JsRegex;
use rustryx_richtext::markdown::lexical_markdown::{ElementTransformer, Transformer};
use rustryx_richtext::markdown::serializers::{
    MarkdownSerializerError, MarkdownSerializerOptions, editor_state_json_to_markdown,
    markdown_to_editor_state_json,
};
use rustryx_richtext::markdown::table::default_transformers;
use serde_json::{Value, json};
use std::rc::Rc;

fn with_extensions(markdown: &str) -> String {
    markdown_to_editor_state_json(
        markdown,
        &MarkdownSerializerOptions {
            extensions: extensions(),
            ..MarkdownSerializerOptions::default()
        },
    )
    .expect("import")
}

fn recognized(node: &Value) -> Value {
    json!({"plugin": node["plugin"], "name": node["name"], "display": node["display"], "data": node["data"], "source": node["source"]})
}

/// The nodes core recognizes, inline anywhere and block at the top level.
fn core_nodes(markdown: &str) -> Vec<Value> {
    let root = serde_json::to_value(parse_markdown_ast(
        markdown,
        &ParseOptions {
            plugins: plugins(),
            ..ParseOptions::default()
        },
    ))
    .expect("JSON");
    let mut found = Vec::new();
    fn visit(node: &Value, top: bool, found: &mut Vec<Value>) {
        if ty(node) == "extension" {
            if node["display"] == "inline" || top {
                found.push(recognized(node));
            }
            return;
        }
        for c in children(node) {
            visit(&c, false, found);
        }
    }
    for block in children(&root) {
        visit(&block, true, &mut found);
    }
    found
}

/// The extension nodes in stored RichText state, in document order.
fn rich_text_nodes(json: &str) -> Vec<Value> {
    let mut found = Vec::new();
    fn visit(node: &Value, found: &mut Vec<Value>) {
        if ty(node) == "astryx-markdown-extension" {
            found.push(recognized(node));
        }
        for c in children(node) {
            visit(&c, found);
        }
    }
    let value: Value = serde_json::from_str(json).expect("JSON");
    visit(&value["root"], &mut found);
    found
}

fn node_types(json: &str) -> Vec<String> {
    let mut types = Vec::new();
    fn visit(node: &Value, types: &mut Vec<String>) {
        types.push(ty(node).to_string());
        if let Some(f) = node["format"].as_u64()
            && f != 0
        {
            types.push(format!("format:{f}"));
        }
        for c in children(node) {
            visit(&c, types);
        }
    }
    let value: Value = serde_json::from_str(json).expect("JSON");
    visit(&value["root"], &mut types);
    types
}

const CORPUS: [&str; 20] = [
    "Hi @{ada} and @{grace}.\n",
    "\x60@{code}\x60 then @{real} and \x60@{code}\x60 again @{real}.\n",
    "\\@{escaped} and @{real}\n",
    "Adjacent @{a}@{b} nodes.\n",
    "- item @{list}\n- other\n",
    "> quote @{quoted}\n",
    "| a | b |\n| --- | --- |\n| @{cell} | x |\n",
    "[link @{inside}](https://example.com) after\n",
    "*emphasis @{inside}* and **strong**\n",
    ":::note\nBody with **bold**\n:::\n\nAfter @{x}\n",
    "{{see **this**, [that](https://example.com), and - this}} stays one node.\n",
    "\x60\x60\x60\n@{fenced}\n\x60\x60\x60\n",
    "Two paragraphs @{one}\n\nand @{two}\n",
    ":::note\nBody\n:::\n\n\n\nAfter @{x}\n",
    "Intro line @{a}\n:::note\nBody\n:::\nAfter line @{b}\n",
    "\x60@{ada}\x60 then @{ada}.\n",
    "\\@{ada} then @{ada}.\n",
    "[x](https://example.com/@{ada}) then @{ada}.\n",
    "Many @{a} @{a} \x60@{a}\x60 @{a}\n",
    "*emphasis @{inside} here* and **strong @{s}**, ~~struck @{d}~~, ***both @{b}***.\n",
];

/// createRichTextExtension (spec:AST-064 FR1, FR4).
#[test]
fn adopts_a_syntax_plugin_as_it_is() {
    assert_eq!(
        create_rich_text_extension(&mentions())
            .expect("adopted")
            .name(),
        "mentions"
    );
}

#[test]
fn refuses_a_plugin_that_declares_a_transform_naming_the_plugin_and_the_capability() {
    let transforming = create_markdown_plugin(PluginDefinition {
        transform: Some(Transform::new(|_, _| Ok(None))),
        ..PluginDefinition::new("transforming")
    })
    .expect("a plugin");
    let refusal = create_rich_text_extension(&transforming).expect_err("refused");
    assert_eq!(refusal.name(), "RichTextExtensionError");
    assert_eq!(refusal.plugin, "transforming");
    assert_eq!(refusal.capability, "transform");
    assert_eq!(refusal.claimant, None);
    assert!(refusal.to_string().contains("\"transforming\""));
}

/// Upstream refuses an entry that did not come from createMarkdownPlugin; in
/// Rust a MarkdownPlugin can only come from create_markdown_plugin, which
/// refuses an invalid definition.
#[test]
fn refuses_an_entry_that_did_not_come_from_create_markdown_plugin() {
    assert!(create_markdown_plugin(PluginDefinition::new("forged")).is_err());
}

/// configuration conflicts (spec:AST-064 FR6).
#[test]
fn refuses_two_extensions_for_one_plugin_and_a_transformer_that_owns_plugin_nodes() {
    let twice = markdown_to_editor_state_json(
        "x",
        &MarkdownSerializerOptions {
            extensions: vec![
                create_rich_text_extension(&mentions()).unwrap(),
                create_rich_text_extension(&mentions()).unwrap(),
            ],
            ..MarkdownSerializerOptions::default()
        },
    );
    assert!(matches!(
        twice,
        Err(MarkdownSerializerError::Extension(
            RichTextExtensionError { .. }
        ))
    ));
    let owning = Transformer::from(ElementTransformer {
        dependencies: vec!["astryx-markdown-extension".into()],
        export: Some(Rc::new(|_, _, _| None)),
        reg_exp: JsRegex::new("(?!)"),
        replace: Rc::new(|_, _, _, _, _| false),
        trigger_on_enter: false,
    });
    let mut transformers = default_transformers();
    transformers.push(owning);
    let error = markdown_to_editor_state_json(
        "x",
        &MarkdownSerializerOptions {
            extensions: extensions(),
            transformers: Some(transformers),
            ..MarkdownSerializerOptions::default()
        },
    )
    .expect_err("refused");
    assert!(error.to_string().contains("claim its nodes"), "{error}");
}

#[test]
fn opens_a_document_whose_plugin_source_holds_base_syntax_with_the_default_transformers() {
    let json = with_extensions(CORPUS[10]);
    let types = node_types(&json);
    assert!(!types.iter().any(|t| t == "link"));
    assert!(!types.iter().any(|t| t == "list"));
    assert!(!types.iter().any(|t| t.starts_with("format:")));
    assert_eq!(
        rich_text_nodes(&json),
        vec![json!({
            "plugin": "asides",
            "name": "aside",
            "display": "inline",
            "data": {"text": "see **this**, [that](https://example.com), and - this"},
            "source": "{{see **this**, [that](https://example.com), and - this}}",
        })]
    );
}

/// recognition (spec:AST-064 FR5).
#[test]
fn recognizes_what_core_recognizes() {
    for markdown in CORPUS {
        assert_eq!(
            rich_text_nodes(&with_extensions(markdown)),
            core_nodes(markdown),
            "{markdown:?}"
        );
    }
}

#[test]
fn keeps_block_syntax_nested_in_a_list_item_as_text() {
    let markdown = "- item\n\n  :::note\n  nested\n  :::\n";
    let json = with_extensions(markdown);
    assert!(rich_text_nodes(&json).is_empty());
    assert_eq!(to_markdown(&json), markdown);
}

#[test]
fn keeps_plugin_syntax_as_text_without_the_extension() {
    let json = to_state(CORPUS[0]);
    assert!(rich_text_nodes(&json).is_empty());
    assert_eq!(to_markdown(&json), CORPUS[0]);
}

/// source authority (spec:AST-064 FR10, FR11).
#[test]
fn round_trips_byte_for_byte() {
    for markdown in CORPUS {
        let json = with_extensions(markdown);
        assert_eq!(to_markdown(&json), markdown);
        let with_defaults = editor_state_json_to_markdown(
            &json,
            &MarkdownSerializerOptions {
                transformers: Some(default_transformers()),
                ..MarkdownSerializerOptions::default()
            },
        )
        .expect("export");
        assert_eq!(with_defaults, markdown);
    }
}

#[test]
fn stores_each_nodes_source_plugin_name_protocol_version_and_data() {
    let json: Value = serde_json::from_str(&with_extensions("Hi @{ada}.\n")).expect("JSON");
    let paragraph = &json["root"]["children"][0];
    let node = children(paragraph)
        .into_iter()
        .find(|c| ty(c) == "astryx-markdown-extension")
        .expect("a node");
    assert_eq!(node["plugin"], "mentions");
    assert_eq!(node["apiVersion"], 1);
    assert_eq!(node["name"], "mention");
    assert_eq!(node["display"], "inline");
    assert_eq!(node["data"], json!({"label": "ada"}));
    assert_eq!(node["source"], "@{ada}");
    assert!(node.get("parseKey").is_none());
}

#[test]
fn rewrites_nothing_in_a_node_when_the_text_beside_it_changes_and_moves_its_bytes_with_it() {
    let e = import_with_plugins(
        "Hi @{ada}   and *more*.\n\n{{keep **this** exactly}}\n",
        &plugins(),
    );
    e.update_with(
        |cx| {
            let first = cx.get_all_text_nodes(cx.get_root())[0];
            cx.set_text_content(first, "Hello ");
        },
        UpdateOptions::discrete(),
    );
    let exported = export_editor(&e);
    assert!(exported.contains("Hello @{ada}"), "{exported}");
    assert!(exported.contains("{{keep **this** exactly}}"), "{exported}");
}

fn edit_and_export_plugins(markdown: &str, find: &'static str, replace: &'static str) -> String {
    let e = import_with_plugins(markdown, &plugins());
    e.update_with(
        move |cx| {
            let target = cx
                .get_all_text_nodes(cx.get_root())
                .into_iter()
                .find(|t| cx.get_text_content(*t).contains(find))
                .unwrap_or_else(|| panic!("No text holds {find}"));
            let next = cx.get_text_content(target).replacen(find, replace, 1);
            cx.set_text_content(target, &next);
        },
        UpdateOptions::discrete(),
    );
    export_editor(&e)
}

fn formats_of(json: &str) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    fn visit(node: &Value, found: &mut Vec<(String, u64)>) {
        if ty(node) == "astryx-markdown-extension" {
            found.push((
                node["source"].as_str().unwrap_or("").to_string(),
                node["format"].as_u64().unwrap_or(0),
            ));
        }
        for c in children(node) {
            visit(&c, found);
        }
    }
    let value: Value = serde_json::from_str(json).expect("JSON");
    visit(&value["root"], &mut found);
    found
}

fn core_line(markdown: &str) -> String {
    fn flat(node: &Value) -> String {
        match ty(node) {
            "text" => node["value"].as_str().unwrap_or("").to_string(),
            "inlineCode" => format!("\x60{}\x60", node["value"].as_str().unwrap_or("")),
            "extension" => format!("[[{}]]", node["source"].as_str().unwrap_or("")),
            _ => children(node).iter().map(flat).collect(),
        }
    }
    let root = serde_json::to_value(parse_markdown_ast(
        markdown,
        &ParseOptions {
            plugins: plugins(),
            ..ParseOptions::default()
        },
    ))
    .expect("JSON");
    children(&root).first().map(flat).unwrap_or_default()
}

fn rich_text_line(json: &str) -> String {
    fn flat(node: &Value) -> String {
        if ty(node) == "astryx-markdown-extension" {
            return format!("[[{}]]", node["source"].as_str().unwrap_or(""));
        }
        if ty(node) == "text" {
            let text = node["text"].as_str().unwrap_or("");
            return if node["format"].as_u64().unwrap_or(0) & 16 != 0 {
                format!("\x60{text}\x60")
            } else {
                text.to_string()
            };
        }
        children(node).iter().map(flat).collect()
    }
    let value: Value = serde_json::from_str(json).expect("JSON");
    children(&value["root"])
        .first()
        .map(flat)
        .unwrap_or_default()
}

/// placement among same-source decoys (spec:AST-064 FR5).
#[test]
fn puts_the_node_where_core_reads_it() {
    for markdown in [
        "\x60@{ada}\x60 then @{ada}.\n",
        "\\@{ada} then @{ada}.\n",
        "[x](https://example.com/@{ada}) then @{ada}.\n",
        "Many @{a} @{a} \x60@{a}\x60 @{a}\n",
    ] {
        assert_eq!(
            rich_text_line(&with_extensions(markdown)),
            core_line(markdown),
            "{markdown:?}"
        );
    }
}

const MARKED: &str = "*emphasis @{inside} here* and **strong @{s}**, ~~struck @{d}~~, ***both @{b}***, [link @{l}](https://example.com).\n";

/// nodes inside marks (spec:AST-064 FR5, FR10).
#[test]
fn keep_the_formats_around_them() {
    let json = with_extensions(MARKED);
    assert_eq!(
        formats_of(&json),
        vec![
            ("@{inside}".to_string(), 2),
            ("@{s}".to_string(), 1),
            ("@{d}".to_string(), 4),
            ("@{b}".to_string(), 3)
        ]
    );
    assert_eq!(rich_text_nodes(&json), core_nodes(MARKED));
}

#[test]
fn stay_inside_their_marks_when_text_beside_them_is_edited_and_read_back_the_same() {
    let exported = edit_and_export_plugins(MARKED, " and ", " or ");
    assert_eq!(exported, MARKED.replacen(" and ", " or ", 1));
    assert_eq!(
        formats_of(&with_extensions(&exported)),
        formats_of(&with_extensions(MARKED))
    );
    assert_eq!(
        edit_and_export_plugins(MARKED, " here", " there"),
        MARKED.replacen(" here", " there", 1)
    );
}

/// a mark on a node alone (spec:AST-064 FR10).
#[test]
fn exports_when_only_the_node_changes_and_reads_back_inside_the_mark() {
    let e = import_with_plugins("Ping @{ada} about it.\n", &plugins());
    e.update_with(
        |cx: &mut Cx| {
            let first = cx.get_all_text_nodes(cx.get_root())[0];
            let node = cx.get_next_sibling(first).expect("No plugin node");
            assert!(
                is_rich_text_extension_node(cx, Some(node)),
                "No plugin node"
            );
            extension_set_format_flag(cx, node, TextFormatType::Bold, true);
        },
        UpdateOptions::discrete(),
    );
    let exported = export_editor(&e);
    assert_eq!(exported, "Ping **@{ada}** about it.\n");
    assert_eq!(
        formats_of(&with_extensions(&exported)),
        vec![("@{ada}".to_string(), 1)]
    );
}

/// a block after a paragraph line (spec:AST-064 FR5).
#[test]
fn splits_the_paragraph_around_the_block_node_as_core_reads_it() {
    let markdown = "Intro line\n:::note\nBody\n:::\nAfter line\n";
    let json = with_extensions(markdown);
    let types = |json: &str| {
        let value: Value = serde_json::from_str(json).expect("JSON");
        children(&value["root"])
            .iter()
            .map(|n| ty(n).to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        types(&json),
        vec!["paragraph", "astryx-markdown-extension", "paragraph"]
    );
    assert_eq!(to_markdown(&json), markdown);
    let edited = edit_and_export_plugins(markdown, "Intro", "Opening");
    assert_eq!(edited, "Opening line\n\n:::note\nBody\n:::\n\nAfter line\n");
    assert_eq!(
        types(&with_extensions(&edited)),
        vec!["paragraph", "astryx-markdown-extension", "paragraph"]
    );
}

/// placement cost.
#[test]
fn places_200_list_items_and_500_identical_nodes_in_a_paragraph_without_a_parse_per_node() {
    let list = format!(
        "{}\n",
        (0..200)
            .map(|i| format!("- item @{{n{i}}}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let paragraph = format!("{}\n", vec!["@{same}"; 500].join(" "));
    let started = web_time::Instant::now();
    let list_json = with_extensions(&list);
    let paragraph_json = with_extensions(&paragraph);
    let elapsed = started.elapsed();
    assert_eq!(rich_text_nodes(&list_json).len(), 200);
    assert_eq!(rich_text_nodes(&paragraph_json).len(), 500);
    assert_eq!(to_markdown(&paragraph_json), paragraph);
    // Upstream: 5 s under Node; scaled for a debug build.
    assert!(elapsed.as_secs_f64() < 120.0, "{elapsed:?}");
}

/// plugin nodes as HTML (spec:AST-064 FR7): the export half. Each node
/// copies as an element whose data-markdown-extension attribute carries its
/// facts and formats, and whose text is its source.
#[test]
fn copy_as_html_carrying_their_facts() {
    let e = import_with_plugins(
        "Hi @{ada}, *see @{grace}*.\n\n:::note\nBody **bold**\n:::\n",
        &plugins(),
    );
    let html = e.read(|cx| cx.generate_html_from_nodes(None));
    assert!(html.contains("data-markdown-extension"), "{html}");
    let facts: Vec<(String, u32)> = e.read(|cx| {
        let mut out = Vec::new();
        for node in cx.get_children(cx.get_root()) {
            let nodes = if is_rich_text_extension_node(cx, Some(node)) {
                vec![node]
            } else {
                cx.get_children(node)
            };
            for n in nodes {
                if let Some(f) = extension_facts(cx, n) {
                    out.push((f.source, extension_format(cx, n)));
                }
            }
        }
        out
    });
    assert_eq!(
        facts,
        vec![
            ("@{ada}".to_string(), 0),
            ("@{grace}".to_string(), 2),
            (":::note\nBody **bold**\n:::".to_string(), 0)
        ]
    );
}

/// The import half of the HTML round trip needs an importDOM hook for
/// custom nodes in the engine's HTML reader (reported as an engine gap).
#[test]
#[ignore = "the engine's HTML reader has no importDOM hook for custom node types yet"]
fn come_back_as_the_same_nodes_with_the_same_source_from_the_html_they_copy_as() {
    let source = import_with_plugins(
        "Hi @{ada}, *see @{grace}*.\n\n:::note\nBody **bold**\n:::\n",
        &plugins(),
    );
    let html = source.read(|cx| cx.generate_html_from_nodes(None));
    let target = editor();
    target.update_with(
        move |cx| {
            let root = cx.get_root();
            cx.clear(root);
            cx.select(root, None, None);
            let nodes = cx.generate_nodes_from_html(&html);
            cx.insert_nodes(&nodes);
        },
        UpdateOptions::discrete(),
    );
    let count = target.read(|cx| {
        cx.all_nodes()
            .filter(|n| n.custom_class().is_some())
            .count()
    });
    assert_eq!(count, 3);
}

/// The headless entry (spec:AST-064 FR3, FR12): the Markdown layer reads no
/// GPUI type, so it runs without a window.
#[test]
fn imports_no_view_module() {
    let dir = format!("{}/src/markdown", env!("CARGO_MANIFEST_DIR"));
    fn visit(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                visit(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    visit(std::path::Path::new(&dir), &mut files);
    assert!(!files.is_empty());
    for file in files {
        let text = std::fs::read_to_string(&file).expect("file");
        for forbidden in [
            "use gpui",
            "gpui::",
            "crate::surface",
            "rustryx_components",
            "rustryx_primitives",
        ] {
            assert!(
                !text.contains(forbidden),
                "{} uses {forbidden}",
                file.display()
            );
        }
    }
    // Recognition, import and export with plugins run headless.
    assert_eq!(to_markdown(&with_extensions(CORPUS[0])), CORPUS[0]);
    let _ = (notes(), asides());
}
