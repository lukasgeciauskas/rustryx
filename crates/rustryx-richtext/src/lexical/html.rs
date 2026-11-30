//! HTML export ($generateHtmlFromNodes) and a small HTML reader for pasted
//! HTML ($generateNodesFromDOM without a browser DOM).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/html/src/index.ts
//! ($generateHtmlFromNodes, $appendNodesToHTML, $generateNodesFromDOM) and
//! the createDOM, exportDOM and importDOM methods of the node classes. The
//! export builds the elements Lexical's exportDOM methods build (without
//! theme class names, as an editor without a theme does) in a small element
//! model that keeps attribute and style order as the DOM does, and
//! serializes them as innerHTML does. The import knows the common tags (a
//! reader of its own, not a browser DOM).

use super::cx::{Cx, LinkAttributes};
use super::dom::{Document, DomId};
use super::node::*;
use super::selection::Selection;

/// An HTML element a node exports: a tag, attributes, inline styles and
/// children. Attributes and style properties keep the order they were first
/// set in, as the DOM keeps them; the style attribute sits where its first
/// property was set.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct HtmlElement {
    /// The tag name (lowercase).
    pub tag: String,
    /// Attributes in order ("style" marks where the style attribute goes).
    pub attributes: Vec<(String, String)>,
    /// Inline style declarations in order.
    pub style: Vec<(String, String)>,
    /// Children.
    pub children: Vec<HtmlNode>,
}

/// An HTML node: an element or text.
#[derive(Clone, Debug, PartialEq)]
pub enum HtmlNode {
    /// An element.
    Element(HtmlElement),
    /// Text.
    Text(String),
}

const VOID: [&str; 6] = ["br", "hr", "img", "input", "col", "meta"];

/// The tags isBlockDomNode counts as blocks.
const BLOCK_TAGS: [&str; 37] = [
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
    "",
    "",
];

fn is_block_tag(tag: &str) -> bool {
    !tag.is_empty() && BLOCK_TAGS.contains(&tag)
}

impl HtmlElement {
    /// An element with this tag.
    pub fn new(tag: &str) -> Self {
        Self {
            tag: tag.to_ascii_lowercase(),
            ..Self::default()
        }
    }

    /// Sets an attribute (builder form of [HtmlElement::set_attr]).
    #[must_use]
    pub fn attr(mut self, k: &str, v: &str) -> Self {
        self.set_attr(k, v);
        self
    }

    /// Sets a style property (builder form of [HtmlElement::set_style]).
    #[must_use]
    pub fn style(mut self, k: &str, v: &str) -> Self {
        self.set_style(k, v);
        self
    }

    /// setAttribute: the name is lowercased; a new attribute goes last, an
    /// existing one keeps its place.
    pub fn set_attr(&mut self, k: &str, v: &str) {
        let k = k.to_ascii_lowercase();
        match self.attributes.iter_mut().find(|(a, _)| *a == k) {
            Some(slot) => slot.1 = v.to_string(),
            None => self.attributes.push((k, v.to_string())),
        }
    }

    /// removeAttribute.
    pub fn remove_attr(&mut self, k: &str) {
        let k = k.to_ascii_lowercase();
        self.attributes.retain(|(a, _)| *a != k);
        if k == "style" {
            self.style.clear();
        }
    }

    /// getAttribute.
    pub fn get_attr(&self, k: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(a, _)| a.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }

    /// style.setProperty: the value is normalized as CSSOM does for the
    /// common cases (trimmed, colours in rgb() form); a new property goes
    /// last, an existing one keeps its place.
    pub fn set_style(&mut self, k: &str, v: &str) {
        let k = k.trim().to_string();
        let v = normalize_css_value(&k, v);
        if v.is_empty() {
            self.style.retain(|(p, _)| *p != k);
            return;
        }
        if !self.attributes.iter().any(|(a, _)| a == "style") {
            self.attributes.push(("style".into(), String::new()));
        }
        match self.style.iter_mut().find(|(p, _)| *p == k) {
            Some(slot) => slot.1 = v,
            None => self.style.push((k, v)),
        }
    }

    /// A style property's value.
    pub fn get_style(&self, k: &str) -> Option<&str> {
        self.style
            .iter()
            .find(|(p, _)| p == k)
            .map(|(_, v)| v.as_str())
    }

    /// setDOMStyleFromCSS(style, css): every property of a CSS text.
    pub fn set_style_from_css(&mut self, css: &str) {
        for (k, v) in super::utils::get_style_object_from_css(css) {
            self.set_style(&k, &v);
        }
    }

    /// Appends a child element.
    pub fn push(&mut self, child: HtmlElement) {
        self.children.push(HtmlNode::Element(child));
    }

    /// outerHTML.
    pub fn to_html(&self) -> String {
        let mut out = String::new();
        self.write(&mut out);
        out
    }

    fn style_text(&self) -> String {
        self.style
            .iter()
            .map(|(k, v)| format!("{k}: {v};"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.tag);
        let mut wrote_style = false;
        for (k, v) in &self.attributes {
            if k == "style" {
                wrote_style = true;
                out.push_str(&format!(" style=\"{}\"", escape_attr(&self.style_text())));
            } else {
                out.push_str(&format!(" {k}=\"{}\"", escape_attr(v)));
            }
        }
        if !wrote_style && !self.style.is_empty() {
            out.push_str(&format!(" style=\"{}\"", escape_attr(&self.style_text())));
        }
        out.push('>');
        if VOID.contains(&self.tag.as_str()) {
            return;
        }
        write_children(&self.children, out);
        out.push_str(&format!("</{}>", self.tag));
    }
}

fn write_children(children: &[HtmlNode], out: &mut String) {
    for c in children {
        match c {
            HtmlNode::Element(e) => e.write(out),
            HtmlNode::Text(t) => out.push_str(&escape_text(t)),
        }
    }
}

/// innerHTML's escaping of text.
fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('\u{a0}', "&nbsp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// innerHTML's escaping of attribute values.
fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('\u{a0}', "&nbsp;")
        .replace('"', "&quot;")
}

/// CSSOM's serialization of a value, for the common cases: trimmed, hex
/// colours as rgb() or rgba(), rgb() lists spaced, colour keywords
/// lowercased.
fn normalize_css_value(prop: &str, v: &str) -> String {
    let v = v.trim();
    if v.is_empty() || prop.starts_with("--") {
        return v.to_string();
    }
    let colorish = prop.ends_with("color") || prop == "background" || prop.starts_with("border");
    if !colorish {
        return v.to_string();
    }
    v.split(' ')
        .map(normalize_color_token)
        .collect::<Vec<_>>()
        .join(" ")
}

fn normalize_color_token(t: &str) -> String {
    if let Some(hex) = t.strip_prefix('#') {
        let digits: Option<Vec<u8>> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|d| d as u8))
            .collect();
        if let Some(d) = digits {
            let pair = |a: u8, b: u8| a * 16 + b;
            let (r, g, b, a) = match d.len() {
                3 => (pair(d[0], d[0]), pair(d[1], d[1]), pair(d[2], d[2]), None),
                4 => (
                    pair(d[0], d[0]),
                    pair(d[1], d[1]),
                    pair(d[2], d[2]),
                    Some(pair(d[3], d[3])),
                ),
                6 => (pair(d[0], d[1]), pair(d[2], d[3]), pair(d[4], d[5]), None),
                8 => (
                    pair(d[0], d[1]),
                    pair(d[2], d[3]),
                    pair(d[4], d[5]),
                    Some(pair(d[6], d[7])),
                ),
                _ => return t.to_string(),
            };
            return match a {
                None => format!("rgb({r}, {g}, {b})"),
                Some(a) => {
                    let alpha = (a as f64 / 255.0 * 1000.0).round() / 1000.0;
                    format!(
                        "rgba({r}, {g}, {b}, {})",
                        rustryx_theme::authoring::js::js_number_to_string(alpha)
                    )
                }
            };
        }
        return t.to_string();
    }
    let lower = t.to_ascii_lowercase();
    if (lower.starts_with("rgb(") || lower.starts_with("rgba(")) && lower.ends_with(')') {
        let open = lower.find('(').unwrap_or(0);
        let inner = &lower[open + 1..lower.len() - 1];
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        return format!("{}({})", &lower[..open], parts.join(", "));
    }
    if t.chars().all(|c| c.is_ascii_alphabetic()) {
        return lower;
    }
    t.to_string()
}

