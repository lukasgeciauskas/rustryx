//! QUOTE_MARKERS: Lexical's quote transformer reading a block quote marker
//! as CommonMark does (">" with or without a space, up to three spaces of
//! indentation); typing keeps Lexical's own "> " trigger.
//!
//! Upstream: packages/richtext/src/markdownQuote.ts.

use std::rc::Rc;

use super::js::{JsRegex, js_regex};
use super::lexical_markdown::{ElementTransformer, Transformer, quote};
use crate::lexical::{Cx, NodeKey};
use crate::markdown::js::MatchArray;

js_regex!(SHORTCUT_MARKER, r"^>\s");

thread_local! {
    static QUOTE_MARKERS: Transformer = {
        let base = quote().element().expect("QUOTE is an element transformer");
        let replace = base.replace.clone();
        Transformer::from(ElementTransformer {
            reg_exp: JsRegex::new(r"^ {0,3}>[ \t]?"),
            replace: Rc::new(move |cx: &mut Cx, parent: NodeKey, children: &[NodeKey], m: &MatchArray, is_import: bool| {
                if is_import || SHORTCUT_MARKER.test(m.full()) {
                    replace(cx, parent, children, m, is_import)
                } else {
                    false
                }
            }),
            ..base
        })
    };
}

/// QUOTE_MARKERS.
pub fn quote_markers() -> Transformer {
    QUOTE_MARKERS.with(Transformer::clone)
}
