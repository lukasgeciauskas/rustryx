//! The clipboard: Lexical's own JSON format ($generateJSONFromSelectedNodes,
//! $insertGeneratedNodes), plain text and HTML, for copy, cut and paste.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/clipboard/src/clipboard.ts,
//! ClipboardImportExtension.ts (the default importers),
//! @lexical/selection/src/lexical-node.ts ($sliceSelectedTextNodeContent).

use serde_json::{Map, Value};

use super::caret::{CaretDirection, PointCaret, RootMode};
use super::commands::{ClipboardEvent, DataTransfer, SELECTION_INSERT_CLIPBOARD_NODES_COMMAND};
use super::cx::Cx;
use super::node::*;
use super::range_ops::{RawPart, tokenize_raw_text};
use super::selection::Selection;

/// The MIME type of Lexical's clipboard JSON.
pub const LEXICAL_MIME_TYPE: &str = "application/x-lexical-editor";

impl Cx {
    /// $sliceSelectedTextNodeContent: the part of a text node's text the
    /// selection covers (the whole text when it is not an edge).
    pub fn slice_selected_text_node_content(&self, sel: &Selection, node: NodeKey) -> String {
        let text = self.node(node).text_str().to_string();
        let Some((anchor, focus)) = sel.start_end_points() else {
            return text;
        };
        if !self.is_selected(node, Some(sel)) || self.is_token_or_segmented(node) {
            return text;
        }
        let is_backward = match sel {
            Selection::Range(r) => self.is_backward_of(r),
            Selection::Table(t) => self.point_is_before(&t.focus, &t.anchor),
            Selection::Node(_) => false,
        };
        let (an, fnode) = (anchor.key, focus.key);
        let is_anchor = node == an;
        let is_focus = node == fnode;
        if !(is_anchor || is_focus) {
            return text;
        }
        let (ao, fo) = self.get_character_offsets(&anchor, &focus);
        let is_same = an == fnode;
        let is_first = node == if is_backward { fnode } else { an };
        let is_last = node == if is_backward { an } else { fnode };
        let (mut start, mut end) = (0usize, None::<usize>);
        if is_same {
            start = ao.min(fo);
            end = Some(ao.max(fo));
        } else if is_first {
            start = if is_backward { fo } else { ao };
        } else if is_last {
            end = Some(if is_backward { ao } else { fo });
        }
        let s = floor_char_boundary(&text, start);
        let e = end.map_or(text.len(), |e| floor_char_boundary(&text, e));
        if s <= e {
            text[s..e].to_string()
        } else {
            String::new()
        }
    }

    fn append_nodes_to_json(
        &self,
        selection: Option<&Selection>,
        node: NodeKey,
        target: &mut Vec<Value>,
    ) -> bool {
        let mut should_include = match selection {
            Some(s) => self.is_selected(node, Some(s)),
            None => true,
        };
        let should_exclude = self.node(node).is_element()
            && self.exclude_from_copy(node, Some(super::class::ExtractDestination::Clone));
        let mut serialized = self.export_node_json(node);
        let mut text_empty = false;
        if self.node(node).is_text() {
            if let Some(s) = selection {
                let t = self.slice_selected_text_node_content(s, node);
                text_empty = t.is_empty();
                serialized.insert("text".into(), Value::String(t));
            } else {
                text_empty = self.node(node).text_str().is_empty();
            }
        }
        if text_empty {
            should_include = false;
        }
        let child_selection = if should_include
            && matches!(selection, Some(Selection::Node(_)))
            && self.node(node).is_element()
        {
            None
        } else {
            selection
        };
        let mut child_target: Vec<Value> = Vec::new();
        if self.node(node).is_element() {
            for child in self.get_children(node) {
                let include_child =
                    self.append_nodes_to_json(child_selection, child, &mut child_target);
                if !should_include
                    && self.node(node).is_element()
                    && include_child
                    && self.extract_with_child(
                        node,
                        child,
                        selection,
                        super::class::ExtractDestination::Clone,
                    )
                {
                    should_include = true;
                }
            }
            serialized.insert("children".into(), Value::Array(child_target.clone()));
        }
        if should_include && !should_exclude {
            target.push(Value::Object(serialized));
        } else {
            target.extend(child_target);
        }
        should_include
    }

    /// $generateJSONFromSelectedNodes(editor, selection): {namespace, nodes}.
    pub fn generate_json_from_selected_nodes(&self, selection: Option<&Selection>) -> Value {
        let mut nodes = Vec::new();
        for top in self.get_children(NodeKey::ROOT) {
            self.append_nodes_to_json(selection, top, &mut nodes);
        }
        let mut m = Map::new();
        m.insert(
            "namespace".into(),
            Value::String(self.editor.namespace().to_string()),
        );
        m.insert("nodes".into(), Value::Array(nodes));
        Value::Object(m)
    }

    /// $generateNodesFromSerializedNodes.
    pub fn generate_nodes_from_serialized_nodes(&mut self, nodes: &[Value]) -> Vec<NodeKey> {
        let mut out = Vec::new();
        for n in nodes {
            if let Ok(k) = self.parse_serialized_node(n) {
                out.push(k);
            }
        }
        out
    }

    /// $getLexicalContent: the selection as Lexical clipboard JSON (None for
    /// a collapsed or empty selection).
    pub fn get_lexical_content(&self) -> Option<String> {
        let sel = self.get_selection()?;
        if sel.is_collapsed() || self.selection_nodes_of(sel).is_empty() {
            return None;
        }
        Some(super::json::stringify(
            &self.generate_json_from_selected_nodes(Some(sel)),
        ))
    }