/// The WebIDL long conversion of HTMLLIElement.value.
fn idl_long(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let t = v.trunc() % 4_294_967_296.0;
    let t = if t < 0.0 { t + 4_294_967_296.0 } else { t };
    if t >= 2_147_483_648.0 {
        (t - 4_294_967_296.0) as i32
    } else {
        t as i32
    }
}

fn js_num(v: f64) -> String {
    rustryx_theme::authoring::js::js_number_to_string(v)
}

/// What a node's exportDOM asks $appendNodesToHTML to do after appending.
enum After {
    None,
    /// ListItemNode's: a nested list's item joins the previous item.
    NestedListItem,
    /// TableNode's: cell keys removed, colgroup filtered, rows in a tbody.
    Table(NodeKey),
}

/// The key attribute TableCellNode.exportDOM marks cells with.
const TEMP_CELL_KEY: &str = "data-temporary-table-cell-lexical-key";

/// Whether tables are exported as the scrollable wrapper builds them
/// ($isScrollableTablesActive).
#[derive(Clone, Copy, Debug, Default)]
pub struct ScrollableTables(pub bool);

impl Cx {
    fn scrollable_tables_active(&self) -> bool {
        self.editor()
            .data::<ScrollableTables>()
            .is_some_and(|s| s.0)
    }

    /// ElementNode.exportDOM's part: indent and direction.
    fn element_export_dom(&self, key: NodeKey, e: &mut HtmlElement) {
        let el = self.node(key).element().expect("element");
        if el.indent > 0 {
            e.set_style("padding-inline-start", &format!("{}px", el.indent * 40));
            e.set_attr("data-lexical-indent", &el.indent.to_string());
        }
        if let Some(d) = el.dir {
            e.set_attr("dir", d.name());
        }
    }

    /// ParagraphNode/HeadingNode/QuoteNode.exportDOM's part after super.
    fn block_export_dom(&self, key: NodeKey, e: &mut HtmlElement) {
        self.element_export_dom(key, e);
        if self.is_empty(key) {
            e.push(HtmlElement::new("br"));
        }
        let el = self.node(key).element().expect("element");
        if el.format != ElementFormat::None {
            e.set_style("text-align", el.format.name());
        }
        if let Some(d) = el.dir {
            e.set_attr("dir", d.name());
        }
    }

    /// The element an element node's exportDOM returns, and its after step.
    fn export_element_dom(&self, key: NodeKey) -> (HtmlElement, After) {
        let n = self.node(key);
        if let Some(c) = n.custom_class()
            && let Some(e) = c.export_html(self, key)
        {
            return (e, After::None);
        }
        let el = n.element().expect("element");
        match n.ty {
            NodeType::Paragraph => {
                let mut e = HtmlElement::new("p");
                self.block_export_dom(key, &mut e);
                (e, After::None)
            }
            NodeType::Heading => {
                let mut e = HtmlElement::new(n.heading_tag().unwrap_or_default().name());
                self.block_export_dom(key, &mut e);
                (e, After::None)
            }
            NodeType::Quote => {
                let mut e = HtmlElement::new("blockquote");
                self.block_export_dom(key, &mut e);
                (e, After::None)
            }
            NodeType::List => {
                let l = n.list().expect("list");
                let mut e = HtmlElement::new(l.list_type.tag());
                if l.start != 1.0 {
                    e.set_attr("start", &js_num(l.start));
                }
                if l.list_type == ListType::Check {
                    e.set_attr("__lexicalListType", "check");
                }
                if let Some(d) = el.dir {
                    e.set_attr("dir", d.name());
                }
                (e, After::None)
            }
            NodeType::ListItem => {
                let mut e = HtmlElement::new("li");
                let parent = n.parent;
                let is_checkbox = parent.is_some_and(|p| {
                    self.node(p)
                        .list()
                        .is_some_and(|l| l.list_type == ListType::Check)
                }) && !self
                    .get_first_child(key)
                    .is_some_and(|c| self.node(c).ty == NodeType::List);
                if is_checkbox {
                    e.set_attr("role", "checkbox");
                    e.set_attr("tabIndex", "-1");
                    let checked = n.list_item().and_then(|l| l.checked).unwrap_or(false);
                    e.set_attr("aria-checked", if checked { "true" } else { "false" });
                }
                let v = n.list_item().map_or(1.0, |l| l.value);
                e.set_attr("value", &idl_long(v).to_string());
                e.set_style_from_css(&el.style);
                for (k, v) in super::utils::get_style_object_from_css(&el.text_style) {
                    e.set_style(&format!("--listitem-marker-{k}"), &v);
                }
                if el.format != ElementFormat::None {
                    e.set_style("text-align", el.format.name());
                }
                if let Some(d) = el.dir {
                    e.set_attr("dir", d.name());
                }
                let after = if self.is_nested_list_node(key) {
                    After::NestedListItem
                } else {
                    After::None
                };
                (e, after)
            }
            NodeType::Link | NodeType::AutoLink => {
                let l = n.link().expect("link");
                let mut e = if n.ty == NodeType::AutoLink && l.is_unlinked {
                    HtmlElement::new("span")
                } else {
                    let mut e = HtmlElement::new("a");
                    e.set_attr("href", &super::link::sanitize_url(&l.url));
                    for (k, v) in [("target", &l.target), ("rel", &l.rel), ("title", &l.title)] {
                        if let Some(v) = v.as_deref().filter(|v| !v.is_empty()) {
                            e.set_attr(k, v);
                        }
                    }
                    e
                };
                self.element_export_dom(key, &mut e);
                (e, After::None)
            }
            NodeType::Code => {
                let c = n.code().expect("code");
                let mut e = HtmlElement::new("pre");
                e.set_attr("spellcheck", "false");
                if let Some(l) = c.language.as_deref().filter(|l| !l.is_empty()) {
                    e.set_attr("data-language", l);
                    if c.is_syntax_highlight_supported {
                        e.set_attr("data-highlight-language", l);
                    }
                }
                if let Some(t) = c.theme.as_deref().filter(|t| !t.is_empty()) {
                    e.set_attr("data-theme", t);
                }
                if !el.style.is_empty() {
                    e.set_style_from_css(&el.style);
                }
                (e, After::None)
            }
            NodeType::Table => {
                let t = n.table().expect("table");
                let mut e = HtmlElement::new("table");
                e.set_style_from_css(&el.style);
                if let Some(widths) = &t.col_widths {
                    let mut cg = HtmlElement::new("colgroup");
                    for i in 0..self.table_get_column_count(key) {
                        let mut col = HtmlElement::new("col");
                        if let Some(w) = widths.get(i).copied().filter(|w| *w != 0.0 && !w.is_nan())
                        {
                            col.set_style("width", &format!("{}px", js_num(w)));
                        }
                        cg.push(col);
                    }
                    e.push(cg);
                }
                if t.row_striping {
                    e.set_attr("data-lexical-row-striping", "true");
                }
                if self.scrollable_tables_active() {
                    if t.frozen_column_count > 0.0 {
                        e.set_attr("data-lexical-frozen-column", "true");
                    }
                    if t.frozen_row_count > 0.0 {
                        e.set_attr("data-lexical-frozen-row", "true");
                    }
                    // ElementNode.exportDOM writes on the wrapper; TableNode
                    // copies the direction, padding and indent to the table.
                    if let Some(d) = el.dir {
                        e.set_attr("dir", d.name());
                    }
                    if el.indent > 0 {
                        e.set_style("padding-inline-start", &format!("{}px", el.indent * 40));
                        e.set_attr("data-lexical-indent", &el.indent.to_string());
                    }
                } else {
                    self.element_export_dom(key, &mut e);
                }
                (e, After::Table(key))
            }
            NodeType::TableRow => {
                let mut e = HtmlElement::new("tr");
                if let Some(h) = n.table_row_height().filter(|h| *h != 0.0 && !h.is_nan()) {
                    e.set_style("height", &format!("{}px", js_num(h)));
                }
                self.element_export_dom(key, &mut e);
                (e, After::None)
            }
            NodeType::TableCell => {
                let c = n.table_cell().expect("cell");
                let header = c.header_state != table_cell_header_states::NO_STATUS;
                let mut e = HtmlElement::new(if header { "th" } else { "td" });
                let width = c.width.filter(|w| *w != 0.0 && !w.is_nan());
                if let Some(w) = width {
                    e.set_style("width", &format!("{}px", js_num(w)));
                }
                if c.col_span > 1 {
                    e.set_attr("colspan", &c.col_span.to_string());
                }
                if c.row_span > 1 {
                    e.set_attr("rowspan", &c.row_span.to_string());
                }
                if let Some(bg) = &c.background_color {
                    e.set_style("background-color", bg);
                }
                let valid_va = c
                    .vertical_align
                    .as_deref()
                    .filter(|v| *v == "middle" || *v == "bottom");
                if let Some(va) = valid_va {
                    e.set_style("vertical-align", va);
                }
                // exportDOM: ElementNode's part, then the cell's.
                self.element_export_dom(key, &mut e);
                e.set_attr(TEMP_CELL_KEY, &key.0.to_string());
                e.set_style("border", "1px solid black");
                e.set_style("width", &format!("{}px", js_num(width.unwrap_or(75.0))));
                e.set_style(
                    "vertical-align",
                    c.vertical_align
                        .as_deref()
                        .filter(|v| !v.is_empty())
                        .unwrap_or("top"),
                );
                e.set_style("text-align", "start");
                if c.background_color.is_none() && header {
                    e.set_style("background-color", "#f2f3f5");
                }
                (e, After::None)
            }
            _ => {
                let mut e = HtmlElement::new(if self.is_inline(key) { "span" } else { "div" });
                self.element_export_dom(key, &mut e);
                (e, After::None)
            }
        }
    }

