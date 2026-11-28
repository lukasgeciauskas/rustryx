//! Helpers the ported upstream tests share: the serializers with default
//! options, headless editors, and readers of stored state JSON and of core
//! Markdown's tree (upstream's parseMarkdownAst / parseInlineAst).

#![allow(dead_code)]

use rustryx_markdown::{ParseOptions, parse_inline_ast, parse_markdown_ast};
use rustryx_richtext::lexical::{Cx, Editor, EditorConfig, UpdateOptions};
use rustryx_richtext::markdown::lexical_markdown::Transformer;
use rustryx_richtext::markdown::serializers::{
    MarkdownSerializerOptions, editor_state_json_to_markdown, markdown_to_editor_state_json,
    rich_text_default_nodes,
};
use rustryx_richtext::markdown::source::{
    export_markdown_keeping_source, import_markdown_keeping_source,
};
use rustryx_richtext::markdown::table::default_transformers;
use serde_json::Value;

/// markdownToEditorStateJSON(markdown).
pub fn to_state(markdown: &str) -> String {
    markdown_to_editor_state_json(markdown, &MarkdownSerializerOptions::default()).expect("import")
}

/// markdownToEditorStateJSON(markdown, {transformers}).
pub fn to_state_with(markdown: &str, transformers: &[Transformer]) -> String {
    markdown_to_editor_state_json(
        markdown,
        &MarkdownSerializerOptions {
            transformers: Some(transformers.to_vec()),
            ..MarkdownSerializerOptions::default()
        },
    )
    .expect("import")
}

/// editorStateJSONToMarkdown(json).
pub fn to_markdown(json: &str) -> String {
    editor_state_json_to_markdown(json, &MarkdownSerializerOptions::default()).expect("export")
}

/// The stored state as JSON.
pub fn state_json(markdown: &str) -> Value {
    serde_json::from_str(&to_state(markdown)).expect("JSON")
}

