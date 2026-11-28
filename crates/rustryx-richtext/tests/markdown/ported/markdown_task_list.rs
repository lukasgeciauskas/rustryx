//! Upstream: markdownTaskList.test.tsx. The checkbox rendering case (one
//! owned checkbox per item, read-only in the view) and the checkbox click
//! belong to the surface's tests; Mod+Enter is checked here headless.

use super::support::*;
use rustryx_richtext::lexical::history::{
    create_empty_history_state, default_clock, register_history,
};
use rustryx_richtext::lexical::list::register_list;
use rustryx_richtext::lexical::rich_text::register_rich_text;
use rustryx_richtext::lexical::{
    Cx, INSERT_PARAGRAPH_COMMAND, KEY_ENTER_COMMAND, KeyEvent, NodeKey, UNDO_COMMAND, UpdateOptions,
};
use rustryx_richtext::markdown::task_list::{
    TaskState, register_task_list_editing, set_task_state,
};
use rustryx_richtext::markdown::util::NodeKinds;
use serde_json::Value;

fn tasks_of(json: &Value) -> Vec<Option<bool>> {
    let mut states = Vec::new();
    fn visit(node: &Value, list_type: Option<&str>, states: &mut Vec<Option<bool>>) {
        if ty(node) == "listitem" {
            let kids = children(node);
            let is_wrapper = kids.len() == 1 && ty(&kids[0]) == "list";
            if !is_wrapper {
                states.push(if list_type == Some("check") {
                    Some(node["checked"] == Value::Bool(true))
                } else if node["$"]["astryxTask"] == Value::Bool(true) {
                    Some(node["$"]["astryxTaskChecked"] == Value::Bool(true))
                } else {
                    None
                });
            }
        }
        let next = if ty(node) == "list" {
            node["listType"].as_str()
        } else {
            list_type
        };
        for c in children(node) {
            visit(&c, next, states);
        }
    }
    visit(&json["root"], None, &mut states);
    states
}

fn rich_text_tasks(markdown: &str) -> Vec<Option<bool>> {
    tasks_of(&state_json(markdown))
}

fn core_tasks(markdown: &str) -> Vec<Option<bool>> {
    let mut states = Vec::new();
    fn visit(nodes: &[Value], states: &mut Vec<Option<bool>>) {
        for node in nodes {
            if ty(node) == "list" {
                for item in node["items"].as_array().cloned().unwrap_or_default() {
                    states.push(item["checked"].as_bool());
                    visit(&children(&item), states);
                }
            } else if let Some(Value::Array(c)) = node.get("children") {
                visit(c, states);
            }
        }
    }
    visit(&core_legacy_blocks(markdown), &mut states);
    states
}

fn top_level_types(markdown: &str) -> Vec<String> {
    root_children(markdown)
        .iter()
        .map(|n| {
            if ty(n) == "list" {
                format!("list:{}", n["listType"].as_str().unwrap_or(""))
            } else {
                ty(n).to_string()
            }
        })
        .collect()
}

fn set_text_of(cx: &mut Cx, from: &str, to: &str) {
    if let Some(t) = cx
        .get_all_text_nodes(cx.get_root())
        .into_iter()
        .find(|t| cx.get_text_content(*t) == from)
    {
        cx.set_text_content(t, to);
    }
}

fn items(cx: &Cx) -> Vec<NodeKey> {
    cx.get_all_text_nodes(cx.get_root())
        .into_iter()
        .filter_map(|t| cx.get_parent(t))
        .filter(|p| cx.is_list_item(Some(*p)))
        .collect()
}

/// task lists (spec:AST-061 FR5).
#[test]
fn reads_exactly_the_task_items_core_markdown_reads() {
    for markdown in [
        "- [ ] open\n- [x] done\n",
        "* [x] star\n",
        "+ [X] plus, uppercase\n",
        "- [ ] a\r\n- [X] b\r\n",
        "- [ ] parent\n    - [x] child\n",
        "- plain\n- [ ] task\n",
        "- [] empty brackets\n",
        "- [ ]no space\n",
        "- [y] other letter\n",
    ] {
        assert_eq!(
            rich_text_tasks(markdown),
            core_tasks(markdown),
            "{markdown:?}"
        );
    }
    assert_eq!(rich_text_tasks("+ [X] plus\n"), vec![Some(true)]);
    assert_eq!(top_level_types("[ ] not a task\n"), vec!["paragraph"]);
    assert_eq!(top_level_types("[x] not a task\n"), vec!["paragraph"]);
    assert_eq!(top_level_types("- [] text\n"), vec!["list:bullet"]);
    assert_eq!(round_trip("- [] text\n"), "- [] text\n");
}

#[test]
fn keeps_task_and_plain_items_written_together_in_one_list() {
    for markdown in [
        "- [ ] task\n- plain\n- [x] done\n",
        "- plain\n- [ ] task\n",
        "- [ ] task\r\n- plain\r\n",
        "- [ ] task\n\n- plain\n\n- [X] done\n",
    ] {
        assert_eq!(
            top_level_types(markdown),
            vec!["list:bullet"],
            "{markdown:?}"
        );
        assert_eq!(
            rich_text_tasks(markdown),
            core_tasks(markdown),
            "{markdown:?}"
        );
        assert_eq!(round_trip(markdown), markdown);
    }
    let nested = "- [ ] parent\n  - plain child\n- plain\n  - [x] task child\n";
    assert_eq!(rich_text_tasks(nested), core_tasks(nested));
    let edited = edit_and_export("- [ ] task\n- plain\n", |cx: &mut Cx| {
        set_text_of(cx, "plain", "plain!")
    });
    assert_eq!(edited, "- [ ] task\n- plain!\n");
    assert_eq!(top_level_types(&edited), vec!["list:bullet"]);
}