    /// TextNode.exportDOM (createDOM, then white-space, text-transform and
    /// the b, i, s and u wrappers). Tab and code highlight nodes are text
    /// nodes here too.
    fn export_text_dom(&self, key: NodeKey, text: &str) -> HtmlNode {
        let t = self.node(key).text().expect("text");
        let format = t.format;
        let outer = if format & IS_CODE != 0 {
            Some("code")
        } else if format & IS_HIGHLIGHT != 0 {
            Some("mark")
        } else if format & IS_SUBSCRIPT != 0 {
            Some("sub")
        } else if format & IS_SUPERSCRIPT != 0 {
            Some("sup")
        } else {
            None
        };
        let inner = if format & IS_BOLD != 0 {
            "strong"
        } else if format & IS_ITALIC != 0 {
            "em"
        } else {
            "span"
        };
        let mut inner_el = HtmlElement::new(inner);
        if !text.is_empty() {
            inner_el.children.push(HtmlNode::Text(text.to_string()));
        }
        let mut el = match outer {
            Some(o) => {
                let mut e = HtmlElement::new(o);
                if format & IS_CODE != 0 {
                    e.set_attr("spellcheck", "false");
                }
                e.push(inner_el);
                e
            }
            None => inner_el,
        };
        if !t.style.is_empty() {
            el.set_style_from_css(&t.style);
        }
        el.set_style("white-space", "pre-wrap");
        if format & IS_LOWERCASE != 0 {
            el.set_style("text-transform", "lowercase");
        } else if format & IS_UPPERCASE != 0 {
            el.set_style("text-transform", "uppercase");
        } else if format & IS_CAPITALIZE != 0 {
            el.set_style("text-transform", "capitalize");
        }
        let mut node = HtmlNode::Element(el);
        for (bit, tag) in [
            (IS_BOLD, "b"),
            (IS_ITALIC, "i"),
            (IS_STRIKETHROUGH, "s"),
            (IS_UNDERLINE, "u"),
        ] {
            if format & bit != 0 {
                let mut w = HtmlElement::new(tag);
                w.children.push(node);
                node = HtmlNode::Element(w);
            }
        }
        node
    }

    /// TableNode.exportDOM's after step.
    fn table_export_after(&self, table: NodeKey, e: &mut HtmlElement) {
        let (map, _, _) = self.compute_table_map_skip_cell_check(table, None, None);
        let mut cell_values: Vec<(NodeKey, u32, usize)> = Vec::new();
        for row in &map {
            for v in row.iter().flatten() {
                if !cell_values.iter().any(|(k, _, _)| *k == v.cell) {
                    let cs = self.node(v.cell).table_cell().map_or(1, |c| c.col_span);
                    cell_values.push((v.cell, cs, v.start_column));
                }
            }
        }
        let mut known = std::collections::BTreeSet::new();
        for child in &mut e.children {
            let HtmlNode::Element(tr) = child else {
                continue;
            };
            if tr.tag != "tr" {
                continue;
            }
            for cell in &mut tr.children {
                let HtmlNode::Element(td) = cell else {
                    continue;
                };
                let Some(k) = td.get_attr(TEMP_CELL_KEY).map(str::to_string) else {
                    continue;
                };
                td.remove_attr(TEMP_CELL_KEY);
                if let Some(pos) = cell_values
                    .iter()
                    .position(|(c, _, _)| c.0.to_string() == k)
                {
                    let (_, cs, start) = cell_values.remove(pos);
                    for i in 0..cs as usize {
                        known.insert(i + start);
                    }
                }
            }
        }
        for child in &mut e.children {
            if let HtmlNode::Element(cg) = child
                && cg.tag == "colgroup"
            {
                let cols = std::mem::take(&mut cg.children);
                cg.children = cols
                    .into_iter()
                    .filter(|c| matches!(c, HtmlNode::Element(x) if x.tag == "col"))
                    .enumerate()
                    .filter(|(i, _)| known.contains(i))
                    .map(|(_, c)| c)
                    .collect();
                break;
            }
        }
        let (rows, rest): (Vec<HtmlNode>, Vec<HtmlNode>) = std::mem::take(&mut e.children)
            .into_iter()
            .partition(|c| matches!(c, HtmlNode::Element(x) if x.tag == "tr"));
        e.children = rest;
        if !rows.is_empty() {
            let mut tbody = HtmlElement::new("tbody");
            tbody.children = rows;
            e.push(tbody);
        }
    }

    fn append_nodes_to_html(
        &self,
        key: NodeKey,
        out: &mut Vec<HtmlNode>,
        selection: Option<&Selection>,
    ) -> bool {
        let mut should_include = match selection {
            Some(s) => self.is_selected(key, Some(s)),
            None => true,
        };
        let n = self.node(key);
        let should_exclude = n.is_element()
            && self.exclude_from_copy(key, Some(super::class::ExtractDestination::Html));
        let (mut element, after): (HtmlNode, After) = match &n.data {
            NodeData::Text(_) => {
                let text = match selection {
                    Some(s) => self.slice_selected_text_node_content(s, key),
                    None => n.text_str().to_string(),
                };
                (self.export_text_dom(key, &text), After::None)
            }
            NodeData::LineBreak => (HtmlNode::Element(HtmlElement::new("br")), After::None),
            NodeData::Decorator => {
                if n.ty == NodeType::HorizontalRule {
                    (HtmlNode::Element(HtmlElement::new("hr")), After::None)
                } else if let Some(e) = n.custom_class().and_then(|c| c.export_html(self, key)) {
                    (HtmlNode::Element(e), After::None)
                } else {
                    return false;
                }
            }
            NodeData::Element(_) => {
                let (e, a) = self.export_element_dom(key);
                (HtmlNode::Element(e), a)
            }
        };
        let child_selection =
            if should_include && matches!(selection, Some(Selection::Node(_))) && n.is_element() {
                None
            } else {
                selection
            };
        let mut fragment = Vec::new();
        let mut last_included = None;
        if n.is_element() {
            for child in self.get_children(key) {
                let inc = self.append_nodes_to_html(child, &mut fragment, child_selection);
                if inc {
                    last_included = Some(child);
                }
                if !should_include
                    && inc
                    && self.extract_with_child(
                        key,
                        child,
                        selection,
                        super::class::ExtractDestination::Html,
                    )
                {
                    should_include = true;
                }
            }
        }
        if should_include && !should_exclude {
            if let HtmlNode::Element(e) = &mut element {
                e.children.extend(fragment);
                // $appendTerminatingLineBreak.
                if last_included.is_some_and(|l| self.node(l).is_line_break())
                    && is_block_tag(&e.tag)
                    && matches!(e.children.last(), Some(HtmlNode::Element(x)) if x.tag == "br")
                {
                    e.push(HtmlElement::new("br").attr("data-lexical-managed-linebreak", "true"));
                }
                if let After::Table(t) = after {
                    self.table_export_after(t, e);
                }
            }
            match after {
                After::NestedListItem => {
                    let HtmlNode::Element(e) = element else {
                        unreachable!()
                    };
                    let prev = out
                        .iter_mut()
                        .rev()
                        .find_map(|c| match c {
                            HtmlNode::Element(x) => Some(x),
                            HtmlNode::Text(_) => None,
                        })
                        .filter(|x| x.tag == "li");
                    match prev {
                        Some(p) => p.children.extend(e.children),
                        None => out.push(HtmlNode::Element(e)),
                    }
                }
                _ => out.push(element),
            }
        } else {
            out.extend(fragment);
        }
        should_include
    }

