//! Auto links (@lexical/link's registerAutoLink, what @lexical/react's
//! AutoLinkPlugin registers): text a matcher recognizes becomes an
//! AutoLinkNode as it is typed or pasted, and an auto link whose text or
//! neighbours stop matching turns back into text.
//!
//! Positions follow Lexical's: a matcher reports byte offsets into the text it
//! is given, and the plugin counts in UTF-16 code units as Lexical does, so
//! its boundary rules land where Lexical's do in any script.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms):
//! @lexical/link/src/LexicalAutoLinkExtension.ts.

use std::rc::Rc;

use super::commands::COMMAND_PRIORITY_LOW;
use super::cx::{Cx, LinkAttributes};
use super::editor::{Editor, Unregister, merge_register};
use super::link::TOGGLE_LINK_COMMAND;
use super::node::{NodeKey, NodeType, utf16_len, utf16_to_utf8_offset};
use super::selection::Selection;

/// The attributes a matcher gives its links (AutoLinkAttributes). Each is
/// left out (None, JavaScript's undefined), null (Some(None)) or a value: an
/// auto link is brought in line with every attribute that is not equal to
/// its own, and one left out never is (so the link is rewritten).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoLinkAttributes {
    /// rel.
    pub rel: Option<Option<String>>,
    /// target.
    pub target: Option<Option<String>>,
    /// title.
    pub title: Option<Option<String>>,
}

impl AutoLinkAttributes {
    /// The attributes a new auto link is made with (left out is null).
    pub fn to_link_attributes(&self) -> LinkAttributes {
        LinkAttributes {
            rel: self.rel.clone().flatten(),
            target: self.target.clone().flatten(),
            title: self.title.clone().flatten(),
        }
    }
}

/// What a matcher found (LinkMatcherResult): where, in bytes of the text it
/// was given, the text matched, the URL and the link's attributes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkMatcherResult {
    /// The attributes the auto link gets (target, rel, title).
    pub attributes: Option<AutoLinkAttributes>,
    /// The match's start, a byte offset into the text.
    pub index: usize,
    /// The match's length in bytes.
    pub length: usize,
    /// The text matched.
    pub text: String,
    /// The link's URL.
    pub url: String,
}

/// LinkMatcher: the first link a text holds, if any.
pub type LinkMatcher = Rc<dyn Fn(&str) -> Option<LinkMatcherResult>>;

/// ChangeHandler: told the new URL and the previous one when an auto link is
/// made (None, then the URL), changed, or removed (the URL is None).
pub type ChangeHandler = Rc<dyn Fn(Option<&str>, Option<&str>)>;

/// A parent whose text is never linked (AutoLinkConfig.excludeParents).
pub type ExcludeParent = Rc<dyn Fn(&Cx, NodeKey) -> bool>;

/// Whether a character separates a link from its neighbours
/// (AutoLinkConfig.separatorRegex, tested on one UTF-16 unit).
pub type Separator = Rc<dyn Fn(char) -> bool>;

/// AutoLinkConfig.
#[derive(Clone)]
pub struct AutoLinkConfig {
    /// changeHandlers.
    pub change_handlers: Vec<ChangeHandler>,
    /// excludeParents.
    pub exclude_parents: Vec<ExcludeParent>,
    /// matchers, tried in order.
    pub matchers: Vec<LinkMatcher>,
    /// separatorRegex (default: /[.,;\s]/).
    pub separator: Separator,
}

impl Default for AutoLinkConfig {
    fn default() -> Self {
        AutoLinkConfig {
            change_handlers: Vec::new(),
            exclude_parents: Vec::new(),
            matchers: Vec::new(),
            separator: Rc::new(is_default_separator),
        }
    }
}

/// PUNCTUATION_OR_SPACE (/[.,;\s]/): a period, comma, semicolon or
/// JavaScript white space.
pub fn is_default_separator(c: char) -> bool {
    matches!(c, '.' | ',' | ';') || crate::markdown::js::is_js_whitespace(c)
}

/// createLinkMatcherWithRegExp(regExp, urlTransformer): the first match of
/// regex is the link, its URL the matched text through transform.
pub fn create_link_matcher_with_regexp(
    regex: fancy_regex::Regex,
    transform: impl Fn(&str) -> String + 'static,
) -> LinkMatcher {
    Rc::new(move |text: &str| {
        let found = regex.find(text).ok().flatten()?;
        Some(LinkMatcherResult {
            attributes: None,
            index: found.start(),
            length: found.end() - found.start(),
            text: found.as_str().to_string(),
            url: transform(found.as_str()),
        })
    })
}

