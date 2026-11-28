//! The source-preserving Markdown import and export (spec AST-062): an
//! untouched top-level block exports exactly as authored, and an edit
//! regenerates only the blocks it changed.
//!
//! Import splits the source into chunks (runs of non-blank lines; a fenced
//! code block is one chunk even across blank lines; a thematic break a chunk
//! of its own) and imports each on its own. Once node transforms settle the
//! tree, the top-level nodes from one or more consecutive chunks form a
//! group, whose first node records the exact bytes it came from and a hash
//! of its canonical Markdown. Facts about the whole document (byte order
//! mark, the bytes before the first block and after the last, the line
//! ending) live on the root.
//!
//! Export reads the tree without changing it: each group's canonical
//! Markdown is regenerated, and when its hash still matches the recorded one
//! the recorded bytes are written instead.
//!
//! Upstream: packages/richtext/src/markdownSource.ts.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

use rustryx_markdown::plugins::MarkdownPlugin;
use serde_json::{Map, Value};

use super::character_references::{
    absent_characters, is_image_source, protect_backslash_escapes, protect_character_references,
    protect_code_spans, protect_images, protect_link_destination_parentheses,
    protect_refused_links, restore_character_references, restore_code_spans, restore_images,
    unwrap_refused_links,
};
use super::extension_node::{extension_is_inline, extension_source, is_rich_text_extension_node};
use super::extensions::{
    extension_text_view, restore_extension_sources, shield_extension_sources, with_extension_export,
};
use super::hard_line_break::is_marked_hard_line_break;
use super::js::{self, js_regex};
use super::lexical_markdown::{ExportCx, MdNode, Transformer, convert_from_markdown_string};
use super::list_indentation::normalize_list_indentation;
use super::space_runs::convert_to_markdown_keeping_time_linear;
use super::util::NodeKinds;
use crate::lexical::{
    Cx, Editor, NodeKey, NodeVersion, StateConfig, TextFormatType, UpdateOptions,
};

/// The whitespace and content one chunk of Markdown source was split into.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct MarkdownChunk {
    /// Blank lines before the chunk; only the first chunk has any.
    pub leading: String,
    /// The chunk's lines, without the line ending that ends the last one.
    pub content: String,
    /// Everything after the content up to the next chunk, or to the end.
    pub trailing: String,
}

/// What a group of top-level nodes was imported from (the "astryxMd"
/// state).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GroupRecord {
    /// The import and chunk this group came from.
    pub group: String,
    /// The rest is recorded on the group's first node only: its node count.
    pub size: Option<f64>,
    /// The bytes it came from.
    pub content: Option<String>,
    /// The bytes between this group and the next one.
    pub trailing: Option<String>,
    /// A hash of the group's canonical Markdown at import.
    pub canonical_hash: Option<String>,
    /// The line ending the group's source uses.
    pub line_ending: Option<String>,
    /// The group right after this one, when no blank line separates them.
    pub next: Option<String>,
}

fn parse_group_record(value: Option<&Value>) -> Option<GroupRecord> {
    let object = value?.as_object()?;
    let group = object.get("g")?.as_str()?.to_string();
    let Some(content) = object.get("s").and_then(Value::as_str) else {
        return Some(GroupRecord {
            group,
            ..GroupRecord::default()
        });
    };
    let string = |k: &str, default: &str| {
        object
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_string()
    };
    Some(GroupRecord {
        group,
        size: Some(object.get("n").and_then(Value::as_f64).unwrap_or(1.0)),
        content: Some(content.to_string()),
        trailing: Some(string("t", "\n\n")),
        canonical_hash: Some(string("h", "")),
        line_ending: Some(string("e", "\n")),
        next: object.get("x").and_then(Value::as_str).map(str::to_string),
    })
}

fn unparse_group_record(record: &Option<GroupRecord>) -> Value {
    let Some(record) = record else {
        return Value::Null;
    };
    let mut out = Map::new();
    out.insert("g".into(), Value::String(record.group.clone()));
    if let Some(content) = &record.content {
        out.insert("s".into(), Value::String(content.clone()));
        if record.size != Some(1.0) {
            out.insert(
                "n".into(),
                record
                    .size
                    .map_or(Value::Null, crate::lexical::json::number),
            );
        }
        if record.trailing.as_deref() != Some("\n\n") {
            out.insert(
                "t".into(),
                record.trailing.clone().map_or(Value::Null, Value::String),
            );
        }
        out.insert(
            "h".into(),
            record
                .canonical_hash
                .clone()
                .map_or(Value::Null, Value::String),
        );
        if let Some(next) = &record.next {
            out.insert("x".into(), Value::String(next.clone()));
        }
        if record.line_ending.as_deref() != Some("\n") {
            out.insert(
                "e".into(),
                record
                    .line_ending
                    .clone()
                    .map_or(Value::Null, Value::String),
            );
        }
    }
    Value::Object(out)
}

