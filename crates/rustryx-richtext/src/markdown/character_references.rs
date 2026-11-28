//! The stand-in passes the import runs on Markdown source before Lexical's
//! transformers read it, and the restores after: links core Markdown
//! refuses, images, code spans, backslash escapes, parentheses in link
//! destinations and character references each become private-use
//! characters that Lexical reads as plain text, and come back as the literal
//! or decoded text afterwards (spec AST-061 FR7, DEC-5; AST-062 FR3). The
//! decoder is core Markdown's ([rustryx_markdown::decode_markdown_character_references]).
//!
//! Upstream: packages/richtext/src/markdownCharacterReferences.ts.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use rustryx_markdown::ast::Phrasing;
use rustryx_markdown::{ParseOptions, decode_markdown_character_references, parse_inline_ast};
use serde_json::Value;

use super::js::{self, char_at, is_js_whitespace};
use super::util::NodeKinds;
use crate::lexical::{Cx, NodeKey, StateConfig, TextFormatType, TextMode};

/// What a stand-in replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StandIn {
    /// A character reference as written.
    Reference(String),
    /// An escaped &.
    Ampersand,
    /// A backslash-escaped character.
    Escape(char),
    /// A backslash in code.
    Backslash,
    /// Text kept as written.
    Literal(String),
}

/// What each stand-in replaced.
pub type StandIns = HashMap<char, StandIn>;

/// Markdown with stand-ins, and what each stands for.
#[derive(Clone, Debug, Default)]
pub struct ProtectedMarkdown {
    /// The source with stand-ins in place.
    pub markdown: String,
    /// What each stand-in replaced.
    pub stand_ins: StandIns,
}

const PRIVATE_USE_RANGES: [(u32, u32); 3] =
    [(0xE000, 0xF8FF), (0xF0000, 0xFFFFD), (0x100000, 0x10FFFD)];

/// absentCharacters: the private-use characters that do not occur in a
/// text, in order.
pub struct AbsentCharacters {
    present: HashSet<char>,
    range: usize,
    next: u32,
}

impl Iterator for AbsentCharacters {
    type Item = char;
    fn next(&mut self) -> Option<char> {
        while self.range < PRIVATE_USE_RANGES.len() {
            let (first, last) = PRIVATE_USE_RANGES[self.range];
            if self.next < first {
                self.next = first;
            }
            while self.next <= last {
                let c = char::from_u32(self.next).expect("private use");
                self.next += 1;
                if !self.present.contains(&c) {
                    return Some(c);
                }
            }
            self.range += 1;
        }
        None
    }
}

/// absentCharacters(text).
pub fn absent_characters(text: &str) -> AbsentCharacters {
    AbsentCharacters {
        present: text.chars().collect(),
        range: 0,
        next: 0,
    }
}

fn fence_open(line: &str) -> Option<&str> {
    // /^ {0,3}(\x60{3,}|~{3,})/
    let spaces = line.bytes().take(4).take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return None;
    }
    let rest = &line[spaces..];
    let c = rest.bytes().next()?;
    if c != b'\x60' && c != b'~' {
        return None;
    }
    let run = rest.bytes().take_while(|&b| b == c).count();
    (run >= 3).then(|| &rest[..run])
}

/// Whether line closes a fence of marker (/^ {0,3}M{n,}[ \t]*$/).
fn closes_fence(line: &str, marker: &str) -> bool {
    let c = marker.as_bytes()[0];
    let spaces = line.bytes().take(4).take_while(|&b| b == b' ').count();
    if spaces > 3 {
        return false;
    }
    let rest = &line[spaces..];
    let run = rest.bytes().take_while(|&b| b == c).count();
    run >= marker.len() && rest[run..].bytes().all(|b| b == b' ' || b == b'\t')
}

type Ranges = Vec<(usize, usize)>;

