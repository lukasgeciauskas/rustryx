//! A small HTML document for the HTML import: a parser that builds the tree
//! a browser's DOMParser builds for the markup clipboards carry, and the DOM
//! reads Lexical's importDOM conversions make (attributes, inline style
//! properties, siblings, text content).
//!
//! The parser follows the HTML parsing rules that shape pasted markup: the
//! implied html, head and body, head elements before the body content, void
//! elements, raw text elements, entities, implied end tags (p, li, dd, dt,
//! headings, table cells and rows), implied tbody and tr in tables, foster
//! parenting of table text, and the newline after a pre start tag. It does
//! keeps the list of active formatting elements (reopened in new blocks)
//! and runs the adoption agency algorithm for misnested formatting end
//! tags. It knows the common named character references only and leaves out
//! the rarer insertion modes (select, frameset, foreign content).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): the DOM helpers of
//! lexical/src/LexicalUtils.ts (isInlineDomNode, isBlockDomNode).

/// A node's index in its [Document].
pub type DomId = usize;

/// What a DOM node is.
#[derive(Clone, Debug, PartialEq)]
pub enum DomData {
    /// The document.
    Document,
    /// An element: its lowercase tag and attributes in order.
    Element {
        /// The tag name, lowercase.
        tag: String,
        /// Attributes (lowercase names) in order.
        attrs: Vec<(String, String)>,
    },
    /// A text node.
    Text(String),
    /// A comment.
    Comment(String),
}

/// A DOM node.
#[derive(Clone, Debug, PartialEq)]
pub struct DomNode {
    /// What it is.
    pub data: DomData,
    /// Its parent.
    pub parent: Option<DomId>,
    /// Its children.
    pub children: Vec<DomId>,
}

/// A parsed HTML document.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The nodes; 0 is the document.
    pub nodes: Vec<DomNode>,
    /// The html element.
    pub html: DomId,
    /// The head element.
    pub head: DomId,
    /// The body element.
    pub body: DomId,
}

const VOID_TAGS: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
const RAW_TEXT_TAGS: [&str; 8] = [
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
];
const HEAD_TAGS: [&str; 7] = [
    "base", "link", "meta", "title", "style", "script", "noscript",
];
/// Start tags that close an open p.
const CLOSES_P: [&str; 33] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "header",
    "hgroup",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "section",
    "summary",
    "ul",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "listing",
    "form",
];
const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];
const INLINE_TAG_NAMES: [&str; 23] = [
    "a", "abbr", "acronym", "b", "cite", "code", "del", "em", "i", "ins", "kbd", "label", "mark",
    "output", "q", "ruby", "s", "samp", "span", "strong", "sub", "sup", "time",
];
const INLINE_TAG_NAMES_2: [&str; 4] = ["u", "tt", "var", "#text"];
const BLOCK_TAG_NAMES: [&str; 35] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "canvas",
    "dd",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "noscript",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "td",
    "tfoot",
    "ul",
    "video",
];
/// Elements whose end implies the end of open p, li, dd, dt and friends.
const IMPLIED_END: [&str; 10] = [
    "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc",
];
/// Scope boundaries.
const SCOPE: [&str; 9] = [
    "applet", "caption", "html", "table", "td", "th", "marquee", "object", "template",
];

fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let tail = &rest[1..];
        if let Some(num) = tail.strip_prefix('#') {
            let (hex, digits) = match num.strip_prefix(['x', 'X']) {
                Some(h) => (true, h),
                None => (false, num),
            };
            let len = digits
                .chars()
                .take_while(|c| {
                    if hex {
                        c.is_ascii_hexdigit()
                    } else {
                        c.is_ascii_digit()
                    }
                })
                .map(char::len_utf8)
                .sum::<usize>();
            if len > 0 {
                let v = u32::from_str_radix(&digits[..len], if hex { 16 } else { 10 })
                    .unwrap_or(0xFFFD);
                let c = match v {
                    0 => '\u{FFFD}',
                    0x80..=0x9F => windows_1252(v),
                    _ => char::from_u32(v).unwrap_or('\u{FFFD}'),
                };
                out.push(c);
                let consumed = 1 + 1 + usize::from(hex) + len;
                rest = &rest[consumed..];
                if let Some(r) = rest.strip_prefix(';') {
                    rest = r;
                }
                continue;
            }
        } else {
            let len = tail
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .map(char::len_utf8)
                .sum::<usize>();
            if len > 0
                && let Some(c) = named_entity(&tail[..len])
            {
                out.push_str(c);
                rest = &rest[1 + len..];
                if let Some(r) = rest.strip_prefix(';') {
                    rest = r;
                }
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

fn windows_1252(v: u32) -> char {
    const TABLE: [u32; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160,
        0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013,
        0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    char::from_u32(TABLE[(v - 0x80) as usize]).unwrap_or('\u{FFFD}')
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" | "AMP" => "&",
        "lt" | "LT" => "<",
        "gt" | "GT" => ">",
        "quot" | "QUOT" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "hellip" => "\u{2026}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "sbquo" => "\u{201a}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "bdquo" => "\u{201e}",
        "bull" => "\u{2022}",
        "middot" => "\u{b7}",
        "euro" => "\u{20ac}",
        "pound" => "\u{a3}",
        "yen" => "\u{a5}",
        "cent" => "\u{a2}",
        "sect" => "\u{a7}",
        "para" => "\u{b6}",
        "deg" => "\u{b0}",
        "plusmn" => "\u{b1}",
        "times" => "\u{d7}",
        "divide" => "\u{f7}",
        "laquo" => "\u{ab}",
        "raquo" => "\u{bb}",
        "iexcl" => "\u{a1}",
        "iquest" => "\u{bf}",
        "shy" => "\u{ad}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwnj" => "\u{200c}",
        "zwj" => "\u{200d}",
        "lrm" => "\u{200e}",
        "rlm" => "\u{200f}",
        "larr" => "\u{2190}",
        "rarr" => "\u{2192}",
        "uarr" => "\u{2191}",
        "darr" => "\u{2193}",
        "hearts" => "\u{2665}",
        "check" => "\u{2713}",
        _ => return None,
    })
}

struct Tag {
    name: String,
    attrs: Vec<(String, String)>,
    end: bool,
}

enum Token {
    Tag(Tag),
    Text(String),
    Comment(String),
}

fn tokenize(src: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let b = src.as_bytes();
    let mut i = 0;
    let mut text_start = 0;
    let flush = |out: &mut Vec<Token>, from: usize, to: usize| {
        if to > from {
            out.push(Token::Text(decode_entities(&src[from..to])));
        }
    };
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let rest = &src[i..];
        if let Some(body) = rest.strip_prefix("<!--") {
            flush(&mut out, text_start, i);
            let end = body.find("-->").map_or(src.len(), |e| i + 4 + e);
            out.push(Token::Comment(src[(i + 4).min(end)..end].to_string()));
            i = (end + 3).min(src.len());
            text_start = i;
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            flush(&mut out, text_start, i);
            let end = rest.find('>').map_or(src.len(), |e| i + e + 1);
            if rest.starts_with("<?") {
                out.push(Token::Comment(
                    src[i + 1..end.saturating_sub(1).max(i + 1)].to_string(),
                ));
            }
            i = end;
            text_start = i;
            continue;
        }
        let end_tag = rest.starts_with("</");
        let name_start = i + if end_tag { 2 } else { 1 };
        if name_start >= b.len() || !b[name_start].is_ascii_alphabetic() {
            if end_tag && name_start < b.len() {
                // "</" not followed by a letter: a bogus comment.
                flush(&mut out, text_start, i);
                let end = rest.find('>').map_or(src.len(), |e| i + e + 1);
                i = end;
                text_start = i;
                continue;
            }
            i += 1;
            continue;
        }
        flush(&mut out, text_start, i);
        let mut j = name_start;
        while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
            j += 1;
        }
        let name = src[name_start..j].to_ascii_lowercase();
        let mut attrs: Vec<(String, String)> = Vec::new();
        loop {
            while j < b.len() && (b[j].is_ascii_whitespace() || b[j] == b'/') {
                j += 1;
            }
            if j >= b.len() || b[j] == b'>' {
                j = (j + 1).min(b.len());
                break;
            }
            let ks = j;
            while j < b.len()
                && !b[j].is_ascii_whitespace()
                && b[j] != b'>'
                && b[j] != b'='
                && !(b[j] == b'/' && j > ks)
            {
                j += 1;
            }
            let key = src[ks..j].to_ascii_lowercase();
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            let mut value = String::new();
            if j < b.len() && b[j] == b'=' {
                j += 1;
                while j < b.len() && b[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < b.len() && (b[j] == b'"' || b[j] == b'\'') {
                    let q = b[j];
                    let vs = j + 1;
                    let ve = src[vs..].find(q as char).map_or(src.len(), |e| vs + e);
                    value = decode_entities(&src[vs..ve]);
                    j = (ve + 1).min(b.len());
                } else {
                    let vs = j;
                    while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                        j += 1;
                    }
                    value = decode_entities(&src[vs..j]);
                }
            }
            if !key.is_empty() && !attrs.iter().any(|(k, _)| *k == key) {
                attrs.push((key, value));
            }
        }
        i = j;
        text_start = i;
        let is_raw = !end_tag && RAW_TEXT_TAGS.contains(&name.as_str());
        out.push(Token::Tag(Tag {
            name: name.clone(),
            attrs,
            end: end_tag,
        }));
        if is_raw {
            let close = format!("</{name}");
            let lower = src[i..].to_ascii_lowercase();
            let end = lower.find(&close).map_or(src.len(), |e| i + e);
            if end > i {
                let raw = &src[i..end];
                out.push(Token::Text(if name == "textarea" || name == "title" {
                    decode_entities(raw)
                } else {
                    raw.to_string()
                }));
            }
            let close_end = src[end..].find('>').map_or(src.len(), |e| end + e + 1);
            out.push(Token::Tag(Tag {
                name,
                attrs: Vec::new(),
                end: true,
            }));
            i = close_end;
            text_start = i;
        }
    }
    flush(&mut out, text_start, src.len());
    out
}