fn is_document_record(value: &Value) -> bool {
    value.get("importId").is_some_and(Value::is_string)
}

struct SourceStates {
    group: Rc<StateConfig<Option<GroupRecord>>>,
    document: Rc<StateConfig<Value>>,
}

thread_local! {
    static STATES: SourceStates = SourceStates {
        group: StateConfig::new("astryxMd", parse_group_record, unparse_group_record),
        document: StateConfig::new(
            "astryxMdDocument",
            |v| match v {
                Some(v) if is_document_record(v) => v.clone(),
                _ => Value::Null,
            },
            Value::clone,
        ),
    };
}

/// groupState ('astryxMd').
pub fn group_state() -> Rc<StateConfig<Option<GroupRecord>>> {
    STATES.with(|s| s.group.clone())
}

/// documentState ('astryxMdDocument'): the importId, byteOrderMark,
/// leading, trailing and lineEnding of the imported document, as an object.
pub fn document_state() -> Rc<StateConfig<Value>> {
    STATES.with(|s| s.document.clone())
}

js_regex!(BLANK_LINE, r"^[ \t]*\r?$");
js_regex!(FENCE_OPEN, r"^ {0,3}(\x60{3,}|~{3,})");
js_regex!(
    THEMATIC_BREAK_LINE,
    r"^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*\r?$"
);
js_regex!(SETEXT_DASHES, r"^ {0,3}-+[ \t]*\r?$");
js_regex!(
    BLOCK_START,
    r"^ {0,3}(?:[-*+][ \t]|\d{1,9}[.)][ \t]|>|#{1,6}(?:[ \t]|\r?$)|\|)"
);
js_regex!(ENDS_WITH_BLANK_LINE, r"\n[ \t]*\r?\n[ \t\r]*$");

fn line_breaks(text: &str) -> usize {
    text.matches('\n').count()
}

/// sameLines: the chunks of markdown covering the same lines as like.
fn same_lines(markdown: &str, like: &[MarkdownChunk]) -> Vec<MarkdownChunk> {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut line = 0;
    like.iter()
        .map(|chunk| {
            line += line_breaks(&chunk.leading);
            let count = line_breaks(&chunk.content) + 1;
            let end = (line + count).min(lines.len());
            let content = lines
                .get(line.min(lines.len())..end)
                .unwrap_or(&[])
                .join("\n");
            line += count - 1 + line_breaks(&chunk.trailing);
            MarkdownChunk {
                content,
                ..chunk.clone()
            }
        })
        .collect()
}

/// splitMarkdownChunks: runs of non-blank lines, a fenced code block kept
/// whole, a thematic break a chunk of its own. Joining every chunk's
/// leading, content and trailing gives back the input.
pub fn split_markdown_chunks(markdown: &str) -> Vec<MarkdownChunk> {
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut chunks: Vec<MarkdownChunk> = Vec::new();
    let mut leading = String::new();
    let mut index = 0;
    while index < lines.len() && BLANK_LINE.test(lines[index]) {
        if index == lines.len() - 1 {
            return Vec::new();
        }
        leading.push_str(lines[index]);
        leading.push('\n');
        index += 1;
    }
    while index < lines.len() {
        let start = index;
        let mut fence: Option<String> = None;
        let mut is_paragraph = true;
        while index < lines.len() {
            let line = lines[index];
            if let Some(f) = &fence {
                index += 1;
                let close = js::cached(&format!(r"^ {{0,3}}{}{{{},}}[ \t]*\r?$", &f[..1], f.len()));
                if close.test(line) {
                    fence = None;
                }
                continue;
            }
            if BLANK_LINE.test(line) {
                break;
            }
            let is_rule = THEMATIC_BREAK_LINE.test(line)
                && !(is_paragraph && index > start && SETEXT_DASHES.test(line));
            if is_rule && index > start {
                break;
            }
            let open = FENCE_OPEN.exec(line);
            if let Some(open) = &open {
                fence = Some(open.at(1).to_string());
            }
            if open.is_some() || BLOCK_START.test(line) {
                is_paragraph = false;
            }
            index += 1;
            if is_rule {
                break;
            }
        }
        let mut content = lines[start..index].join("\n");
        let mut trailing = String::new();
        if content.ends_with('\r') {
            content.pop();
            trailing.push('\r');
        }
        while index < lines.len() && BLANK_LINE.test(lines[index]) {
            trailing.push('\n');
            trailing.push_str(lines[index]);
            index += 1;
        }
        if index < lines.len() {
            trailing.push('\n');
        }
        chunks.push(MarkdownChunk {
            leading: if chunks.is_empty() {
                leading.clone()
            } else {
                String::new()
            },
            content,
            trailing,
        });
    }
    chunks
}

/// Lines without the carriage return before each line feed.
fn without_carriage_returns(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' && matches!(chars.peek(), None | Some('\n')) {
            continue;
        }
        out.push(c);
    }
    out
}