/// The fenced code blocks of text, and its code spans, each in order.
fn code_ranges_by_kind(text: &str) -> (Ranges, Ranges) {
    let mut ranges: Ranges = Vec::new();
    let mut line_start = 0;
    let mut fence: Option<(String, usize)> = None;
    loop {
        let line_end = text[line_start..].find('\n').map(|i| line_start + i);
        let end = line_end.unwrap_or(text.len());
        let line = &text[line_start..end];
        match &fence {
            None => {
                if let Some(open) = fence_open(line) {
                    fence = Some((open.to_string(), line_start));
                }
            }
            Some((marker, start)) => {
                if closes_fence(line, marker) {
                    ranges.push((*start, end));
                    fence = None;
                }
            }
        }
        match line_end {
            None => break,
            Some(e) => line_start = e + 1,
        }
    }
    if let Some((_, start)) = fence {
        ranges.push((start, text.len()));
    }
    let fenced_count = ranges.len();
    let b = text.as_bytes();
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut index = 0;
    let mut fence_index = 0;
    while index < b.len() {
        if let Some(&(s, e)) = ranges.get(fence_index)
            && index >= s
        {
            index = e;
            fence_index += 1;
            continue;
        }
        if b[index] == b'\x60' {
            let mut end = index;
            while end < b.len() && b[end] == b'\x60' {
                end += 1;
            }
            runs.push((index, end - index));
            index = end;
            continue;
        }
        index += 1;
    }
    let mut by_length: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(start, length) in &runs {
        by_length.entry(length).or_default().push(start);
    }
    let next_run_after = |length: usize, after: usize| -> Option<usize> {
        let starts = by_length.get(&length)?;
        let i = starts.partition_point(|&s| s < after);
        starts.get(i).copied()
    };
    let mut resume_at = 0;
    for &(start, length) in &runs {
        if start < resume_at {
            continue;
        }
        let mut backslashes = 0;
        while start > backslashes && b[start - 1 - backslashes] == b'\\' {
            backslashes += 1;
        }
        let escaped = backslashes % 2 == 1;
        let open_start = if escaped { start + 1 } else { start };
        let open_length = if escaped { length - 1 } else { length };
        if open_length == 0 {
            continue;
        }
        let Some(closer) = next_run_after(open_length, start + length) else {
            continue;
        };
        ranges.push((open_start, closer + open_length));
        resume_at = closer + open_length;
    }
    let mut spans: Ranges = ranges.split_off(fenced_count);
    spans.sort_by_key(|r| r.0);
    (ranges, spans)
}

/// codeRanges: fenced code and code spans, by start.
fn code_ranges(text: &str) -> Ranges {
    let (fenced, spans) = code_ranges_by_kind(text);
    let mut all: Ranges = fenced.into_iter().chain(spans).collect();
    all.sort_by_key(|r| r.0);
    all
}

/// Hands out stand-ins, one per key.
struct StandInPool {
    available: AbsentCharacters,
    by_key: HashMap<String, char>,
    stand_ins: StandIns,
}

impl StandInPool {
    fn new(text: &str) -> Self {
        Self {
            available: absent_characters(text),
            by_key: HashMap::new(),
            stand_ins: HashMap::new(),
        }
    }

    fn get(&mut self, key: &str, value: StandIn) -> Option<char> {
        if let Some(&c) = self.by_key.get(key) {
            return Some(c);
        }
        let c = self.available.next()?;
        self.by_key.insert(key.to_string(), c);
        self.stand_ins.insert(c, value);
        Some(c)
    }
}

/// protectBackslashEscapes: every backslash escape outside code becomes a
/// stand-in for the escaped character, and every backslash in code one for
/// itself (except before |, which a table reads first).
pub fn protect_backslash_escapes(markdown: &str) -> ProtectedMarkdown {
    if !markdown.contains('\\') {
        return ProtectedMarkdown {
            markdown: markdown.to_string(),
            stand_ins: HashMap::new(),
        };
    }
    let mut pool = StandInPool::new(markdown);
    let code = code_ranges(markdown);
    let mut output = String::with_capacity(markdown.len());
    let mut copied = 0;
    let mut code_index = 0;
    let mut index = markdown.find('\\');
    while let Some(i) = index {
        while code.get(code_index).is_some_and(|r| r.1 <= i) {
            code_index += 1;
        }
        let character = char_at(markdown, i + 1);
        let in_code = code.get(code_index).is_some_and(|r| r.0 <= i);
        if in_code && character == Some('|') {
            index = markdown
                .get(i + 2..)
                .and_then(|s| s.find('\\'))
                .map(|j| i + 2 + j);
            continue;
        }
        let is_escape = !in_code && character.is_some_and(|c| c.is_ascii_punctuation());
        if in_code || is_escape {
            let stand_in = if in_code {
                pool.get("code", StandIn::Backslash)
            } else {
                let c = character.expect("an escaped character");
                pool.get(&format!("escape:{c}"), StandIn::Escape(c))
            };
            let Some(stand_in) = stand_in else {
                break;
            };
            output.push_str(&markdown[copied..i]);
            output.push(stand_in);
            copied = i + if in_code { 1 } else { 2 };
            index = markdown[copied..].find('\\').map(|j| copied + j);
            continue;
        }
        index = markdown[i + 1..].find('\\').map(|j| i + 1 + j);
    }
    output.push_str(&markdown[copied..]);
    ProtectedMarkdown {
        markdown: output,
        stand_ins: pool.stand_ins,
    }
}

