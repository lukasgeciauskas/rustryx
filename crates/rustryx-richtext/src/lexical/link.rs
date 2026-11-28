//! Links: LinkNode and AutoLinkNode accessors, $toggleLink, the link
//! transform, registerLink (TOGGLE_LINK_COMMAND with the URL validation
//! hook), formatUrl and sanitizeUrl.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/link/src/LexicalLinkNode.ts,
//! LexicalLinkExtension.ts (registerLink).

use std::rc::Rc;

use super::caret::{CaretDirection, PointCaret};
use super::commands::*;
use super::cx::{Cx, LinkAttributes};
use super::editor::{Editor, Unregister, merge_register};
use super::node::*;
use super::selection::{NodeSelection, PointRef, PointType, Selection};

/// TOGGLE_LINK_COMMAND's payload: a URL with attributes, or None to unlink.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkPayload {
    /// The URL (None removes links).
    pub url: Option<String>,
    /// rel (None leaves it; Some(None) sets null).
    pub rel: Option<Option<String>>,
    /// target.
    pub target: Option<Option<String>>,
    /// title.
    pub title: Option<Option<String>>,
}

impl LinkPayload {
    /// A link to url with no attributes.
    pub fn url(url: &str) -> Self {
        Self {
            url: Some(url.to_string()),
            ..Self::default()
        }
    }

    /// Unlink.
    pub fn unlink() -> Self {
        Self::default()
    }
}

/// TOGGLE_LINK_COMMAND.
pub const TOGGLE_LINK_COMMAND: Command<LinkPayload> = Command::new("TOGGLE_LINK_COMMAND");

/// The attributes $toggleLink applies (undefined vs null kept apart).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToggleAttributes {
    /// rel; Lexical's default is "noreferrer".
    pub rel: Option<Option<String>>,
    /// target.
    pub target: Option<Option<String>>,
    /// title.
    pub title: Option<Option<String>>,
}