/// The first line ending in text, or fallback when it has none.
fn line_ending_of(text: &str, fallback: &str) -> String {
    match text.find('\n') {
        None => fallback.to_string(),
        Some(i) if i > 0 && text.as_bytes()[i - 1] == b'\r' => "\r\n".to_string(),
        Some(_) => "\n".to_string(),
    }
}

/// Every line ending in text rewritten as line_ending.
fn with_line_ending(text: &str, line_ending: &str) -> String {
    let lf = text.replace("\r\n", "\n");
    if line_ending == "\n" {
        lf
    } else {
        lf.replace('\n', line_ending)
    }
}

fn to_base36(mut n: u32) -> String {
    if n == 0 {
        return "0".to_string();
    }
    let mut digits = Vec::new();
    while n > 0 {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    digits.reverse();
    String::from_utf8(digits).expect("ascii")
}

/// hashOf: a 64-bit hash of text (two 32-bit FNV-1a passes over its UTF-16
/// units), written in base 36 as upstream writes it.
pub fn hash_of(text: &str) -> String {
    let len = js::utf16_len(text) as u32;
    let mut first: u32 = 0x811c9dc5;
    let mut second: u32 = 0x01000193 ^ len;
    for code in text.encode_utf16() {
        let code = code as u32;
        first = (first ^ code).wrapping_mul(0x01000193);
        second = (second ^ code).wrapping_mul(0x5bd1e995);
    }
    let second = to_base36(second);
    format!(
        "{}{}{}",
        to_base36(first),
        "0".repeat(7usize.saturating_sub(second.len())),
        second
    )
}

thread_local! {
    static IMPORT_COUNT: Cell<u32> = const { Cell::new(0) };
    static RANDOM: Cell<u64> = const { Cell::new(0) };
}

fn random_base36(count: usize) -> String {
    RANDOM.with(|r| {
        let mut state = r.get();
        if state == 0 {
            let now = web_time::SystemTime::now()
                .duration_since(web_time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            state = now ^ 0x9E37_79B9_7F4A_7C15 ^ (&state as *const u64 as u64);
            if state == 0 {
                state = 0x2545_F491_4F6C_DD1D;
            }
        }
        let mut out = String::with_capacity(count);
        for _ in 0..count {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(state % 36) as usize] as char);
        }
        r.set(state);
        out
    })
}

/// An import id no other import shares (six random base-36 characters and
/// the import's count).
fn next_import_id() -> String {
    let count = IMPORT_COUNT.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    format!("{}{}", random_base36(6), to_base36(count))
}