    /// $generateHtmlFromNodes(editor, selection): the document (or the
    /// selection) as HTML, the innerHTML of a div the nodes are exported to.
    pub fn generate_html_from_nodes(&self, selection: Option<&Selection>) -> String {
        let mut out = Vec::new();
        for c in self.get_children(NodeKey::ROOT) {
            self.append_nodes_to_html(c, &mut out, selection);
        }
        let mut s = String::new();
        write_children(&out, &mut s);
        s
    }

    /// $generateNodesFromDOM for an HTML string: the string parsed as
    /// DOMParser parses text/html, then converted.
    pub fn generate_nodes_from_html(&mut self, html: &str) -> Vec<NodeKey> {
        let doc = Document::parse(html);
        self.generate_nodes_from_dom(&doc)
    }

    /// $generateNodesFromDOM(editor, dom): the nodes the body's children
    /// convert to through the registered nodes' importDOM conversions.
    pub fn generate_nodes_from_dom(&mut self, doc: &Document) -> Vec<NodeKey> {
        let mut artificial = Vec::new();
        let mut out = Vec::new();
        for &child in doc.children(doc.body) {
            if !is_ignored(doc, child) {
                out.extend(self.create_nodes_from_dom(
                    doc,
                    child,
                    &mut artificial,
                    false,
                    Vec::new(),
                    None,
                ));
            }
        }
        self.unwrap_artificial_nodes(&artificial);
        out
    }

    fn create_nodes_from_dom(
        &mut self,
        doc: &Document,
        id: DomId,
        artificial: &mut Vec<NodeKey>,
        has_block_ancestor: bool,
        mut for_child: Vec<(String, StyleFormat)>,
        parent_lexical: Option<NodeKey>,
    ) -> Vec<NodeKey> {
        let _ = parent_lexical;
        let mut out = Vec::new();
        if is_ignored(doc, id) {
            return out;
        }
        let mut current = None;
        let mut post = None;
        let mut drop_children = false;
        if let Some(conv) = self.convert_dom_node(doc, id) {
            post = conv.after;
            drop_children = conv.drop_children;
            if let Some(&last) = conv.nodes.last() {
                let mut node = last;
                for (_, f) in &for_child {
                    node = f.apply(self, node);
                }
                current = Some(node);
                if conv.nodes.len() > 1 {
                    out.extend(conv.nodes);
                } else {
                    out.push(node);
                }
            }
            if let Some(fc) = conv.for_child {
                let name = doc.node_name(id).to_string();
                match for_child.iter_mut().find(|(n, _)| *n == name) {
                    Some(slot) => slot.1 = fc,
                    None => for_child.push((name, fc)),
                }
            }
        }
        let has_block_for_children = match current {
            Some(c) if self.is_root_or_shadow_root(Some(c)) => false,
            Some(c) => self.is_block_element_node(c) || has_block_ancestor,
            None => has_block_ancestor,
        };
        let mut child_nodes = Vec::new();
        for &child in doc.children(id) {
            child_nodes.extend(self.create_nodes_from_dom(
                doc,
                child,
                artificial,
                has_block_for_children,
                for_child.clone(),
                current,
            ));
        }
        if drop_children {
            child_nodes.clear();
        }
        if let Some(p) = post {
            child_nodes = self.run_import_after(p, child_nodes);
        }
        if doc.is_block_dom_node(id) {
            child_nodes = self.wrap_continuous_inlines(
                doc,
                id,
                child_nodes,
                !has_block_for_children,
                artificial,
            );
        }
        match current {
            None => {
                if !child_nodes.is_empty() {
                    out.extend(child_nodes);
                } else if doc.is_block_dom_node(id) && is_between_two_inline_nodes(doc, id) {
                    out.push(self.create_line_break_node());
                }
            }
            Some(c) => {
                if self.node(c).is_element() {
                    self.append(c, &child_nodes);
                }
            }
        }
        out
    }

    fn is_block_element_node(&self, key: NodeKey) -> bool {
        self.node(key).is_element() && !self.is_inline(key)
    }

    fn wrap_continuous_inlines(
        &mut self,
        doc: &Document,
        id: DomId,
        nodes: Vec<NodeKey>,
        paragraphs: bool,
        artificial: &mut Vec<NodeKey>,
    ) -> Vec<NodeKey> {
        let align = doc.style(id, "text-align");
        let format = ElementFormat::from_name(&align).unwrap_or_default();
        let mut out = Vec::new();
        let mut inlines = Vec::new();
        for i in 0..nodes.len() {
            let node = nodes[i];
            if self.is_block_element_node(node) {
                if !align.is_empty() && self.get_format_type(node) == ElementFormat::None {
                    self.element_set_format(node, format);
                }
                out.push(node);
            } else {
                inlines.push(node);
                if i == nodes.len() - 1 || self.is_block_element_node(nodes[i + 1]) {
                    let wrapper = if paragraphs {
                        self.create_paragraph_node()
                    } else {
                        let a = self.create_artificial_node();
                        artificial.push(a);
                        a
                    };
                    self.element_set_format(wrapper, format);
                    self.append(wrapper, &inlines);
                    inlines.clear();
                    out.push(wrapper);
                }
            }
        }
        out
    }

    /// $unwrapArtificialNodes: the wrappers of inline runs inside blocks are
    /// replaced by their children, a line break between two of them.
    fn unwrap_artificial_nodes(&mut self, artificial: &[NodeKey]) {
        for &n in artificial {
            if self.node(n).parent.is_some()
                && let Some(next) = self.node(n).next
                && artificial.contains(&next)
            {
                let br = self.create_line_break_node();
                self.insert_after(n, br);
            }
        }
        for &n in artificial {
            if let Some(parent) = self.node(n).parent {
                let idx = self.get_index_within_parent(n).unwrap_or(0);
                let children = self.get_children(n);
                self.splice(parent, idx, 1, &children);
            }
        }
    }

