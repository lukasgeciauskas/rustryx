//! LIST_EXPORT: writes lists as Lexical does, except that a nested list is
//! indented to its parent item's content column and each task item writes
//! its box.
//!
//! Upstream: packages/richtext/src/markdownListExport.ts.

use std::rc::Rc;

use serde_json::Value;

use super::js::{self, JsRegex};
use super::lexical_markdown::transformers::escape_bullet_digit_start;
use super::lexical_markdown::{ElementTransformer, ExportCx, MdNode, Transformer};
use super::task_list::{TaskState, get_task_state};
use crate::lexical::{Cx, ListType, NodeKey, NodeType};

/// The bullet Lexical recorded for a list on import (-, * or +), read from
/// the list's serialized state.
fn bullet_of(cx: &Cx, list: NodeKey) -> &'static str {
    let marker = cx.node_state(list).and_then(|s| {
        s.to_json()
            .get("$")
            .and_then(|d| d.get("mdListMarker"))
            .cloned()
    });
    match marker {
        Some(Value::String(s)) if s == "*" => "*",
        Some(Value::String(s)) if s == "+" => "+",
        _ => "-",
    }
}

fn export_list(
    ecx: &ExportCx<'_>,
    list: MdNode,
    export_children: &dyn Fn(MdNode) -> String,
    indent: &str,
) -> String {
    let cx = ecx.cx();
    let list_key = ecx.key(list);
    let mut lines: Vec<String> = Vec::new();
    let list_type = cx.list_get_list_type(list_key);
    let mut index = 0.0;
    let mut child_indent = format!("{indent}  ");
    for item in ecx.children(list) {
        if !ecx.is_type(item, NodeType::ListItem) {
            continue;
        }
        let first = ecx.first_child(item);
        if ecx.children_size(item) == 1
            && let Some(first) = first
            && cx.node(first).node_type() == NodeType::List
        {
            lines.push(export_list(
                ecx,
                MdNode::Node(first),
                export_children,
                &child_indent,
            ));
            continue;
        }
        let marker = if list_type == ListType::Number {
            format!(
                "{}. ",
                js::number_to_string(cx.list_get_start(list_key) + index)
            )
        } else {
            format!("{} ", bullet_of(cx, list_key))
        };
        let task = if list_type == ListType::Number {
            None
        } else {
            get_task_state(cx, ecx.key(item))
        };
        let checkbox = match task {
            None => "",
            Some(TaskState::Checked) => "[x] ",
            Some(TaskState::Unchecked) => "[ ] ",
        };
        let mut text = export_children(item);
        if list_type != ListType::Number {
            text = escape_bullet_digit_start(&text);
        }
        lines.push(format!("{indent}{marker}{checkbox}{text}"));
        child_indent = format!("{indent}{}", " ".repeat(marker.len()));
        index += 1.0;
    }
    lines.join("\n")
}

thread_local! {
    static LIST_EXPORT: Transformer = Transformer::from(ElementTransformer {
        dependencies: vec!["list".to_string(), "listitem".to_string()],
        export: Some(Rc::new(|ecx: &ExportCx<'_>, node: MdNode, export_children: &dyn Fn(MdNode) -> String| {
            ecx.is_type(node, NodeType::List).then(|| export_list(ecx, node, export_children, ""))
        })),
        reg_exp: JsRegex::new("(?!)"),
        replace: Rc::new(|_, _, _, _, _| false),
        trigger_on_enter: false,
    });
}

/// LIST_EXPORT.
pub fn list_export() -> Transformer {
    LIST_EXPORT.with(Transformer::clone)
}