/// importMarkdownKeepingSource(editor, markdown, transformers, plugins):
/// imports Markdown into the editor's root and records its authored bytes,
/// in two discrete updates.
pub fn import_markdown_keeping_source(
    editor: &Editor,
    markdown: &str,
    transformers: &[Transformer],
    plugins: &[MarkdownPlugin],
) {
    let import_id = next_import_id();
    let byte_order_mark = markdown.starts_with('\u{FEFF}');
    let body = if byte_order_mark {
        &markdown[3..]
    } else {
        markdown
    }
    .to_string();
    let chunks = split_markdown_chunks(&body);
    let import_chunks = same_lines(&normalize_list_indentation(&body), &chunks);
    let line_ending = line_ending_of(&body, "\n");
    {
        let chunks = chunks.clone();
        let transformers = transformers.to_vec();
        let plugins = plugins.to_vec();
        let import_id = import_id.clone();
        editor.update_with(
            move |cx: &mut Cx| {
                let root = cx.get_root();
                cx.clear(root);
                for (index, chunk) in chunks.iter().enumerate() {
                    let holder = cx.create_paragraph_node();
                    cx.append(root, &[holder]);
                    let content = import_chunks
                        .get(index)
                        .map_or(&chunk.content, |c| &c.content);
                    let shielded =
                        shield_extension_sources(&without_carriage_returns(content), &plugins);
                    let images = protect_images(&shielded.markdown);
                    let refused = protect_refused_links(&images.markdown);
                    let code = protect_code_spans(&refused.markdown);
                    let escaped = protect_backslash_escapes(&code.markdown);
                    let destinations = protect_link_destination_parentheses(&escaped.markdown);
                    let referenced = protect_character_references(&destinations.markdown);
                    convert_from_markdown_string(
                        cx,
                        &referenced.markdown,
                        &transformers,
                        Some(holder),
                        false,
                        false,
                    );
                    let mut stand_ins = HashMap::new();
                    for map in [
                        &refused.stand_ins,
                        &code.stand_ins,
                        &escaped.stand_ins,
                        &destinations.stand_ins,
                        &referenced.stand_ins,
                    ] {
                        stand_ins.extend(map.iter().map(|(k, v)| (*k, v.clone())));
                    }
                    restore_character_references(cx, holder, &stand_ins);
                    restore_code_spans(cx, holder, &code.spans);
                    restore_images(cx, holder, &images.images);
                    unwrap_refused_links(cx, holder);
                    restore_extension_sources(cx, holder, &shielded.stand_ins);
                    join_soft_line_breaks(cx, holder);
                    let group = format!("{import_id}:{index}");
                    for node in cx.get_children(holder) {
                        cx.set_state(
                            node,
                            &group_state(),
                            Some(GroupRecord {
                                group: group.clone(),
                                ..GroupRecord::default()
                            }),
                        );
                    }
                    for node in cx.get_children(holder) {
                        cx.insert_before(holder, node);
                    }
                    cx.remove(holder);
                }
                nest_following_lists(cx, root);
                if cx.get_children_size(root) == 0 {
                    let paragraph = cx.create_paragraph_node();
                    cx.append(root, &[paragraph]);
                }
            },
            UpdateOptions::discrete(),
        );
    }
    let transformers = transformers.to_vec();
    editor.update_with(
        move |cx: &mut Cx| {
            record_groups(cx, &chunks, &import_id, &transformers);
            let root = cx.get_root();
            let has_groups = cx.get_children(root).iter().any(|n| {
                cx.get_state(*n, &group_state())
                    .is_some_and(|r| r.content.is_some())
            });
            let mut record = Map::new();
            record.insert("importId".into(), Value::String(import_id));
            record.insert("byteOrderMark".into(), Value::Bool(byte_order_mark));
            let leading = if has_groups {
                chunks
                    .first()
                    .map(|c| c.leading.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let trailing = if has_groups {
                chunks
                    .last()
                    .map(|c| c.trailing.clone())
                    .unwrap_or_default()
            } else {
                body
            };
            record.insert("leading".into(), Value::String(leading));
            record.insert("trailing".into(), Value::String(trailing));
            record.insert("lineEnding".into(), Value::String(line_ending));
            cx.set_state(root, &document_state(), Value::Object(record));
        },
        UpdateOptions::discrete(),
    );
}

/// $joinSoftLineBreaks: joins the lines of a paragraph, list item or quote
/// across soft line breaks (every line break the import did not mark hard,
/// outside code), as one space.
pub fn join_soft_line_breaks(cx: &mut Cx, element: NodeKey) {
    for child in cx.get_children(element) {
        if cx.is_element_node(Some(child)) && !cx.is_code(Some(child)) {
            join_soft_line_breaks(cx, child);
        }
    }
    for child in cx.get_children(element) {
        if !cx.is_line_break_node(Some(child)) || is_marked_hard_line_break(cx, child) {
            continue;
        }
        if let Some(previous) = cx.get_previous_sibling(child)
            && cx.is_text_node(Some(previous))
            && !cx.text_has_format(previous, TextFormatType::Code)
        {
            let text = cx.get_text_content(previous);
            let trimmed = text.trim_end_matches([' ', '\t']).to_string();
            cx.set_text_content(previous, &trimmed);
        }
        if let Some(next) = cx.get_next_sibling(child)
            && cx.is_text_node(Some(next))
            && !cx.text_has_format(next, TextFormatType::Code)
        {
            let text = cx.get_text_content(next);
            let trimmed = text.trim_start_matches([' ', '\t']).to_string();
            cx.set_text_content(next, &trimmed);
        }
        let space = cx.create_text_node(" ");
        cx.replace(child, space, false);
    }
}

/// $nestFollowingLists: moves a list that begins nested right after another
/// list into that list's last item, as CommonMark nests it.
pub fn nest_following_lists(cx: &mut Cx, root: NodeKey) {
    for node in cx.get_children(root) {
        if !cx.has_node(node) {
            continue;
        }
        let previous = cx.get_previous_sibling(node);
        if !cx.is_list(Some(node)) || !cx.is_list(previous) {
            continue;
        }
        let previous = previous.expect("checked");
        let mut first = cx.get_first_child(node);
        while let Some(f) = first
            && cx.is_list_item(Some(f))
            && cx.get_children_size(f) == 1
            && cx.is_list(cx.get_first_child(f))
        {
            cx.append(previous, &[f]);
            first = cx.get_first_child(node);
        }
        if cx.get_children_size(node) == 0 {
            cx.remove(node);
        }
    }
}

fn record_groups(
    cx: &mut Cx,
    chunks: &[MarkdownChunk],
    import_id: &str,
    transformers: &[Transformer],
) {
    let children = cx.get_children(cx.get_root());
    let prefix = format!("{import_id}:");
    let chunk_of = |cx: &Cx, node: NodeKey| -> Option<usize> {
        let group = cx.get_state(node, &group_state())?.group;
        let rest = group.strip_prefix(&prefix)?;
        Some(js::digits_to_number(rest) as usize)
    };
    let mut index = 0;
    let mut is_first_group = true;
    while index < children.len() {
        let Some(first_chunk) = chunk_of(cx, children[index]) else {
            index += 1;
            continue;
        };
        let mut group: Vec<NodeKey> = Vec::new();
        while index < children.len() && chunk_of(cx, children[index]) == Some(first_chunk) {
            group.push(children[index]);
            index += 1;
        }
        let next_chunk = if index == children.len() {
            chunks.len()
        } else {
            chunk_of(cx, children[index]).unwrap_or(chunks.len())
        };
        let start_chunk = if is_first_group { 0 } else { first_chunk };
        is_first_group = false;
        let covered = chunks
            .get(start_chunk..next_chunk.max(start_chunk))
            .unwrap_or(&[]);
        let mut content = String::new();
        for (position, chunk) in covered.iter().enumerate() {
            if position != 0 {
                content.push_str(&chunk.leading);
            }
            content.push_str(&chunk.content);
            if position != covered.len() - 1 {
                content.push_str(&chunk.trailing);
            }
        }
        let is_last_group = index == children.len();
        let last_trailing = covered
            .last()
            .map(|c| c.trailing.clone())
            .unwrap_or_default();
        let trailing = if is_last_group {
            String::new()
        } else {
            last_trailing.clone()
        };
        let hash = canonical_markdown(cx, &group, transformers).1;
        let line_ending = line_ending_of(&format!("{content}{last_trailing}"), "\n");
        let next = (!is_last_group && !ENDS_WITH_BLANK_LINE.test(&trailing))
            .then(|| format!("{import_id}:{next_chunk}"));
        let record = GroupRecord {
            group: format!("{import_id}:{first_chunk}"),
            size: Some(group.len() as f64),
            content: Some(content),
            trailing: Some(trailing),
            canonical_hash: Some(hash),
            line_ending: Some(line_ending),
            next,
        };
        for (position, node) in group.iter().enumerate() {
            let value = if position == 0 {
                record.clone()
            } else {
                GroupRecord {
                    group: record.group.clone(),
                    ..GroupRecord::default()
                }
            };
            cx.set_state(*node, &group_state(), Some(value));
        }
    }
}

/// Every node in the runs' subtrees, in document order.
fn descendants_of(cx: &Cx, nodes: &[NodeKey]) -> Vec<NodeKey> {
    fn visit(cx: &Cx, node: NodeKey, out: &mut Vec<NodeKey>) {
        out.push(node);
        if cx.is_element_node(Some(node)) {
            for child in cx.get_children(node) {
                visit(cx, child, out);
            }
        }
    }
    let mut out = Vec::new();
    for &n in nodes {
        visit(cx, n, &mut out);
    }
    out
}

js_regex!(IMAGE_LABEL_END, r"\]\[(?:[^\\\]]|\\.)*\]$");

/// An image's source as an export writes it: a shortcut reference image
/// right before a link in its collapsed form.
fn image_source_for_export(cx: &Cx, node: NodeKey) -> String {
    let source = cx.get_text_content(node);
    let is_shortcut = source.ends_with(']') && !IMAGE_LABEL_END.test(&source);
    if is_shortcut && cx.is_link(cx.get_next_sibling(node)) {
        format!("{source}[]")
    } else {
        source
    }
}

type Placeholders = (HashMap<NodeKey, String>, Vec<(String, String)>);

fn extension_placeholders(cx: &Cx, nodes: &[NodeKey], text: &str) -> Placeholders {
    let mut placeholders = HashMap::new();
    let mut sources = Vec::new();
    let mut free = absent_characters(text);
    for &node in nodes {
        let source = if is_rich_text_extension_node(cx, Some(node)) && extension_is_inline(cx, node)
        {
            Some(extension_source(cx, node))
        } else if is_image_source(cx, node) {
            Some(image_source_for_export(cx, node))
        } else {
            None
        };
        if let Some(source) = source {
            let Some(placeholder) = free.next() else {
                break;
            };
            placeholders.insert(node, placeholder.to_string());
            sources.push((placeholder.to_string(), source));
        }
    }
    (placeholders, sources)
}

/// One group's canonical Markdown, kept by the version of its first node.
struct CanonicalEntry {
    descendants: Vec<NodeVersion>,
    transformers: Vec<Transformer>,
    markdown: String,
    hash: String,
}

thread_local! {
    /// Upstream canonicalCache: canonical Markdown per run of nodes, keyed by
    /// the run's first node. A node keeps its version across editor states
    /// until it changes, so a run whose every descendant is the same version
    /// as last time is unchanged and costs a walk instead of an export.
    static CANONICAL_CACHE: std::cell::RefCell<HashMap<NodeVersion, CanonicalEntry>> =
        std::cell::RefCell::new(HashMap::new());
}

#[cfg(test)]
thread_local! {
    /// How many canonical exports ran (not answered from the cache).
    pub(crate) static CANONICAL_EXPORTS: Cell<usize> = const { Cell::new(0) };
}

/// Upstream $canonicalMarkdown: the group's canonical Markdown and its hash,
/// from the cache while the group is unchanged.
fn canonical_markdown(
    cx: &Cx,
    nodes: &[NodeKey],
    transformers: &[Transformer],
) -> (String, String) {
    let descendants = descendants_of(cx, nodes);
    let versions: Option<Vec<NodeVersion>> =
        descendants.iter().map(|n| cx.node_version(*n)).collect();
    let key = nodes.first().and_then(|n| cx.node_version(*n));
    if let (Some(key), Some(versions)) = (&key, &versions) {
        let hit = CANONICAL_CACHE.with(|cache| {
            cache.borrow().get(key).and_then(|entry| {
                (entry.transformers.len() == transformers.len()
                    && entry
                        .transformers
                        .iter()
                        .zip(transformers)
                        .all(|(a, b)| a.ptr_eq(b))
                    && entry.descendants == *versions)
                    .then(|| (entry.markdown.clone(), entry.hash.clone()))
            })
        });
        if let Some(hit) = hit {
            return hit;
        }
    }
    let (markdown, hash) = export_canonical(cx, nodes, &descendants, transformers);
    if let (Some(key), Some(versions)) = (key, versions) {
        CANONICAL_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            // A WeakMap forgets an entry with its node: drop the versions no
            // state holds any more.
            if cache.len() >= 256 {
                cache.retain(|k, _| k.is_alive());
            }
            cache.insert(
                key,
                CanonicalEntry {
                    descendants: versions,
                    transformers: transformers.to_vec(),
                    markdown: markdown.clone(),
                    hash: hash.clone(),
                },
            );
        });
    }
    (markdown, hash)
}