/// The stored root's children.
pub fn root_children(markdown: &str) -> Vec<Value> {
    state_json(markdown)["root"]["children"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// A no-op round trip.
pub fn round_trip(markdown: &str) -> String {
    to_markdown(&to_state(markdown))
}

/// A no-op round trip with transformers.
pub fn round_trip_with(markdown: &str, transformers: &[Transformer]) -> String {
    editor_state_json_to_markdown(
        &to_state_with(markdown, transformers),
        &MarkdownSerializerOptions {
            transformers: Some(transformers.to_vec()),
            ..MarkdownSerializerOptions::default()
        },
    )
    .expect("export")
}

/// A headless editor with RichText's nodes.
pub fn editor() -> Editor {
    Editor::new(EditorConfig {
        namespace: "rustryx-markdown-tests".into(),
        nodes: rich_text_default_nodes(),
        ..EditorConfig::default()
    })
}

/// Imports markdown, applies edit in one discrete update, and exports.
pub fn edit_and_export(markdown: &str, edit: impl FnOnce(&mut Cx) + 'static) -> String {
    let e = editor();
    let state = e
        .parse_editor_state_str(&to_state(markdown))
        .expect("state");
    e.set_editor_state(state, None);
    e.update_with(edit, UpdateOptions::discrete());
    to_markdown(&e.get_editor_state().to_json_string())
}

/// Builds a tree in a fresh editor and exports it with
/// $exportMarkdownKeepingSource(DEFAULT_TRANSFORMERS).
pub fn export_built(build: impl FnOnce(&mut Cx) + 'static) -> String {
    let e = editor();
    e.update_with(build, UpdateOptions::discrete());
    e.read(|cx| export_markdown_keeping_source(cx, &default_transformers()))
}

/// importMarkdownKeepingSource into a fresh editor with plugins.
pub fn import_with_plugins(
    markdown: &str,
    plugins: &[rustryx_markdown::plugins::MarkdownPlugin],
) -> Editor {
    let e = editor();
    import_markdown_keeping_source(&e, markdown, &default_transformers(), plugins);
    e
}

/// $exportMarkdownKeepingSource(DEFAULT_TRANSFORMERS) of an editor.
pub fn export_editor(e: &Editor) -> String {
    e.read(|cx| export_markdown_keeping_source(cx, &default_transformers()))
}

/// Core Markdown's tree (parseMarkdownAst) as JSON.
pub fn core_root(markdown: &str) -> Value {
    serde_json::to_value(parse_markdown_ast(markdown, &ParseOptions::default())).expect("AST JSON")
}

/// Core Markdown's top-level blocks.
pub fn core_blocks(markdown: &str) -> Vec<Value> {
    core_root(markdown)["children"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Core Markdown's inline nodes (parseInlineAst) as JSON.
pub fn core_inline(markdown: &str) -> Vec<Value> {
    serde_json::to_value(parse_inline_ast(markdown, &ParseOptions::default()))
        .expect("AST JSON")
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// A node's type.
pub fn ty(node: &Value) -> &str {
    node["type"].as_str().unwrap_or("")
}

/// A node's children.
pub fn children(node: &Value) -> Vec<Value> {
    node["children"].as_array().cloned().unwrap_or_default()
}

/// Every URL of the links under nodes, in order.
pub fn urls_in(nodes: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for node in nodes {
        if ty(node) == "link" {
            out.push(node["url"].as_str().unwrap_or("").to_string());
        }
        out.extend(urls_in(&children(node)));
    }
    out
}

/// A stored or core node's text (text, value, or its children's).
pub fn text_of(node: &Value) -> String {
    if let Some(t) = node["text"].as_str() {
        return t.to_string();
    }
    if let Some(v) = node["value"].as_str() {
        return v.to_string();
    }
    children(node).iter().map(text_of).collect()
}

/// A stored node's text with line breaks as line endings.
pub fn text_with_breaks(node: &Value) -> String {
    if ty(node) == "linebreak" {
        return "\n".into();
    }
    if let Some(t) = node["text"].as_str() {
        return t.to_string();
    }
    children(node).iter().map(text_with_breaks).collect()
}

/// Core Markdown's released inline shape (parseInline) as JSON.
pub fn core_legacy_inline(markdown: &str) -> Vec<Value> {
    serde_json::to_value(rustryx_markdown::parse_inline(
        markdown,
        &ParseOptions::default(),
    ))
    .expect("JSON")
    .as_array()
    .cloned()
    .unwrap_or_default()
}

/// Core Markdown's released block shape (parseMarkdown) as JSON.
pub fn core_legacy_blocks(markdown: &str) -> Vec<Value> {
    serde_json::to_value(rustryx_markdown::parse_markdown(
        markdown,
        &ParseOptions::default(),
    ))
    .expect("JSON")
    .as_array()
    .cloned()
    .unwrap_or_default()
}

/// Every link in stored state: its URL and title.
pub fn rich_links(markdown: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    fn visit(node: &Value, out: &mut Vec<(String, Option<String>)>) {
        if ty(node) == "link" {
            out.push((
                node["url"].as_str().unwrap_or("").to_string(),
                node["title"].as_str().map(str::to_string),
            ));
        }
        for c in children(node) {
            visit(&c, out);
        }
    }
    visit(&state_json(markdown)["root"], &mut out);
    out
}

/// The URLs of the links core reads inline.
pub fn core_urls(markdown: &str) -> Vec<String> {
    urls_in(&core_inline(markdown))
}

/// Exports a paragraph holding one link to url (with title), made in the
/// editor.
pub fn export_link(url: &str, title: Option<&str>, text: &str) -> String {
    let url = url.to_string();
    let title = title.map(str::to_string);
    let text = text.to_string();
    export_built(move |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        let link = cx.create_link_node(
            &url,
            rustryx_richtext::lexical::LinkAttributes {
                title,
                ..Default::default()
            },
        );
        let t = cx.create_text_node(&text);
        cx.append(link, &[t]);
        cx.append(p, &[link]);
        cx.append(root, &[p]);
    })
}

/// A JavaScript-style linear congruential generator (state * 1103515245 +
/// 12345) mod 2^31, as upstream's tests seed them.
pub struct Lcg(pub u64);

impl Lcg {
    /// The next number in [0, 1).
    pub fn next(&mut self) -> f64 {
        self.0 = (self.0 * 1103515245 + 12345) % 2147483648;
        self.0 as f64 / 2147483648.0
    }

    /// One of items.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() * items.len() as f64).floor() as usize]
    }
}

/// Imports markdown with importMarkdownKeepingSource (DEFAULT_TRANSFORMERS,
/// no plugins), applies edit, and exports with $exportMarkdownKeepingSource.
pub fn import_edit_export(markdown: &str, edit: impl FnOnce(&mut Cx) + 'static) -> String {
    let e = import_with_plugins(markdown, &[]);
    e.update_with(edit, UpdateOptions::discrete());
    export_editor(&e)
}

/// Appends text to the last text node under the root.
pub fn append_to_last_text(cx: &mut Cx, text: &str) {
    let last = *cx
        .get_all_text_nodes(cx.get_root())
        .last()
        .expect("a text node");
    let next = format!("{}{text}", cx.get_text_content(last));
    cx.set_text_content(last, &next);
}

/// Whether text holds a private-use character (a stand-in left behind).
pub fn has_private_use(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c as u32, 0xE000..=0xF8FF | 0xF0000..=0x10FFFD))
}

/// An editor with registerMarkdownShortcuts(DEFAULT_TRANSFORMERS) and an
/// empty, selected paragraph.
pub fn shortcut_editor() -> Editor {
    let e = editor();
    let unregister = rustryx_richtext::markdown::lexical_markdown::register_markdown_shortcuts(
        &e,
        &default_transformers(),
    );
    std::mem::forget(unregister);
    e.update_with(
        |cx| {
            let root = cx.get_root();
            cx.clear(root);
            let p = cx.create_paragraph_node();
            cx.append(root, &[p]);
            cx.select(p, None, None);
        },
        UpdateOptions::discrete(),
    );
    e
}

/// Types text one character per discrete update, as upstream's tests do.
pub fn type_text(e: &Editor, text: &str) {
    for c in text.chars() {
        let s = c.to_string();
        e.update_with(
            move |cx| {
                if cx.range_selection().is_some() {
                    cx.selection_insert_text(&s);
                }
            },
            UpdateOptions::discrete(),
        );
    }
}

/// The first block's type and text, after any queued update has run.
pub fn first_block(e: &Editor) -> String {
    e.update_with(|_| {}, UpdateOptions::discrete());
    e.read(|cx| {
        let first = cx.get_first_child(cx.get_root());
        match first {
            Some(f) => format!("{}:{}", cx.node(f).type_name(), cx.get_text_content(f)),
            None => "undefined:undefined".to_string(),
        }
    })
}

/// A stored node's text, without line breaks (text, or its children's).
pub fn plain_text(node: &Value) -> String {
    if let Some(t) = node["text"].as_str() {
        return t.to_string();
    }
    children(node).iter().map(plain_text).collect()
}
