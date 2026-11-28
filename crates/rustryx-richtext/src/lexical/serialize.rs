//! JSON export and import of editor states, key for key as Lexical 0.52's
//! generated exporters and importers write and read each node type.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalGeneratedJSON.ts,
//! LexicalEditorState.ts ($exportNodeToJSON), LexicalUpdates.ts
//! ($parseSerializedNode, parseEditorState), LexicalNodeState.ts
//! ($updateStateFromJSON), @lexical/rich-text, @lexical/list, @lexical/link,
//! @lexical/table and @lexical/code-core GeneratedJSON files.

use serde_json::{Map, Value};

use super::class::NodeBase;
use super::cx::Cx;
use super::editor::{Editor, EditorError};
use super::editor_state::EditorState;
use super::json::{num, num_c, num_k, number, string_of, to_u32};
use super::node::*;

fn opt_str(v: &Option<String>) -> Value {
    match v {
        Some(s) => Value::String(s.clone()),
        None => Value::Null,
    }
}

impl Cx {
    /// shouldSerializeTextStyles: false for roots and elements with text
    /// children.
    fn should_serialize_text_styles(&self, key: NodeKey) -> bool {
        if self.is_root_or_shadow_root(Some(key)) {
            return false;
        }
        let mut child = self.get_first_child(key);
        while let Some(c) = child {
            if self.node(c).is_text() {
                return false;
            }
            child = self.node(c).next;
        }
        true
    }

    fn export_element_fields(
        &self,
        key: NodeKey,
        json: &mut Map<String, Value>,
        own: &[(&str, Value)],
        with_indent: bool,
    ) {
        let e = self.node(key).element().expect("element");
        let ser = (e.text_format != 0 || !e.text_style.is_empty())
            && self.should_serialize_text_styles(key);
        json.insert("children".into(), Value::Array(Vec::new()));
        for (k, v) in own {
            json.insert((*k).into(), v.clone());
        }
        json.insert(
            "direction".into(),
            match e.dir {
                Some(d) => Value::String(d.name().into()),
                None => Value::Null,
            },
        );
        json.insert("format".into(), Value::String(e.format.name().into()));
        if with_indent {
            json.insert("indent".into(), Value::from(e.indent));
        }
        // textFormat and textStyle hold their places even when left out, so
        // a later assignment (ParagraphNode) lands here.
        json.insert(
            "textFormat".into(),
            if e.text_format != 0 && ser {
                Value::from(e.text_format)
            } else {
                Value::Null
            },
        );
        json.insert(
            "textStyle".into(),
            if !e.text_style.is_empty() && ser {
                Value::String(e.text_style.clone())
            } else {
                Value::Null
            },
        );
    }

    fn export_text_fields(&self, key: NodeKey, json: &mut Map<String, Value>) {
        let t = self.node(key).text().expect("text");
        json.insert("detail".into(), Value::from(t.detail));
        json.insert("format".into(), Value::from(t.format));
        json.insert("mode".into(), Value::String(t.mode.name().into()));
        json.insert("style".into(), Value::String(t.style.clone()));
        json.insert("text".into(), Value::String(t.text.clone()));
    }