/// pairedDelimiters: for each [, ], ( and ) outside code and not escaped,
/// the index of the one it pairs with by nesting; -1 for the rest.
fn paired_delimiters(text: &str, code: &[(usize, usize)]) -> Vec<isize> {
    let b = text.as_bytes();
    let mut pair = vec![-1isize; b.len()];
    let mut brackets: Vec<usize> = Vec::new();
    let mut parentheses: Vec<usize> = Vec::new();
    let mut code_index = 0;
    let mut index = 0;
    while index < b.len() {
        while code_index < code.len() && code[code_index].1 <= index {
            code_index += 1;
        }
        if code_index < code.len() && code[code_index].0 <= index {
            index = code[code_index].1;
            continue;
        }
        let c = b[index];
        let open = match c {
            b']' => brackets.pop(),
            b')' => parentheses.pop(),
            _ => None,
        };
        if c == b'\\' {
            index += 1;
        } else if c == b'[' {
            brackets.push(index);
        } else if c == b'(' {
            parentheses.push(index);
        } else if let Some(open) = open {
            pair[index] = open as isize;
            pair[open] = index as isize;
        }
        index += 1;
    }
    pair
}

/// Where an angle-bracket destination after open (the "(") ends.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum AngleEnd {
    At(usize),
    Refused,
    NotAngle,
}

fn skip_whitespace(text: &str, mut index: usize) -> usize {
    while let Some(c) = char_at(text, index)
        && is_js_whitespace(c)
    {
        index += c.len_utf8();
    }
    index
}

fn angle_destination_end(text: &str, open: usize) -> AngleEnd {
    let b = text.as_bytes();
    let mut index = open + 1;
    while index < b.len() && (b[index] == b' ' || b[index] == b'\t') {
        index += 1;
    }
    if b.get(index) != Some(&b'<') {
        return AngleEnd::NotAngle;
    }
    index += 1;
    while index < b.len() {
        let c = b[index];
        if c == b'\\' && b.get(index + 1) != Some(&b'\n') && b.get(index + 1) != Some(&b'\r') {
            index += 1;
        } else if c == b'\n' || c == b'\r' || c == b'<' {
            return AngleEnd::Refused;
        } else if c == b'>' {
            break;
        }
        index += 1;
    }
    if index >= b.len() {
        return AngleEnd::Refused;
    }
    index += 1;
    index = skip_whitespace(text, index);
    let quote = b.get(index).copied();
    if matches!(quote, Some(b'"' | b'\'' | b'(')) {
        let quote = quote.expect("checked");
        let closer = if quote == b'(' { b')' } else { quote };
        index += 1;
        while index < b.len() && b[index] != closer {
            if b[index] == b'\\' {
                index += 1;
            } else if quote == b'(' && b[index] == b'(' {
                return AngleEnd::Refused;
            }
            index += 1;
        }
        index += 1;
        index = skip_whitespace(text, index);
    }
    if b.get(index) == Some(&b')') {
        AngleEnd::At(index)
    } else {
        AngleEnd::Refused
    }
}

fn parse_inline(source: &str) -> Vec<Phrasing> {
    parse_inline_ast(source, &ParseOptions::default())
}

/// Whether core parses source as one text node holding exactly source.
fn parses_as_its_own_text(source: &str) -> bool {
    matches!(parse_inline(source).as_slice(), [Phrasing::Text(t)] if t.value == source)
}

fn core_refuses_destination(destination: &str) -> bool {
    parses_as_its_own_text(&format!("[x]({destination})"))
}

/// coreRefusesUrl: whether core Markdown refuses a link to url, a
/// destination already decoded.
pub fn core_refuses_url(url: &str) -> bool {
    if url.contains(['\n', '\r']) {
        return true;
    }
    let mut escaped = String::with_capacity(url.len());
    for c in url.chars() {
        match c {
            '<' => escaped.push_str("%3C"),
            '>' => escaped.push_str("%3E"),
            '\\' | '(' | ')' | '&' | '[' | ']' | '"' | '\'' => {
                escaped.push('\\');
                escaped.push(c);
            }
            _ => escaped.push(c),
        }
    }
    core_refuses_destination(&if js::has_whitespace(url) {
        format!("<{escaped}>")
    } else {
        escaped
    })
}

fn find_from(text: &str, needle: &str, from: usize) -> Option<usize> {
    text.get(from..)?.find(needle).map(|i| from + i)
}

