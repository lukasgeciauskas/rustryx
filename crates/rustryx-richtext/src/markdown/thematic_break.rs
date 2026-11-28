//! THEMATIC_BREAK: a thematic break line becomes a horizontal rule, written
//! back as "---"; a dash line under a paragraph line stays its text (a
//! setext underline).
//!
//! Upstream: packages/richtext/src/markdownThematicBreak.ts.

use std::rc::Rc;

use super::js::{JsRegex, MatchArray, js_regex};
use super::lexical_markdown::{ElementTransformer, ExportCx, MdNode, Transformer};
use super::util::NodeKinds;
use crate::lexical::{Cx, NodeKey, NodeType};

js_regex!(SETEXT_UNDERLINE, r"^ {0,3}-+[ \t]*$");

thread_local! {
    static THEMATIC_BREAK: Transformer = Transformer::from(ElementTransformer {
        dependencies: vec!["horizontalrule".to_string()],
        export: Some(Rc::new(|ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String| {
            ecx.is_type(node, NodeType::HorizontalRule).then(|| "---".to_string())
        })),
        reg_exp: JsRegex::new(r"^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$"),
        replace: Rc::new(|cx: &mut Cx, parent: NodeKey, children: &[NodeKey], m: &MatchArray, is_import: bool| {
            let previous = cx.get_previous_sibling(parent);
            if is_import
                && SETEXT_UNDERLINE.test(m.full())
                && let Some(previous) = previous
                && cx.is_paragraph_node(Some(previous))
                && cx.get_text_content_size(previous) > 0
            {
                if let Some(&line) = children.first()
                    && cx.is_text_node(Some(line))
                {
                    cx.set_text_content(line, m.full());
                }
                return false;
            }
            let rule = cx.create_horizontal_rule_node();
            if is_import || cx.get_next_sibling(parent).is_some() {
                cx.replace(parent, rule, false);
            } else {
                cx.insert_before(parent, rule);
            }
            cx.select_next(rule, None, None);
            true
        }),
        trigger_on_enter: false,
    });
}

/// THEMATIC_BREAK.
pub fn thematic_break() -> Transformer {
    THEMATIC_BREAK.with(Transformer::clone)
}
