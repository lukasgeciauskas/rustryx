//! Upstream: internal/MarkdownExtensionsPlugin.test.tsx, its parts that do not
//! draw: each stored node derived again from its source (spec AST-064 FR11),
//! getMarkdown() keeping every source, and the configuration refusal. The
//! rendering cases (core's renderer, fallbacks, marks drawn around nodes)
//! belong to the surface's tests.

use super::plugins::{extensions, mentions, notes, plugins};
use super::support::*;
use rustryx_richtext::lexical::TextFormatType;
use rustryx_richtext::markdown::extension_node::facts_from;
use rustryx_richtext::markdown::extensions::{create_rich_text_extension, plugins_of};
use rustryx_richtext::markdown::extensions_plugin::{derive_extension_node, marks_of};
use rustryx_richtext::markdown::serializers::{
    MarkdownSerializerOptions, markdown_to_editor_state_json,
};
use rustryx_richtext::markdown::table::default_transformers;
use serde_json::{Value, json};

const SOURCE: &str = "Hi @{ada} and @{broken}.\n\n:::note\nRemember this\n:::\n";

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

fn first_extension(json: &Value) -> serde_json::Map<String, Value> {
    fn find(node: &Value) -> Option<Value> {
        if ty(node) == "astryx-markdown-extension" {
            return Some(node.clone());
        }
        children(node).iter().find_map(find)
    }
    find(&json["root"])
        .expect("an extension node")
        .as_object()
        .cloned()
        .expect("an object")
}

/// Markdown plugin nodes in RichText (spec:AST-064 FR8, FR11).
#[test]
fn derives_each_node_again_from_its_source_and_never_draws_stored_data() {
    let mut stored: Value = serde_json::from_str(&with_extensions("Hi @{ada}.\n")).expect("JSON");
    let mut node = first_extension(&stored);
    node.insert("data".into(), json!({"label": "stale"}));
    let derived = derive_extension_node(&facts_from(&node), &plugins()).expect("derived");
    assert_eq!(derived.data, json!({"label": "ada"}));
    node.insert("data".into(), json!({"label": "ada"}));
    node.insert("apiVersion".into(), json!(2));
    assert!(derive_extension_node(&facts_from(&node), &plugins()).is_none());
    // Changed syntax that no longer matches, and a missing plugin.
    node.insert("apiVersion".into(), json!(1));
    node.insert("source".into(), json!("@{ada"));
    assert!(derive_extension_node(&facts_from(&node), &plugins()).is_none());
    node.insert("source".into(), json!("@{ada}"));
    assert!(derive_extension_node(&facts_from(&node), &[notes()]).is_none());
    stored["root"] = Value::Null;
}

#[test]
fn shows_the_source_of_a_node_whose_plugin_the_surface_was_not_given() {
    let stored: Value = serde_json::from_str(&with_extensions(SOURCE)).expect("JSON");
    let node = first_extension(&stored);
    assert!(derive_extension_node(&facts_from(&node), &[notes()]).is_none());
}

#[test]
fn draws_a_node_inside_the_marks_around_it() {
    assert_eq!(
        marks_of(TextFormatType::Italic.bit()),
        vec![(TextFormatType::Italic, "em")]
    );
    assert_eq!(
        marks_of(
            TextFormatType::Bold.bit()
                | TextFormatType::Strikethrough.bit()
                | TextFormatType::Italic.bit()
        ),
        vec![
            (TextFormatType::Strikethrough, "del"),
            (TextFormatType::Italic, "em"),
            (TextFormatType::Bold, "strong")
        ]
    );
}

#[test]
fn keeps_every_node_source_in_get_markdown() {
    let e = editor();
    let state = e
        .parse_editor_state_str(&with_extensions(SOURCE))
        .expect("state");
    e.set_editor_state(state, None);
    assert_eq!(export_editor(&e), SOURCE);
}

#[test]
fn refuses_a_configuration_that_adopts_one_plugin_twice() {
    let twice = vec![
        create_rich_text_extension(&mentions()).unwrap(),
        create_rich_text_extension(&mentions()).unwrap(),
    ];
    assert!(plugins_of(&twice, &default_transformers()).is_err());
}