impl Cx {
    /// $isLinkNode (links and autolinks).
    pub fn is_link_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| matches!(self.node(k).ty, NodeType::Link | NodeType::AutoLink))
    }

    /// $isAutoLinkNode.
    pub fn is_auto_link_node(&self, key: impl Into<Option<NodeKey>>) -> bool {
        key.into()
            .is_some_and(|k| self.node(k).ty == NodeType::AutoLink)
    }

    fn link_mut(&mut self, key: NodeKey) -> &mut LinkFields {
        match &mut self.get_writable(key).ext {
            NodeExt::Link(l) => l,
            _ => panic!("Expected node {key} to be a link"),
        }
    }

    /// LinkNode.getURL.
    pub fn link_get_url(&self, key: NodeKey) -> &str {
        self.node(key).link().map_or("", |l| l.url.as_str())
    }

    /// LinkNode.setURL.
    pub fn link_set_url(&mut self, key: NodeKey, url: &str) {
        self.link_mut(key).url = url.to_string();
    }

    /// LinkNode.setTarget.
    pub fn link_set_target(&mut self, key: NodeKey, target: Option<&str>) {
        self.link_mut(key).target = target.map(str::to_string);
    }

    /// LinkNode.setRel.
    pub fn link_set_rel(&mut self, key: NodeKey, rel: Option<&str>) {
        self.link_mut(key).rel = rel.map(str::to_string);
    }

    /// LinkNode.setTitle.
    pub fn link_set_title(&mut self, key: NodeKey, title: Option<&str>) {
        self.link_mut(key).title = title.map(str::to_string);
    }

    /// AutoLinkNode.setIsUnlinked.
    pub fn auto_link_set_is_unlinked(&mut self, key: NodeKey, value: bool) {
        self.link_mut(key).is_unlinked = value;
    }

    /// LinkNode.shouldMergeAdjacentLink (autolinks never merge).
    pub fn should_merge_adjacent_link(&self, link: NodeKey, other: NodeKey) -> bool {
        if self.node(link).ty == NodeType::AutoLink {
            return false;
        }
        let (a, b) = (self.node(link), self.node(other));
        a.ty == b.ty && a.link() == b.link()
    }

    fn save_caret_pair(&self, which: PointRef) -> [PointCaret; 2] {
        let p = self.selection_point(which).expect("point");
        let next = self.caret_from_point(&p, CaretDirection::Next);
        [next, self.get_flipped(&next)]
    }

    fn restore_caret_pair(&mut self, which: PointRef, pair: &[PointCaret; 2]) {
        for c in pair {
            if self.has_node(c.origin()) && self.is_attached(c.origin()) {
                let n = self.normalize_caret(*c);
                self.set_point_from_caret(which, &n);
                return;
            }
        }
    }

    /// $linkNodeTransform: blocks inside a link move out (taking a copy of
    /// the link around their children), and adjacent equal links merge.
    pub fn link_node_transform(&mut self, link: NodeKey) {
        let is_range = self.range_selection().is_some();
        let mut anchor_pair = if is_range {
            Some(self.save_caret_pair(PointRef::Anchor))
        } else {
            None
        };
        let mut focus_pair = if is_range {
            Some(self.save_caret_pair(PointRef::Focus))
        } else {
            None
        };
        let mut transformed = false;
        let mut child = self.get_first_child(link);
        while let Some(node) = child {
            let next = self.node(node).next;
            if self.node(node).is_element() && !self.is_inline(node) {
                let block_children = self.get_children(node);
                if !block_children.is_empty() {
                    let inner = self.copy_node(link);
                    self.append(inner, &block_children);
                    self.append(node, &[inner]);
                    transformed = true;
                }
                let caret = PointCaret::Sibling {
                    origin: node,
                    dir: CaretDirection::Next,
                };
                let rewound = self.rewind_sibling_caret(&caret);
                self.insert_node_to_nearest_root_at_caret(
                    node,
                    &rewound,
                    &super::caret::SplitOptions::no_split(),
                );
            }
            child = next;
        }
        let fix = |cx: &Cx,
                   pair: [PointCaret; 2],
                   absorbing: NodeKey,
                   merging: NodeKey|
         -> [PointCaret; 2] {
            let affected = |c: &PointCaret| c.is_sibling() && c.origin() == absorbing;
            if !affected(&pair[0]) && !affected(&pair[1]) {
                return pair;
            }
            let fixed = cx.normalize_caret(PointCaret::Child {
                origin: merging,
                dir: CaretDirection::Next,
            });
            [fixed, cx.get_flipped(&fixed)]
        };
        if self.is_attached(link) {
            let prev = self.node(link).prev;
            if let Some(p) =
                prev.filter(|p| self.is_link_node(*p) && self.should_merge_adjacent_link(*p, link))
            {
                anchor_pair = anchor_pair.map(|a| fix(self, a, p, link));
                focus_pair = focus_pair.map(|f| fix(self, f, p, link));
                let children = self.get_children(link);
                self.append(p, &children);
                self.remove(link);
                self.restore_link_selection(anchor_pair, focus_pair);
                return;
            }
            let next = self.node(link).next;
            if let Some(n) =
                next.filter(|n| self.is_link_node(*n) && self.should_merge_adjacent_link(link, *n))
            {
                anchor_pair = anchor_pair.map(|a| fix(self, a, link, n));
                focus_pair = focus_pair.map(|f| fix(self, f, link, n));
                let children = self.get_children(n);
                self.append(link, &children);
                self.remove(n);
                transformed = true;
            }
        }
        if !transformed {
            return;
        }
        if self.has_node(link) && !self.can_be_empty(link) && self.is_empty(link) {
            let parent = self.node(link).parent;
            self.remove(link);
            if let Some(p) = parent
                && self.is_empty(p)
            {
                self.remove(p);
            }
        }
        self.restore_link_selection(anchor_pair, focus_pair);
    }

    fn restore_link_selection(
        &mut self,
        anchor: Option<[PointCaret; 2]>,
        focus: Option<[PointCaret; 2]>,
    ) {
        if self.range_selection().is_none() {
            return;
        }
        if let Some(a) = anchor {
            self.restore_caret_pair(PointRef::Anchor, &a);
        }
        if let Some(f) = focus {
            self.restore_caret_pair(PointRef::Focus, &f);
        }
        self.normalize_selection_experimental();
    }

    fn find_plain_link_parent(&self, node: NodeKey) -> Option<NodeKey> {
        self.find_matching_parent(node, |cx, p| cx.node(p).ty == NodeType::Link)
    }

    fn apply_link_attrs(
        &mut self,
        link: NodeKey,
        url: &str,
        attrs: &ToggleAttributes,
        rel: &Option<String>,
    ) {
        self.link_set_url(link, url);
        if let Some(t) = &attrs.target {
            self.link_set_target(link, t.as_deref());
        }
        self.link_set_rel(link, rel.as_deref());
        if let Some(t) = &attrs.title {
            self.link_set_title(link, t.as_deref());
        }
    }

    /// $toggleLink(url, attributes): wraps the selection in a link, updates
    /// the link it is in, or (url None) removes links from it.
    pub fn toggle_link(&mut self, url: Option<&str>, attrs: &ToggleAttributes) {
        let rel: Option<String> = match &attrs.rel {
            None => Some("noreferrer".to_string()),
            Some(r) => r.clone(),
        };
        let new_attrs = LinkAttributes {
            rel: rel.clone(),
            target: attrs.target.clone().flatten(),
            title: attrs.title.clone().flatten(),
        };
        let Some(sel) = self.get_selection().cloned() else {
            return;
        };
        if let Selection::Node(ns) = &sel {
            let nodes: Vec<NodeKey> = ns
                .nodes
                .iter()
                .copied()
                .filter(|k| self.has_node(*k))
                .collect();
            for node in nodes {
                match url {
                    None => {
                        if let Some(lp) = self.find_plain_link_parent(node) {
                            self.insert_before(lp, node);
                            if self.get_children_size(lp) == 0 {
                                self.remove(lp);
                            }
                        }
                    }
                    Some(u) => {
                        if let Some(existing) = self.find_plain_link_parent(node) {
                            self.apply_link_attrs(existing, u, attrs, &rel);
                        } else {
                            let l = self.create_link_node(u, new_attrs.clone());
                            self.insert_before(node, l);
                            self.append(l, &[node]);
                        }
                    }
                }
            }
            return;
        }
        let Selection::Range(r) = &sel else {
            return;
        };
        if r.is_collapsed()
            && url.is_none()
            && let Some(&node) = self.selection_nodes_of(&sel).first()
        {
            if let Some(pl) = self.find_plain_link_parent(node) {
                let parent = self.get_parent_or_throw(pl);
                let idx = self.get_index_within_parent(pl).unwrap_or(0);
                let children = self.get_children(pl);
                self.splice(parent, idx, 0, &children);
                self.remove(pl);
            }
            return;
        }
        let nodes = self.selection_extract();
        let Some(url) = url else {
            let mut processed: Vec<NodeKey> = Vec::new();
            for &node in &nodes {
                if !self.has_node(node) {
                    continue;
                }
                if let Some(pl) = self.find_plain_link_parent(node) {
                    if processed.contains(&pl) {
                        continue;
                    }
                    self.split_link_at_selection(pl, &nodes);
                    processed.push(pl);
                }
            }
            return;
        };
        let mut updated: Vec<NodeKey> = Vec::new();
        let update = |cx: &mut Cx, link: NodeKey, updated: &mut Vec<NodeKey>| {
            if updated.contains(&link) {
                return;
            }
            updated.push(link);
            cx.apply_link_attrs(link, url, attrs, &rel);
        };
        if nodes.len() == 1
            && let Some(l) = self.find_matching_parent(nodes[0], |cx, n| cx.is_link_node(n))
        {
            update(self, l, &mut updated);
            return;
        }
        self.with_selected_nodes(|cx| {
            let mut link_node: Option<NodeKey> = None;
            for &node in &nodes {
                if !cx.has_node(node) || !cx.is_attached(node) {
                    continue;
                }
                if let Some(pl) = cx.find_matching_parent(node, |cx, n| cx.is_link_node(n)) {
                    update(cx, pl, &mut updated);
                    continue;
                }
                if cx.node(node).is_element() {
                    if !cx.is_inline(node) {
                        continue;
                    }
                    if cx.is_link_node(node) {
                        if cx.node(node).ty != NodeType::AutoLink
                            && link_node
                                .is_none_or(|l| !cx.is_parent_of(cx.get_parent_or_throw(l), node))
                        {
                            update(cx, node, &mut updated);
                            link_node = Some(node);
                            continue;
                        }
                        for child in cx.get_children(node) {
                            cx.insert_before(node, child);
                        }
                        cx.remove(node);
                        continue;
                    }
                }
                let prev = cx.node(node).prev;
                if let Some(p) = prev
                    && cx.is_link_node(p)
                    && Some(p) == link_node
                {
                    cx.append(p, &[node]);
                    continue;
                }
                let l = cx.create_link_node(url, new_attrs.clone());
                cx.insert_after(node, l);
                cx.append(l, &[node]);
                link_node = Some(l);
            }
        });
    }

    fn point_node_at(&self, which: PointRef, delta: i64) -> Option<NodeKey> {
        let p = self.selection_point(which)?;
        if p.ty == PointType::Element {
            let idx = p.offset as i64 + delta;
            if idx < 0 {
                return None;
            }
            return self.get_children(p.key).get(idx as usize).copied();
        }
        None
    }

    fn with_selected_nodes(&mut self, f: impl FnOnce(&mut Cx)) {
        if self.range_selection().is_none() {
            f(self);
            return;
        }
        self.normalize_selection_experimental();
        let backward = self.selection_is_backward();
        let anchor_node = self.point_node_at(PointRef::Anchor, if backward { -1 } else { 0 });
        let focus_node = self.point_node_at(PointRef::Focus, if backward { 0 } else { -1 });
        f(self);
        if (anchor_node.is_some() || focus_node.is_some())
            && let Some(mut fin) = self.range_selection().cloned()
        {
            if let Some(a) = anchor_node
                && let Some(ap) = self.has_node(a).then(|| self.node(a).parent).flatten()
            {
                let idx =
                    self.get_index_within_parent(a).unwrap_or(0) + if backward { 1 } else { 0 };
                fin.anchor = super::selection::Point::element(ap, idx);
            }
            if let Some(fnode) = focus_node
                && let Some(fp) = self
                    .has_node(fnode)
                    .then(|| self.node(fnode).parent)
                    .flatten()
            {
                let idx =
                    self.get_index_within_parent(fnode).unwrap_or(0) + if backward { 0 } else { 1 };
                fin.focus = super::selection::Point::element(fp, idx);
            }
            self.set_selection(Some(Selection::Range(fin)));
            self.normalize_selection_experimental();
        }
    }

    fn split_link_at_selection(&mut self, link: NodeKey, extracted: &[NodeKey]) {
        let extracted_keys: Vec<NodeKey> = extracted
            .iter()
            .copied()
            .filter(|n| self.has_node(*n) && self.is_parent_of(link, *n))
            .collect();
        let all = self.get_children(link);
        let is_extracted = |cx: &Cx, c: NodeKey| -> bool {
            extracted_keys.contains(&c)
                || (cx.node(c).is_element()
                    && extracted.iter().any(|n| {
                        cx.has_node(*n) && cx.is_parent_of(link, *n) && cx.is_parent_of(c, *n)
                    }))
        };
        let extracted_children: Vec<NodeKey> = all
            .iter()
            .copied()
            .filter(|c| is_extracted(self, *c))
            .collect();
        if extracted_children.len() == all.len() {
            for c in all {
                self.insert_before(link, c);
            }
            self.remove(link);
            return;
        }
        let first = all.iter().position(|c| is_extracted(self, *c));
        let last = all.iter().rposition(|c| is_extracted(self, *c));
        let (Some(first), Some(last)) = (first, last) else {
            return;
        };
        let at_start = first == 0;
        let at_end = last == all.len() - 1;
        if at_start {
            for &c in &extracted_children {
                self.insert_before(link, c);
            }
        } else if at_end {
            for &c in extracted_children.iter().rev() {
                self.insert_after(link, c);
            }
        } else {
            for &c in extracted_children.iter().rev() {
                self.insert_after(link, c);
            }
            let trailing: Vec<NodeKey> = all[last + 1..].to_vec();
            if !trailing.is_empty() {
                let new_link = self.copy_node(link);
                let lastc = *extracted_children.last().expect("non-empty");
                self.insert_after(lastc, new_link);
                for c in trailing {
                    self.append(new_link, &[c]);
                }
            }
        }
    }
}