    fn run_import_after(&mut self, after: ImportAfter, children: Vec<NodeKey>) -> Vec<NodeKey> {
        match after {
            ImportAfter::ListChildren(list) => {
                let mut items = Vec::new();
                for c in children {
                    if self.node(c).ty == NodeType::ListItem {
                        items.push(c);
                        let inner = self.get_children(c);
                        if inner.len() > 1 {
                            for x in inner {
                                if self.node(x).ty == NodeType::List {
                                    let li = self.create_list_item_node(None);
                                    self.append(li, &[x]);
                                    items.push(li);
                                }
                            }
                        }
                    } else {
                        let li = self.create_list_item_node(None);
                        self.append(li, &[c]);
                        items.push(li);
                    }
                }
                let _ = list;
                items
            }
            ImportAfter::ListItemFormat(li) => {
                if children.len() == 1 {
                    let first = children[0];
                    if self.node(first).ty == NodeType::Paragraph
                        && self.get_format_type(li) == ElementFormat::None
                        && self.get_format_type(first) != ElementFormat::None
                    {
                        let f = self.get_format_type(first);
                        self.element_set_format(li, f);
                        return self.get_children(first);
                    }
                }
                children
            }
            ImportAfter::Descendants(ty) => self.descendants_matching(&children, ty),
            ImportAfter::TableCell(fmt) => {
                let mut result = Vec::new();
                let mut paragraph: Option<NodeKey> = None;
                let remove_single_break = |cx: &mut Cx, p: Option<NodeKey>| {
                    if let Some(p) = p
                        && let Some(first) = cx.get_first_child(p)
                        && cx.node(first).is_line_break()
                        && cx.get_children_size(p) == 1
                    {
                        cx.remove(first);
                    }
                };
                for child in children {
                    let n = self.node(child);
                    if self.is_inline_element_or_decorator(child)
                        || n.is_text()
                        || n.is_line_break()
                    {
                        if self.node(child).is_text() {
                            for (on, ty) in [
                                (fmt.bold, TextFormatType::Bold),
                                (fmt.strikethrough, TextFormatType::Strikethrough),
                                (fmt.italic, TextFormatType::Italic),
                                (fmt.underline, TextFormatType::Underline),
                            ] {
                                if on {
                                    self.text_toggle_format(child, ty);
                                }
                            }
                            if !fmt.color.is_empty() {
                                let existing = self.text_get_style(child).to_string();
                                if !existing.contains("color:") {
                                    self.text_set_style(
                                        child,
                                        &format!("{existing}color: {};", fmt.color),
                                    );
                                }
                            }
                        }
                        match paragraph {
                            Some(p) => self.append(p, &[child]),
                            None => {
                                let p = self.create_paragraph_node();
                                self.append(p, &[child]);
                                result.push(p);
                                paragraph = Some(p);
                            }
                        }
                    } else {
                        result.push(child);
                        remove_single_break(self, paragraph);
                        paragraph = None;
                    }
                }
                remove_single_break(self, paragraph);
                if result.is_empty() {
                    result.push(self.create_paragraph_node());
                }
                result
            }
        }
    }

    /// $descendantsMatching(children, predicate) for a node type.
    fn descendants_matching(&self, children: &[NodeKey], ty: NodeType) -> Vec<NodeKey> {
        let mut result = Vec::new();
        let mut stack: Vec<NodeKey> = children.iter().rev().copied().collect();
        while let Some(c) = stack.pop() {
            if self.node(c).ty == ty {
                result.push(c);
            } else if self.node(c).is_element() {
                let mut kids = self.get_children(c);
                kids.reverse();
                // $lastToFirstIterator pushes the last child first, so the
                // first child is popped first.
                for k in kids.into_iter().rev() {
                    stack.push(k);
                }
            }
        }
        result
    }

    /// getConversionFunction's custom half: the custom classes' importDOM
    /// conversion of the highest priority for the DOM node (classes in type
    /// name order; the first wins a tie).
    fn custom_dom_conversion(
        &self,
        doc: &Document,
        id: DomId,
    ) -> Option<super::class::DomConversion> {
        if !doc.is_element(id) {
            return None;
        }
        let mut classes: Vec<(String, std::rc::Rc<dyn super::class::NodeClass>)> = self
            .editor
            .inner
            .types
            .iter()
            .filter_map(|(name, r)| r.class.clone().map(|c| (name.clone(), c)))
            .collect();
        classes.sort_by(|a, b| a.0.cmp(&b.0));
        let mut best: Option<super::class::DomConversion> = None;
        for (_, class) in classes {
            if let Some(c) = class.import_dom(doc, id)
                && best.as_ref().is_none_or(|b| b.priority < c.priority)
            {
                best = Some(c);
            }
        }
        best
    }

    /// The priority of the built-in conversion Lexical's nodes give the DOM
    /// node's tag.
    fn builtin_dom_priority(doc: &Document, id: DomId) -> u8 {
        match doc.node_name(id) {
            "a" | "div" => 1,
            "span" if is_google_docs_title(doc, id) => 3,
            _ => 0,
        }
    }

    /// The conversion of the highest priority the registered nodes' importDOM
    /// maps give the DOM node, run ($createNodesFromDOM's
    /// getConversionFunction).
    fn convert_dom_node(&mut self, doc: &Document, id: DomId) -> Option<Conversion> {
        let custom = self.custom_dom_conversion(doc, id);
        if let Some(c) = &custom
            && c.priority > Self::builtin_dom_priority(doc, id)
        {
            let nodes = (c.conversion)(self, doc, id);
            return Some(Conversion {
                nodes,
                after: None,
                for_child: None,
                drop_children: c.drops_children,
            });
        }
        let builtin = self.convert_builtin_dom_node(doc, id);
        if builtin.is_none()
            && let Some(c) = custom
        {
            let nodes = (c.conversion)(self, doc, id);
            return Some(Conversion {
                nodes,
                after: None,
                for_child: None,
                drop_children: c.drops_children,
            });
        }
        builtin
    }

    fn convert_builtin_dom_node(&mut self, doc: &Document, id: DomId) -> Option<Conversion> {
        let name = doc.node_name(id).to_string();
        let conv = |nodes: Vec<NodeKey>| {
            Some(Conversion {
                nodes,
                after: None,
                for_child: None,
                drop_children: false,
            })
        };
        match name.as_str() {
            "#text" => {
                let nodes = self.convert_text_dom_node(doc, id);
                conv(nodes)
            }
            "b" => {
                let normal = doc.style(id, "font-weight") == "normal";
                let f = StyleFormat::from_style(
                    doc,
                    id,
                    if normal {
                        None
                    } else {
                        Some(TextFormatType::Bold)
                    },
                );
                Some(Conversion {
                    nodes: Vec::new(),
                    after: None,
                    for_child: Some(f),
                    drop_children: false,
                })
            }
            "code" => {
                let text = doc.text_content(id);
                if text.contains('\n') || doc.has_descendant_tag(id, "br") {
                    return self.convert_pre_element(doc, id);
                }
                Some(Conversion {
                    nodes: Vec::new(),
                    after: None,
                    for_child: Some(StyleFormat::from_style(doc, id, Some(TextFormatType::Code))),
                    drop_children: false,
                })
            }
            "em" | "i" | "mark" | "s" | "strong" | "sub" | "sup" | "u" => {
                let ty = match name.as_str() {
                    "em" | "i" => TextFormatType::Italic,
                    "mark" => TextFormatType::Highlight,
                    "s" => TextFormatType::Strikethrough,
                    "strong" => TextFormatType::Bold,
                    "sub" => TextFormatType::Subscript,
                    "sup" => TextFormatType::Superscript,
                    _ => TextFormatType::Underline,
                };
                Some(Conversion {
                    nodes: Vec::new(),
                    after: None,
                    for_child: Some(StyleFormat::from_style(doc, id, Some(ty))),
                    drop_children: false,
                })
            }
            "span" => {
                if is_google_docs_title(doc, id) {
                    let h = self.create_heading_node(HeadingTag::H1);
                    return conv(vec![h]);
                }
                Some(Conversion {
                    nodes: Vec::new(),
                    after: None,
                    for_child: Some(StyleFormat::from_style(doc, id, None)),
                    drop_children: false,
                })
            }
            "p" => {
                if doc
                    .first_child(id)
                    .is_some_and(|c| is_google_docs_title(doc, c))
                {
                    return conv(Vec::new());
                }
                let p = self.create_paragraph_node();
                self.set_format_from_dom(p, doc, id);
                self.set_indent_from_dom(p, doc, id);
                if self.get_format_type(p) == ElementFormat::None
                    && let Some(f) = doc.attr(id, "align").and_then(ElementFormat::from_name)
                {
                    self.element_set_format(p, f);
                }
                self.set_direction_from_dom(p, doc, id);
                conv(vec![p])
            }
            "br" => {
                if is_only_child_in_block(doc, id) || is_last_child_in_block(doc, id) {
                    return None;
                }
                let br = self.create_line_break_node();
                conv(vec![br])
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let h = self.create_heading_node(HeadingTag::from_name(&name).unwrap_or_default());
                self.set_indent_from_dom(h, doc, id);
                self.set_format_from_dom(h, doc, id);
                self.set_direction_from_dom(h, doc, id);
                conv(vec![h])
            }
            "blockquote" => {
                let q = self.create_quote_node();
                self.set_format_from_dom(q, doc, id);
                self.set_indent_from_dom(q, doc, id);
                self.set_direction_from_dom(q, doc, id);
                conv(vec![q])
            }
            "ol" | "ul" => {
                let list = if name == "ol" {
                    let start = doc.attr(id, "start").and_then(parse_html_int).unwrap_or(1);
                    self.create_list_node(ListType::Number, start as f64)
                } else if is_dom_checklist(doc, id) {
                    self.create_list_node(ListType::Check, 1.0)
                } else {
                    self.create_list_node(ListType::Bullet, 1.0)
                };
                self.set_direction_from_dom(list, doc, id);
                Some(Conversion {
                    nodes: vec![list],
                    after: Some(ImportAfter::ListChildren(list)),
                    for_child: None,
                    drop_children: false,
                })
            }
            "li" => self.convert_list_item_element(doc, id),
            "a" => {
                let content = doc.text_content(id);
                if !content.is_empty() || doc.element_children(id).next().is_some() {
                    let attrs = LinkAttributes {
                        rel: doc.attr(id, "rel").map(str::to_string),
                        target: doc.attr(id, "target").map(str::to_string),
                        title: doc.attr(id, "title").map(str::to_string),
                    };
                    let l = self.create_link_node(doc.attr(id, "href").unwrap_or(""), attrs);
                    return conv(vec![l]);
                }
                conv(Vec::new())
            }
            "div" => {
                let is_code = doc.style(id, "font-family").contains("monospace");
                if is_code {
                    let c = self.create_code_node(None);
                    return conv(vec![c]);
                }
                conv(Vec::new())
            }
            "pre" => self.convert_pre_element(doc, id),
            "table" => {
                if doc.has_class(id, "js-file-line-container") {
                    let c = self.create_code_node(None);
                    return conv(vec![c]);
                }
                self.convert_table_element(doc, id)
            }
            "tr" => {
                if doc
                    .closest(id, "table")
                    .is_some_and(|t| doc.has_class(t, "js-file-line-container"))
                {
                    return conv(Vec::new());
                }
                let height = px_value(&doc.style(id, "height"));
                let row = self.create_table_row_node(height);
                self.set_direction_from_dom(row, doc, id);
                Some(Conversion {
                    nodes: vec![row],
                    after: Some(ImportAfter::Descendants(NodeType::TableCell)),
                    for_child: None,
                    drop_children: false,
                })
            }
            "td" | "th" => {
                if name == "td"
                    && (doc.has_class(id, "js-file-line")
                        || doc
                            .closest(id, "table")
                            .is_some_and(|t| doc.has_class(t, "js-file-line-container")))
                {
                    return conv(Vec::new());
                }
                self.convert_table_cell_element(doc, id)
            }
            "hr" => {
                let hr = self.create_horizontal_rule_node();
                conv(vec![hr])
            }
            _ => None,
        }
    }