const FORMATTING: [&str; 14] = [
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];
const TABLE_PARTS: [&str; 9] = [
    "caption", "col", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr",
];

struct Builder {
    doc: Document,
    stack: Vec<DomId>,
    /// The active formatting elements; None is a marker.
    active: Vec<Option<DomId>>,
    body_started: bool,
    skip_newline: bool,
    head_raw: bool,
}

impl Builder {
    fn new_node(&mut self, data: DomData) -> DomId {
        self.doc.nodes.push(DomNode {
            data,
            parent: None,
            children: Vec::new(),
        });
        self.doc.nodes.len() - 1
    }

    fn append(&mut self, parent: DomId, child: DomId) {
        self.doc.nodes[child].parent = Some(parent);
        self.doc.nodes[parent].children.push(child);
    }

    fn current(&self) -> DomId {
        *self.stack.last().expect("open element")
    }

    fn current_tag(&self) -> &str {
        self.doc.tag(self.current()).unwrap_or("")
    }

    fn in_scope(&self, tag: &str, extra: &[&str]) -> bool {
        for &id in self.stack.iter().rev() {
            let t = self.doc.tag(id).unwrap_or("");
            if t == tag {
                return true;
            }
            if SCOPE.contains(&t) || extra.contains(&t) {
                return false;
            }
        }
        false
    }

    fn in_table_scope(&self, tags: &[&str]) -> bool {
        for &id in self.stack.iter().rev() {
            let t = self.doc.tag(id).unwrap_or("");
            if tags.contains(&t) {
                return true;
            }
            if t == "html" || t == "table" || t == "template" {
                return false;
            }
        }
        false
    }

    fn pop_until(&mut self, tags: &[&str]) {
        while self.stack.len() > 2 {
            let id = self.stack.pop().expect("open element");
            if tags.contains(&self.doc.tag(id).unwrap_or("")) {
                break;
            }
        }
    }

    fn implied_end_tags(&mut self, except: &str) {
        while self.stack.len() > 2 {
            let t = self.current_tag().to_string();
            if t != except && IMPLIED_END.contains(&t.as_str()) {
                self.stack.pop();
            } else {
                break;
            }
        }
    }

    fn close_p(&mut self) {
        if self.in_scope("p", &["button"]) {
            self.implied_end_tags("p");
            self.pop_until(&["p"]);
        }
    }

    /// The appropriate place for inserting a node: the current node, or
    /// before the table when content lands in a table's structure (foster
    /// parenting).
    fn insertion_point(&self, foster: bool) -> (DomId, Option<usize>) {
        let cur = self.current();
        if foster
            && matches!(
                self.current_tag(),
                "table" | "tbody" | "thead" | "tfoot" | "tr"
            )
        {
            let ti = self
                .stack
                .iter()
                .rposition(|id| self.doc.tag(*id) == Some("table"));
            if let Some(ti) = ti {
                let table = self.stack[ti];
                if let Some(p) = self.doc.nodes[table].parent {
                    let pos = self.doc.nodes[p]
                        .children
                        .iter()
                        .position(|c| *c == table)
                        .unwrap_or(0);
                    return (p, Some(pos));
                }
                return (self.stack[ti - 1], None);
            }
        }
        (cur, None)
    }

    fn insert_at(&mut self, (parent, before): (DomId, Option<usize>), id: DomId) {
        self.doc.nodes[id].parent = Some(parent);
        match before {
            Some(pos) => self.doc.nodes[parent].children.insert(pos, id),
            None => self.doc.nodes[parent].children.push(id),
        }
    }

