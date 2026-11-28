//! ORDERED_LIST_KEEPING_START: Lexical's ordered list transformer, where a
//! nested numbered list starts at the number its first item was written
//! with (spec AST-061 DEC-6).
//!
//! Upstream: packages/richtext/src/markdownOrderedList.ts.

use std::rc::Rc;

use super::js::{self, MatchArray};
use super::lexical_markdown::{ElementTransformer, Transformer, ordered_list};
use super::util::NodeKinds;
use crate::lexical::{Cx, ListType, NodeKey};

fn nested_list_of_last_item(cx: &Cx, list: NodeKey) -> NodeKey {
    let mut current = list;
    loop {
        let last = cx.get_last_child(current);
        let Some(last) = last.filter(|l| cx.is_list_item(Some(*l))) else {
            return current;
        };
        let nested = cx.get_first_child(last);
        if cx.get_children_size(last) != 1 || !cx.is_list(nested) {
            return current;
        }
        current = nested.expect("checked");
    }
}

thread_local! {
    static ORDERED_LIST_KEEPING_START: Transformer = {
        let base = ordered_list().element().expect("ORDERED_LIST is an element transformer");
        let replace = base.replace.clone();
        Transformer::from(ElementTransformer {
            replace: Rc::new(move |cx: &mut Cx, parent: NodeKey, children: &[NodeKey], m: &MatchArray, is_import: bool| {
                let previous = cx.get_previous_sibling(parent);
                let result = replace(cx, parent, children, m, is_import);
                if let Some(previous) = previous
                    && cx.has_node(previous)
                    && cx.is_list(Some(previous))
                    && cx.list_get_list_type(previous) == ListType::Number
                {
                    let nested = nested_list_of_last_item(cx, previous);
                    if nested != previous
                        && cx.list_get_list_type(nested) == ListType::Number
                        && cx.get_children_size(nested) == 1
                    {
                        cx.list_set_start(nested, js::digits_to_number(m.at(2)));
                    }
                }
                result
            }),
            ..base
        })
    };
}

/// ORDERED_LIST_KEEPING_START.
pub fn ordered_list_keeping_start() -> Transformer {
    ORDERED_LIST_KEEPING_START.with(Transformer::clone)
}