    /// $convertTextDOMNode: whitespace collapsed as the browser renders it,
    /// or raw text inside pre.
    fn convert_text_dom_node(&mut self, doc: &Document, id: DomId) -> Vec<NodeKey> {
        let raw = doc.text_content(id);
        if find_parent_pre(doc, id) {
            return self.generate_nodes_from_raw_text(&raw);
        }
        let mut text = collapse_ws(&raw.replace('\r', ""));
        if text.is_empty() {
            return Vec::new();
        }
        if text.starts_with(' ') {
            let mut prev = Some(id);
            let mut start_of_line = true;
            while let Some(p) = prev.and_then(|p| find_text_in_line(doc, p, false)) {
                prev = Some(p);
                let c = doc.text_content(p);
                if !c.is_empty() {
                    if c.ends_with([' ', '\t', '\n']) {
                        text.remove(0);
                    }
                    start_of_line = false;
                    break;
                }
            }
            if start_of_line {
                text.remove(0);
            }
        }
        if text.ends_with(' ') {
            let mut next = Some(id);
            let mut end_of_line = true;
            while let Some(n) = next.and_then(|n| find_text_in_line(doc, n, true)) {
                next = Some(n);
                let c = doc.text_content(n);
                let c = c.trim_start_matches([' ', '\t', '\n']);
                if !c.is_empty() {
                    end_of_line = false;
                    break;
                }
            }
            if end_of_line {
                text.pop();
            }
        }
        if text.is_empty() {
            return Vec::new();
        }
        vec![self.create_text_node(&text)]
    }

    fn convert_pre_element(&mut self, doc: &Document, id: DomId) -> Option<Conversion> {
        let language = doc.attr(id, "data-language").filter(|l| !l.is_empty());
        let theme = doc.attr(id, "data-theme").filter(|t| !t.is_empty());
        let c = self.create_code_node(language);
        self.code_set_theme(c, theme);
        Some(Conversion {
            nodes: vec![c],
            after: None,
            for_child: None,
            drop_children: false,
        })
    }

    fn convert_list_item_element(&mut self, doc: &Document, id: DomId) -> Option<Conversion> {
        let checkbox = |cx: &mut Cx, input: DomId| -> Option<Conversion> {
            if doc.attr(input, "type") != Some("checkbox") {
                return Some(Conversion {
                    nodes: Vec::new(),
                    after: None,
                    for_child: None,
                    drop_children: false,
                });
            }
            let li = cx.create_list_item_node(Some(doc.has_attr(input, "checked")));
            Some(Conversion {
                nodes: vec![li],
                after: Some(ImportAfter::ListItemFormat(li)),
                for_child: None,
                drop_children: false,
            })
        };
        if doc.has_class(id, "task-list-item") {
            for c in doc.element_children(id).collect::<Vec<_>>() {
                if doc.tag(c) == Some("input") {
                    return checkbox(self, c);
                }
            }
        }
        if doc.has_class(id, "joplin-checkbox") {
            for c in doc.element_children(id).collect::<Vec<_>>() {
                if doc.has_class(c, "checkbox-wrapper")
                    && let Some(first) = doc.element_children(c).next()
                    && doc.tag(first) == Some("input")
                {
                    return checkbox(self, first);
                }
            }
        }
        let checked = match doc.attr(id, "aria-checked") {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        };
        let li = self.create_list_item_node(checked);
        self.set_format_from_dom(li, doc, id);
        self.set_direction_from_dom(li, doc, id);
        Some(Conversion {
            nodes: vec![li],
            after: Some(ImportAfter::ListItemFormat(li)),
            for_child: None,
            drop_children: false,
        })
    }

    fn convert_table_element(&mut self, doc: &Document, id: DomId) -> Option<Conversion> {
        let t = self.create_table_node();
        if doc.has_attr(id, "data-lexical-row-striping") {
            self.table_set_row_striping(t, true);
        }
        if doc.has_attr(id, "data-lexical-frozen-column") {
            self.table_set_frozen_columns(t, 1.0);
        }
        if doc.has_attr(id, "data-lexical-frozen-row") {
            self.table_set_frozen_rows(t, 1.0);
        }
        if let Some(cg) = doc
            .element_children(id)
            .find(|c| doc.tag(*c) == Some("colgroup"))
        {
            let mut columns = Some(Vec::new());
            for col in doc
                .element_children(cg)
                .filter(|c| doc.tag(*c) == Some("col"))
            {
                let mut width = doc.style(col, "width");
                if px_value(&width).is_none() {
                    width = doc.attr(col, "width").unwrap_or("").to_string();
                    if width.is_empty() || !width.chars().all(|c| c.is_ascii_digit()) {
                        columns = None;
                        break;
                    }
                }
                if let Some(cs) = columns.as_mut() {
                    cs.push(parse_float_prefix(&width));
                }
            }
            if let Some(cs) = columns {
                self.table_set_col_widths(t, Some(cs));
            }
        }
        self.set_direction_from_dom(t, doc, id);
        Some(Conversion {
            nodes: vec![t],
            after: Some(ImportAfter::Descendants(NodeType::TableRow)),
            for_child: None,
            drop_children: false,
        })
    }

