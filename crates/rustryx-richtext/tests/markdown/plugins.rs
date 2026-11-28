//! The three Markdown plugins of upstream's markdownExtensions.test.ts
//! (mentions, notes, asides), written against rustryx-markdown's plugin
//! protocol as the generator writes them against core's.

#![allow(dead_code)]

use rustryx_markdown::ast::{ExtensionDisplay, ExtensionNode};
use rustryx_markdown::plugins::{
    ExtensionRenderer, MarkdownPlugin, PluginDefinition, SyntaxCapability, SyntaxContribution,
    TokenizeResult, create_markdown_plugin,
};
use rustryx_richtext::markdown::extensions::{
    RichTextMarkdownExtension, create_rich_text_extension,
};
use serde_json::json;

fn node(
    plugin: &str,
    name: &str,
    display: ExtensionDisplay,
    data: serde_json::Value,
) -> ExtensionNode {
    ExtensionNode {
        plugin: plugin.into(),
        name: name.into(),
        data,
        display,
        source: None,
        position: None,
    }
}

/// @{label}: an inline mention.
pub fn mentions() -> MarkdownPlugin {
    create_markdown_plugin(PluginDefinition {
        parse_key: Some("v1".into()),
        syntax: Some(SyntaxCapability {
            inline: vec![SyntaxContribution::new(["@{"], 80, |input| {
                let close = input.source[input.offset + 2..]
                    .find('}')
                    .map(|i| input.offset + 2 + i);
                match close {
                    Some(close) if close < input.end => Ok(TokenizeResult::Match {
                        end: close + 1,
                        node: node(
                            "mentions",
                            "mention",
                            ExtensionDisplay::Inline,
                            json!({"label": &input.source[input.offset + 2..close]}),
                        ),
                    }),
                    _ => Ok(TokenizeResult::NoMatch),
                }
            })],
            block: vec![],
        }),
        renderers: [(
            "mention".to_string(),
            ExtensionRenderer::new(|n| Ok(format!("@{}", n.data["label"].as_str().unwrap_or("")))),
        )]
        .into(),
        ..PluginDefinition::new("mentions")
    })
    .expect("mentions")
}

/// :::note ... ::: as a block.
pub fn notes() -> MarkdownPlugin {
    create_markdown_plugin(PluginDefinition {
        parse_key: Some("v1".into()),
        syntax: Some(SyntaxCapability {
            inline: vec![],
            block: vec![SyntaxContribution::new([":::note"], 500, |input| {
                let close = input.source[input.offset..]
                    .find("\n:::")
                    .map(|i| input.offset + i);
                match close {
                    Some(close) if close + 4 <= input.end => {
                        let body_start = (input.offset + 8).min(close);
                        Ok(TokenizeResult::Match {
                            end: close + 4,
                            node: node(
                                "notes",
                                "note",
                                ExtensionDisplay::Block,
                                json!({"body": input.source.get(body_start..close).unwrap_or("")}),
                            ),
                        })
                    }
                    _ => Ok(TokenizeResult::NoMatch),
                }
            })],
        }),
        renderers: [(
            "note".to_string(),
            ExtensionRenderer::new(|n| Ok(n.data["body"].as_str().unwrap_or("").to_string())),
        )]
        .into(),
        ..PluginDefinition::new("notes")
    })
    .expect("notes")
}

/// {{text}}: inline source that holds base Markdown.
pub fn asides() -> MarkdownPlugin {
    create_markdown_plugin(PluginDefinition {
        parse_key: Some("v1".into()),
        syntax: Some(SyntaxCapability {
            inline: vec![SyntaxContribution::new(["{{"], 200, |input| {
                let close = input.source[input.offset + 2..]
                    .find("}}")
                    .map(|i| input.offset + 2 + i);
                match close {
                    Some(close) if close + 2 <= input.end => Ok(TokenizeResult::Match {
                        end: close + 2,
                        node: node(
                            "asides",
                            "aside",
                            ExtensionDisplay::Inline,
                            json!({"text": &input.source[input.offset + 2..close]}),
                        ),
                    }),
                    _ => Ok(TokenizeResult::NoMatch),
                }
            })],
            block: vec![],
        }),
        renderers: [(
            "aside".to_string(),
            ExtensionRenderer::new(|n| Ok(n.data["text"].as_str().unwrap_or("").to_string())),
        )]
        .into(),
        ..PluginDefinition::new("asides")
    })
    .expect("asides")
}

/// The three plugins.
pub fn plugins() -> Vec<MarkdownPlugin> {
    vec![mentions(), notes(), asides()]
}

/// The three plugins, adopted.
pub fn extensions() -> Vec<RichTextMarkdownExtension> {
    plugins()
        .iter()
        .map(|p| create_rich_text_extension(p).expect("adoptable"))
        .collect()
}