    /// $getHtmlContent: the selection as HTML ("" for a collapsed or empty
    /// selection).
    pub fn get_html_content(&self) -> String {
        let Some(sel) = self.get_selection() else {
            return String::new();
        };
        if sel.is_collapsed() || self.selection_nodes_of(sel).is_empty() {
            return String::new();
        }
        self.generate_html_from_nodes(Some(sel))
    }

    /// $getClipboardDataFromSelection: text/plain, application/x-lexical-editor
    /// and text/html for the selection.
    pub fn get_clipboard_data_from_selection(&self) -> DataTransfer {
        let mut data = DataTransfer::new();
        data.set_data("text/plain", "");
        if let Some(sel) = self.get_selection() {
            if let Some(json) = self.get_lexical_content() {
                data.set_data(LEXICAL_MIME_TYPE, &json);
            }
            data.set_data("text/html", &self.get_html_content());
            let _ = sel;
            data.set_data("text/plain", &self.selection_get_text_content());
        }
        data
    }

    /// $copyToClipboardEvent(editor, event): writes the selection into the
    /// event's clipboard data; false for a collapsed selection.
    pub fn copy_to_clipboard_event(&mut self, event: &ClipboardEvent) -> bool {
        let Some(sel) = self.get_selection() else {
            return false;
        };
        if sel.is_collapsed() {
            return false;
        }
        let data = self.get_clipboard_data_from_selection();
        event.prevent_default();
        let mut cd = event.clipboard_data.borrow_mut();
        for k in ["text/html", LEXICAL_MIME_TYPE] {
            if !data.types().iter().any(|t| t == k) {
                cd.set_data(k, "");
            }
        }
        for t in data.types() {
            cd.set_data(&t, &data.get_data(&t));
        }
        true
    }

    /// $insertGeneratedNodes(editor, nodes, selection).
    pub fn insert_generated_nodes(&mut self, nodes: &[NodeKey]) {
        let v = nodes.to_vec();
        if !self.dispatch_command(&SELECTION_INSERT_CLIPBOARD_NODES_COMMAND, &v) {
            self.selection_insert_nodes(nodes);
            self.update_selection_on_insert();
        }
    }

    fn update_selection_on_insert(&mut self) {
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        if !sel.is_collapsed() {
            return;
        }
        let anchor_caret = self.caret_from_point(&sel.anchor, CaretDirection::Previous);
        let mut inspect = None;
        if anchor_caret.is_text() {
            inspect = Some(anchor_caret.origin());
        } else {
            let end = self.get_flipped(&PointCaret::Child {
                origin: NodeKey::ROOT,
                dir: CaretDirection::Next,
            });
            let range = self.get_caret_range(anchor_caret, end);
            let mut it = self.iter_node_carets(&range, RootMode::Root);
            while let Some(c) = it.next(self) {
                let o = c.origin();
                if self.node(o).is_text() {
                    inspect = Some(o);
                    break;
                } else if self.node(o).is_element() && !self.is_inline(o) {
                    break;
                }
            }
        }
        if let Some(n) = inspect.filter(|n| self.node(*n).is_text()) {
            let f = self.text_get_format(n);
            let s = self.text_get_style(n).to_string();
            if let Some(r) = self.range_selection_mut()
                && (r.format != f || r.style != s)
            {
                r.format = f;
                r.style = s;
                r.dirty = true;
            }
        }
    }

    /// $insertDataTransferForPlainText.
    pub fn insert_data_transfer_for_plain_text(&mut self, data: &DataTransfer) {
        let mut text = data.get_data("text/plain");
        if text.is_empty() {
            text = data.get_data("text/uri-list");
        }
        self.selection_insert_raw_text(&text);
    }

    /// $insertDataTransferForRichText: Lexical JSON first, then HTML, then
    /// plain text and URI lists (the default import order).
    pub fn insert_data_transfer_for_rich_text(&mut self, data: &DataTransfer) -> bool {
        let plain = data.get_data("text/plain");
        for mime in [
            LEXICAL_MIME_TYPE,
            "text/html",
            "text/plain",
            "text/uri-list",
        ] {
            let d = data.get_data(mime);
            if d.is_empty() {
                continue;
            }
            if mime == "text/html" && d == plain {
                continue;
            }
            let done = match mime {
                LEXICAL_MIME_TYPE => self.import_lexical_clipboard(&d),
                "text/html" => self.import_html_clipboard(&d),
                _ => {
                    self.import_plain_text(&d);
                    true
                }
            };
            if done {
                return true;
            }
        }
        false
    }

    fn import_lexical_clipboard(&mut self, data: &str) -> bool {
        let Ok(payload) = serde_json::from_str::<Value>(data) else {
            return false;
        };
        let ns = payload.get("namespace").and_then(Value::as_str);
        if ns == Some(self.editor.namespace())
            && let Some(Value::Array(nodes)) = payload.get("nodes")
        {
            let nodes = self.generate_nodes_from_serialized_nodes(nodes);
            self.insert_generated_nodes(&nodes);
            return true;
        }
        false
    }

    fn import_html_clipboard(&mut self, html: &str) -> bool {
        let nodes = self.generate_nodes_from_html(html);
        self.insert_generated_nodes(&nodes);
        true
    }

    fn import_plain_text(&mut self, data: &str) {
        if self.range_selection().is_none() {
            self.selection_insert_raw_text(data);
            return;
        }
        for part in tokenize_raw_text(data) {
            if self.range_selection().is_none() {
                continue;
            }
            match part {
                RawPart::LineBreak => {
                    self.selection_insert_paragraph();
                }
                RawPart::Tab => {
                    let t = self.create_tab_node();
                    self.selection_insert_nodes(&[t]);
                }
                RawPart::Text(t) => self.selection_insert_text(t),
            }
        }
    }
}
