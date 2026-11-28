//! Markdown plugins in RichText (spec AST-064): createRichTextExtension,
//! RichTextMarkdownExtension and RichTextExtensionError; the configuration
//! check (pluginsOf); the shielding that hands each plugin node core's parser
//! recognizes to the import as a stand-in, and the restore that turns each
//! stand-in into a RichTextExtensionNode; and the transformers that export
//! plugin nodes as their exact source.
//!
//! Upstream: packages/richtext/src/markdownExtensions.ts.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use rustryx_markdown::plugins::{MarkdownPlugin, get_markdown_plugin_capabilities};
use rustryx_markdown::{ParseOptions, parse_markdown_ast};
use serde_json::Value;

use super::character_references::absent_characters;
use super::extension_node::{
    ExtensionDisplayKind, RICH_TEXT_EXTENSION_NODE_TYPE, RichTextExtensionNodeFacts,
    create_rich_text_extension_node, extension_is_inline, extension_source,
    is_rich_text_extension_node,
};
use super::js::JsRegex;
use super::lexical_markdown::{
    ElementTransformer, ExportCx, MdNode, TextMatchTransformer, Transformer,
};
use super::util::NodeKinds;
use crate::lexical::{Cx, NodeKey};

/// One Markdown plugin adopted by RichText (RichTextMarkdownExtension).
/// Opaque: create it with [create_rich_text_extension].
#[derive(Clone)]
pub struct RichTextMarkdownExtension {
    name: String,
    plugin: MarkdownPlugin,
}

impl RichTextMarkdownExtension {
    /// The adopted plugin's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The adopted plugin entry.
    pub fn plugin(&self) -> &MarkdownPlugin {
        &self.plugin
    }
}

impl fmt::Debug for RichTextMarkdownExtension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RichTextMarkdownExtension")
            .field("name", &self.name)
            .finish()
    }
}

/// Why RichText refused a plugin or a configuration (RichTextExtensionError).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RichTextExtensionError {
    /// The plugin refused, or the one a configuration claims twice.
    pub plugin: String,
    /// What RichText cannot honor: "transform", or what was claimed twice.
    pub capability: String,
    /// The transformer or second extension claiming the same thing.
    pub claimant: Option<String>,
    /// The message.
    pub message: String,
}

impl RichTextExtensionError {
    /// An error naming the plugin, the capability and the claimant.
    pub fn new(plugin: &str, capability: &str, claimant: Option<&str>) -> Self {
        let message = match claimant {
            None => format!(
                "RichText cannot adopt Markdown plugin \"{plugin}\": RichText does not run its {capability}."
            ),
            Some(claimant) => format!(
                "RichText cannot use Markdown plugin \"{plugin}\" with {claimant}: both claim its {capability}."
            ),
        };
        Self {
            plugin: plugin.to_string(),
            capability: capability.to_string(),
            claimant: claimant.map(str::to_string),
            message,
        }
    }

    /// The error's name, as upstream's Error subclass names itself.
    pub fn name(&self) -> &'static str {
        "RichTextExtensionError"
    }
}

impl fmt::Display for RichTextExtensionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RichTextExtensionError {}

/// createRichTextExtension(plugin): adopts a plugin, or refuses one that
/// declares a transform (FR1, FR4).
pub fn create_rich_text_extension(
    plugin: &MarkdownPlugin,
) -> Result<RichTextMarkdownExtension, RichTextExtensionError> {
    let capabilities = get_markdown_plugin_capabilities(plugin);
    if capabilities.transform {
        return Err(RichTextExtensionError::new(
            plugin.name(),
            "transform",
            None,
        ));
    }
    Ok(RichTextMarkdownExtension {
        name: plugin.name().to_string(),
        plugin: plugin.clone(),
    })
}

