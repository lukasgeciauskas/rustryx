//! HARD_LINE_BREAK: writes a line break added in the editor as a Markdown
//! hard break (a backslash and a line ending), and a break that ends its
//! block as nothing.
//!
//! Upstream: packages/richtext/src/markdownHardLineBreak.ts.

use std::rc::Rc;

use serde_json::Value;

use super::js::{self, JsRegex};
use super::lexical_markdown::{ExportCx, MdNode, TextMatchTransformer, Transformer};
use super::util::NodeKinds;
use crate::lexical::{Cx, NodeKey};

/// Whether Lexical's Markdown import marked this line break as a hard one
/// (its serialized "$" holds a non-empty mdHardLineBreak).
pub fn is_marked_hard_line_break(cx: &Cx, node: NodeKey) -> bool {
    cx.node_state(node).is_some_and(|state| {
        let json = state.to_json();
        matches!(
            json.get("$").and_then(|s| s.get("mdHardLineBreak")),
            Some(Value::String(s)) if !s.is_empty()
        )
    })
}

fn ends_its_block(cx: &Cx, node: NodeKey) -> bool {
    let mut next = cx.get_next_sibling(node);
    while let Some(n) = next {
        let is_blank_text =
            cx.is_text_node(Some(n)) && js::trim(&cx.get_text_content(n)).is_empty();
        if !cx.is_line_break_node(Some(n)) && !is_blank_text {
            return false;
        }
        next = cx.get_next_sibling(n);
    }
    true
}

thread_local! {
    static HARD_LINE_BREAK: Transformer = Transformer::from(TextMatchTransformer {
        dependencies: vec!["linebreak".to_string()],
        export: Some(Rc::new(
            |ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String, _: &dyn Fn(MdNode, &str) -> String| {
                let cx = ecx.cx();
                let key = ecx.key(node);
                if !ecx.is_line_break(node)
                    || cx.find_matching_parent(key, |cx, k| cx.is_heading_node(Some(k))).is_some()
                {
                    return None;
                }
                if ends_its_block(cx, key) {
                    return Some(String::new());
                }
                if is_marked_hard_line_break(cx, key) {
                    None
                } else {
                    Some("\\\n".to_string())
                }
            },
        )),
        import_reg_exp: None,
        reg_exp: JsRegex::new("(?!)"),
        replace: None,
        get_end_index: None,
        trigger: None,
    });
}

/// HARD_LINE_BREAK.
pub fn hard_line_break() -> Transformer {
    HARD_LINE_BREAK.with(Transformer::clone)
}