    fn convert_table_cell_element(&mut self, doc: &Document, id: DomId) -> Option<Conversion> {
        use super::node::table_cell_header_states as hs;
        let is_th = doc.tag(id) == Some("th");
        let width = px_value(&doc.style(id, "width"));
        let mut header = hs::NO_STATUS;
        if is_th {
            match doc.attr(id, "scope") {
                Some("col") => header = hs::COLUMN,
                Some("row") => header = hs::ROW,
                _ => {
                    let row = doc.parent_element(id).filter(|r| doc.tag(*r) == Some("tr"));
                    let in_header_row = row.is_some_and(|r| {
                        doc.parent_element(r)
                            .is_some_and(|g| doc.tag(g) == Some("thead"))
                            || row_index(doc, r) == Some(0)
                    });
                    let first_column = cell_index(doc, id) == Some(0);
                    if in_header_row {
                        header |= hs::ROW;
                    }
                    if first_column {
                        header |= hs::COLUMN;
                    }
                    if header == hs::NO_STATUS {
                        header = hs::ROW;
                    }
                }
            }
        }
        let col_span = span_attr(doc.attr(id, "colspan"), 1, 1000);
        let cell = self.create_table_cell_node(header, col_span, width);
        let row_span = span_attr(doc.attr(id, "rowspan"), 0, 65534);
        self.table_cell_set_row_span(cell, row_span);
        let bg = doc.style(id, "background-color");
        if !bg.is_empty() {
            self.table_cell_set_background_color(cell, Some(&bg));
        }
        let va = doc.style(id, "vertical-align");
        if va == "middle" || va == "bottom" {
            self.table_cell_set_vertical_align(cell, Some(&va));
        }
        self.set_direction_from_dom(cell, doc, id);
        let decoration = doc.style(id, "text-decoration");
        let words: Vec<&str> = decoration.split(' ').collect();
        let weight = doc.style(id, "font-weight");
        let fmt = CellFormat {
            bold: weight == "700" || weight == "bold",
            strikethrough: words.contains(&"line-through"),
            italic: doc.style(id, "font-style") == "italic",
            underline: words.contains(&"underline"),
            color: doc.style(id, "color"),
        };
        Some(Conversion {
            nodes: vec![cell],
            after: Some(ImportAfter::TableCell(fmt)),
            for_child: None,
            drop_children: false,
        })
    }

    /// $setFormatFromDOM: the alignment from style.textAlign.
    fn set_format_from_dom(&mut self, key: NodeKey, doc: &Document, id: DomId) {
        let a = doc.style(id, "text-align");
        if !a.is_empty()
            && let Some(f) = ElementFormat::from_name(&a)
        {
            self.element_set_format(key, f);
        }
    }

    /// setNodeIndentFromDOM: data-lexical-indent, else padding-inline-start
    /// in 40px steps.
    fn set_indent_from_dom(&mut self, key: NodeKey, doc: &Document, id: DomId) {
        if let Some(a) = doc.attr(id, "data-lexical-indent")
            && let Some(v) = parse_int_prefix(a)
            && v >= 0
        {
            self.set_indent(key, v as u32);
            return;
        }
        let size = parse_int_prefix(&doc.style(id, "padding-inline-start")).unwrap_or(0);
        let indent = (size as f64 / 40.0).round();
        self.set_indent(key, indent.max(0.0) as u32);
    }

    /// $setDirectionFromDOM: a dir of ltr or rtl.
    fn set_direction_from_dom(&mut self, key: NodeKey, doc: &Document, id: DomId) {
        match doc.attr(id, "dir") {
            Some("ltr") => self.element_set_direction(key, Some(Direction::Ltr)),
            Some("rtl") => self.element_set_direction(key, Some(Direction::Rtl)),
            _ => {}
        }
    }
}

impl Cx {
    /// $createArtificialNode__DO_NOT_USE: an element of type "artificial",
    /// Lexical's temporary wrapper (the HTML import wraps inline runs in one,
    /// then unwraps it).
    pub fn create_artificial_node(&mut self) -> NodeKey {
        self.create_custom_node(
            std::rc::Rc::new(ArtificialClass),
            Box::new(ArtificialData),
            "",
        )
    }
}

/// ArtificialNode__DO_NOT_USE: the temporary wrapper of an inline run
/// inside a block, unwrapped when the import ends.
struct ArtificialClass;

#[derive(Clone, Debug, PartialEq)]
struct ArtificialData;

impl super::class::NodeClass for ArtificialClass {
    fn node_type(&self) -> &str {
        "artificial"
    }
    fn base(&self) -> super::class::NodeBase {
        super::class::NodeBase::Element
    }
    fn import_json(&self, _json: &super::class::JsonMap) -> Box<dyn super::class::CustomData> {
        Box::new(ArtificialData)
    }
}

/// A DOM node's conversion output (DOMConversionOutput).
struct Conversion {
    nodes: Vec<NodeKey>,
    after: Option<ImportAfter>,
    for_child: Option<StyleFormat>,
    /// A forChild that returns null: the children's nodes are dropped.
    drop_children: bool,
}

/// The after steps of the conversions.
enum ImportAfter {
    /// ListNode's $normalizeChildren.
    ListChildren(NodeKey),
    /// ListItemNode's setFormatFromChildren.
    ListItemFormat(NodeKey),
    /// $descendantsMatching of a type (table rows, row cells).
    Descendants(NodeType),
    /// TableCellNode's paragraph wrapping and text formats.
    TableCell(CellFormat),
}

struct CellFormat {
    bold: bool,
    strikethrough: bool,
    italic: bool,
    underline: bool,
    color: String,
}

/// applyTextFormatFromStyle(style, shouldApply): the formats a text
/// element's style (and tag) give its text descendants.
#[derive(Clone, Debug)]
struct StyleFormat {
    bold: bool,
    strikethrough: bool,
    italic: bool,
    underline: bool,
    vertical_align: String,
    text_transform: String,
    apply: Option<TextFormatType>,
}

impl StyleFormat {
    fn from_style(doc: &Document, id: DomId, apply: Option<TextFormatType>) -> Self {
        let weight = doc.style(id, "font-weight");
        let decoration = doc.style(id, "text-decoration");
        let words: Vec<&str> = decoration.split(' ').collect();
        Self {
            bold: weight == "700" || weight == "bold",
            strikethrough: words.contains(&"line-through"),
            italic: doc.style(id, "font-style") == "italic",
            underline: words.contains(&"underline"),
            vertical_align: doc.style(id, "vertical-align"),
            text_transform: doc.style(id, "text-transform"),
            apply,
        }
    }

    fn apply(&self, cx: &mut Cx, node: NodeKey) -> NodeKey {
        let is_text = cx.node(node).is_text();
        let inline_formattable = !is_text
            && cx
                .node(node)
                .custom_class()
                .is_some_and(|c| c.inline_format(cx, node).is_some());
        if !is_text && !inline_formattable {
            return node;
        }
        let has = |cx: &Cx, ty: TextFormatType| {
            if is_text {
                cx.text_has_format(node, ty)
            } else {
                cx.node(node)
                    .custom_class()
                    .and_then(|c| c.inline_format(cx, node))
                    .is_some_and(|f| f & ty.bit() != 0)
            }
        };
        let toggle = |cx: &mut Cx, ty: TextFormatType| {
            if is_text {
                cx.text_toggle_format(node, ty);
            } else if let Some(c) = cx.node(node).custom_class().cloned() {
                let f = c.inline_format(cx, node).unwrap_or(0);
                let nf = toggle_text_format_type(f, ty, None);
                c.set_inline_format(cx, node, nf);
            }
        };
        let mut todo = Vec::new();
        if self.bold {
            todo.push(TextFormatType::Bold);
        }
        if self.strikethrough {
            todo.push(TextFormatType::Strikethrough);
        }
        if self.italic {
            todo.push(TextFormatType::Italic);
        }
        if self.underline {
            todo.push(TextFormatType::Underline);
        }
        if self.vertical_align == "sub" {
            todo.push(TextFormatType::Subscript);
        }
        if self.vertical_align == "super" {
            todo.push(TextFormatType::Superscript);
        }
        match self.text_transform.as_str() {
            "lowercase" => todo.push(TextFormatType::Lowercase),
            "uppercase" => todo.push(TextFormatType::Uppercase),
            "capitalize" => todo.push(TextFormatType::Capitalize),
            _ => {}
        }
        if let Some(a) = self.apply {
            todo.push(a);
        }
        for ty in todo {
            if !has(cx, ty) {
                toggle(cx, ty);
            }
        }
        node
    }
}