/// A match with its place counted in UTF-16 units, as Lexical counts.
struct Found {
    result: LinkMatcherResult,
    start: usize,
    end: usize,
}

fn find_first_match(text: &str, matchers: &[LinkMatcher]) -> Option<Found> {
    let result = matchers.iter().find_map(|m| m(text))?;
    let start = utf16_len(&text[..result.index]);
    let end = start + utf16_len(&text[result.index..result.index + result.length]);
    Some(Found { result, start, end })
}

/// isSeparator on one UTF-16 unit (a lone surrogate, or none, never is one).
fn is_separator(unit: Option<u16>, separator: &Separator) -> bool {
    unit.and_then(|u| char::from_u32(u32::from(u)))
        .is_some_and(|c| separator(c))
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn ends_with_separator(text: &str, separator: &Separator) -> bool {
    is_separator(text.encode_utf16().last(), separator)
}

fn starts_with_separator(text: &str, separator: &Separator) -> bool {
    is_separator(text.encode_utf16().next(), separator)
}

/// startsWithTLD: a period then the start of a top-level domain.
fn starts_with_tld(text: &str, is_email: bool) -> bool {
    let Some(rest) = text.strip_prefix('.') else {
        return false;
    };
    if is_email {
        rest.chars().take_while(char::is_ascii_alphabetic).count() >= 2
    } else {
        rest.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
    }
}

fn is_text_ending_with_separator(cx: &Cx, node: NodeKey, separator: &Separator) -> bool {
    cx.node(node).is_text() && ends_with_separator(&cx.get_text_content(node), separator)
}

fn is_previous_node_valid(cx: &Cx, node: NodeKey, separator: &Separator) -> bool {
    let mut previous = cx.get_previous_sibling(node);
    if let Some(p) = previous
        && cx.node(p).is_element()
    {
        previous = cx.get_last_descendant(p);
    }
    match previous {
        None => true,
        Some(p) => cx.node(p).is_line_break() || is_text_ending_with_separator(cx, p, separator),
    }
}

fn is_next_node_valid(cx: &Cx, node: NodeKey, separator: &Separator) -> bool {
    let mut next = cx.get_next_sibling(node);
    if let Some(n) = next
        && cx.node(n).is_element()
    {
        next = cx.get_first_descendant(n);
    }
    match next {
        None => true,
        Some(n) => {
            cx.node(n).is_line_break()
                || (cx.node(n).is_text()
                    && starts_with_separator(&cx.get_text_content(n), separator))
        }
    }
}

/// isContentAroundIsValid, positions in UTF-16 units of text.
fn is_content_around_valid(
    cx: &Cx,
    match_start: usize,
    match_end: usize,
    separator: &Separator,
    text: &[u16],
    nodes: &[NodeKey],
) -> bool {
    let before = if match_start > 0 {
        is_separator(text.get(match_start - 1).copied(), separator)
    } else {
        is_previous_node_valid(cx, nodes[0], separator)
    };
    if !before {
        return false;
    }
    if match_end < text.len() {
        is_separator(text.get(match_end).copied(), separator)
    } else {
        is_next_node_valid(cx, nodes[nodes.len() - 1], separator)
    }
}

/// extractMatchingNodes: the nodes before, inside and after a match, and how
/// far into the text the matching nodes start (UTF-16 units).
fn extract_matching_nodes(
    cx: &Cx,
    nodes: &[NodeKey],
    start: usize,
    end: usize,
) -> (usize, Vec<NodeKey>, Vec<NodeKey>) {
    let mut matching = Vec::new();
    let mut after = Vec::new();
    let mut matching_offset = 0;
    let mut offset = 0;
    for &node in nodes {
        let len = utf16_len(&cx.get_text_content(node));
        let node_start = offset;
        let node_end = offset + len;
        if node_end <= start {
            matching_offset += len;
        } else if node_start >= end {
            after.push(node);
        } else {
            matching.push(node);
        }
        offset += len;
    }
    (matching_offset, matching, after)
}

fn copy_text_format(cx: &mut Cx, from: NodeKey, to: NodeKey) {
    let format = cx.text_get_format(from);
    let detail = cx.text_get_detail(from);
    let style = cx.text_get_style(from).to_string();
    cx.text_set_format(to, format);
    cx.text_set_detail(to, detail);
    cx.text_set_style(to, &style);
}

/// A UTF-16 offset into a node's text as a byte offset.
fn byte_offset(cx: &Cx, node: NodeKey, units: usize) -> usize {
    utf16_to_utf8_offset(&cx.get_text_content(node), units)
}

/// $createAutoLinkNode_: wraps the match across nodes in an AutoLinkNode;
/// returns the text node after it, if any.
fn create_auto_link(
    cx: &mut Cx,
    nodes: &[NodeKey],
    start: usize,
    end: usize,
    found: &LinkMatcherResult,
) -> Option<NodeKey> {
    let attrs = found
        .attributes
        .as_ref()
        .map(AutoLinkAttributes::to_link_attributes)
        .unwrap_or_default();
    let link = cx.create_auto_link_node(&found.url, attrs, false);
    if nodes.len() == 1 {
        let node = nodes[0];
        let (link_text, remaining) = if start == 0 {
            let at = byte_offset(cx, node, end);
            let parts = cx.split_text(node, &[at]);
            (parts[0], parts.get(1).copied())
        } else {
            let a = byte_offset(cx, node, start);
            let b = byte_offset(cx, node, end);
            let parts = cx.split_text(node, &[a, b]);
            (parts[1], parts.get(2).copied())
        };
        let text = cx.create_text_node(&found.text);
        copy_text_format(cx, link_text, text);
        cx.append(link, &[text]);
        cx.replace(link_text, link, false);
        return remaining;
    }
    if nodes.len() > 1 {
        let first = nodes[0];
        let mut offset = utf16_len(&cx.get_text_content(first));
        let first_link_text = if start == 0 {
            first
        } else {
            let at = byte_offset(cx, first, start);
            cx.split_text(first, &[at])[1]
        };
        let mut link_nodes = Vec::new();
        let mut remaining = None;
        for &node in &nodes[1..] {
            let len = utf16_len(&cx.get_text_content(node));
            let node_start = offset;
            let node_end = offset + len;
            if node_start < end {
                if node_end <= end {
                    link_nodes.push(node);
                } else {
                    let at = byte_offset(cx, node, end - node_start);
                    let parts = cx.split_text(node, &[at]);
                    link_nodes.push(parts[0]);
                    remaining = parts.get(1).copied();
                }
            }
            offset += len;
        }
        let selection = cx.get_selection().cloned();
        let selected_text = selection.as_ref().and_then(|s| {
            cx.selection_nodes_of(s)
                .into_iter()
                .find(|k| cx.node(*k).is_text())
        });
        let content = cx.get_text_content(first_link_text);
        let text = cx.create_text_node(&content);
        copy_text_format(cx, first_link_text, text);
        let mut children = vec![text];
        children.extend(link_nodes);
        cx.append(link, &children);
        // The caret is not kept when it was in the first text node: put it
        // back.
        if selected_text == Some(first_link_text) {
            match &selection {
                Some(Selection::Range(r)) => {
                    cx.select(text, Some(r.anchor.offset), Some(r.focus.offset))
                }
                Some(Selection::Node(_)) => {
                    let len = cx.get_text_content(text).len();
                    cx.select(text, Some(0), Some(len));
                }
                _ => {}
            }
        }
        cx.replace(first_link_text, link, false);
        return remaining;
    }
    None
}

fn is_live_auto_link(cx: &Cx, node: Option<NodeKey>) -> bool {
    node.is_some_and(|n| cx.is_auto_link_node(n) && !link_fields(cx, n).is_unlinked)
}

fn link_fields(cx: &Cx, node: NodeKey) -> &super::node::LinkFields {
    cx.node(node).link().expect("a link node")
}

/// $handleLinkCreation.
fn handle_link_creation(
    cx: &mut Cx,
    nodes: Vec<NodeKey>,
    matchers: &[LinkMatcher],
    on_change: &dyn Fn(Option<&str>, Option<&str>),
    separator: &Separator,
) {
    if nodes
        .iter()
        .any(|&n| is_live_auto_link(cx, cx.get_parent(n)))
    {
        return;
    }
    let mut current = nodes;
    let initial: String = current.iter().map(|&n| cx.get_text_content(n)).collect();
    let initial_units = units(&initial);
    let mut text = initial.clone();
    let mut invalid_match_end = 0;
    while let Some(found) = find_first_match(&text, matchers) {
        let byte_end = found.result.index + found.result.length;
        let valid = is_content_around_valid(
            cx,
            invalid_match_end + found.start,
            invalid_match_end + found.end,
            separator,
            &initial_units,
            &current,
        );
        if valid {
            let (matching_offset, matching, after) = extract_matching_nodes(
                cx,
                &current,
                invalid_match_end + found.start,
                invalid_match_end + found.end,
            );
            if matching
                .iter()
                .any(|&n| is_live_auto_link(cx, cx.get_parent(n)))
            {
                invalid_match_end += found.end;
                text = text[byte_end..].to_string();
                continue;
            }
            let start = invalid_match_end + found.start - matching_offset;
            let end = invalid_match_end + found.end - matching_offset;
            let remaining = create_auto_link(cx, &matching, start, end, &found.result);
            current = match remaining {
                Some(r) => std::iter::once(r).chain(after).collect(),
                None => after,
            };
            on_change(Some(&found.result.url), None);
            invalid_match_end = 0;
        } else {
            invalid_match_end += found.end;
        }
        text = text[byte_end..].to_string();
    }
}

/// handleLinkEdit: an auto link whose text no longer matches in full, or
/// whose neighbours break its boundary, turns back into text; otherwise its
/// URL and attributes follow the match.
fn handle_link_edit(
    cx: &mut Cx,
    link: NodeKey,
    matchers: &[LinkMatcher],
    on_change: &dyn Fn(Option<&str>, Option<&str>),
    separator: &Separator,
) {
    let unlink = |cx: &mut Cx| {
        let url = link_fields(cx, link).url.clone();
        replace_with_children(cx, link);
        on_change(None, Some(&url));
    };
    let children = cx.get_children(link);
    if children
        .iter()
        .any(|&c| !cx.node(c).is_text() || !cx.is_simple_text(c))
    {
        unlink(cx);
        return;
    }
    let text = cx.get_text_content(link);
    let found = find_first_match(&text, matchers);
    let Some(found) = found.filter(|f| f.result.text == text) else {
        unlink(cx);
        return;
    };
    if !is_previous_node_valid(cx, link, separator) || !is_next_node_valid(cx, link, separator) {
        unlink(cx);
        return;
    }
    let url = link_fields(cx, link).url.clone();
    if url != found.result.url {
        cx.link_set_url(link, &found.result.url);
        on_change(Some(&found.result.url), Some(&url));
    }
    if let Some(attrs) = &found.result.attributes {
        // linkNode.getRel() !== attributes.rel, then setRel(rel || null): an
        // attribute left out is never equal, so it is written as null.
        let current = link_fields(cx, link).clone();
        let differs = |own: &Option<String>, want: &Option<Option<String>>| match want {
            None => true,
            Some(want) => own != want,
        };
        let value = |want: &Option<Option<String>>| -> Option<String> {
            want.clone().flatten().filter(|v| !v.is_empty())
        };
        if differs(&current.rel, &attrs.rel) {
            cx.link_set_rel(link, value(&attrs.rel).as_deref());
        }
        if differs(&current.target, &attrs.target) {
            cx.link_set_target(link, value(&attrs.target).as_deref());
        }
        if differs(&current.title, &attrs.title) {
            cx.link_set_title(link, value(&attrs.title).as_deref());
        }
    }
}

/// handleBadNeighbors: text typed right after or before an auto link that
/// breaks its boundary unlinks it, or extends it by a top-level domain.
fn handle_bad_neighbors(
    cx: &mut Cx,
    text_node: NodeKey,
    matchers: &[LinkMatcher],
    on_change: &dyn Fn(Option<&str>, Option<&str>),
    separator: &Separator,
) {
    let parent = cx.get_parent(text_node);
    let previous = cx.get_previous_sibling(text_node);
    let next = cx.get_next_sibling(text_node);
    let text = cx.get_text_content(text_node);
    if is_live_auto_link(cx, parent) {
        return;
    }
    if let Some(prev) = previous.filter(|&p| is_live_auto_link(cx, Some(p)))
        && cx.get_previous_sibling(text_node) == Some(prev)
        && cx.get_parent(text_node) == cx.get_parent(prev)
    {
        if !starts_with_separator(&text, separator) {
            let url = link_fields(cx, prev).url.clone();
            replace_with_children(cx, prev);
            on_change(None, Some(&url));
            return;
        }
        let is_email = link_fields(cx, prev).url.starts_with("mailto:");
        if starts_with_tld(&text, is_email) {
            let combined = cx.get_text_content(prev) + &text;
            if find_first_match(&combined, matchers).is_some_and(|f| f.result.text == combined) {
                cx.append(prev, &[text_node]);
                handle_link_edit(cx, prev, matchers, on_change, separator);
                let url = link_fields_or_none(cx, prev);
                on_change(None, url.as_deref());
            }
        }
    }
    if let Some(nx) = next.filter(|&n| is_live_auto_link(cx, Some(n)))
        && !ends_with_separator(&text, separator)
        && cx.get_next_sibling(text_node) == Some(nx)
        && cx.get_parent(text_node) == cx.get_parent(nx)
    {
        let url = link_fields(cx, nx).url.clone();
        replace_with_children(cx, nx);
        on_change(None, Some(&url));
    }
}

/// The URL of a link that may have been unlinked since (Lexical reads the
/// latest version of a removed node, which keeps its URL).
fn link_fields_or_none(cx: &Cx, node: NodeKey) -> Option<String> {
    cx.get_node_by_key(node)
        .and_then(|n| n.link())
        .map(|l| l.url.clone())
}

/// replaceWithChildren: moves an element's children out after it and
/// removes it.
fn replace_with_children(cx: &mut Cx, node: NodeKey) {
    let children = cx.get_children(node);
    for &child in children.iter().rev() {
        cx.insert_after(node, child);
    }
    cx.remove(node);
}

/// getTextNodesToMatch: the text node and the simple text nodes after it, up
/// to one holding white space.
fn text_nodes_to_match(cx: &Cx, text_node: NodeKey) -> Vec<NodeKey> {
    let mut out = vec![text_node];
    let mut next = cx.get_next_sibling(text_node);
    while let Some(n) = next {
        if !cx.node(n).is_text() || !cx.is_simple_text(n) {
            break;
        }
        out.push(n);
        if crate::markdown::js::has_whitespace(&cx.get_text_content(n)) {
            break;
        }
        next = cx.get_next_sibling(n);
    }
    out
}

/// registerAutoLink(editor, config): the text transform that makes, updates
/// and removes auto links, and the unlink toggle of TOGGLE_LINK_COMMAND.
pub fn register_auto_link(editor: &Editor, config: AutoLinkConfig) -> Unregister {
    let config = Rc::new(config);
    let transform = {
        let config = config.clone();
        editor.register_node_transform("text", move |cx: &mut Cx, text_node: NodeKey| {
            let on_change = |url: Option<&str>, prev: Option<&str>| {
                for handler in &config.change_handlers {
                    handler(url, prev);
                }
            };
            let matchers = &config.matchers;
            let separator = &config.separator;
            let parent = cx.get_parent_or_throw(text_node);
            let previous = cx.get_previous_sibling(text_node);
            if cx.is_auto_link_node(parent) {
                handle_link_edit(cx, parent, matchers, &on_change, separator);
            } else if !cx.is_link_node(parent)
                && !config.exclude_parents.iter().any(|p| p(cx, parent))
            {
                if cx.is_simple_text(text_node)
                    && (starts_with_separator(&cx.get_text_content(text_node), separator)
                        || !previous.is_some_and(|p| cx.is_auto_link_node(p)))
                {
                    let nodes = text_nodes_to_match(cx, text_node);
                    handle_link_creation(cx, nodes, matchers, &on_change, separator);
                }
                handle_bad_neighbors(cx, text_node, matchers, &on_change, separator);
            }
        })
    };
    let unlink = editor.register_command(
        &TOGGLE_LINK_COMMAND,
        |cx: &mut Cx, payload| {
            if payload.url.is_some() || cx.range_selection().is_none() {
                return false;
            }
            for node in cx.selection_extract() {
                if let Some(parent) = cx.get_parent(node)
                    && cx.is_auto_link_node(parent)
                {
                    let unlinked = link_fields(cx, parent).is_unlinked;
                    cx.auto_link_set_is_unlinked(parent, !unlinked);
                    cx.mark_dirty(parent);
                }
            }
            false
        },
        COMMAND_PRIORITY_LOW,
    );
    merge_register(vec![transform, unlink])
}

/// Whether the editor registers AutoLinkNode (useAutoLink's check).
pub fn has_auto_link_node(editor: &Editor) -> bool {
    editor.has_node(NodeType::AutoLink.builtin_name())
}