fn export_canonical(
    cx: &Cx,
    nodes: &[NodeKey],
    descendants: &[NodeKey],
    transformers: &[Transformer],
) -> (String, String) {
    #[cfg(test)]
    CANONICAL_EXPORTS.with(|c| c.set(c.get() + 1));
    let text: String = descendants
        .iter()
        .map(|n| cx.get_text_content(*n))
        .collect();
    let (placeholders, sources) = extension_placeholders(cx, descendants, &text);
    let ecx = ExportCx::new(cx);
    let children: Vec<MdNode> = if placeholders.is_empty() {
        nodes.iter().map(|n| MdNode::Node(*n)).collect()
    } else {
        nodes
            .iter()
            .map(|n| marked_view(&ecx, *n, None, &placeholders))
            .collect()
    };
    let root = ecx.children_of(children);
    let mut markdown =
        convert_to_markdown_keeping_time_linear(&ecx, &with_extension_export(transformers), root);
    for (placeholder, source) in sources {
        markdown = markdown.replace(&placeholder, &source);
    }
    let hash = hash_of(&markdown);
    (markdown, hash)
}

js_regex!(LINE_START_QUOTE_HEADING, r"^ *(?=>|#{1,6}(?:[ \t]|$))");
js_regex!(LINE_START_BULLET, r"^ *(?=[-+](?:[ \t]|$))");
js_regex!(LINE_START_SETEXT, r"^ *(?=[=-][=\- \t]*$)");
js_regex!(LINE_START_TABLE, r"^ *(?=[|:][|:\- \t]*-[|:\- \t]*$)");
js_regex!(ORDERED_LIST_START, r"^( *\d{1,9})(?=[.)](?:[ \t]|$))");
js_regex!(
    INLINE_SYNTAX,
    r"[[\]]|&(?=#[0-9]{1,7};|#[xX][0-9a-fA-F]{1,6};|[A-Za-z][A-Za-z0-9]*;)"
);