/// protectRefusedLinks: each inline link whose destination core refuses
/// keeps from becoming a link: whole, as text, where core shows its source;
/// by its "(" alone where core reads no link there.
pub fn protect_refused_links(markdown: &str) -> ProtectedMarkdown {
    let mut stand_ins = HashMap::new();
    if !markdown.contains("](") {
        return ProtectedMarkdown {
            markdown: markdown.to_string(),
            stand_ins,
        };
    }
    let pair = paired_delimiters(markdown, &code_ranges(markdown));
    let mut refused: Vec<(usize, usize, bool)> = Vec::new();
    let mut probed_to: isize = -1;
    let mut found = markdown.find("](");
    while let Some(index) = found {
        found = find_from(markdown, "](", index + 1);
        let open = pair[index];
        let angle = angle_destination_end(markdown, index + 1);
        let close = match angle {
            AngleEnd::At(i) => i as isize,
            _ => pair[index + 1],
        };
        if (index as isize) < probed_to || open == -1 || close == -1 {
            continue;
        }
        probed_to = close;
        let (open, close) = (open as usize, close as usize);
        if !core_refuses_destination(&markdown[index + 2..close]) {
            continue;
        }
        let source = &markdown[open..close + 1];
        if parses_as_its_own_text(source) {
            while refused.last().is_some_and(|r| r.0 >= open) {
                refused.pop();
            }
            refused.push((open, close + 1, true));
        } else {
            refused.push((index + 1, index + 2, false));
        }
    }
    if refused.is_empty() {
        return ProtectedMarkdown {
            markdown: markdown.to_string(),
            stand_ins,
        };
    }
    let mut available = absent_characters(markdown);
    let mut output = String::with_capacity(markdown.len());
    let mut copied = 0;
    for (start, end, whole) in refused {
        let Some(next) = available.next() else {
            break;
        };
        if start < copied {
            break;
        }
        stand_ins.insert(
            next,
            if whole {
                StandIn::Literal(markdown[start..end].to_string())
            } else {
                StandIn::Escape('(')
            },
        );
        output.push_str(&markdown[copied..start]);
        output.push(next);
        copied = end;
    }
    output.push_str(&markdown[copied..]);
    ProtectedMarkdown {
        markdown: output,
        stand_ins,
    }
}

thread_local! {
    static IMAGE_SOURCE_STATE: Rc<StateConfig<bool>> =
        StateConfig::new("astryxMdImage", |v| matches!(v, Some(Value::Bool(true))), |b| Value::Bool(*b));
}

/// imageSourceState ('astryxMdImage'): marks text that holds one image's
/// Markdown source.
pub fn image_source_state() -> Rc<StateConfig<bool>> {
    IMAGE_SOURCE_STATE.with(Rc::clone)
}

/// $isImageSource: whether node is text holding an image's source.
pub fn is_image_source(cx: &Cx, node: NodeKey) -> bool {
    cx.is_text_node(Some(node)) && cx.get_state(node, &image_source_state())
}

/// Images and the source each stand-in replaced.
#[derive(Clone, Debug, Default)]
pub struct ProtectedImages {
    /// The source with stand-ins in place.
    pub markdown: String,
    /// Each stand-in's image source.
    pub images: HashMap<char, String>,
}

/// protectImages: every image outside code becomes a stand-in for its whole
/// source.
pub fn protect_images(markdown: &str) -> ProtectedImages {
    let mut images = HashMap::new();
    if !markdown.contains("![") {
        return ProtectedImages {
            markdown: markdown.to_string(),
            images,
        };
    }
    let b = markdown.as_bytes();
    let pair = paired_delimiters(markdown, &code_ranges(markdown));
    let mut found: Vec<(usize, usize)> = Vec::new();
    let mut next_start = markdown.find("![");
    while let Some(start) = next_start {
        next_start = find_from(markdown, "![", start + 1);
        let open = start + 1;
        let text_close = pair[open];
        if text_close == -1 || (text_close as usize) < open {
            continue;
        }
        let text_close = text_close as usize;
        if found.last().is_some_and(|f| start < f.1) {
            continue;
        }
        let mut backslashes = 0;
        while start > backslashes && b[start - 1 - backslashes] == b'\\' {
            backslashes += 1;
        }
        if backslashes % 2 == 1 {
            continue;
        }
        let after = b.get(text_close + 1).copied();
        if after == Some(b'(') {
            let angle = angle_destination_end(markdown, text_close + 1);
            let close = match angle {
                AngleEnd::At(i) => i as isize,
                _ => pair[text_close + 1],
            };
            if close == -1 || angle == AngleEnd::Refused {
                continue;
            }
            let close = close as usize;
            if !matches!(
                parse_inline(&markdown[start..close + 1]).as_slice(),
                [Phrasing::Image(_)]
            ) {
                continue;
            }
            found.push((start, close + 1));
        } else if after == Some(b'[') && pair[text_close + 1] > (text_close + 1) as isize {
            found.push((start, pair[text_close + 1] as usize + 1));
        } else {
            found.push((start, text_close + 1));
        }
    }
    if found.is_empty() {
        return ProtectedImages {
            markdown: markdown.to_string(),
            images,
        };
    }
    let mut available = absent_characters(markdown);
    let mut output = String::with_capacity(markdown.len());
    let mut copied = 0;
    for (start, end) in found {
        let Some(next) = available.next() else {
            break;
        };
        images.insert(next, markdown[start..end].to_string());
        output.push_str(&markdown[copied..start]);
        output.push(next);
        copied = end;
    }
    output.push_str(&markdown[copied..]);
    ProtectedImages {
        markdown: output,
        images,
    }
}