/// formatUrl: adds a scheme (https://, mailto: or tel:) when the URL has none.
pub fn format_url(url: &str) -> String {
    let has_scheme = {
        let mut it = url.char_indices();
        match it.next() {
            Some((_, c)) if c.is_ascii_alphabetic() => {
                let mut ok = false;
                for (_, c) in it {
                    if c == ':' {
                        ok = true;
                        break;
                    }
                    if !(c.is_ascii_alphanumeric() || c == '+' || c == '.' || c == '-') {
                        break;
                    }
                }
                ok
            }
            _ => false,
        }
    };
    if has_scheme || url.starts_with(['/', '#', '.']) {
        return url.to_string();
    }
    if url.contains('@') {
        return format!("mailto:{url}");
    }
    let is_phone = {
        let t = url.strip_prefix('+').unwrap_or(url);
        t.chars().count() >= 5
            && t.chars().all(|c| {
                c.is_ascii_digit() || c.is_whitespace() || c == '(' || c == ')' || c == '-'
            })
    };
    if is_phone {
        return format!("tel:{url}");
    }
    format!("https://{url}")
}

/// LinkNode.sanitizeUrl: 'about:blank' for schemes outside http, https,
/// mailto, sms and tel.
pub fn sanitize_url(url: &str) -> String {
    let raw = url;
    let formatted = format_url(url);
    let supported = ["http:", "https:", "mailto:", "sms:", "tel:"];
    match url::Url::parse(&format_url(&formatted)) {
        Ok(u) => {
            let scheme = format!("{}:", u.scheme());
            if !supported.contains(&scheme.as_str()) {
                return "about:blank".into();
            }
        }
        Err(_) => {
            let normalized: String = raw
                .chars()
                .filter(|c| !(c.is_control() || c.is_whitespace()))
                .collect();
            if let Some(i) = normalized.find(':') {
                let scheme = &normalized[..i];
                let valid = scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                    && scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '.' || c == '-');
                if valid
                    && !supported.contains(&format!("{}:", scheme.to_ascii_lowercase()).as_str())
                {
                    return "about:blank".into();
                }
            }
        }
    }
    formatted
}

