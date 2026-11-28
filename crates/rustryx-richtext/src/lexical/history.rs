//! Undo and redo (@lexical/history): stacks of editor states with Lexical's
//! merge rules (consecutive typing or deleting within the delay merges,
//! history-merge tags merge, historic updates are skipped).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): @lexical/history/src/index.ts.

use std::cell::RefCell;
use std::rc::Rc;

use super::commands::*;
use super::cx::{DirtyElements, KeySet};
use super::editor::{Editor, Unregister, merge_register};
use super::editor_state::EditorState;
use super::node::*;
use super::selection::{PointType, Selection};

/// A history entry: a state of an editor.
#[derive(Clone)]
pub struct HistoryStateEntry {
    /// The editor.
    pub editor: Editor,
    /// Its state.
    pub editor_state: EditorState,
}

/// The undo and redo stacks and the current entry (HistoryState).
#[derive(Default, Clone)]
pub struct HistoryState {
    /// The current entry.
    pub current: Option<HistoryStateEntry>,
    /// What redo restores, last first.
    pub redo_stack: Vec<HistoryStateEntry>,
    /// What undo restores, last first.
    pub undo_stack: Vec<HistoryStateEntry>,
}

/// A shared history state (createEmptyHistoryState).
pub type SharedHistoryState = Rc<RefCell<HistoryState>>;

/// createEmptyHistoryState.
pub fn create_empty_history_state() -> SharedHistoryState {
    Rc::new(RefCell::new(HistoryState::default()))
}

/// A clock in milliseconds (Date.now); injectable for tests.
pub type Clock = Rc<dyn Fn() -> f64>;

thread_local! {
    static ORIGIN: web_time::Instant = web_time::Instant::now();
}

/// A monotonic clock in milliseconds.
pub fn default_clock() -> Clock {
    Rc::new(|| ORIGIN.with(|o| o.elapsed().as_secs_f64() * 1000.0))
}