/// Splits every text node under node at each stand-in in map, and calls f
/// on each piece that is a stand-in.
fn split_at_stand_ins<V>(
    cx: &mut Cx,
    node: NodeKey,
    map: &HashMap<char, V>,
    mut f: impl FnMut(&mut Cx, NodeKey, &V),
) {
    for text in cx.get_all_text_nodes(node) {
        let content = cx.get_text_content(text);
        let mut offsets: Vec<usize> = Vec::new();
        for (offset, c) in content.char_indices() {
            if map.contains_key(&c) {
                offsets.push(offset);
                offsets.push(offset + c.len_utf8());
            }
        }
        if offsets.is_empty() {
            continue;
        }
        let cuts: Vec<usize> = offsets
            .into_iter()
            .filter(|&p| p > 0 && p < content.len())
            .collect();
        let pieces = cx.split_text(text, &cuts);
        for piece in pieces {
            let piece_text = cx.get_text_content(piece);
            let mut chars = piece_text.chars();
            if let (Some(c), None) = (chars.next(), chars.next())
                && let Some(value) = map.get(&c)
            {
                f(cx, piece, value);
            }
        }
    }
}

/// $restoreImages: each image's source back where its stand-in sits, as
/// token text marked as an image's source.
pub fn restore_images(cx: &mut Cx, node: NodeKey, images: &HashMap<char, String>) {
    if images.is_empty() {
        return;
    }
    split_at_stand_ins(cx, node, images, |cx, piece, source| {
        cx.set_text_content(piece, source);
        cx.text_set_mode(piece, TextMode::Token);
        cx.set_state(piece, &image_source_state(), true);
    });
}

/// $unwrapRefusedLinks: takes every link under node whose URL core refuses
/// out of its link, leaving its text.
pub fn unwrap_refused_links(cx: &mut Cx, node: NodeKey) {
    for d in cx.dfs(Some(node), None) {
        let key = d.node;
        if cx.has_node(key) && cx.is_link(Some(key)) && core_refuses_url(cx.link_get_url(key)) {
            for child in cx.get_children(key) {
                cx.insert_before(key, child);
            }
            cx.remove(key);
        }
    }
}

