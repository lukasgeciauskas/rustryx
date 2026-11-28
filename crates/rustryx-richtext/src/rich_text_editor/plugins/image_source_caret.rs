//! ImageSourceCaretPlugin (upstream internal/ImageSourceCaretPlugin.tsx): a
//! collapsed caret never rests inside the text holding an image's source
//! (Lexical replaces a whole token with text typed inside it): an arrow key
//! moves it past the image, any other move to the nearer edge.

use std::cell::Cell;
use std::rc::Rc;

use crate::lexical::{
    COMMAND_PRIORITY_CRITICAL, CONTROLLED_TEXT_INSERTION_COMMAND, Cx, Editor, KEY_DOWN_COMMAND,
    KeyEvent, NodeKey, PointRef, PointType, SELECTION_CHANGE_COMMAND, Unregister, merge_register,
};
use crate::markdown::character_references::is_image_source;

type CaretPoint = (NodeKey, usize);

fn caret_point(cx: &Cx) -> Option<CaretPoint> {
    let sel = cx.range_selection()?;
    (sel.is_collapsed() && sel.anchor.ty == PointType::Text)
        .then_some((sel.anchor.key, sel.anchor.offset))
}

/// $edgeFor: the edge of token a caret at offset moves to.
fn edge_for(cx: &Cx, token: NodeKey, offset: usize, arrow_from: Option<CaretPoint>) -> usize {
    let size = cx.get_text_content_size(token);
    let nearer = if offset * 2 < size { 0 } else { size };
    let Some((key, from)) = arrow_from else {
        return nearer;
    };
    if key == token {
        return if from == 0 {
            size
        } else if from == size {
            0
        } else {
            nearer
        };
    }
    if let Some(before) = cx.get_previous_sibling(token)
        && before == key
        && from == cx.get_text_content_size(before)
    {
        return size;
    }
    if let Some(after) = cx.get_next_sibling(token)
        && after == key
        && from == 0
    {
        return 0;
    }
    nearer
}

/// $moveCaretOutOfImage.
fn move_caret_out(cx: &mut Cx, arrow_from: Option<CaretPoint>) {
    let Some((key, offset)) = caret_point(cx) else {
        return;
    };
    if !cx.has_node(key)
        || !is_image_source(cx, key)
        || offset == 0
        || offset == cx.get_text_content_size(key)
    {
        return;
    }
    let edge = edge_for(cx, key, offset, arrow_from);
    cx.set_selection_point(PointRef::Anchor, key, edge, PointType::Text);
    cx.set_selection_point(PointRef::Focus, key, edge, PointType::Text);
}

/// Registers the rule. The caret before an arrow key's move is read from
/// KEY_DOWN_COMMAND, as upstream's capturing keydown listener reads it.
pub fn register_image_source_caret(editor: &Editor) -> Unregister {
    let arrow_from: Rc<Cell<Option<CaretPoint>>> = Rc::new(Cell::new(None));
    let (a1, a2) = (arrow_from.clone(), arrow_from);
    merge_register(vec![
        editor.register_command(
            &KEY_DOWN_COMMAND,
            move |cx: &mut Cx, event: &KeyEvent| {
                a1.set(if event.key == "ArrowLeft" || event.key == "ArrowRight" {
                    caret_point(cx)
                } else {
                    None
                });
                false
            },
            COMMAND_PRIORITY_CRITICAL,
        ),
        editor.register_command(
            &SELECTION_CHANGE_COMMAND,
            move |cx: &mut Cx, _: &()| {
                move_caret_out(cx, a2.take());
                false
            },
            COMMAND_PRIORITY_CRITICAL,
        ),
        editor.register_command(
            &CONTROLLED_TEXT_INSERTION_COMMAND,
            |cx: &mut Cx, _: &String| {
                move_caret_out(cx, None);
                false
            },
            COMMAND_PRIORITY_CRITICAL,
        ),
    ])
}
