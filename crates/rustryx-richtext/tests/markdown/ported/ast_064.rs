//! Spec AST-064's verification cases beyond upstream's tests: the
//! capability matrix (FR4), a failed match (FR5), an unrelated custom
//! transformer (FR6) and a node moved (FR10). FR11 is in
//! markdown_extensions_plugin.

use super::plugins::{extensions, mentions};
use super::support::*;
use rustryx_markdown::ast::{ExtensionDisplay, ExtensionNode};
use rustryx_markdown::plugins::{
    ExtensionRenderer, MarkdownPlugin, PluginDefinition, SyntaxCapability, SyntaxContribution,
    TokenizeResult, Transform, create_markdown_plugin, get_markdown_plugin_capabilities,
};
use rustryx_richtext::lexical::{Cx, UpdateOptions};
use rustryx_richtext::markdown::extensions::create_rich_text_extension;
use rustryx_richtext::markdown::lexical_markdown::bold_star;
use rustryx_richtext::markdown::serializers::{
    MarkdownSerializerOptions, markdown_to_editor_state_json,
};
use rustryx_richtext::markdown::table::default_transformers;
use serde_json::json;

fn mention_like(
    name: &str,
    node_name: &'static str,
    fail: bool,
    transform: bool,
) -> MarkdownPlugin {
    create_markdown_plugin(PluginDefinition {
        parse_key: Some("v1".into()),
        syntax: Some(SyntaxCapability {
            inline: vec![SyntaxContribution::new(["@{"], 80, move |input| {
                if fail {
                    return Err("tokenizer failed".into());
                }
                let close = input.source[input.offset + 2..]
                    .find('}')
                    .map(|i| input.offset + 2 + i);
                match close {
                    Some(close) if close < input.end => Ok(TokenizeResult::Match {
                        end: close + 1,
                        node: ExtensionNode {
                            plugin: "x".into(),
                            name: node_name.into(),
                            data: json!({}),
                            display: ExtensionDisplay::Inline,
                            source: None,
                            position: None,
                        },
                    }),
                    _ => Ok(TokenizeResult::NoMatch),
                }
            })],
            block: vec![],
        }),
        transform: transform.then(|| Transform::new(|_, _| Ok(None))),
        renderers: [(
            "mention".to_string(),
            ExtensionRenderer::new(|_| Ok(String::new())),
        )]
        .into(),
        ..PluginDefinition::new(name)
    })
    .expect("a plugin")
}

fn nodes_in(json: &str) -> usize {
    json.matches("\"type\":\"astryx-markdown-extension\"")
        .count()
}

/// FR4: the capability report reads syntax and transform, and nothing else.
#[test]
fn reports_syntax_and_transform_capabilities() {
    let syntax = get_markdown_plugin_capabilities(&mentions());
    assert!(syntax.syntax && !syntax.transform);
    let both = get_markdown_plugin_capabilities(&mention_like("x", "mention", false, true));
    assert!(both.syntax && both.transform);
}

/// FR4: a plugin with a transform, with or without syntax, is refused,
/// naming the plugin and the capability.
#[test]
fn refuses_a_transform_with_or_without_syntax() {
    let only = create_markdown_plugin(PluginDefinition {
        transform: Some(Transform::new(|_, _| Ok(None))),
        ..PluginDefinition::new("only-transform")
    })
    .expect("a plugin");
    for plugin in [only, mention_like("x", "mention", false, true)] {
        let error = create_rich_text_extension(&plugin).expect_err("refused");
        assert_eq!(error.plugin, plugin.name());
        assert_eq!(error.capability, "transform");
        assert!(error.message.contains(plugin.name()));
    }
}

/// FR4: a match whose node name has no renderer never becomes a node; its
/// source stays text and exports as written.
#[test]
fn keeps_a_rendererless_match_as_text() {
    let plugin = mention_like("x", "unrendered", false, false);
    let extension = create_rich_text_extension(&plugin).expect("adopted");
    let markdown = "Hi @{ada} there\n";
    let json = markdown_to_editor_state_json(
        markdown,
        &MarkdownSerializerOptions {
            extensions: vec![extension],
            ..Default::default()
        },
    )
    .expect("import");
    assert_eq!(nodes_in(&json), 0);
    assert_eq!(to_markdown(&json), markdown);
}

/// FR4/FR5: a refused plugin's syntax, or a match that fails, stays text.
#[test]
fn keeps_a_refused_or_failed_plugins_syntax_as_text() {
    let markdown = "Hi @{ada} there\n";
    let json = to_state(markdown);
    assert_eq!(nodes_in(&json), 0);
    assert_eq!(to_markdown(&json), markdown);
    let failing =
        create_rich_text_extension(&mention_like("x", "mention", true, false)).expect("adopted");
    let json = markdown_to_editor_state_json(
        markdown,
        &MarkdownSerializerOptions {
            extensions: vec![failing],
            ..Default::default()
        },
    )
    .expect("import");
    assert_eq!(nodes_in(&json), 0);
    assert_eq!(to_markdown(&json), markdown);
}

/// FR6: an unrelated custom transformer works beside the extensions.
#[test]
fn opens_with_an_unrelated_custom_transformer() {
    let mut transformers = vec![bold_star()];
    transformers.extend(default_transformers());
    let markdown = "**Hi** @{ada}\n";
    let json = markdown_to_editor_state_json(
        markdown,
        &MarkdownSerializerOptions {
            extensions: extensions(),
            transformers: Some(transformers),
            ..Default::default()
        },
    )
    .expect("import");
    assert_eq!(nodes_in(&json), 1);
    assert_eq!(to_markdown(&json), markdown);
}

/// FR10: a node moved with its block moves its bytes.
#[test]
fn moves_a_nodes_bytes_with_its_block() {
    let markdown = "Hi @{ada} there\n\nSecond\n";
    let json = markdown_to_editor_state_json(
        markdown,
        &MarkdownSerializerOptions {
            extensions: extensions(),
            ..Default::default()
        },
    )
    .expect("import");
    let e = editor();
    let state = e.parse_editor_state_str(&json).expect("state");
    e.set_editor_state(state, None);
    e.update_with(
        |cx: &mut Cx| {
            let first = cx.get_children(cx.get_root())[0];
            let root = cx.get_root();
            cx.append(root, &[first]);
        },
        UpdateOptions::discrete(),
    );
    assert_eq!(export_editor(&e), "Second\n\nHi @{ada} there\n");
}