/// protectLinkDestinationParentheses: every parenthesis inside an inline
/// link destination, outside code, becomes a stand-in for itself.
pub fn protect_link_destination_parentheses(markdown: &str) -> ProtectedMarkdown {
    let mut stand_ins = HashMap::new();
    if !markdown.contains("](") {
        return ProtectedMarkdown {
            markdown: markdown.to_string(),
            stand_ins,
        };
    }
    let b = markdown.as_bytes();
    let code = code_ranges(markdown);
    let mut inner: Vec<usize> = Vec::new();
    let mut code_index = 0;
    let mut found = markdown.find("](");
    while let Some(index) = found {
        while code.get(code_index).is_some_and(|r| r.1 <= index) {
            code_index += 1;
        }
        if let Some(&(s, e)) = code.get(code_index)
            && s <= index
        {
            found = find_from(markdown, "](", e);
            continue;
        }
        let mut parentheses: Vec<usize> = Vec::new();
        let mut depth: i64 = 1;
        let mut position = index + 2;
        let mut is_link = b.get(position) != Some(&b'<');
        while is_link && position < b.len() {
            let c = char_at(markdown, position).expect("in bounds");
            if is_js_whitespace(c) {
                is_link = depth == 1;
                break;
            }
            if c == '(' {
                depth += 1;
                parentheses.push(position);
            } else if c == ')' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                parentheses.push(position);
            }
            position += c.len_utf8();
        }
        if is_link && depth <= 1 {
            inner.extend(parentheses);
        }
        found = find_from(markdown, "](", position + 1);
    }
    if inner.is_empty() {
        return ProtectedMarkdown {
            markdown: markdown.to_string(),
            stand_ins,
        };
    }
    let mut available = absent_characters(markdown);
    let mut by_character: HashMap<u8, char> = HashMap::new();
    let mut output = String::with_capacity(markdown.len());
    let mut copied = 0;
    for position in inner {
        let c = b[position];
        let stand_in = match by_character.get(&c) {
            Some(&s) => Some(s),
            None => available.next().inspect(|&s| {
                by_character.insert(c, s);
                stand_ins.insert(s, StandIn::Escape(c as char));
            }),
        };
        let Some(stand_in) = stand_in else {
            break;
        };
        output.push_str(&markdown[copied..position]);
        output.push(stand_in);
        copied = position + 1;
    }
    output.push_str(&markdown[copied..]);
    ProtectedMarkdown {
        markdown: output,
        stand_ins,
    }
}

/// Code spans a stand-in pass replaced.
#[derive(Clone, Debug, Default)]
pub struct ProtectedCodeSpans {
    /// The source with stand-ins in place.
    pub markdown: String,
    /// Each stand-in's code.
    pub spans: HashMap<char, String>,
    /// Stand-ins for backticks in link destinations and titles.
    pub stand_ins: StandIns,
}

fn has_unescaped_pipe(text: &str) -> bool {
    let b = text.as_bytes();
    let mut index = text.find('|');
    while let Some(i) = index {
        let mut backslashes = 0;
        while i > backslashes && b[i - 1 - backslashes] == b'\\' {
            backslashes += 1;
        }
        if backslashes % 2 == 0 {
            return true;
        }
        index = find_from(text, "|", i + 1);
    }
    false
}

fn is_delimiter_cell(cell: &str) -> bool {
    // /^:?-+:?$/
    let cell = cell.strip_prefix(':').unwrap_or(cell);
    let cell = cell.strip_suffix(':').unwrap_or(cell);
    !cell.is_empty() && cell.bytes().all(|b| b == b'-')
}

fn is_table_delimiter_row(line: &str) -> bool {
    let mut body = js::trim(line);
    if let Some(rest) = body.strip_prefix('|') {
        body = rest;
    }
    if let Some(rest) = body.strip_suffix('|') {
        body = rest;
    }
    body.split('|')
        .all(|cell| is_delimiter_cell(js::trim(cell)))
}

fn link_target_ranges(markdown: &str, code: &[(usize, usize)]) -> Ranges {
    let mut ranges = Vec::new();
    if !markdown.contains("](") {
        return ranges;
    }
    let pair = paired_delimiters(markdown, code);
    let mut found = markdown.find("](");
    while let Some(index) = found {
        found = find_from(markdown, "](", index + 1);
        let close = match angle_destination_end(markdown, index + 1) {
            AngleEnd::At(i) => i as isize,
            _ => pair[index + 1],
        };
        if pair[index] != -1 && close != -1 {
            ranges.push((index + 1, close as usize + 1));
        }
    }
    ranges
}

fn table_row_ranges(markdown: &str) -> Ranges {
    let mut ranges = Vec::new();
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut starts = Vec::with_capacity(lines.len());
    let mut offset = 0;
    for line in &lines {
        starts.push(offset);
        offset += line.len() + 1;
    }
    let mut index = 1;
    while index < lines.len() {
        let line = lines[index];
        if line.contains('|') && is_table_delimiter_row(line) && lines[index - 1].contains('|') {
            let mut end = index + 1;
            while end < lines.len() && !js::trim(lines[end]).is_empty() {
                end += 1;
            }
            ranges.push((starts[index - 1], starts[end - 1] + lines[end - 1].len()));
            index = end;
        }
        index += 1;
    }
    ranges
}

/// Whether positions asked in order lie in ranges sorted by start.
struct Cursor<'a> {
    ranges: &'a [(usize, usize)],
    next: usize,
    covered_to: Option<usize>,
}

impl Cursor<'_> {
    fn contains(&mut self, position: usize) -> bool {
        while self.next < self.ranges.len() && self.ranges[self.next].0 <= position {
            let end = self.ranges[self.next].1;
            self.covered_to = Some(self.covered_to.map_or(end, |c| c.max(end)));
            self.next += 1;
        }
        self.covered_to.is_some_and(|c| position < c)
    }
}