/// IGNORE_TAGS: style and script.
fn is_ignored(doc: &Document, id: DomId) -> bool {
    matches!(doc.tag(id), Some("style" | "script"))
}

fn is_google_docs_title(doc: &Document, id: DomId) -> bool {
    doc.tag(id) == Some("span") && doc.style(id, "font-size") == "26pt"
}

fn is_dom_checklist(doc: &Document, id: DomId) -> bool {
    doc.attr(id, "__lexicallisttype") == Some("check")
        || doc.has_class(id, "contains-task-list")
        || doc.attr(id, "data-is-checklist") == Some("1")
        || doc
            .children(id)
            .iter()
            .any(|c| doc.is_element(*c) && doc.has_attr(*c, "aria-checked"))
}

fn is_whitespace_text(doc: &Document, id: DomId) -> bool {
    doc.is_text(id) && {
        let t = doc.text_content(id);
        !t.is_empty() && t.chars().all(|c| matches!(c, ' ' | '\t' | '\n'))
    }
}

/// isOnlyChildInBlockNode.
fn is_only_child_in_block(doc: &Document, id: DomId) -> bool {
    let Some(p) = doc.parent_element(id).filter(|p| doc.is_block_dom_node(*p)) else {
        return false;
    };
    let first = doc.first_child(p).expect("child");
    if first == id || (doc.next_sibling(first) == Some(id) && is_whitespace_text(doc, first)) {
        let last = doc.last_child(p).expect("child");
        if last == id || (doc.previous_sibling(last) == Some(id) && is_whitespace_text(doc, last)) {
            return true;
        }
    }
    false
}

/// isLastChildInBlockNode.
fn is_last_child_in_block(doc: &Document, id: DomId) -> bool {
    let Some(p) = doc.parent_element(id).filter(|p| doc.is_block_dom_node(*p)) else {
        return false;
    };
    let first = doc.first_child(p).expect("child");
    if first == id || (doc.next_sibling(first) == Some(id) && is_whitespace_text(doc, first)) {
        return false;
    }
    let last = doc.last_child(p).expect("child");
    last == id || (doc.previous_sibling(last) == Some(id) && is_whitespace_text(doc, last))
}

/// isDomNodeBetweenTwoInlineNodes.
fn is_between_two_inline_nodes(doc: &Document, id: DomId) -> bool {
    match (doc.next_sibling(id), doc.previous_sibling(id)) {
        (Some(n), Some(p)) => doc.is_inline_dom_node(n) && doc.is_inline_dom_node(p),
        _ => false,
    }
}

/// findParentPreDOMNode: a pre (or white-space: pre*) ancestor.
fn find_parent_pre(doc: &Document, id: DomId) -> bool {
    let mut p = doc.parent(id);
    while let Some(x) = p {
        if doc.is_element(x)
            && (doc.tag(x) == Some("pre") || doc.style(x, "white-space").starts_with("pre"))
        {
            return true;
        }
        p = doc.parent(x);
    }
    false
}

/// findTextInLine: the text before or after in the same rendered line.
fn find_text_in_line(doc: &Document, text: DomId, forward: bool) -> Option<DomId> {
    let mut node = text;
    loop {
        let mut sibling = if forward {
            doc.next_sibling(node)
        } else {
            doc.previous_sibling(node)
        };
        while sibling.is_none() {
            node = doc.parent_element(node)?;
            sibling = if forward {
                doc.next_sibling(node)
            } else {
                doc.previous_sibling(node)
            };
        }
        node = sibling.expect("sibling");
        if doc.is_element(node) {
            let display = doc.style(node, "display");
            if (display.is_empty() && !doc.is_inline_dom_node(node))
                || (!display.is_empty() && !display.starts_with("inline"))
            {
                return None;
            }
        }
        while let Some(d) = if forward {
            doc.first_child(node)
        } else {
            doc.last_child(node)
        } {
            node = d;
        }
        if doc.is_text(node) {
            return Some(node);
        }
        if doc.tag(node) == Some("br") {
            return None;
        }
    }
}

/// textContent.replace(/[ \t\n]+/g, ' ').
fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for c in s.chars() {
        if matches!(c, ' ' | '\t' | '\n') {
            if !in_ws {
                out.push(' ');
            }
            in_ws = true;
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    out
}

/// PIXEL_VALUE_REG_EXP (/^(\d+(?:\.\d+)?)px$/) and parseFloat.
fn px_value(s: &str) -> Option<f64> {
    let n = s.strip_suffix("px")?;
    let (int, frac) = match n.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (n, None),
    };
    if int.is_empty() || !int.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if let Some(f) = frac
        && (f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    n.parse().ok()
}

/// parseInt(s, 10).
fn parse_int_prefix(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, digits) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let len = digits.chars().take_while(char::is_ascii_digit).count();
    if len == 0 {
        return None;
    }
    let v: i64 = digits[..len].parse().ok()?;
    Some(if neg { -v } else { v })
}

/// parseFloat.
fn parse_float_prefix(s: &str) -> f64 {
    let t = s.trim_start();
    let mut end = 0;
    let mut seen_dot = false;
    for (i, c) in t.char_indices() {
        if c.is_ascii_digit() || (c == '-' && i == 0) {
            end = i + 1;
        } else if c == '.' && !seen_dot {
            seen_dot = true;
            end = i + 1;
        } else {
            break;
        }
    }
    t[..end].parse().unwrap_or(f64::NAN)
}

/// The rules for parsing non-negative integers (ol.start allows negatives).
fn parse_html_int(s: &str) -> Option<i64> {
    parse_int_prefix(s)
}

/// HTMLTableCellElement.colSpan and rowSpan: clamped, a default for
/// missing or invalid values.
fn span_attr(v: Option<&str>, min: u32, max: u32) -> u32 {
    match v.and_then(parse_int_prefix) {
        Some(n) if n >= 0 => {
            let n = n.min(max as i64) as u32;
            if n < min.max(1) && min == 1 {
                1
            } else {
                n.max(min)
            }
        }
        _ => 1,
    }
}

/// HTMLTableCellElement.cellIndex.
fn cell_index(doc: &Document, cell: DomId) -> Option<usize> {
    let row = doc
        .parent_element(cell)
        .filter(|r| doc.tag(*r) == Some("tr"))?;
    doc.element_children(row)
        .filter(|c| matches!(doc.tag(*c), Some("td" | "th")))
        .position(|c| c == cell)
}

/// HTMLTableRowElement.rowIndex: the row's index among the table's rows
/// (thead first, then tbody and direct rows, then tfoot).
fn row_index(doc: &Document, row: DomId) -> Option<usize> {
    let table = doc.closest(row, "table")?;
    let rows_of = |g: DomId| -> Vec<DomId> {
        doc.element_children(g)
            .filter(|r| doc.tag(*r) == Some("tr"))
            .collect()
    };
    let mut all = Vec::new();
    for g in doc
        .element_children(table)
        .filter(|g| doc.tag(*g) == Some("thead"))
    {
        all.extend(rows_of(g));
    }
    for g in doc.element_children(table) {
        match doc.tag(g) {
            Some("tbody") => all.extend(rows_of(g)),
            Some("tr") => all.push(g),
            _ => {}
        }
    }
    for g in doc
        .element_children(table)
        .filter(|g| doc.tag(*g) == Some("tfoot"))
    {
        all.extend(rows_of(g));
    }
    all.iter().position(|r| *r == row)
}

/// The CSSOM value normalization the export applies, for the DOM reads.
pub(crate) fn css_value_for(prop: &str, v: &str) -> String {
    normalize_css_value(prop, v)
}