    /// exportJSON of one node, without its children (they are filled into
    /// "children" by the caller). Keys set to Null placeholders that Lexical
    /// leaves undefined are removed before returning.
    pub fn export_node_json(&self, key: NodeKey) -> Map<String, Value> {
        let n = self.node(key);
        let mut json = Map::new();
        let mut undefined: Vec<&'static str> = Vec::new();
        match n.ty {
            NodeType::Root | NodeType::Quote => {
                self.export_element_fields(key, &mut json, &[], true);
            }
            NodeType::Paragraph => {
                self.export_element_fields(key, &mut json, &[], true);
                let tf_undefined = json.get("textFormat") == Some(&Value::Null);
                let ts_undefined = json.get("textStyle") == Some(&Value::Null);
                if tf_undefined || ts_undefined {
                    let first_text = self
                        .get_children(key)
                        .into_iter()
                        .find(|c| self.node(*c).is_text());
                    let (tf, ts) = match first_text {
                        Some(t) => (self.text_get_format(t), self.text_get_style(t).to_string()),
                        None => {
                            let e = self.node(key).element().expect("element");
                            (e.text_format, e.text_style.clone())
                        }
                    };
                    json.insert("textFormat".into(), Value::from(tf));
                    json.insert("textStyle".into(), Value::String(ts));
                }
            }
            NodeType::Heading => {
                let tag = n.heading_tag().unwrap_or_default();
                self.export_element_fields(
                    key,
                    &mut json,
                    &[("tag", Value::String(tag.name().into()))],
                    true,
                );
            }
            NodeType::List => {
                let l = n.list().expect("list");
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        ("listType", Value::String(l.list_type.name().into())),
                        ("start", number(l.start)),
                        ("tag", Value::String(l.list_type.tag().into())),
                    ],
                    true,
                );
            }
            NodeType::ListItem => {
                let li = n.list_item().expect("list item");
                let checked = self.list_item_get_checked(key);
                let indent = self.get_indent(key);
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        ("checked", checked.map_or(Value::Null, Value::Bool)),
                        ("indent", Value::from(indent)),
                        ("value", number(li.value)),
                    ],
                    false,
                );
                if checked.is_none() {
                    undefined.push("checked");
                }
            }
            NodeType::Link => {
                let l = n.link().expect("link");
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        ("rel", opt_str(&l.rel)),
                        ("target", opt_str(&l.target)),
                        ("title", opt_str(&l.title)),
                        ("url", Value::String(l.url.clone())),
                    ],
                    true,
                );
            }
            NodeType::AutoLink => {
                let l = n.link().expect("link");
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        ("isUnlinked", Value::Bool(l.is_unlinked)),
                        ("rel", opt_str(&l.rel)),
                        ("target", opt_str(&l.target)),
                        ("title", opt_str(&l.title)),
                        ("url", Value::String(l.url.clone())),
                    ],
                    true,
                );
            }
            NodeType::Code => {
                let c = n.code().expect("code");
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        ("language", opt_str(&c.language)),
                        ("theme", opt_str(&c.theme)),
                    ],
                    true,
                );
                if c.language.is_none() {
                    undefined.push("language");
                }
                if c.theme.is_none() {
                    undefined.push("theme");
                }
            }
            NodeType::Table => {
                let t = n.table().expect("table");
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        (
                            "colWidths",
                            t.col_widths.as_ref().map_or(Value::Null, |w| {
                                Value::Array(w.iter().map(|x| number(*x)).collect())
                            }),
                        ),
                        ("frozenColumnCount", number(t.frozen_column_count)),
                        ("frozenRowCount", number(t.frozen_row_count)),
                        ("rowStriping", Value::Bool(t.row_striping)),
                    ],
                    true,
                );
                if t.col_widths.is_none() {
                    undefined.push("colWidths");
                }
                if t.frozen_column_count == 0.0 || t.frozen_column_count.is_nan() {
                    undefined.push("frozenColumnCount");
                }
                if t.frozen_row_count == 0.0 || t.frozen_row_count.is_nan() {
                    undefined.push("frozenRowCount");
                }
                if !t.row_striping {
                    undefined.push("rowStriping");
                }
            }
            NodeType::TableRow => {
                let h = n.table_row_height();
                self.export_element_fields(
                    key,
                    &mut json,
                    &[("height", h.map_or(Value::Null, number))],
                    true,
                );
                if h.is_none() {
                    undefined.push("height");
                }
            }
            NodeType::TableCell => {
                let c = n.table_cell().expect("cell");
                let va = c
                    .vertical_align
                    .as_deref()
                    .filter(|v| *v == "middle" || *v == "bottom")
                    .map(str::to_string);
                self.export_element_fields(
                    key,
                    &mut json,
                    &[
                        ("backgroundColor", opt_str(&c.background_color)),
                        ("colSpan", Value::from(c.col_span)),
                        ("headerState", Value::from(c.header_state)),
                        ("rowSpan", Value::from(c.row_span)),
                        ("verticalAlign", opt_str(&va)),
                        ("width", c.width.map_or(Value::Null, number)),
                    ],
                    true,
                );
                if va.is_none() {
                    undefined.push("verticalAlign");
                }
                if c.width.is_none() {
                    undefined.push("width");
                }
            }
            NodeType::Text => self.export_text_fields(key, &mut json),
            NodeType::Tab => {
                let t = n.text().expect("text");
                json.insert("detail".into(), Value::from(t.detail));
                json.insert("mode".into(), Value::String(t.mode.name().into()));
                json.insert("text".into(), Value::String(t.text.clone()));
                json.insert("format".into(), Value::from(t.format));
                json.insert("style".into(), Value::String(t.style.clone()));
            }
            NodeType::CodeHighlight => {
                let h = n.highlight_type().map(str::to_string);
                json.insert("highlightType".into(), opt_str(&h));
                if h.is_none() {
                    undefined.push("highlightType");
                }
                self.export_text_fields(key, &mut json);
            }
            NodeType::LineBreak | NodeType::HorizontalRule => {}
            NodeType::Custom => {
                let class = n.custom_class().expect("custom").clone();
                match class.base() {
                    NodeBase::Element => self.export_element_fields(key, &mut json, &[], true),
                    NodeBase::Text => self.export_text_fields(key, &mut json),
                    NodeBase::Decorator => {}
                }
            }
        }
        // Lexical's undefined textFormat / textStyle placeholders.
        for k in ["textFormat", "textStyle"] {
            if json.get(k) == Some(&Value::Null) {
                json.shift_remove(k);
            }
        }
        for k in undefined {
            json.shift_remove(k);
        }
        json.insert("type".into(), Value::String(n.type_name().to_string()));
        json.insert("version".into(), Value::from(1));
        if let Some(state) = &n.state {
            for (k, v) in state.to_json() {
                json.insert(k, v);
            }
        }
        if let Some(class) = n.custom_class().cloned() {
            class.export_json(self, key, &mut json);
        }
        json
    }

    /// $exportNodeToJSON: the node's JSON with its children.
    pub fn export_node_to_json(&self, key: NodeKey) -> Value {
        let mut json = self.export_node_json(key);
        if self.node(key).is_element() {
            let children: Vec<Value> = self
                .get_children(key)
                .into_iter()
                .map(|c| self.export_node_to_json(c))
                .collect();
            json.insert("children".into(), Value::Array(children));
        }
        Value::Object(json)
    }

    // -----------------------------------------------------------------------
    // Import
    // -----------------------------------------------------------------------

    fn update_element_from_json(&mut self, key: NodeKey, json: &Map<String, Value>) {
        let dir = match json.get("direction") {
            Some(Value::String(s)) if s == "ltr" => Some(Direction::Ltr),
            Some(Value::String(s)) if s == "rtl" => Some(Direction::Rtl),
            _ => None,
        };
        let format = string_of(json.get("format"))
            .and_then(ElementFormat::from_name)
            .unwrap_or_default();
        let indent = num_c(json.get("indent"), 0.0, 0.0, f64::INFINITY, true);
        let text_format = to_u32(num(json.get("textFormat"), 0.0));
        let text_style = string_of(json.get("textStyle")).unwrap_or("").to_string();
        let w = self.get_writable(key);
        if let Some(e) = w.element_mut() {
            e.dir = dir;
            e.format = format;
            e.indent = indent.min(u32::MAX as f64) as u32;
            e.text_format = text_format;
            e.text_style = text_style;
        }
    }

    fn update_text_from_json(
        &mut self,
        key: NodeKey,
        json: &Map<String, Value>,
        with_format: bool,
    ) {
        let detail = match json.get("detail") {
            Some(Value::String(s)) if s == "directionless" => IS_DIRECTIONLESS,
            Some(Value::String(s)) if s == "unmergeable" => IS_UNMERGEABLE,
            v => to_u32(num(v, 0.0)),
        };
        let format = match json.get("format") {
            Some(Value::String(s)) => match TextFormatType::from_name(s) {
                Some(f) => f.bit(),
                None => to_u32(num(json.get("format"), 0.0)),
            },
            v => to_u32(num(v, 0.0)),
        };
        let mode = string_of(json.get("mode"))
            .and_then(TextMode::from_name)
            .unwrap_or_default();
        let style = string_of(json.get("style")).unwrap_or("").to_string();
        let text = string_of(json.get("text")).unwrap_or("").to_string();
        let w = self.get_writable(key);
        if let Some(t) = w.text_mut() {
            t.detail = detail;
            if with_format {
                t.format = format;
            }
            t.mode = mode;
            t.style = style;
            t.text = text;
        }
    }

    /// $updateStateFromJSON and $applyFlatStates.
    fn update_state_from_json(&mut self, key: NodeKey, json: &Map<String, Value>) {
        let raw = json.get(NODE_STATE_KEY);
        if self.node(key).state.is_some() || raw.is_some() {
            let state = self.writable_node_state(key);
            state.update_from_json(raw);
        }
        let shared = self.editor.shared_node_state(self.node(key).type_name());
        for config in shared.flat_configs.iter() {
            if let Some(v) = json.get(config.key()) {
                let parsed = config.parse_any(Some(v));
                let current = match &self.node(key).state {
                    Some(s) => s.get_any(config.clone()),
                    None => config.default_any(),
                };
                if config.is_equal_any(current.as_ref(), parsed.as_ref()) {
                    continue;
                }
                let state = self.writable_node_state(key);
                state.update_from_known(config.clone(), parsed);
            }
        }
    }

    /// importJSON + updateFromJSON for one serialized node (no children).
    pub(crate) fn import_node(
        &mut self,
        json: &Map<String, Value>,
    ) -> Result<NodeKey, EditorError> {
        let ty_name = string_of(json.get("type")).unwrap_or("");
        let reg = self.editor.registered_type(ty_name).ok_or_else(|| {
            EditorError::new(format!("parseEditorState: type \"{ty_name}\" + not found"))
        })?;
        let key = match reg {
            Ok(builtin) => match builtin {
                NodeType::Root => NodeKey::ROOT,
                NodeType::Paragraph => self.create_paragraph_node(),
                NodeType::Text => self.create_text_node(""),
                NodeType::LineBreak => self.create_line_break_node(),
                NodeType::Tab => self.create_tab_node(),
                NodeType::Heading => self.create_heading_node(HeadingTag::H1),
                NodeType::Quote => self.create_quote_node(),
                NodeType::List => self.create_list_node(ListType::Number, 1.0),
                NodeType::ListItem => self.create_list_item_node(None),
                NodeType::Link => self.create_link_node("", Default::default()),
                NodeType::AutoLink => self.create_auto_link_node("", Default::default(), false),
                NodeType::Code => self.create_code_node(None),
                NodeType::CodeHighlight => self.create_code_highlight_node("", None),
                NodeType::Table => self.create_table_node(),
                NodeType::TableRow => self.create_table_row_node(None),
                NodeType::TableCell => self.create_table_cell_node(0, 1, None),
                NodeType::HorizontalRule => self.create_horizontal_rule_node(),
                NodeType::Custom => unreachable!(),
            },
            Err(class) => {
                let data = class.import_json(json);
                self.create_custom_node(class.clone(), data, "")
            }
        };
        self.update_state_from_json(key, json);
        self.update_fields_from_json(key, json);
        Ok(key)
    }

    fn update_fields_from_json(&mut self, key: NodeKey, json: &Map<String, Value>) {
        let ty = self.node(key).ty;
        match ty {
            NodeType::Text => self.update_text_from_json(key, json, true),
            NodeType::CodeHighlight => {
                self.update_text_from_json(key, json, false);
                let h = match json.get("highlightType") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
                    _ => None,
                };
                if let NodeExt::CodeHighlight(x) = &mut self.get_writable(key).ext {
                    *x = h;
                }
            }
            NodeType::Tab => {
                let format = match json.get("format") {
                    Some(Value::String(s)) => match TextFormatType::from_name(s) {
                        Some(f) => f.bit(),
                        None => to_u32(num(json.get("format"), 0.0)),
                    },
                    v => to_u32(num(v, 0.0)),
                };
                let style = string_of(json.get("style")).unwrap_or("").to_string();
                if let Some(t) = self.get_writable(key).text_mut() {
                    t.format = format;
                    t.style = style;
                }
            }
            NodeType::LineBreak | NodeType::HorizontalRule => {}
            NodeType::Custom => {
                let class = self.node(key).custom_class().expect("custom").clone();
                match class.base() {
                    NodeBase::Element => self.update_element_from_json(key, json),
                    NodeBase::Text => self.update_text_from_json(key, json, true),
                    NodeBase::Decorator => {}
                }
            }
            _ => {
                self.update_element_from_json(key, json);
                match ty {
                    NodeType::Heading => {
                        let tag = string_of(json.get("tag"))
                            .and_then(HeadingTag::from_name)
                            .unwrap_or_default();
                        if let NodeExt::Heading(t) = &mut self.get_writable(key).ext {
                            *t = tag;
                        }
                    }
                    NodeType::List => {
                        let lt = string_of(json.get("listType"))
                            .and_then(ListType::from_name)
                            .unwrap_or_default();
                        let start = num(json.get("start"), 1.0);
                        if let NodeExt::List(l) = &mut self.get_writable(key).ext {
                            l.list_type = lt;
                            l.start = start;
                        }
                    }
                    NodeType::ListItem => {
                        let indent = num_k(json.get("indent"), 0.0, 0.0, 128.0, true) as u32;
                        self.set_indent(key, indent);
                        let checked = match json.get("checked") {
                            None => None,
                            Some(Value::Bool(b)) => Some(*b),
                            Some(_) => Some(false),
                        };
                        let value = num(json.get("value"), 1.0);
                        if let NodeExt::ListItem(l) = &mut self.get_writable(key).ext {
                            l.checked = checked;
                            l.value = value;
                        }
                    }
                    NodeType::Link | NodeType::AutoLink => {
                        let s = |k: &str| {
                            string_of(json.get(k))
                                .filter(|s| !s.is_empty())
                                .map(str::to_string)
                        };
                        let rel = s("rel");
                        let target = s("target");
                        let title = s("title");
                        let url = string_of(json.get("url")).unwrap_or("").to_string();
                        let is_unlinked = matches!(json.get("isUnlinked"), Some(Value::Bool(true)));
                        let auto = ty == NodeType::AutoLink;
                        if let NodeExt::Link(l) = &mut self.get_writable(key).ext {
                            l.rel = rel;
                            l.target = target;
                            l.title = title;
                            l.url = url;
                            if auto {
                                l.is_unlinked = is_unlinked;
                            }
                        }
                    }
                    NodeType::Code => {
                        let language = match json.get("language") {
                            None | Some(Value::Null) => None,
                            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
                            _ => None,
                        };
                        let theme = match json.get("theme") {
                            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
                            _ => None,
                        };
                        if let NodeExt::Code(c) = &mut self.get_writable(key).ext {
                            c.language = language;
                            c.theme = theme;
                        }
                    }
                    NodeType::Table => {
                        let col_widths = match json.get("colWidths") {
                            None => None,
                            Some(Value::Array(a)) => {
                                Some(a.iter().map(|v| num(Some(v), 0.0)).collect())
                            }
                            Some(_) => Some(Vec::new()),
                        };
                        let fc = num(json.get("frozenColumnCount"), 0.0);
                        let fr = num(json.get("frozenRowCount"), 0.0);
                        let rs = matches!(json.get("rowStriping"), Some(Value::Bool(true)));
                        if let NodeExt::Table(t) = &mut self.get_writable(key).ext {
                            t.col_widths = col_widths;
                            t.frozen_column_count = fc;
                            t.frozen_row_count = fr;
                            t.row_striping = rs;
                        }
                    }
                    NodeType::TableRow => {
                        let h = json.get("height").map(|v| num(Some(v), 0.0));
                        if let NodeExt::TableRow(x) = &mut self.get_writable(key).ext {
                            *x = h;
                        }
                    }
                    NodeType::TableCell => {
                        let bg = string_of(json.get("backgroundColor"))
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        let col_span =
                            num_c(json.get("colSpan"), 1.0, 1.0, f64::INFINITY, true) as u32;
                        let header = to_u32(num(json.get("headerState"), 0.0));
                        let row_span =
                            num_c(json.get("rowSpan"), 1.0, 1.0, f64::INFINITY, true) as u32;
                        let va = string_of(json.get("verticalAlign"))
                            .filter(|v| *v == "middle" || *v == "bottom")
                            .map(str::to_string);
                        let width = match json.get("width") {
                            None => None,
                            Some(v) => {
                                let w = num(Some(v), 0.0);
                                if w == 0.0 { None } else { Some(w) }
                            }
                        };
                        if let NodeExt::TableCell(c) = &mut self.get_writable(key).ext {
                            c.background_color = bg;
                            c.col_span = col_span;
                            c.header_state = (header & 3) | (c.header_state & !3);
                            c.row_span = row_span;
                            c.vertical_align = va;
                            c.width = width;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// $parseSerializedNode: a node and its children from JSON.
    pub fn parse_serialized_node(&mut self, json: &Value) -> Result<NodeKey, EditorError> {
        let Value::Object(map) = json else {
            return Err(EditorError::new(
                "parseEditorState: a serialized node must be an object".into(),
            ));
        };
        let key = self.import_node(map)?;
        if self.node(key).is_element()
            && let Some(Value::Array(children)) = map.get("children")
        {
            for child in children {
                let c = self.parse_serialized_node(child)?;
                self.append(key, &[c]);
            }
        }
        Ok(key)
    }
}

/// toJSON() of a state.
pub(crate) fn export_state(state: &EditorState) -> Value {
    let cx = Cx::new_read(super::editor::null_editor(), state.clone());
    let mut m = Map::new();
    m.insert("root".into(), cx.export_node_to_json(NodeKey::ROOT));
    Value::Object(m)
}

/// parseEditorState(json, editor): a new read-only state from serialized
/// JSON (an object with a "root").
pub(crate) fn parse_state(editor: &Editor, json: &Value) -> Result<EditorState, EditorError> {
    let mut cx = Cx {
        editor: editor.clone(),
        state: EditorState::empty(),
        read_only: false,
        w: Default::default(),
        detached_selection: None,
    };
    let root = json
        .get("root")
        .ok_or_else(|| EditorError::new("parseEditorState: no root".into()))?;
    cx.parse_serialized_node(root)?;
    let mut state = cx.state;
    state.read_only = true;
    state.parsed = true;
    Ok(state)
}