/// The React HistoryPlugin's default delay (useHistory's 1000 ms).
pub const HISTORY_PLUGIN_DEFAULT_DELAY: f64 = 1000.0;
/// HistoryExtension's default delay (300 ms).
pub const HISTORY_EXTENSION_DEFAULT_DELAY: f64 = 300.0;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum ChangeType {
    Other,
    ComposingCharacter,
    InsertCharacterAfterSelection,
    DeleteCharacterBeforeSelection,
    DeleteCharacterAfterSelection,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum MergeAction {
    Merge,
    Push,
    Discard,
}

fn u16_offset(state: &EditorState, key: NodeKey, offset: usize) -> usize {
    match state.nodes.get(key) {
        Some(n) if n.is_text() => utf8_to_utf16_offset(n.text_str(), offset),
        _ => offset,
    }
}

fn get_change_type(
    prev: Option<&EditorState>,
    next: &EditorState,
    dirty_leaves: &KeySet,
    dirty_elements: &DirtyElements,
    is_composing: bool,
) -> ChangeType {
    let Some(prev) = prev else {
        return ChangeType::Other;
    };
    if dirty_leaves.is_empty() && dirty_elements.is_empty() && !is_composing {
        return ChangeType::Other;
    }
    if is_composing {
        return ChangeType::ComposingCharacter;
    }
    let (Some(Selection::Range(ns)), Some(Selection::Range(ps))) =
        (&next.selection, &prev.selection)
    else {
        return ChangeType::Other;
    };
    if !ps.is_collapsed() || !ns.is_collapsed() {
        return ChangeType::Other;
    }
    let mut dirty_nodes: Vec<NodeKey> = Vec::new();
    for k in dirty_leaves.iter() {
        if next.nodes.contains(k) {
            dirty_nodes.push(k);
        }
    }
    for (k, intentional) in dirty_elements.iter() {
        if intentional && next.nodes.get(k).is_some_and(|n| !n.is_root()) {
            dirty_nodes.push(k);
        }
    }
    if dirty_nodes.is_empty() {
        return ChangeType::Other;
    }
    if dirty_nodes.len() > 1 {
        let next_anchor = next.nodes.get(ns.anchor.key);
        let prev_anchor = next.nodes.get(ps.anchor.key);
        if let (Some(na), Some(_)) = (next_anchor, prev_anchor)
            && !prev.nodes.contains(na.key)
            && na.is_text()
            && utf16_len(na.text_str()) == 1
            && u16_offset(next, ns.anchor.key, ns.anchor.offset) == 1
        {
            return ChangeType::InsertCharacterAfterSelection;
        }
        return ChangeType::Other;
    }
    let nd = next.nodes.get(dirty_nodes[0]).expect("dirty");
    let Some(pd) = prev.nodes.get(nd.key) else {
        return ChangeType::Other;
    };
    if !pd.is_text() || !nd.is_text() || pd.text().map(|t| t.mode) != nd.text().map(|t| t.mode) {
        return ChangeType::Other;
    }
    let (pt, nt) = (pd.text_str(), nd.text_str());
    if pt == nt {
        return ChangeType::Other;
    }
    if ns.anchor.key != ps.anchor.key || ns.anchor.ty != PointType::Text {
        return ChangeType::Other;
    }
    let nao = u16_offset(next, ns.anchor.key, ns.anchor.offset) as i64;
    let pao = u16_offset(prev, ps.anchor.key, ps.anchor.offset) as i64;
    let diff = utf16_len(nt) as i64 - utf16_len(pt) as i64;
    if diff == 1 && pao == nao - 1 {
        return ChangeType::InsertCharacterAfterSelection;
    }
    if diff == -1 && pao == nao + 1 {
        return ChangeType::DeleteCharacterBeforeSelection;
    }
    if diff == -1 && pao == nao {
        return ChangeType::DeleteCharacterAfterSelection;
    }
    ChangeType::Other
}

fn is_text_node_unchanged(
    editor: &Editor,
    key: NodeKey,
    prev: &EditorState,
    next: &EditorState,
) -> bool {
    let (pn, nn) = (prev.nodes.get(key), next.nodes.get(key));
    let deleting_line = matches!((&prev.selection, &next.selection), (Some(Selection::Range(p)), Some(Selection::Range(n)))
        if p.anchor.ty == PointType::Element && p.focus.ty == PointType::Element && n.anchor.ty == PointType::Text && n.focus.ty == PointType::Text);
    if let (Some(p), Some(n)) = (pn, nn)
        && !deleting_line
        && p.is_text()
        && n.is_text()
        && p.parent == n.parent
    {
        let a = editor.read_state(prev, |cx| {
            serde_json::Value::Object(cx.export_node_json(key))
        });
        let b = editor.read_state(next, |cx| {
            serde_json::Value::Object(cx.export_node_json(key))
        });
        return super::json::stringify(&a) == super::json::stringify(&b);
    }
    false
}

struct MergeGetter {
    prev_change_time: f64,
    prev_change_type: ChangeType,
    composition_start_time: f64,
    composition_start_type: ChangeType,
    composition_start_state: Option<EditorState>,
}

/// registerHistory(editor, historyState, delay, dateNow): undo and redo
/// commands and the update listener that records entries.
pub fn register_history(
    editor: &Editor,
    history: SharedHistoryState,
    delay: f64,
    now: Clock,
) -> Unregister {
    let start = now();
    let getter = Rc::new(RefCell::new(MergeGetter {
        prev_change_time: start,
        prev_change_type: ChangeType::Other,
        composition_start_time: start,
        composition_start_type: ChangeType::Other,
        composition_start_state: None,
    }));
    let ed = editor.clone();
    let h = history.clone();
    let n = now.clone();
    let apply = move |payload: &super::editor::UpdateListenerPayload| {
        let editor = &ed;
        let current = h.borrow().current.clone();
        if let Some(c) = &current
            && super::editor_state::EditorState::same_snapshot(
                &payload.editor_state,
                &c.editor_state,
            )
        {
            return;
        }
        let tags = &payload.tags;
        let has = |t: &str| tags.iter().any(|x| x == t);
        let change_time = n();
        let mut g = getter.borrow_mut();
        let mut prev_state = Some(payload.prev_editor_state.clone());
        if has(super::COMPOSITION_START_TAG) {
            g.composition_start_time = g.prev_change_time;
            g.composition_start_type = g.prev_change_type;
            g.composition_start_state = prev_state.clone();
        }
        let action = if has(super::HISTORIC_TAG) {
            g.prev_change_type = ChangeType::Other;
            g.prev_change_time = change_time;
            MergeAction::Discard
        } else {
            if has(super::COMPOSITION_END_TAG)
                && let Some(s) = g.composition_start_state.clone()
            {
                g.prev_change_time = g.composition_start_time;
                g.prev_change_type = g.composition_start_type;
                prev_state = Some(s);
            }
            let change_type = if has(super::PASTE_TAG) || has(super::CUT_TAG) {
                ChangeType::Other
            } else {
                get_change_type(
                    prev_state.as_ref(),
                    &payload.editor_state,
                    &payload.dirty_leaves,
                    &payload.dirty_elements,
                    editor.is_composing(),
                )
            };
            let action = (|| {
                let is_same_editor = current.as_ref().is_none_or(|c| c.editor.ptr_eq(editor));
                let should_push = has(super::HISTORY_PUSH_TAG);
                if !should_push && is_same_editor && has(super::HISTORY_MERGE_TAG) {
                    return MergeAction::Merge;
                }
                if change_type == ChangeType::ComposingCharacter {
                    return MergeAction::Discard;
                }
                let Some(prev) = prev_state.as_ref() else {
                    return MergeAction::Push;
                };
                let has_dirty =
                    !payload.dirty_leaves.is_empty() || !payload.dirty_elements.is_empty();
                if !has_dirty {
                    return if payload.editor_state.selection.is_some() {
                        MergeAction::Merge
                    } else {
                        MergeAction::Discard
                    };
                }
                if !should_push
                    && change_type != ChangeType::Other
                    && change_type == g.prev_change_type
                    && change_time < g.prev_change_time + delay
                    && is_same_editor
                {
                    return MergeAction::Merge;
                }
                if payload.dirty_leaves.len() == 1 {
                    let k = payload.dirty_leaves.iter().next().expect("one");
                    if is_text_node_unchanged(editor, k, prev, &payload.editor_state) {
                        return MergeAction::Merge;
                    }
                }
                MergeAction::Push
            })();
            g.prev_change_time = change_time;
            g.prev_change_type = change_type;
            action
        };
        drop(g);
        match action {
            MergeAction::Push => {
                let redo_nonempty = !h.borrow().redo_stack.is_empty();
                if redo_nonempty {
                    h.borrow_mut().redo_stack.clear();
                    editor.dispatch_command(&CAN_REDO_COMMAND, &false);
                }
                let undo_entry = match &current {
                    None => None,
                    Some(c) if c.editor.ptr_eq(editor) => Some(c.clone()),
                    Some(_) => {
                        if payload.prev_editor_state.is_empty() {
                            None
                        } else {
                            Some(HistoryStateEntry {
                                editor: editor.clone(),
                                editor_state: payload.prev_editor_state.clone(),
                            })
                        }
                    }
                };
                if let Some(u) = undo_entry {
                    h.borrow_mut().undo_stack.push(u);
                    editor.dispatch_command(&CAN_UNDO_COMMAND, &true);
                }
            }
            MergeAction::Discard => return,
            MergeAction::Merge => {}
        }
        h.borrow_mut().current = Some(HistoryStateEntry {
            editor: editor.clone(),
            editor_state: payload.editor_state.clone(),
        });
    };
    let h_undo = history.clone();
    let h_redo = history.clone();
    let h_clear = history.clone();
    let h_clear2 = history;
    merge_register(vec![
        editor.register_command(
            &UNDO_COMMAND,
            move |cx, _| {
                undo_redo(cx, &h_undo, true);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &REDO_COMMAND,
            move |cx, _| {
                undo_redo(cx, &h_redo, false);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &CLEAR_EDITOR_COMMAND,
            move |_, _| {
                *h_clear.borrow_mut() = HistoryState::default();
                false
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_command(
            &CLEAR_HISTORY_COMMAND,
            move |cx, _| {
                *h_clear2.borrow_mut() = HistoryState::default();
                cx.dispatch_command(&CAN_REDO_COMMAND, &false);
                cx.dispatch_command(&CAN_UNDO_COMMAND, &false);
                true
            },
            COMMAND_PRIORITY_EDITOR,
        ),
        editor.register_update_listener(apply),
    ])
}

fn undo_redo(cx: &mut super::cx::Cx, h: &SharedHistoryState, is_undo: bool) {
    let editor = cx.editor().clone();
    let (from_len, entry) = {
        let mut hs = h.borrow_mut();
        let stack = if is_undo {
            &mut hs.undo_stack
        } else {
            &mut hs.redo_stack
        };
        if stack.is_empty() {
            return;
        }
        let e = stack.pop();
        (stack.len(), e)
    };
    let current = h.borrow().current.clone();
    if let Some(e) = &entry {
        let inverse = match &current {
            Some(c) if c.editor.ptr_eq(&e.editor) => Some(c.clone()),
            _ => {
                let s = e.editor.get_editor_state();
                if s.is_empty() {
                    None
                } else {
                    Some(HistoryStateEntry {
                        editor: e.editor.clone(),
                        editor_state: s,
                    })
                }
            }
        };
        if let Some(inv) = inverse {
            let mut hs = h.borrow_mut();
            if is_undo {
                hs.redo_stack.push(inv);
            } else {
                hs.undo_stack.push(inv);
            }
            drop(hs);
            if is_undo {
                cx.dispatch_command(&CAN_REDO_COMMAND, &true);
            } else {
                cx.dispatch_command(&CAN_UNDO_COMMAND, &true);
            }
        }
    }
    if from_len == 0 {
        if is_undo {
            cx.dispatch_command(&CAN_UNDO_COMMAND, &false);
        } else {
            cx.dispatch_command(&CAN_REDO_COMMAND, &false);
        }
    }
    h.borrow_mut().current = entry.clone();
    if let Some(e) = entry {
        if e.editor.ptr_eq(&editor) {
            editor.request_set_editor_state(e.editor_state, Some(super::HISTORIC_TAG));
        } else {
            e.editor
                .set_editor_state(e.editor_state, Some(super::HISTORIC_TAG));
        }
    }
}

impl HistoryState {
    /// Whether undo has an entry.
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Whether redo has an entry.
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
}