#[test]
fn keeps_untouched_task_lists_exact_and_writes_edited_ones_as_gfm() {
    for markdown in [
        "- [ ] Open task\n- [x] Completed task\n",
        "* [X] Upper\r\n+ [ ] Plus\r\n",
    ] {
        assert_eq!(round_trip(markdown), markdown);
    }
    let edited = edit_and_export("- [ ] Open task\n- [X] Done\n", |cx: &mut Cx| {
        set_text_of(cx, "Open task", "Open task!")
    });
    assert_eq!(edited, "- [ ] Open task!\n- [x] Done\n");
    assert_eq!(rich_text_tasks(&edited), vec![Some(false), Some(true)]);
    let to_plain = edit_and_export("- [ ] a\n- [x] b\n", |cx: &mut Cx| {
        let first = items(cx)[0];
        set_task_state(cx, first, None);
    });
    assert_eq!(to_plain, "- a\n- [x] b\n");
    assert_eq!(rich_text_tasks(&to_plain), vec![None, Some(true)]);
    let to_task = edit_and_export(&to_plain, |cx: &mut Cx| {
        let all = items(cx);
        set_task_state(cx, all[0], Some(TaskState::Unchecked));
        set_task_state(cx, all[1], None);
    });
    assert_eq!(to_task, "- [ ] a\n- b\n");
    assert_eq!(rich_text_tasks(&to_task), vec![Some(false), None]);
}

fn enter(
    markdown: &str,
    needle: &'static str,
    offset: Option<usize>,
    presses: usize,
    typed: &'static str,
) -> String {
    let e = editor();
    std::mem::forget(register_rich_text(&e));
    std::mem::forget(register_list(&e, false));
    std::mem::forget(register_task_list_editing(&e));
    let state = e
        .parse_editor_state_str(&to_state(markdown))
        .expect("state");
    e.set_editor_state(state, None);
    e.update_with(
        move |cx| {
            if let Some(text) = cx
                .get_all_text_nodes(cx.get_root())
                .into_iter()
                .find(|t| cx.get_text_content(*t) == needle)
            {
                let at = offset.unwrap_or(needle.len());
                cx.select(text, Some(at), Some(at));
            }
            for _ in 0..presses {
                cx.dispatch_command(&INSERT_PARAGRAPH_COMMAND, &());
            }
            if !typed.is_empty() && cx.range_selection().is_some() {
                cx.selection_insert_text(typed);
            }
        },
        UpdateOptions::discrete(),
    );
    to_markdown(&e.get_editor_state().to_json_string())
}

#[test]
fn makes_an_unchecked_task_when_enter_splits_or_ends_a_task_and_a_plain_item_after_a_plain_one() {
    assert_eq!(
        enter("- [x] done\n", "done", None, 1, "new"),
        "- [x] done\n- [ ] new\n"
    );
    assert_eq!(
        enter("- [ ] open\n", "open", None, 1, "new"),
        "- [ ] open\n- [ ] new\n"
    );
    assert_eq!(
        enter("- [x] doneafter\n", "doneafter", Some(4), 1, ""),
        "- [x] done\n- [ ] after\n"
    );
    assert_eq!(
        enter("- [x] done\n", "done", Some(0), 1, ""),
        "- [ ] \n- [x] done\n"
    );
    assert_eq!(
        enter("- [x] one\n- [x] two\n", "one", None, 1, "new"),
        "- [x] one\n- [ ] new\n- [x] two\n"
    );
    assert_eq!(
        enter("- [ ] parent\n  - [x] child\n", "child", None, 1, "new"),
        "- [ ] parent\n  - [x] child\n  - [ ] new\n"
    );
    assert_eq!(
        enter("- [x] done\n- plain\n", "plain", None, 1, "new"),
        "- [x] done\n- plain\n- new\n"
    );
    assert_eq!(
        enter("- [x] done\n", "done", None, 2, "new"),
        "- [x] done\n\nnew\n"
    );
    let empty_checked = "- [x] \n- [ ] b\n";
    assert_eq!(rich_text_tasks(empty_checked), core_tasks(empty_checked));
}

#[test]
fn checks_an_item_with_mod_enter_and_undo_reverts_it() {
    let e = editor();
    std::mem::forget(register_rich_text(&e));
    std::mem::forget(register_list(&e, false));
    std::mem::forget(register_task_list_editing(&e));
    std::mem::forget(register_history(
        &e,
        create_empty_history_state(),
        1000.0,
        default_clock(),
    ));
    let state = e
        .parse_editor_state_str(&to_state("- [ ] Open task\n- [ ] Next\n"))
        .expect("state");
    e.set_editor_state(state, None);
    e.update_with(
        |cx| {
            let second = items(cx)[1];
            cx.select_end(second);
        },
        UpdateOptions::discrete(),
    );
    let event = KeyEvent::new("Enter").with_ctrl(true);
    e.dispatch_command(&KEY_ENTER_COMMAND, &Some(event));
    assert_eq!(
        to_markdown(&e.get_editor_state().to_json_string()),
        "- [ ] Open task\n- [x] Next\n"
    );
    e.dispatch_command(&UNDO_COMMAND, &());
    assert_eq!(
        to_markdown(&e.get_editor_state().to_json_string()),
        "- [ ] Open task\n- [ ] Next\n"
    );
}