/// absentToken(text): a token that appears nowhere in text.
pub fn absent_token(text: &str) -> String {
    if let Some(c) = absent_characters(text).next() {
        return c.to_string();
    }
    let all: Vec<char> = absent_characters("").collect();
    for &a in &all {
        for &b in &all {
            let candidate: String = [a, b].iter().collect();
            if !text.contains(&candidate) {
                return candidate;
            }
        }
    }
    panic!("No escape token is absent from the text")
}

fn marked_view(
    ecx: &ExportCx<'_>,
    node: NodeKey,
    token: Option<&str>,
    placeholders: &HashMap<NodeKey, String>,
) -> MdNode {
    let cx = ecx.cx();
    let placeholder = placeholders.get(&node);
    if let Some(p) = placeholder
        && is_rich_text_extension_node(cx, Some(node))
    {
        return extension_text_view(ecx, node, p);
    }
    if let Some(p) = placeholder
        && cx.is_text_node(Some(node))
    {
        return ecx.text_view(MdNode::Node(node), p.clone());
    }
    if cx.is_text_node(Some(node)) {
        if cx.text_has_format(node, TextFormatType::Code) || cx.is_code(cx.get_parent(node)) {
            return MdNode::Node(node);
        }
        let Some(token) = token else {
            return ecx.delegate(MdNode::Node(node));
        };
        let mut text = INLINE_SYNTAX.replace_all_with(&cx.get_text_content(node), |m| {
            format!("{token}{}", m.full())
        });
        if text.ends_with('!') && cx.is_link(cx.get_next_sibling(node)) {
            text.pop();
            text.push_str(token);
            text.push('!');
        }
        let before = cx.get_previous_sibling(node);
        if text.starts_with('(')
            && let Some(b) = before
            && is_image_source(cx, b)
            && cx.get_text_content(b).ends_with(']')
        {
            text = format!("{token}{text}");
        }
        if before.is_none_or(|p| cx.is_line_break_node(Some(p))) {
            let ordered = ORDERED_LIST_START.exec(&text).map(|m| m.at(1).to_string());
            let start = [
                &*LINE_START_QUOTE_HEADING,
                &*LINE_START_BULLET,
                &*LINE_START_SETEXT,
                &*LINE_START_TABLE,
            ]
            .iter()
            .find_map(|p| p.exec(&text))
            .map(|m| m.full().to_string());
            if let Some(before) = ordered.or(start) {
                text = format!("{before}{token}{}", &text[before.len()..]);
            }
        }
        return ecx.text_view(MdNode::Node(node), text);
    }
    if cx.is_element_node(Some(node)) && !cx.is_code(Some(node)) {
        let original = cx.get_children(node);
        let children: Vec<MdNode> = original
            .iter()
            .map(|c| marked_view(ecx, *c, token, placeholders))
            .collect();
        for (index, child) in children.iter().enumerate() {
            if *child != MdNode::Node(original[index]) {
                let prev = index.checked_sub(1).map(|i| children[i]);
                let next = children.get(index + 1).copied();
                ecx.set_siblings(*child, prev, next);
            }
        }
        return ecx.element_view(MdNode::Node(node), children);
    }
    MdNode::Node(node)
}