    fn insert_element(&mut self, tag: &str, attrs: Vec<(String, String)>, push: bool) -> DomId {
        let id = self.new_node(DomData::Element {
            tag: tag.to_string(),
            attrs,
        });
        let at = self.insertion_point(!TABLE_PARTS.contains(&tag) && tag != "table");
        self.insert_at(at, id);
        if push {
            self.stack.push(id);
        }
        id
    }

    fn detach(&mut self, id: DomId) {
        if let Some(p) = self.doc.nodes[id].parent.take() {
            self.doc.nodes[p].children.retain(|c| *c != id);
        }
    }

    fn clone_element(&mut self, id: DomId) -> DomId {
        let data = self.doc.nodes[id].data.clone();
        self.new_node(data)
    }

    fn in_stack(&self, id: DomId) -> bool {
        self.stack.contains(&id)
    }

    /// Reconstructs the active formatting elements.
    fn reconstruct(&mut self) {
        let Some(&Some(last)) = self.active.last() else {
            return;
        };
        if self.in_stack(last) {
            return;
        }
        let mut i = self.active.len() - 1;
        while i > 0 {
            match self.active[i - 1] {
                Some(e) if !self.in_stack(e) => i -= 1,
                _ => break,
            }
        }
        for j in i..self.active.len() {
            let Some(e) = self.active[j] else { continue };
            let n = self.clone_element(e);
            let at = self.insertion_point(true);
            self.insert_at(at, n);
            self.stack.push(n);
            self.active[j] = Some(n);
        }
    }

    fn clear_active_to_marker(&mut self) {
        while let Some(e) = self.active.pop() {
            if e.is_none() {
                break;
            }
        }
    }

    /// The adoption agency algorithm for a formatting element's end tag.
    fn adoption_agency(&mut self, subject: &str) {
        let cur = self.current();
        if self.doc.tag(cur) == Some(subject) && !self.active.contains(&Some(cur)) {
            self.stack.pop();
            return;
        }
        for _ in 0..8 {
            let fe_pos = self
                .active
                .iter()
                .rposition(|e| e.is_none() || e.is_some_and(|x| self.doc.tag(x) == Some(subject)));
            let Some(fe_pos) = fe_pos.filter(|p| self.active[*p].is_some()) else {
                self.any_other_end_tag(subject);
                return;
            };
            let fe = self.active[fe_pos].expect("element");
            let Some(fe_stack) = self.stack.iter().position(|x| *x == fe) else {
                self.active.remove(fe_pos);
                return;
            };
            if !self.in_scope(subject, &[]) {
                return;
            }
            let furthest = self.stack[fe_stack + 1..]
                .iter()
                .copied()
                .find(|x| is_special(self.doc.tag(*x).unwrap_or("")));
            let Some(furthest) = furthest else {
                self.stack.truncate(fe_stack);
                self.active.remove(fe_pos);
                return;
            };
            let common = self.stack[fe_stack - 1];
            let mut bookmark = fe_pos;
            let mut node_idx = self
                .stack
                .iter()
                .position(|x| *x == furthest)
                .expect("in stack");
            let mut last_node = furthest;
            let mut inner = 0;
            loop {
                inner += 1;
                node_idx -= 1;
                let node = self.stack[node_idx];
                if node == fe {
                    break;
                }
                let in_list = self.active.iter().position(|e| *e == Some(node));
                if inner > 3
                    && let Some(p) = in_list
                {
                    self.active.remove(p);
                    if p < bookmark {
                        bookmark -= 1;
                    }
                }
                let Some(lp) = self.active.iter().position(|e| *e == Some(node)) else {
                    self.stack.remove(node_idx);
                    continue;
                };
                let n = self.clone_element(node);
                self.active[lp] = Some(n);
                self.stack[node_idx] = n;
                if last_node == furthest {
                    bookmark = lp + 1;
                }
                self.detach(last_node);
                self.append(n, last_node);
                last_node = n;
            }
            self.detach(last_node);
            self.append(common, last_node);
            let ne = self.clone_element(fe);
            let kids = std::mem::take(&mut self.doc.nodes[furthest].children);
            for k in kids {
                self.doc.nodes[k].parent = None;
                self.append(ne, k);
            }
            self.append(furthest, ne);
            let fe_pos = self
                .active
                .iter()
                .position(|e| *e == Some(fe))
                .expect("in list");
            self.active.remove(fe_pos);
            let bookmark = if fe_pos < bookmark {
                bookmark - 1
            } else {
                bookmark
            };
            self.active
                .insert(bookmark.min(self.active.len()), Some(ne));
            self.stack.retain(|x| *x != fe);
            let fb = self
                .stack
                .iter()
                .position(|x| *x == furthest)
                .expect("in stack");
            self.stack.insert(fb + 1, ne);
        }
    }

