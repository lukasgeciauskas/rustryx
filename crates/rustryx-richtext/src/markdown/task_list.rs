//! TASK_LIST: GFM task list items as core Markdown reads them, kept as node
//! state on items of ordinary bullet lists; $getTaskState / $setTaskState;
//! and registerTaskListEditing, the editor's Enter and Mod+Enter behaviour
//! for task items.
//!
//! Upstream: packages/richtext/src/markdownTaskList.ts.

use std::rc::Rc;

use super::js::{JsRegex, MatchArray};
use super::lexical_markdown::{ElementTransformer, Transformer};
use super::util::NodeKinds;
use crate::lexical::{
    COMMAND_PRIORITY_LOW, Cx, Editor, INSERT_PARAGRAPH_COMMAND, KEY_ENTER_COMMAND, KeyEvent,
    ListType, NodeKey, StateConfig, Unregister, merge_register,
};

/// Whether a task is checked.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TaskState {
    /// 'checked'
    Checked,
    /// 'unchecked'
    Unchecked,
}

struct TaskStates {
    kind: Rc<StateConfig<bool>>,
    checked: Rc<StateConfig<bool>>,
}

thread_local! {
    static STATES: TaskStates = TaskStates {
        kind: StateConfig::boolean("astryxTask"),
        checked: StateConfig::boolean("astryxTaskChecked"),
    };
}

/// taskKind ('astryxTask'): whether an item is a task.
pub fn task_kind_state() -> Rc<StateConfig<bool>> {
    STATES.with(|s| s.kind.clone())
}

/// taskChecked ('astryxTaskChecked'): whether a task is checked.
pub fn task_checked_state() -> Rc<StateConfig<bool>> {
    STATES.with(|s| s.checked.clone())
}

fn is_check_list(cx: &Cx, list: Option<NodeKey>) -> bool {
    list.is_some_and(|l| cx.is_list(Some(l)) && cx.list_get_list_type(l) == ListType::Check)
}

/// $getTaskState: whether item is a task and whether it is checked; None
/// for a plain item. An item of one of Lexical's check lists is a task too.
pub fn get_task_state(cx: &Cx, item: NodeKey) -> Option<TaskState> {
    if cx.get_state(item, &task_kind_state()) {
        return Some(if cx.get_state(item, &task_checked_state()) {
            TaskState::Checked
        } else {
            TaskState::Unchecked
        });
    }
    if is_check_list(cx, cx.get_parent(item)) {
        return Some(if cx.list_item_get_checked(item) == Some(true) {
            TaskState::Checked
        } else {
            TaskState::Unchecked
        });
    }
    None
}

/// $setTaskState: makes item a task in the given state, or a plain item for
/// None.
pub fn set_task_state(cx: &mut Cx, item: NodeKey, state: Option<TaskState>) {
    if is_check_list(cx, cx.get_parent(item)) {
        cx.list_item_set_checked(item, Some(state == Some(TaskState::Checked)));
        return;
    }
    cx.set_state(item, &task_kind_state(), state.is_some());
    cx.set_state(
        item,
        &task_checked_state(),
        state == Some(TaskState::Checked),
    );
}

fn indent_of(whitespace: &str) -> u32 {
    let tabs = whitespace.matches('\t').count();
    let spaces = whitespace.matches(' ').count();
    (tabs + spaces / 4) as u32
}

thread_local! {
    static TASK_LIST: Transformer = Transformer::from(ElementTransformer {
        dependencies: vec!["list".to_string(), "listitem".to_string()],
        export: Some(Rc::new(|_, _, _| None)),
        reg_exp: JsRegex::new(r"^(\s*)([-*+])\s\[([ xX])\]\s"),
        replace: Rc::new(|cx: &mut Cx, parent: NodeKey, children: &[NodeKey], m: &MatchArray, is_import: bool| {
            let item = cx.create_list_item_node(None);
            cx.set_state(item, &task_kind_state(), true);
            cx.set_state(item, &task_checked_state(), m.at(3) != " ");
            let previous = cx.get_previous_sibling(parent);
            let next = cx.get_next_sibling(parent);
            let is_bullet = |cx: &Cx, n: Option<NodeKey>| {
                n.is_some_and(|n| cx.is_list(Some(n)) && cx.list_get_list_type(n) == ListType::Bullet)
            };
            if is_bullet(cx, next) {
                let next = next.expect("checked");
                match cx.get_first_child(next) {
                    None => cx.append(next, &[item]),
                    Some(first) => {
                        cx.insert_before(first, item);
                    }
                }
                cx.remove(parent);
            } else if is_bullet(cx, previous) {
                cx.append(previous.expect("checked"), &[item]);
                cx.remove(parent);
            } else {
                let list = cx.create_list_node(ListType::Bullet, 1.0);
                cx.append(list, &[item]);
                cx.replace(parent, list, false);
            }
            cx.append(item, children);
            if !is_import {
                cx.select(item, Some(0), Some(0));
            }
            let indent = indent_of(m.at(1));
            if indent > 0 {
                cx.set_indent(item, indent);
            }
            true
        }),
        trigger_on_enter: false,
    });
}

/// TASK_LIST.
pub fn task_list() -> Transformer {
    TASK_LIST.with(Transformer::clone)
}

fn selected_task_item(cx: &Cx) -> Option<NodeKey> {
    let selection = cx.range_selection()?;
    let anchor = cx.point_node(&selection.anchor);
    cx.find_matching_parent(anchor, |cx, k| {
        cx.is_list_item(Some(k)) && get_task_state(cx, k).is_some()
    })
}

/// registerTaskListEditing: Enter in a task makes the new item an unchecked
/// task (at the start of a task, the new item goes before and the text
/// keeps its state); Mod+Enter checks or unchecks the task holding the
/// caret.
pub fn register_task_list_editing(editor: &Editor) -> Unregister {
    merge_register(vec![
        editor.register_command(
            &INSERT_PARAGRAPH_COMMAND,
            |cx: &mut Cx, _: &()| {
                let Some(item) = selected_task_item(cx) else {
                    return false;
                };
                let Some(selection) = cx.range_selection().cloned() else {
                    return false;
                };
                if super::js::trim(&cx.get_text_content(item)).is_empty() {
                    return false;
                }
                let state = get_task_state(cx, item);
                let anchor = cx.point_node(&selection.anchor);
                let is_at_start = selection.is_collapsed()
                    && selection.anchor.offset == 0
                    && (anchor == item || Some(anchor) == cx.get_first_descendant(item));
                let created = cx.selection_insert_paragraph();
                let Some(created) = created
                    .filter(|c| cx.is_list_item(Some(*c)) && get_task_state(cx, *c).is_some())
                else {
                    return true;
                };
                if is_at_start {
                    set_task_state(cx, created, state);
                    set_task_state(cx, item, Some(TaskState::Unchecked));
                } else {
                    set_task_state(cx, created, Some(TaskState::Unchecked));
                }
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
        editor.register_command(
            &KEY_ENTER_COMMAND,
            |cx: &mut Cx, event: &Option<KeyEvent>| {
                let is_modified = event
                    .as_ref()
                    .is_some_and(|e| (e.meta_key || e.ctrl_key) && !e.shift_key && !e.alt_key);
                let item = if is_modified {
                    selected_task_item(cx)
                } else {
                    None
                };
                let Some(item) = item else {
                    return false;
                };
                if let Some(e) = event {
                    e.prevent_default();
                }
                let next = if get_task_state(cx, item) == Some(TaskState::Checked) {
                    TaskState::Unchecked
                } else {
                    TaskState::Checked
                };
                set_task_state(cx, item, Some(next));
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
    ])
}