fn regenerated_markdown(
    cx: &Cx,
    nodes: &[NodeKey],
    canonical: &str,
    transformers: &[Transformer],
) -> String {
    let mut text = canonical.to_string();
    for n in nodes {
        text.push_str(&cx.get_text_content(*n));
    }
    let token = absent_token(&text);
    let (placeholders, sources) =
        extension_placeholders(cx, &descendants_of(cx, nodes), &format!("{text}{token}"));
    let ecx = ExportCx::new(cx);
    let children: Vec<MdNode> = nodes
        .iter()
        .map(|n| marked_view(&ecx, *n, Some(&token), &placeholders))
        .collect();
    let root = ecx.children_of(children);
    let mut marked =
        convert_to_markdown_keeping_time_linear(&ecx, &with_extension_export(transformers), root)
            .replace(&token, "\\");
    for (placeholder, source) in sources {
        marked = marked.replace(&placeholder, &source);
    }
    marked
}

struct ExportPiece {
    text: String,
    trailing: Option<String>,
    is_as_written: bool,
    group: Option<String>,
    next: Option<String>,
}

fn is_rule_line(text: &str) -> bool {
    !text.contains('\n') && THEMATIC_BREAK_LINE.test(text)
}

fn keeps_recorded_trailing(piece: &ExportPiece, next: &ExportPiece) -> bool {
    let Some(trailing) = piece.trailing.as_deref().filter(|t| t.contains('\n')) else {
        return false;
    };
    if ENDS_WITH_BLANK_LINE.test(trailing) {
        return true;
    }
    if piece.is_as_written && is_rule_line(&piece.text) {
        return true;
    }
    if piece.next.is_none() || piece.next != next.group || !next.is_as_written {
        return false;
    }
    piece.is_as_written || (is_rule_line(&next.text) && !SETEXT_DASHES.test(&next.text))
}

/// A JavaScript value as + concatenation writes it (for damaged records).
fn js_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::Array(_)) | Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