    /// "Any other end tag" in body.
    fn any_other_end_tag(&mut self, name: &str) {
        for idx in (2..self.stack.len()).rev() {
            let id = self.stack[idx];
            let t = self.doc.tag(id).unwrap_or("").to_string();
            if t == name {
                self.implied_end_tags(name);
                self.stack.truncate(idx);
                return;
            }
            if is_special(&t) {
                return;
            }
        }
    }

    fn in_table(&self) -> bool {
        self.stack
            .iter()
            .any(|id| self.doc.tag(*id) == Some("table"))
    }

    fn insert_text(&mut self, text: &str) {
        let mut text = text;
        if self.skip_newline {
            self.skip_newline = false;
            text = text.strip_prefix('\n').unwrap_or(text);
        }
        if text.is_empty() {
            return;
        }
        if !self.body_started {
            // Whitespace before the body content is dropped.
            text = text.trim_start_matches([' ', '\t', '\n', '\x0c', '\r']);
            if text.is_empty() {
                return;
            }
        }
        let ws = text
            .chars()
            .all(|c| matches!(c, ' ' | '\t' | '\n' | '\x0c' | '\r'));
        self.body_started = true;
        let table_ctx = matches!(
            self.current_tag(),
            "table" | "tbody" | "thead" | "tfoot" | "tr"
        );
        if !table_ctx {
            self.reconstruct();
        }
        let cur = self.current();
        if table_ctx && !ws {
            // Foster parenting: before the table.
            let table = self
                .stack
                .iter()
                .rev()
                .copied()
                .find(|id| self.doc.tag(*id) == Some("table"));
            if let Some(t) = table
                && let Some(p) = self.doc.nodes[t].parent
            {
                let id = self.new_node(DomData::Text(text.to_string()));
                self.doc.nodes[id].parent = Some(p);
                let pos = self.doc.nodes[p]
                    .children
                    .iter()
                    .position(|c| *c == t)
                    .unwrap_or(0);
                self.doc.nodes[p].children.insert(pos, id);
                return;
            }
        }
        if let Some(&last) = self.doc.nodes[cur].children.last()
            && let DomData::Text(t) = &mut self.doc.nodes[last].data
        {
            t.push_str(text);
            return;
        }
        let id = self.new_node(DomData::Text(text.to_string()));
        self.append(cur, id);
    }