/// protectCodeSpans: each code span outside fenced code becomes a stand-in
/// for its code (as core reads it), and each backtick in a link's
/// destination or title one for itself.
pub fn protect_code_spans(markdown: &str) -> ProtectedCodeSpans {
    let mut spans = HashMap::new();
    let mut stand_ins = HashMap::new();
    if !markdown.contains('\x60') {
        return ProtectedCodeSpans {
            markdown: markdown.to_string(),
            spans,
            stand_ins,
        };
    }
    let (fenced, code_spans) = code_ranges_by_kind(markdown);
    let all: Ranges = fenced.iter().chain(code_spans.iter()).copied().collect();
    let targets = link_target_ranges(markdown, &all);
    let rows = table_row_ranges(markdown);
    let mut in_target = Cursor {
        ranges: &targets,
        next: 0,
        covered_to: None,
    };
    let mut in_row = Cursor {
        ranges: &rows,
        next: 0,
        covered_to: None,
    };
    let mut replacements: Vec<(usize, usize, Option<String>)> = Vec::new();
    for &(start, end) in &code_spans {
        let source = &markdown[start..end];
        let is_in_row = in_row.contains(start);
        if in_target.contains(start) || (is_in_row && has_unescaped_pipe(source)) {
            continue;
        }
        if let [Phrasing::InlineCode(code)] = parse_inline(source).as_slice() {
            replacements.push((start, end, Some(code.value.clone())));
        }
    }
    for &(from, to) in &targets {
        let mut index = find_from(markdown, "\x60", from);
        while let Some(i) = index.filter(|&i| i < to) {
            replacements.push((i, i + 1, None));
            index = find_from(markdown, "\x60", i + 1);
        }
    }
    replacements.sort_by_key(|r| r.0);
    let mut available = absent_characters(markdown);
    let mut output = String::with_capacity(markdown.len());
    let mut copied = 0;
    for (start, end, content) in replacements {
        if start < copied {
            continue;
        }
        let Some(next) = available.next() else {
            break;
        };
        match content {
            None => {
                stand_ins.insert(next, StandIn::Literal("\x60".to_string()));
            }
            Some(code) => {
                spans.insert(next, code);
            }
        }
        output.push_str(&markdown[copied..start]);
        output.push(next);
        copied = end;
    }
    output.push_str(&markdown[copied..]);
    ProtectedCodeSpans {
        markdown: output,
        spans,
        stand_ins,
    }
}

/// $restoreCodeSpans: each code span back where its stand-in sits, as text
/// with the code format (in a table cell, \| in code is |).
pub fn restore_code_spans(cx: &mut Cx, node: NodeKey, spans: &HashMap<char, String>) {
    if spans.is_empty() {
        return;
    }
    split_at_stand_ins(cx, node, spans, |cx, piece, code| {
        let in_cell = cx
            .find_matching_parent(piece, |cx, k| cx.is_table_cell_node(Some(k)))
            .is_some();
        let text = if in_cell {
            code.replace("\\|", "|")
        } else {
            code.clone()
        };
        cx.set_text_content(piece, &text);
        if !cx.text_has_format(piece, TextFormatType::Code) {
            cx.text_toggle_format(piece, TextFormatType::Code);
        }
    });
}

/// The reference-like text at index (REFERENCE_LIKE, sticky): &#xH…;, &#N…;
/// or &name;.
fn reference_like(text: &str, index: usize) -> Option<&str> {
    let b = text.as_bytes();
    if b.get(index) != Some(&b'&') {
        return None;
    }
    let mut i = index + 1;
    if b.get(i) == Some(&b'#') {
        i += 1;
        if matches!(b.get(i), Some(b'x' | b'X')) {
            let hex = b[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_hexdigit())
                .count();
            if hex > 0 && b.get(i + 1 + hex) == Some(&b';') {
                return Some(&text[index..i + 1 + hex + 1]);
            }
        }
        let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && b.get(i + digits) == Some(&b';') {
            return Some(&text[index..i + digits + 1]);
        }
        return None;
    }
    if !b.get(i).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let name = b[i..]
        .iter()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    (b.get(i + name) == Some(&b';')).then(|| &text[index..i + name + 1])
}

