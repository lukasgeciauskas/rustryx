//! CharCountPlugin (upstream RichTextEditor.tsx): the editor's plain-text
//! length for the maxLength counter: first the rendered text's length, then
//! the text content's length on every change (JavaScript string lengths, in
//! UTF-16 code units).

use crate::lexical::{Cx, Editor, NodeKey};

/// Upstream COUNTER_WARNING_THRESHOLD: the counter announces from 80% of the
/// limit.
pub const COUNTER_WARNING_THRESHOLD: f64 = 0.8;

/// A text content's length, as JavaScript counts it.
pub fn text_length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The rendered text's length: the root element's textContent, which holds the
/// text and tabs of the document without the separators between blocks.
pub fn rendered_length(editor: &Editor) -> usize {
    fn walk(cx: &Cx, key: NodeKey) -> usize {
        let node = cx.node(key);
        if let Some(t) = node.text() {
            return text_length(&t.text);
        }
        if node.is_element() {
            return cx.get_children(key).into_iter().map(|c| walk(cx, c)).sum();
        }
        0
    }
    editor.read(|cx| walk(cx, cx.get_root()))
}

/// The text content's length (registerTextContentListener's).
pub fn content_length(editor: &Editor) -> usize {
    editor.read(|cx| text_length(&cx.get_text_content(cx.get_root())))
}

/// Whether a count announces against limit: at or past the threshold.
pub fn announces(count: usize, limit: usize) -> bool {
    count as f64 >= limit as f64 * COUNTER_WARNING_THRESHOLD
}