    fn start_tag(&mut self, tag: Tag) {
        let name = tag.name.as_str();
        self.skip_newline = false;
        match name {
            "html" | "body" => {
                let target = if name == "html" {
                    self.doc.html
                } else {
                    self.doc.body
                };
                if let DomData::Element { attrs, .. } = &mut self.doc.nodes[target].data {
                    for (k, v) in tag.attrs {
                        if !attrs.iter().any(|(a, _)| *a == k) {
                            attrs.push((k, v));
                        }
                    }
                }
                return;
            }
            "head" => return,
            _ => {}
        }
        if !self.body_started && HEAD_TAGS.contains(&name) {
            let id = self.new_node(DomData::Element {
                tag: name.to_string(),
                attrs: tag.attrs,
            });
            let head = self.doc.head;
            self.append(head, id);
            if !VOID_TAGS.contains(&name) {
                // Raw text content (style, script, title) goes in the element.
                self.stack.push(id);
                self.head_raw = true;
            }
            return;
        }
        if TABLE_PARTS.contains(&name) && !self.in_table() {
            return;
        }
        if TABLE_PARTS.contains(&name) && !self.in_table_scope(&["td", "th", "caption"]) {
            // In table, table body or row: back to the table context
            // (foster parented elements are closed).
            while self.stack.len() > 2
                && !matches!(
                    self.current_tag(),
                    "table" | "tbody" | "thead" | "tfoot" | "tr" | "html"
                )
                && !(name == "col" && self.current_tag() == "colgroup")
            {
                self.stack.pop();
            }
        }
        self.body_started = true;
        if CLOSES_P.contains(&name) {
            self.close_p();
        }
        if HEADINGS.contains(&name) && HEADINGS.contains(&self.current_tag()) {
            self.stack.pop();
        }
        match name {
            "li" | "dd" | "dt" => {
                let targets: &[&str] = if name == "li" { &["li"] } else { &["dd", "dt"] };
                for idx in (0..self.stack.len()).rev() {
                    let t = self.doc.tag(self.stack[idx]).unwrap_or("").to_string();
                    if targets.contains(&t.as_str()) {
                        self.implied_end_tags(&t);
                        self.pop_until(&[t.as_str()]);
                        break;
                    }
                    if is_special(&t) && !matches!(t.as_str(), "address" | "div" | "p") {
                        break;
                    }
                }
                self.close_p();
            }
            "table" => {
                if matches!(
                    self.current_tag(),
                    "table" | "tbody" | "thead" | "tfoot" | "tr"
                ) && self.in_table_scope(&["table"])
                {
                    self.pop_until(&["table"]);
                }
            }
            "caption" | "colgroup" | "tbody" | "thead" | "tfoot" => {
                if self.in_table_scope(&["tbody", "thead", "tfoot", "caption", "colgroup"]) {
                    self.pop_until(&["tbody", "thead", "tfoot", "caption", "colgroup"]);
                }
                self.close_cells_and_rows();
            }
            "col" => {
                if self.current_tag() == "table" {
                    self.insert_element("colgroup", Vec::new(), true);
                }
            }
            "tr" => {
                if self.in_table_scope(&["tr"]) {
                    self.close_cells();
                    self.pop_until(&["tr"]);
                }
                if self.current_tag() == "table" {
                    self.insert_element("tbody", Vec::new(), true);
                }
            }
            "td" | "th" => {
                if self.in_table_scope(&["td", "th"]) {
                    self.close_cells();
                }
                if self.current_tag() == "table" {
                    self.insert_element("tbody", Vec::new(), true);
                }
                if matches!(self.current_tag(), "tbody" | "thead" | "tfoot") {
                    self.insert_element("tr", Vec::new(), true);
                }
            }
            _ => {}
        }
        if !matches!(
            name,
            "td" | "th" | "tr" | "tbody" | "thead" | "tfoot" | "caption" | "colgroup" | "col"
        ) && self.current_tag() == "colgroup"
        {
            self.stack.pop();
        }
        let block_like = CLOSES_P.contains(&name)
            || matches!(name, "li" | "dd" | "dt" | "table" | "hr")
            || TABLE_PARTS.contains(&name);
        if !block_like {
            if name == "a"
                && let Some(p) = self
                    .active
                    .iter()
                    .rposition(|e| e.is_none() || e.is_some_and(|x| self.doc.tag(x) == Some("a")))
                && let Some(old) = self.active[p]
            {
                self.adoption_agency("a");
                self.active.retain(|e| *e != Some(old));
                self.stack.retain(|x| *x != old);
            }
            self.reconstruct();
        }
        let void = VOID_TAGS.contains(&name);
        let id = self.insert_element(name, tag.attrs, !void);
        if FORMATTING.contains(&name) {
            self.active.push(Some(id));
        }
        if matches!(name, "td" | "th" | "caption") {
            self.active.push(None);
        }
        if matches!(name, "pre" | "listing" | "textarea") {
            self.skip_newline = true;
        }
    }

    fn close_cells(&mut self) {
        if self.in_table_scope(&["td", "th"]) {
            self.implied_end_tags("");
            self.pop_until(&["td", "th"]);
            self.clear_active_to_marker();
        }
    }

    fn close_cells_and_rows(&mut self) {
        self.close_cells();
        if self.in_table_scope(&["tr"]) {
            self.pop_until(&["tr"]);
        }
    }

    fn end_tag(&mut self, tag: Tag) {
        let name = tag.name.as_str();
        self.skip_newline = false;
        if self.head_raw {
            self.head_raw = false;
            if self.stack.len() > 2 && self.doc.tag(self.current()) == Some(name) {
                self.stack.pop();
            }
            return;
        }
        if !self.body_started && name != "br" {
            // Before the body content (before html, before head, in head,
            // after head), other end tags are ignored.
            return;
        }
        match name {
            "html" | "body" | "head" => {}
            "p" => {
                if !self.in_scope("p", &["button"]) {
                    self.body_started = true;
                    self.insert_element("p", Vec::new(), false);
                } else {
                    self.implied_end_tags("p");
                    self.pop_until(&["p"]);
                }
            }
            "br" => {
                self.body_started = true;
                self.insert_element("br", Vec::new(), false);
            }
            _ if HEADINGS.contains(&name) => {
                if HEADINGS.iter().any(|h| self.in_scope(h, &[])) {
                    self.implied_end_tags("");
                    self.pop_until(&HEADINGS);
                }
            }
            "li" => {
                if self.in_scope("li", &["ol", "ul"]) {
                    self.implied_end_tags("li");
                    self.pop_until(&["li"]);
                }
            }
            "td" | "th" | "caption" => {
                if self.in_table_scope(&[name]) {
                    self.implied_end_tags("");
                    self.pop_until(&[name]);
                    self.clear_active_to_marker();
                }
            }
            "tr" | "tbody" | "thead" | "tfoot" | "table" | "colgroup" => {
                if self.in_table_scope(&[name]) {
                    if self.in_table_scope(&["td", "th"]) {
                        self.close_cells();
                    }
                    self.pop_until(&[name]);
                }
            }
            _ if FORMATTING.contains(&name) => self.adoption_agency(name),
            _ if is_special(name) => {
                if self.in_scope(name, &[]) {
                    self.implied_end_tags(name);
                    self.pop_until(&[name]);
                }
            }
            _ => self.any_other_end_tag(name),
        }
    }
}