/// pluginsOf(extensions, transformers): the plugins behind extensions, once
/// the configuration is one RichText can honor: no plugin adopted twice, and
/// no transformer that imports or exports plugin nodes (FR6).
pub fn plugins_of(
    extensions: &[RichTextMarkdownExtension],
    transformers: &[Transformer],
) -> Result<Vec<MarkdownPlugin>, RichTextExtensionError> {
    let mut seen: Vec<&str> = Vec::new();
    for extension in extensions {
        if seen.contains(&extension.name.as_str()) {
            return Err(RichTextExtensionError::new(
                &extension.name,
                "syntax",
                Some(&format!("a second extension for \"{}\"", extension.name)),
            ));
        }
        seen.push(&extension.name);
    }
    if let Some(first) = extensions.first() {
        for (index, transformer) in transformers.iter().enumerate() {
            if transformer
                .dependencies()
                .is_some_and(|d| d.iter().any(|t| t == RICH_TEXT_EXTENSION_NODE_TYPE))
            {
                return Err(RichTextExtensionError::new(
                    &first.name,
                    "nodes",
                    Some(&format!(
                        "transformer {index} ({})",
                        transformer.type_name()
                    )),
                ));
            }
        }
    }
    Ok(extensions.iter().map(|e| e.plugin.clone()).collect())
}

/// A plugin node core recognized, with its plugin's protocol version.
#[derive(Clone, Debug)]
pub struct ShieldedNode {
    /// The node's facts as core read them (apiVersion included).
    pub facts: RichTextExtensionNodeFacts,
}

/// Markdown with a stand-in for each recognized node.
#[derive(Clone, Debug, Default)]
pub struct ShieldedMarkdown {
    /// The Markdown with stand-ins in place.
    pub markdown: String,
    /// What each stand-in holds the place of.
    pub stand_ins: HashMap<char, ShieldedNode>,
}

/// One extension node of core's tree, as the walk reads it.
struct Recognized {
    plugin: String,
    name: String,
    display: ExtensionDisplayKind,
    data: Value,
    source: Option<String>,
}

fn recognized_nodes(markdown: &str, plugins: &[MarkdownPlugin]) -> (Vec<Recognized>, usize) {
    let root = parse_markdown_ast(
        markdown,
        &ParseOptions {
            plugins: plugins.to_vec(),
            ..ParseOptions::default()
        },
    );
    let mut adoptable = Vec::new();
    let mut total = 0;
    fn visit(node: &Value, is_top_level: bool, adoptable: &mut Vec<Recognized>, total: &mut usize) {
        let Some(object) = node.as_object() else {
            return;
        };
        if object.get("type").and_then(Value::as_str) == Some("extension") {
            *total += 1;
            let display = if object.get("display").and_then(Value::as_str) == Some("block") {
                ExtensionDisplayKind::Block
            } else {
                ExtensionDisplayKind::Inline
            };
            let source = object.get("source").and_then(Value::as_str);
            let is_inline = object.get("display").and_then(Value::as_str) == Some("inline");
            if source.is_some() && (is_inline || is_top_level) {
                adoptable.push(Recognized {
                    plugin: object
                        .get("plugin")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    name: object
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    display,
                    data: object.get("data").cloned().unwrap_or(Value::Null),
                    source: source.map(str::to_string),
                });
            }
            return;
        }
        if let Some(Value::Array(children)) = object.get("children") {
            for child in children {
                visit(child, false, adoptable, total);
            }
        }
    }
    let json = serde_json::to_value(&root).unwrap_or(Value::Null);
    if let Some(Value::Array(children)) = json.get("children") {
        for block in children {
            visit(block, true, &mut adoptable, &mut total);
        }
    }
    (adoptable, total)
}

fn occurrences(text: &str, source: &str, from: usize) -> usize {
    let mut count = 0;
    let mut at = find_from(text, source, from);
    while let Some(i) = at {
        count += 1;
        at = find_from(text, source, next_char(text, i));
    }
    count
}

fn find_from(text: &str, needle: &str, from: usize) -> Option<usize> {
    text.get(from..)?.find(needle).map(|i| from + i)
}