/// A URL validation hook (LinkPlugin's validateUrl).
pub type ValidateUrl = Rc<dyn Fn(&str) -> bool>;

/// registerLink(editor, {validateUrl, attributes}): the link transform,
/// TOGGLE_LINK_COMMAND, and (with validateUrl) pasting a URL over a
/// selection links it.
pub fn register_link(
    editor: &Editor,
    validate_url: Option<ValidateUrl>,
    attributes: Option<ToggleAttributes>,
) -> Unregister {
    let v1 = validate_url.clone();
    let a1 = attributes.clone().unwrap_or_default();
    let mut regs = vec![
        editor.register_node_transform("link", |cx, k| cx.link_node_transform(k)),
        editor.register_command(
            &TOGGLE_LINK_COMMAND,
            move |cx, payload| {
                let Some(url) = payload.url.as_deref() else {
                    cx.toggle_link(None, &ToggleAttributes::default());
                    return true;
                };
                if let Some(v) = &v1
                    && !v(url)
                {
                    return false;
                }
                let merged = ToggleAttributes {
                    rel: payload.rel.clone().or(a1.rel.clone()),
                    target: payload.target.clone().or(a1.target.clone()),
                    title: payload.title.clone().or(a1.title.clone()),
                };
                cx.toggle_link(Some(url), &merged);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
    ];
    if let Some(v) = validate_url {
        let attrs = attributes.unwrap_or_default();
        regs.push(editor.register_command(
            &PASTE_COMMAND,
            move |cx, event| {
                let Some(sel) = cx.range_selection().cloned() else {
                    return false;
                };
                if sel.is_collapsed() {
                    return false;
                }
                let mut text = event.clipboard_data.borrow().get_data("text");
                if text.is_empty() {
                    text = event.clipboard_data.borrow().get_data("text/plain");
                }
                if !v(&text) {
                    return false;
                }
                let nodes = cx.selection_get_nodes();
                if !nodes.iter().any(|&n| {
                    cx.node(n).is_element() || (cx.node(n).is_text() && !cx.is_simple_text(n))
                }) {
                    let payload = LinkPayload {
                        url: Some(text),
                        rel: attrs.rel.clone(),
                        target: attrs.target.clone(),
                        title: attrs.title.clone(),
                    };
                    cx.dispatch_command(&TOGGLE_LINK_COMMAND, &payload);
                    event.prevent_default();
                    return true;
                }
                false
            },
            COMMAND_PRIORITY_LOW,
        ));
    }
    merge_register(regs)
}

#[allow(dead_code)]
fn unused(_: NodeSelection) {}