fn is_special(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "applet"
            | "area"
            | "article"
            | "aside"
            | "base"
            | "basefont"
            | "bgsound"
            | "blockquote"
            | "body"
            | "br"
            | "button"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "embed"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "frame"
            | "frameset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hgroup"
            | "hr"
            | "html"
            | "iframe"
            | "img"
            | "input"
            | "li"
            | "link"
            | "listing"
            | "main"
            | "marquee"
            | "menu"
            | "meta"
            | "nav"
            | "noembed"
            | "noframes"
            | "noscript"
            | "object"
            | "ol"
            | "p"
            | "param"
            | "plaintext"
            | "pre"
            | "script"
            | "section"
            | "select"
            | "source"
            | "style"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "template"
            | "textarea"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "track"
            | "ul"
            | "wbr"
            | "xmp"
    )
}

impl Document {
    /// DOMParser.parseFromString(html, "text/html").
    pub fn parse(html: &str) -> Document {
        let src = html.replace("\r\n", "\n").replace('\r', "\n");
        let mut b = Builder {
            doc: Document {
                nodes: vec![DomNode {
                    data: DomData::Document,
                    parent: None,
                    children: Vec::new(),
                }],
                html: 0,
                head: 0,
                body: 0,
            },
            stack: Vec::new(),
            active: Vec::new(),
            body_started: false,
            skip_newline: false,
            head_raw: false,
        };
        let html_el = b.new_node(DomData::Element {
            tag: "html".into(),
            attrs: Vec::new(),
        });
        b.append(0, html_el);
        let head = b.new_node(DomData::Element {
            tag: "head".into(),
            attrs: Vec::new(),
        });
        b.append(html_el, head);
        let body = b.new_node(DomData::Element {
            tag: "body".into(),
            attrs: Vec::new(),
        });
        b.append(html_el, body);
        b.doc.html = html_el;
        b.doc.head = head;
        b.doc.body = body;
        b.stack = vec![html_el, body];
        for t in tokenize(&src) {
            match t {
                Token::Text(s) => {
                    if b.head_raw {
                        let cur = b.current();
                        let id = b.new_node(DomData::Text(s));
                        b.append(cur, id);
                    } else {
                        b.insert_text(&s);
                    }
                }
                Token::Comment(c) => {
                    let id = b.new_node(DomData::Comment(c));
                    let cur = b.current();
                    b.append(cur, id);
                }
                Token::Tag(tag) => {
                    if tag.end {
                        b.end_tag(tag);
                    } else {
                        b.start_tag(tag);
                    }
                }
            }
        }
        b.doc
    }

    /// The node.
    pub fn node(&self, id: DomId) -> &DomNode {
        &self.nodes[id]
    }

    /// The tag of an element.
    pub fn tag(&self, id: DomId) -> Option<&str> {
        match &self.nodes[id].data {
            DomData::Element { tag, .. } => Some(tag),
            _ => None,
        }
    }

    /// nodeName, lowercase ("#text" for text, "#comment" for comments).
    pub fn node_name(&self, id: DomId) -> &str {
        match &self.nodes[id].data {
            DomData::Element { tag, .. } => tag,
            DomData::Text(_) => "#text",
            DomData::Comment(_) => "#comment",
            DomData::Document => "#document",
        }
    }

    /// Whether the node is an element.
    pub fn is_element(&self, id: DomId) -> bool {
        matches!(self.nodes[id].data, DomData::Element { .. })
    }

    /// Whether the node is text.
    pub fn is_text(&self, id: DomId) -> bool {
        matches!(self.nodes[id].data, DomData::Text(_))
    }

    /// getAttribute.
    pub fn attr(&self, id: DomId, name: &str) -> Option<&str> {
        match &self.nodes[id].data {
            DomData::Element { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str()),
            _ => None,
        }
    }

    /// hasAttribute.
    pub fn has_attr(&self, id: DomId, name: &str) -> bool {
        self.attr(id, name).is_some()
    }

    /// classList.contains.
    pub fn has_class(&self, id: DomId, class: &str) -> bool {
        self.attr(id, "class")
            .is_some_and(|c| c.split_ascii_whitespace().any(|x| x == class))
    }

