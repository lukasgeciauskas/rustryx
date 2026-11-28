//! BlockDirectionPlugin (upstream internal/BlockDirectionPlugin.tsx): every
//! prose container (paragraph, heading, quote, list item, at any depth)
//! carries an explicit direction taken from its own text, and every container
//! (list, code block, table, row, cell, the root) carries none, so a document
//! reads the same way in the editor and in RichTextView and a stored document
//! reopens as written.

use crate::lexical::{
    Cx, Direction, Editor, HISTORY_MERGE_TAG, NodeKey, NodeType, Unregister, UpdateOptions,
    merge_register,
};
use crate::surface::first_strong_direction;

/// The prose containers' types: one direction covers each.
const PROSE: [&str; 4] = ["paragraph", "heading", "quote", "listitem"];
/// The containers' types: they take their parent's direction.
const CONTAINERS: [&str; 5] = ["list", "code", "table", "tablerow", "tablecell"];

fn is_prose(cx: &Cx, key: NodeKey) -> bool {
    matches!(
        cx.node(key).node_type(),
        NodeType::Paragraph | NodeType::Heading | NodeType::Quote | NodeType::ListItem
    )
}

fn is_container(cx: &Cx, key: NodeKey) -> bool {
    matches!(
        cx.node(key).node_type(),
        NodeType::List
            | NodeType::Code
            | NodeType::Table
            | NodeType::TableRow
            | NodeType::TableCell
    )
}

/// $heldList: the list a holder item exists to carry.
fn held_list(cx: &Cx, key: NodeKey) -> Option<NodeKey> {
    if cx.node(key).node_type() != NodeType::ListItem {
        return None;
    }
    let children = cx.get_children(key);
    match children.as_slice() {
        [only] if cx.node(*only).node_type() == NodeType::List => Some(*only),
        _ => None,
    }
}

/// $parentItemOf: the nearest prose item before a holder.
fn parent_item_of(cx: &Cx, key: NodeKey) -> Option<NodeKey> {
    let mut sibling = cx.get_previous_sibling(key);
    while let Some(s) = sibling {
        if cx.node(s).node_type() == NodeType::ListItem && held_list(cx, s).is_none() {
            return Some(s);
        }
        sibling = cx.get_previous_sibling(s);
    }
    None
}

/// $proseText: the text of a node's prose descendants, decorators and code
/// aside, read until it decides a direction.
fn prose_text(cx: &Cx, key: NodeKey) -> String {
    let mut text = String::new();
    for child in cx.get_children(key) {
        let node = cx.node(child);
        if node.is_decorator() || node.node_type() == NodeType::Code {
            continue;
        }
        if node.is_element() {
            text.push_str(&prose_text(cx, child));
        } else {
            text.push_str(&cx.get_text_content(child));
        }
        if first_strong_direction(&text).is_some() {
            break;
        }
    }
    text
}

/// $ownDirection: the direction a prose container's own text asks for.
pub fn own_direction(cx: &Cx, key: NodeKey) -> Option<Direction> {
    if held_list(cx, key).is_some() {
        return parent_item_of(cx, key).and_then(|item| own_direction(cx, item));
    }
    first_strong_direction(&prose_text(cx, key)).map(|d| match d {
        rustryx_i18n::Direction::Ltr => Direction::Ltr,
        rustryx_i18n::Direction::Rtl => Direction::Rtl,
    })
}

fn wanted(cx: &Cx, key: NodeKey) -> Option<Direction> {
    if is_prose(cx, key) {
        own_direction(cx, key)
    } else {
        None
    }
}

/// $isSettled: whether a node's direction is what it should be.
pub fn is_settled(cx: &Cx, key: NodeKey) -> bool {
    if key.is_root() {
        return cx.get_direction(key).is_none();
    }
    if !is_prose(cx, key) && !is_container(cx, key) {
        return true;
    }
    cx.get_direction(key) == wanted(cx, key)
}

fn write_own_direction(cx: &mut Cx, key: NodeKey) {
    if !is_settled(cx, key) {
        let dir = if key.is_root() { None } else { wanted(cx, key) };
        cx.element_set_direction(key, dir);
    }
}

/// $proseContainers: every prose container at or above a node, nearest first.
fn prose_containers(cx: &Cx, key: NodeKey) -> Vec<NodeKey> {
    let mut found = Vec::new();
    let mut current = Some(key);
    while let Some(k) = current {
        if cx.has_node(k) && is_prose(cx, k) {
            found.push(k);
        }
        current = cx.get_parent(k);
    }
    found
}

/// $allProseContainers: every node whose direction the plugin owns, the root
/// first.
fn all_containers(cx: &Cx) -> Vec<NodeKey> {
    let mut found = vec![cx.get_root()];
    fn visit(cx: &Cx, key: NodeKey, found: &mut Vec<NodeKey>) {
        if is_prose(cx, key) || is_container(cx, key) {
            found.push(key);
        }
        if cx.node(key).is_element() {
            for child in cx.get_children(key) {
                visit(cx, child, found);
            }
        }
    }
    for child in cx.get_children(cx.get_root()) {
        visit(cx, child, &mut found);
    }
    found
}

/// Writes every owned node's direction.
pub fn settle_all(cx: &mut Cx) {
    for key in all_containers(cx) {
        write_own_direction(cx, key);
    }
}

/// registerBlockDirection: keeps every prose container's direction equal to
/// its own text's.
pub fn register_block_direction(editor: &Editor) -> Unregister {
    let mut registrations = vec![editor.register_node_transform("text", |cx: &mut Cx, key| {
        for k in prose_containers(cx, key) {
            write_own_direction(cx, k);
        }
    })];
    for ty in PROSE {
        registrations.push(editor.register_node_transform(ty, |cx: &mut Cx, key| {
            for k in prose_containers(cx, key) {
                write_own_direction(cx, k);
            }
        }));
    }
    for ty in CONTAINERS {
        registrations.push(editor.register_node_transform(ty, |cx: &mut Cx, key| {
            write_own_direction(cx, key);
            for k in prose_containers(cx, key) {
                write_own_direction(cx, k);
            }
        }));
    }
    let ed = editor.clone();
    registrations.push(editor.register_update_listener(move |payload| {
        let stale = ed.read_state(&payload.editor_state, |cx| {
            all_containers(cx).into_iter().any(|k| !is_settled(cx, k))
        });
        if stale {
            ed.update_with(settle_all, UpdateOptions::tag(HISTORY_MERGE_TAG));
        }
    }));
    merge_register(registrations)
}

/// BlockDirectionPlugin: registers the rule and settles the document already
/// in the editor at once (a discrete update, merged into history).
pub fn block_direction_plugin(editor: &Editor) -> Unregister {
    let teardown = register_block_direction(editor);
    editor.update_with(
        settle_all,
        UpdateOptions {
            discrete: true,
            ..UpdateOptions::tag(HISTORY_MERGE_TAG)
        },
    );
    teardown
}