/// $exportMarkdownKeepingSource(transformers): the root's Markdown per
/// spec AST-062, read without changing the tree.
pub fn export_markdown_keeping_source(cx: &Cx, transformers: &[Transformer]) -> String {
    let root = cx.get_root();
    let document = cx.get_state(root, &document_state());
    let document = (!document.is_null()).then_some(document);
    let line_ending = document
        .as_ref()
        .and_then(|d| d.get("lineEnding"))
        .filter(|v| !v.is_null())
        .map_or_else(|| "\n".to_string(), |v| js_text(Some(v)));
    let import_id = document
        .as_ref()
        .and_then(|d| d.get("importId"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let children = cx.get_children(root);
    let mut pieces: Vec<ExportPiece> = Vec::new();
    let mut index = 0;
    while index < children.len() {
        let first = children[index];
        let record = cx.get_state(first, &group_state());
        let mut group = vec![first];
        index += 1;
        if let Some(r) = record.as_ref().filter(|r| r.content.is_some()) {
            while index < children.len() {
                let next = cx.get_state(children[index], &group_state());
                if next
                    .as_ref()
                    .is_some_and(|n| n.group == r.group && n.content.is_none())
                {
                    group.push(children[index]);
                    index += 1;
                } else {
                    break;
                }
            }
        }
        let (canonical, hash) = canonical_markdown(cx, &group, transformers);
        let is_own = match (&import_id, &record) {
            (Some(id), Some(r)) => r.group.starts_with(&format!("{id}:")),
            _ => false,
        };
        if let Some(r) = &record
            && let Some(content) = &r.content
            && r.size == Some(group.len() as f64)
            && r.canonical_hash.as_deref() == Some(hash.as_str())
        {
            pieces.push(ExportPiece {
                text: if is_own {
                    content.clone()
                } else {
                    with_line_ending(content, &line_ending)
                },
                trailing: if is_own { r.trailing.clone() } else { None },
                is_as_written: is_own,
                group: Some(r.group.clone()),
                next: r.next.clone(),
            });
            continue;
        }
        let regenerated = regenerated_markdown(cx, &group, &canonical, transformers);
        let own_ending = record
            .as_ref()
            .and_then(|r| r.line_ending.clone())
            .filter(|_| is_own);
        pieces.push(ExportPiece {
            text: with_line_ending(&regenerated, own_ending.as_deref().unwrap_or(&line_ending)),
            trailing: if is_own {
                record.as_ref().and_then(|r| r.trailing.clone())
            } else {
                None
            },
            is_as_written: false,
            group: record.as_ref().map(|r| r.group.clone()),
            next: if is_own {
                record.as_ref().and_then(|r| r.next.clone())
            } else {
                None
            },
        });
    }
    let separator = format!("{line_ending}{line_ending}");
    let mut output = String::new();
    if document.as_ref().and_then(|d| d.get("byteOrderMark")) == Some(&Value::Bool(true)) {
        output.push('\u{FEFF}');
    }
    output.push_str(&js_text(document.as_ref().and_then(|d| d.get("leading"))));
    for (position, piece) in pieces.iter().enumerate() {
        output.push_str(&piece.text);
        if position < pieces.len() - 1 {
            if keeps_recorded_trailing(piece, &pieces[position + 1]) {
                output.push_str(piece.trailing.as_deref().unwrap_or(""));
            } else {
                output.push_str(&separator);
            }
        }
    }
    output.push_str(&js_text(document.as_ref().and_then(|d| d.get("trailing"))));
    output
}

#[cfg(test)]
mod canonical_cache_tests {
    use super::*;
    use crate::lexical::{EditorConfig, NodeType};
    use crate::markdown::serializers::{
        MarkdownSerializerOptions, markdown_to_editor_state_json, rich_text_default_nodes,
    };
    use crate::markdown::table::default_transformers;

    fn exports() -> usize {
        CANONICAL_EXPORTS.with(|c| c.get())
    }

    /// Upstream canonicalCache: an unchanged tree exports with a lookup per
    /// group; a changed group alone is exported again.
    #[test]
    fn an_unchanged_group_exports_from_the_cache() {
        let markdown = "# Title\n\nFirst *para*graph.\n\n- one\n- two\n\nLast.\n";
        let json =
            markdown_to_editor_state_json(markdown, &MarkdownSerializerOptions::default()).unwrap();
        let editor = Editor::new(EditorConfig {
            nodes: rich_text_default_nodes(),
            ..EditorConfig::default()
        });
        let state = editor.parse_editor_state_str(&json).unwrap();
        editor.set_editor_state(state, None);
        let transformers = default_transformers();
        let before = exports();
        let first = editor.read(|cx| export_markdown_keeping_source(cx, &transformers));
        assert_eq!(first, markdown);
        let computed = exports() - before;
        assert!(computed >= 4, "each group once: {computed}");
        let before = exports();
        let second = editor.read(|cx| export_markdown_keeping_source(cx, &transformers));
        assert_eq!(second, first);
        assert_eq!(exports() - before, 0, "an unchanged tree is all lookups");
        // Change the last paragraph: only its group is exported again.
        editor.update(|cx| {
            let root = cx.get_root();
            let last = cx.get_last_child(root).unwrap();
            assert_eq!(cx.node(last).node_type(), NodeType::Paragraph);
            let t = cx.get_first_child(last).unwrap();
            cx.set_text_content(t, "Last!");
        });
        let before = exports();
        let third = editor.read(|cx| export_markdown_keeping_source(cx, &transformers));
        assert!(
            third.ends_with("Last!\n") || third.ends_with("Last!"),
            "{third}"
        );
        assert_eq!(exports() - before, 1, "the changed group alone");
    }
}