    /// An inline style property as CSSOM reads it ("" when unset).
    pub fn style(&self, id: DomId, prop: &str) -> String {
        let Some(css) = self.attr(id, "style") else {
            return String::new();
        };
        let mut found = String::new();
        for decl in css.split(';') {
            let Some((k, v)) = decl.split_once(':') else {
                continue;
            };
            if k.trim().eq_ignore_ascii_case(prop) {
                let v = v.trim();
                let v = v.strip_suffix("!important").map_or(v, |s| s.trim_end());
                found = css_value(prop, v);
            }
        }
        found
    }

    /// childNodes.
    pub fn children(&self, id: DomId) -> &[DomId] {
        &self.nodes[id].children
    }

    /// The element children (HTMLElement.children).
    pub fn element_children(&self, id: DomId) -> impl Iterator<Item = DomId> + '_ {
        self.nodes[id]
            .children
            .iter()
            .copied()
            .filter(|c| self.is_element(*c))
    }

    /// parentNode.
    pub fn parent(&self, id: DomId) -> Option<DomId> {
        self.nodes[id].parent
    }

    /// parentElement.
    pub fn parent_element(&self, id: DomId) -> Option<DomId> {
        self.nodes[id].parent.filter(|p| self.is_element(*p))
    }

    fn sibling(&self, id: DomId, offset: isize) -> Option<DomId> {
        let p = self.nodes[id].parent?;
        let sibs = &self.nodes[p].children;
        let i = sibs.iter().position(|c| *c == id)? as isize + offset;
        if i < 0 {
            return None;
        }
        sibs.get(i as usize).copied()
    }

    /// nextSibling.
    pub fn next_sibling(&self, id: DomId) -> Option<DomId> {
        self.sibling(id, 1)
    }

    /// previousSibling.
    pub fn previous_sibling(&self, id: DomId) -> Option<DomId> {
        self.sibling(id, -1)
    }

    /// firstChild.
    pub fn first_child(&self, id: DomId) -> Option<DomId> {
        self.nodes[id].children.first().copied()
    }

    /// lastChild.
    pub fn last_child(&self, id: DomId) -> Option<DomId> {
        self.nodes[id].children.last().copied()
    }

    /// textContent.
    pub fn text_content(&self, id: DomId) -> String {
        match &self.nodes[id].data {
            DomData::Text(t) | DomData::Comment(t) => t.clone(),
            _ => {
                let mut s = String::new();
                self.collect_text(id, &mut s);
                s
            }
        }
    }

    fn collect_text(&self, id: DomId, out: &mut String) {
        for &c in &self.nodes[id].children {
            match &self.nodes[c].data {
                DomData::Text(t) => out.push_str(t),
                DomData::Element { .. } => self.collect_text(c, out),
                _ => {}
            }
        }
    }

    /// closest(tag): the element or its nearest ancestor with the tag.
    pub fn closest(&self, id: DomId, tag: &str) -> Option<DomId> {
        let mut n = Some(id);
        while let Some(x) = n {
            if self.tag(x) == Some(tag) {
                return Some(x);
            }
            n = self.parent_element(x);
        }
        None
    }

    /// Whether a descendant element has the tag.
    pub fn has_descendant_tag(&self, id: DomId, tag: &str) -> bool {
        self.nodes[id]
            .children
            .iter()
            .any(|&c| self.tag(c) == Some(tag) || self.has_descendant_tag(c, tag))
    }

    /// isInlineDomNode: an inline display or an inline tag (text included).
    pub fn is_inline_dom_node(&self, id: DomId) -> bool {
        if self.is_element(id) && self.style(id, "display").starts_with("inline") {
            return true;
        }
        let n = self.node_name(id);
        INLINE_TAG_NAMES.contains(&n) || INLINE_TAG_NAMES_2.contains(&n)
    }

    /// isBlockDomNode: a block tag without an inline display.
    pub fn is_block_dom_node(&self, id: DomId) -> bool {
        if self.is_element(id) && self.style(id, "display").starts_with("inline") {
            return false;
        }
        BLOCK_TAG_NAMES.contains(&self.node_name(id))
    }
}

/// CSSOM's serialization of a declared value for the common cases.
fn css_value(prop: &str, v: &str) -> String {
    let prop = prop.to_ascii_lowercase();
    let keyword = matches!(
        prop.as_str(),
        "text-align"
            | "font-weight"
            | "font-style"
            | "text-decoration"
            | "vertical-align"
            | "text-transform"
            | "display"
            | "white-space"
    );
    if keyword {
        return v.to_ascii_lowercase();
    }
    super::html::css_value_for(&prop, v)
}