fn next_char(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

/// shieldExtensionSources(markdown, plugins): the source of every plugin
/// node core recognizes replaced with a stand-in (FR5).
pub fn shield_extension_sources(markdown: &str, plugins: &[MarkdownPlugin]) -> ShieldedMarkdown {
    let mut stand_ins = HashMap::new();
    if plugins.is_empty() {
        return ShieldedMarkdown {
            markdown: markdown.to_string(),
            stand_ins,
        };
    }
    let (adoptable, total) = recognized_nodes(markdown, plugins);
    if adoptable.is_empty() {
        return ShieldedMarkdown {
            markdown: markdown.to_string(),
            stand_ins,
        };
    }
    let versions: HashMap<&str, u32> = plugins
        .iter()
        .map(|p| (p.name(), p.api_version()))
        .collect();
    let mut tokens = absent_characters(markdown);
    let mut remaining: HashMap<String, usize> = HashMap::new();
    for node in &adoptable {
        *remaining
            .entry(node.source.clone().unwrap_or_default())
            .or_default() += 1;
    }
    let mut text = markdown.to_string();
    let mut shielded = 0;
    let mut search_from = 0;
    for node in adoptable {
        let source = node.source.clone().unwrap_or_default();
        let token = tokens.next();
        let Some(token) = token.filter(|_| !source.is_empty()) else {
            break;
        };
        let first = find_from(&text, &source, search_from);
        let left = remaining.get(&source).copied().unwrap_or(0);
        let is_every = occurrences(&text, &source, search_from) == left;
        remaining.insert(
            source.clone(),
            remaining.get(&source).copied().unwrap_or(1).wrapping_sub(1),
        );
        let mut at = first;
        while let Some(i) = at {
            let mut candidate = String::with_capacity(text.len());
            candidate.push_str(&text[..i]);
            candidate.push(token);
            candidate.push_str(&text[i + source.len()..]);
            if is_every || recognized_nodes(&candidate, plugins).1 + shielded + 1 == total {
                text = candidate;
                shielded += 1;
                search_from = i + token.len_utf8();
                let api_version = versions.get(node.plugin.as_str()).copied().unwrap_or(1);
                stand_ins.insert(
                    token,
                    ShieldedNode {
                        facts: RichTextExtensionNodeFacts {
                            plugin: node.plugin.clone(),
                            api_version: api_version as f64,
                            name: node.name.clone(),
                            display: node.display,
                            data: node.data.clone(),
                            source: source.clone(),
                        },
                    },
                );
                break;
            }
            at = find_from(&text, &source, next_char(&text, i));
        }
    }
    ShieldedMarkdown {
        markdown: text,
        stand_ins,
    }
}

fn node_for(cx: &mut Cx, shielded: &ShieldedNode, format: u32) -> NodeKey {
    create_rich_text_extension_node(cx, shielded.facts.clone(), format)
}

/// $restoreExtensionSources(holder, standIns): an extension node in place of
/// every stand-in imported into holder: inline nodes where their stand-in
/// is, and a block node in place of the paragraph holding only its stand-in.
pub fn restore_extension_sources(
    cx: &mut Cx,
    holder: NodeKey,
    stand_ins: &HashMap<char, ShieldedNode>,
) {
    if stand_ins.is_empty() {
        return;
    }
    for text in cx.get_all_text_nodes(holder) {
        if cx.has_node(text) {
            restore_in_text(cx, text, holder, stand_ins);
        }
    }
}

fn restore_in_text(
    cx: &mut Cx,
    text_node: NodeKey,
    holder: NodeKey,
    stand_ins: &HashMap<char, ShieldedNode>,
) {
    let text = cx.get_text_content(text_node);
    let mut offsets: Vec<usize> = Vec::new();
    for (offset, c) in text.char_indices() {
        if stand_ins.contains_key(&c) {
            for o in [offset, offset + c.len_utf8()] {
                if !offsets.contains(&o) {
                    offsets.push(o);
                }
            }
        }
    }
    offsets.retain(|&o| o != 0 && o != text.len());
    let whole = {
        let mut chars = text.chars();
        matches!((chars.next(), chars.next()), (Some(c), None) if stand_ins.contains_key(&c))
    };
    if offsets.is_empty() && !whole {
        return;
    }
    offsets.sort_unstable();
    let pieces = if offsets.is_empty() {
        vec![text_node]
    } else {
        cx.split_text(text_node, &offsets)
    };
    for piece in pieces {
        let piece_text = cx.get_text_content(piece);
        let mut chars = piece_text.chars();
        let Some(shielded) = (match (chars.next(), chars.next()) {
            (Some(c), None) => stand_ins.get(&c),
            _ => None,
        }) else {
            continue;
        };
        if shielded.facts.display == ExtensionDisplayKind::Inline {
            let format = cx.text_get_format(piece);
            let node = node_for(cx, shielded, format);
            cx.replace(piece, node, false);
            continue;
        }
        let paragraph = cx.get_parent(piece);
        match paragraph {
            Some(p) if cx.is_paragraph_node(Some(p)) && cx.get_parent(p) == Some(holder) => {
                let block = node_for(cx, shielded, 0);
                place_block_node(cx, p, piece, block);
            }
            _ => {
                let text = cx.create_text_node(&shielded.facts.source);
                cx.replace(piece, text, false);
            }
        }
    }
}

fn place_block_node(cx: &mut Cx, paragraph: NodeKey, stand_in: NodeKey, block: NodeKey) {
    let mut after = cx.get_next_siblings(stand_in);
    let before = cx.get_previous_siblings(stand_in);
    if let Some(&last) = before.last()
        && cx.is_line_break_node(Some(last))
    {
        cx.remove(last);
    }
    if let Some(&first) = after.first()
        && cx.is_line_break_node(Some(first))
    {
        cx.remove(first);
        after.remove(0);
    }
    cx.remove(stand_in);
    if !after.is_empty() {
        let rest = cx.create_paragraph_node();
        cx.append(rest, &after);
        cx.insert_after(paragraph, rest);
    }
    cx.insert_after(paragraph, block);
    if cx.get_children_size(paragraph) == 0 {
        cx.remove(paragraph);
    }
}

/// Whether n is a RichTextExtensionNode as the exporter reads it (a text
/// view of one is a text node, not the node).
pub fn is_extension_md(ecx: &ExportCx<'_>, n: MdNode) -> bool {
    ecx.is_decorator(n) && is_rich_text_extension_node(ecx.cx(), Some(ecx.key(n)))
}

thread_local! {
    static EXTENSION_EXPORT_TRANSFORMERS: Vec<Transformer> = vec![
        Transformer::from(ElementTransformer {
            dependencies: vec![RICH_TEXT_EXTENSION_NODE_TYPE.to_string()],
            export: Some(Rc::new(|ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String| {
                (is_extension_md(ecx, node) && !extension_is_inline(ecx.cx(), ecx.key(node)))
                    .then(|| extension_source(ecx.cx(), ecx.key(node)))
            })),
            reg_exp: JsRegex::new("(?!)"),
            replace: Rc::new(|_, _, _, _, _| false),
            trigger_on_enter: false,
        }),
        Transformer::from(TextMatchTransformer {
            dependencies: vec![RICH_TEXT_EXTENSION_NODE_TYPE.to_string()],
            export: Some(Rc::new(
                |ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String, _: &dyn Fn(MdNode, &str) -> String| {
                    (is_extension_md(ecx, node) && extension_is_inline(ecx.cx(), ecx.key(node)))
                        .then(|| extension_source(ecx.cx(), ecx.key(node)))
                },
            )),
            import_reg_exp: Some(JsRegex::new("(?!)")),
            reg_exp: JsRegex::new("(?!)"),
            replace: Some(Rc::new(|_, _, _| None)),
            get_end_index: None,
            trigger: None,
        }),
    ];
}

/// EXTENSION_EXPORT_TRANSFORMERS: export every plugin node as its exact
/// source (FR10), always part of RichText's export.
pub fn extension_export_transformers() -> Vec<Transformer> {
    EXTENSION_EXPORT_TRANSFORMERS.with(Vec::clone)
}

/// withExtensionExport(transformers): the plugin node export first.
pub fn with_extension_export(transformers: &[Transformer]) -> Vec<Transformer> {
    let mut combined = extension_export_transformers();
    combined.extend(transformers.iter().cloned());
    combined
}

/// extensionTextView(node, placeholder): a text view of an inline plugin
/// node holding placeholder, with the node's formats.
pub fn extension_text_view(ecx: &ExportCx<'_>, node: NodeKey, placeholder: &str) -> MdNode {
    ecx.text_of(node, placeholder.to_string())
}
