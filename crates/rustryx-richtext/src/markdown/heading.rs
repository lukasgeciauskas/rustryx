//! HEADING_MARKERS: Lexical's heading transformer reading an ATX heading
//! marker as CommonMark does (up to three spaces of indentation); typing
//! keeps Lexical's own "# " trigger.
//!
//! Upstream: packages/richtext/src/markdownHeading.ts.

use std::rc::Rc;

use super::js::{JsRegex, js_regex};
use super::lexical_markdown::{ElementTransformer, Transformer, heading};
use crate::lexical::{Cx, NodeKey};
use crate::markdown::js::MatchArray;

js_regex!(SHORTCUT_MARKER, r"^(#{1,6})\s");

thread_local! {
    static HEADING_MARKERS: Transformer = {
        let base = heading().element().expect("HEADING is an element transformer");
        let replace = base.replace.clone();
        Transformer::from(ElementTransformer {
            reg_exp: JsRegex::new(r"^ {0,3}(#{1,6})\s"),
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

/// HEADING_MARKERS.
pub fn heading_markers() -> Transformer {
    HEADING_MARKERS.with(Transformer::clone)
}