/// protectCharacterReferences: every character reference outside code
/// becomes a stand-in, and the escaped & of an escaped reference one too.
pub fn protect_character_references(markdown: &str) -> ProtectedMarkdown {
    if !markdown.contains('&') {
        return ProtectedMarkdown {
            markdown: markdown.to_string(),
            stand_ins: HashMap::new(),
        };
    }
    let b = markdown.as_bytes();
    let mut pool = StandInPool::new(markdown);
    let code = code_ranges(markdown);
    let mut output = String::with_capacity(markdown.len());
    let mut copied = 0;
    let mut code_index = 0;
    let mut index = markdown.find('&');
    while let Some(i) = index {
        while code.get(code_index).is_some_and(|r| r.1 <= i) {
            code_index += 1;
        }
        if let Some(&(s, e)) = code.get(code_index)
            && s <= i
        {
            index = find_from(markdown, "&", e);
            continue;
        }
        let Some(reference) = reference_like(markdown, i) else {
            index = find_from(markdown, "&", i + 1);
            continue;
        };
        let mut backslashes = 0;
        while i > backslashes && b[i - 1 - backslashes] == b'\\' {
            backslashes += 1;
        }
        let end = i + reference.len();
        if backslashes % 2 == 1 {
            if let Some(stand_in) = pool.get("\u{0}ampersand", StandIn::Ampersand) {
                output.push_str(&markdown[copied..i - 1]);
                output.push(stand_in);
                copied = i + 1;
            }
        } else if decode_markdown_character_references(reference) != reference {
            if let Some(stand_in) = pool.get(reference, StandIn::Reference(reference.to_string())) {
                output.push_str(&markdown[copied..i]);
                output.push(stand_in);
                copied = end;
            }
        } else if reference.starts_with("&#")
            && let Some(stand_in) = pool.get("\u{0}ampersand", StandIn::Ampersand)
        {
            output.push_str(&markdown[copied..i]);
            output.push(stand_in);
            copied = i + 1;
        }
        index = find_from(markdown, "&", end);
    }
    output.push_str(&markdown[copied..]);
    ProtectedMarkdown {
        markdown: output,
        stand_ins: pool.stand_ins,
    }
}

fn restored(text: &str, stand_ins: &StandIns, replace: fn(&StandIn) -> String) -> Option<String> {
    let mut output = String::with_capacity(text.len());
    let mut changed = false;
    for c in text.chars() {
        match stand_ins.get(&c) {
            None => output.push(c),
            Some(s) => {
                output.push_str(&replace(s));
                changed = true;
            }
        }
    }
    changed.then_some(output)
}

fn decoded(stand_in: &StandIn) -> String {
    match stand_in {
        StandIn::Literal(text) => text.clone(),
        StandIn::Ampersand => "&".to_string(),
        StandIn::Backslash => "\\".to_string(),
        StandIn::Escape(c) => c.to_string(),
        StandIn::Reference(source) => decode_markdown_character_references(source).into_owned(),
    }
}

fn as_written(stand_in: &StandIn) -> String {
    match stand_in {
        StandIn::Literal(text) => text.clone(),
        StandIn::Ampersand => "&".to_string(),
        StandIn::Backslash => "\\".to_string(),
        StandIn::Escape(c) => format!("\\{c}"),
        StandIn::Reference(source) => source.clone(),
    }
}

/// $restoreCharacterReferences: the stand-ins under node replaced with what
/// they name (or, in code, as written), in text, link destinations and link
/// titles.
pub fn restore_character_references(cx: &mut Cx, node: NodeKey, stand_ins: &StandIns) {
    if stand_ins.is_empty() {
        return;
    }
    fn visit(cx: &mut Cx, current: NodeKey, in_code: bool, stand_ins: &StandIns) {
        if cx.is_text_node(Some(current)) {
            let text = cx.get_text_content(current);
            let replace = if in_code || cx.text_has_format(current, TextFormatType::Code) {
                as_written
            } else {
                decoded
            };
            if let Some(next) = restored(&text, stand_ins, replace) {
                cx.set_text_content(current, &next);
            }
            return;
        }
        if cx.is_link(Some(current)) {
            let url = cx.link_get_url(current).to_string();
            if let Some(next) = restored(&url, stand_ins, decoded) {
                cx.link_set_url(current, &next);
            }
            let title = cx.node(current).link().and_then(|l| l.title.clone());
            if let Some(title) = title
                && let Some(next) = restored(&title, stand_ins, decoded)
            {
                cx.link_set_title(current, Some(&next));
            }
        }
        if cx.is_element_node(Some(current)) {
            let is_code = in_code || cx.is_code(Some(current));
            for child in cx.get_children(current) {
                visit(cx, child, is_code, stand_ins);
            }
        }
    }
    visit(cx, node, false, stand_ins);
}
