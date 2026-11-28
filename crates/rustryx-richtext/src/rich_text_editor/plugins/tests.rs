//! The internal plugins' tests, headless on the engine (upstream
//! internal/*.test.tsx), numbered after their it() names.

use std::rc::Rc;

use crate::editor::ViewLayout;
use crate::lexical::{
    CONTROLLED_TEXT_INSERTION_COMMAND, ClipboardEvent, Cx, DataTransfer, Direction, Editor,
    EditorConfig, KEY_DOWN_COMMAND, KeyEvent, NodeKey, NodeType, PASTE_COMMAND, PointType,
    SELECT_ALL_COMMAND, Selection, UNDO_COMMAND, Unregister,
};
use crate::markdown::lexical_markdown::{Transformer, check_list, register_markdown_shortcuts};
use crate::markdown::serializers::{
    MarkdownSerializerOptions, markdown_to_editor_state_json, rich_text_default_nodes,
};
use crate::markdown::source::export_markdown_keeping_source;
use crate::markdown::table::default_transformers;
use crate::surface::ParagraphRegistry;

pub(crate) struct H {
    pub editor: Editor,
    transformers: Vec<Transformer>,
    regs: Vec<Unregister>,
}

impl Drop for H {
    fn drop(&mut self) {
        for f in self.regs.drain(..).rev() {
            f();
        }
    }
}

/// An editable editor holding md, with every plugin the editor registers.
pub(crate) fn editor_md(md: &str) -> H {
    editor_with(md, default_transformers())
}

pub(crate) fn editor_with(md: &str, transformers: Vec<Transformer>) -> H {
    let editor = Editor::new(EditorConfig {
        nodes: rich_text_default_nodes(),
        headless: false,
        ..EditorConfig::default()
    });
    let options = MarkdownSerializerOptions {
        transformers: Some(transformers.clone()),
        ..MarkdownSerializerOptions::default()
    };
    let json = markdown_to_editor_state_json(md, &options).expect("markdown imports");
    let state = editor.parse_editor_state_str(&json).expect("state parses");
    editor.set_editor_state(state, Some(crate::lexical::HISTORY_MERGE_TAG));
    let layout = Rc::new(ViewLayout::new(ParagraphRegistry::new()));
    let mut regs = crate::rich_text_editor::register_engine(
        &editor,
        layout,
        crate::lexical::history::default_clock(),
    );
    regs.push(register_markdown_shortcuts(&editor, &transformers));
    regs.push(super::list_item_shortcuts::register_list_item_shortcuts(
        &editor,
        transformers.clone(),
    ));
    regs.push(super::task_checkbox::register_task_checkbox(&editor, false));
    H {
        editor,
        transformers,
        regs,
    }
}

impl H {
    pub fn md(&self) -> String {
        let t = self.transformers.clone();
        self.editor
            .read(|cx| export_markdown_keeping_source(cx, &t))
    }

    /// The first text node holding needle, and the offset of needle in it.
    fn find(&self, needle: &str) -> (NodeKey, usize) {
        self.editor.read(|cx| {
            for d in cx.dfs(None, None) {
                if let Some(t) = cx.node(d.node).text()
                    && let Some(at) = t.text.find(needle)
                {
                    return (d.node, at);
                }
            }
            panic!("no text holds {needle:?}");
        })
    }

    /// A collapsed caret delta bytes into needle.
    pub fn caret(&self, needle: &str, delta: usize) {
        let (key, at) = self.find(needle);
        self.editor
            .update(move |cx| cx.select(key, Some(at + delta), Some(at + delta)));
    }

    /// The caret at offset in the first block of type ty.
    pub fn caret_in(&self, ty: NodeType, offset: usize) {
        self.editor.update(move |cx| {
            let block = cx
                .dfs(None, None)
                .into_iter()
                .map(|d| d.node)
                .find(|k| cx.node(*k).node_type() == ty)
                .expect("a block of that type");
            match cx.get_first_child(block) {
                Some(t) if cx.node(t).is_text() => cx.select(t, Some(offset), Some(offset)),
                _ => cx.select(block, Some(0), Some(0)),
            }
        });
    }

    /// A key press through Lexical's keydown; whether it was prevented.
    pub fn key(&self, key: &str, shift: bool) -> bool {
        let event = KeyEvent::new(key).with_shift(shift);
        self.editor.dispatch_command(&KEY_DOWN_COMMAND, &event);
        event.default_prevented()
    }

    /// Types text one character at a time, as beforeinput does.
    pub fn type_str(&self, text: &str) {
        for ch in text.chars() {
            self.editor
                .dispatch_command(&CONTROLLED_TEXT_INSERTION_COMMAND, &ch.to_string());
        }
    }

    /// Each top-level block as "type: text", line breaks as ⏎ and the caret
    /// as | (upstream's blocks()).
    pub fn blocks(&self) -> Vec<String> {
        self.editor.read(|cx| {
            let caret = cx
                .range_selection()
                .filter(|r| r.is_collapsed())
                .map(|r| r.anchor);
            cx.get_children(cx.get_root())
                .into_iter()
                .map(|b| {
                    let node = cx.node(b);
                    let ty = match node.ext() {
                        crate::lexical::NodeExt::Heading(tag) => format!("h{}", *tag as u8 + 1),
                        _ => node.type_name().to_string(),
                    };
                    let mut text = String::new();
                    if caret.is_some_and(|c| c.key == b && c.offset == 0) {
                        text.push('|');
                    }
                    for child in cx.get_children(b) {
                        let n = cx.node(child);
                        if n.is_line_break() {
                            text.push('⏎');
                        } else {
                            let t = cx.get_text_content(child);
                            match caret.filter(|c| c.key == child && c.ty == PointType::Text) {
                                Some(c) => {
                                    text.push_str(&t[..c.offset]);
                                    text.push('|');
                                    text.push_str(&t[c.offset..]);
                                }
                                None => text.push_str(&t),
                            }
                        }
                    }
                    format!("{ty}: {text}")
                })
                .collect()
        })
    }

    fn code(cx: &Cx) -> NodeKey {
        cx.dfs(None, None)
            .into_iter()
            .map(|d| d.node)
            .find(|k| cx.node(*k).node_type() == NodeType::Code)
            .expect("a code block")
    }

    /// The code block's text with the selection marked: | for a caret, [ and
    /// ] for the anchor and focus of a forward selection (swapped backward).
    pub fn code_marked(&self) -> String {
        self.editor.read(|cx| {
            let code = Self::code(cx);
            let children = cx.get_children(code);
            let mut starts = Vec::new();
            let mut text = String::new();
            for &c in &children {
                starts.push(text.len());
                text.push_str(&cx.get_text_content(c));
            }
            let at = |p: &crate::lexical::Point| -> usize {
                if p.key == code {
                    starts.get(p.offset).copied().unwrap_or(text.len())
                } else {
                    let i = children.iter().position(|c| *c == p.key).unwrap_or(0);
                    starts[i] + p.offset
                }
            };
            let r = cx.range_selection().expect("a range selection");
            let (a, f) = (at(&r.anchor), at(&r.focus));
            if a == f {
                return format!("{}|{}", &text[..a], &text[a..]);
            }
            let (s, e) = (a.min(f), a.max(f));
            let (open, close) = if a <= f { ('[', ']') } else { (']', '[') };
            format!("{}{open}{}{close}{}", &text[..s], &text[s..e], &text[e..])
        })
    }

    /// Selects code offsets from..to in the code block (from is the anchor).
    pub fn select_code(&self, from: usize, to: usize) {
        self.editor.update(move |cx| {
            let code = Self::code(cx);
            let place = |cx: &Cx, offset: usize| -> crate::lexical::Point {
                let mut start = 0;
                for (i, c) in cx.get_children(code).into_iter().enumerate() {
                    let size = cx.get_text_content_size(c);
                    if cx.node(c).is_text()
                        && cx.node(c).node_type() != NodeType::Tab
                        && offset <= start + size
                    {
                        return crate::lexical::Point::text(c, offset - start);
                    }
                    if offset <= start {
                        return crate::lexical::Point::element(code, i);
                    }
                    start += size;
                }
                crate::lexical::Point::element(code, cx.get_children_size(code))
            };
            let a = place(cx, from);
            let f = place(cx, to);
            cx.set_selection(Some(Selection::Range(crate::lexical::RangeSelection::new(
                a, f,
            ))));
        });
    }
}

// ---------------------------------------------------------------------------
// CodeBackspacePlugin

#[test]
fn code_backspace_turns_the_block_into_a_paragraph_of_its_lines_and_the_heading_above_keeps_its_text()
 {
    let h = editor_md(
        "### Code and quote\n\n```\nconst first = 1;\nconst second = 2;\n```\n\nAfter the code\n",
    );
    h.caret_in(NodeType::Code, 0);
    assert!(h.key("Backspace", false));
    assert_eq!(
        h.blocks(),
        vec![
            "h3: Code and quote",
            "paragraph: |const first = 1;⏎const second = 2;",
            "paragraph: After the code"
        ]
    );
    assert_eq!(
        h.md().trim_end(),
        "### Code and quote\n\nconst first = 1;\\\nconst second = 2;\n\nAfter the code"
    );
}

#[test]
fn code_backspace_never_merges_the_code_into_a_paragraph_above() {
    let h = editor_md("Intro\n\n```\nalpha\nbeta\n```\n");
    h.caret_in(NodeType::Code, 0);
    h.key("Backspace", false);
    assert_eq!(
        h.blocks(),
        vec!["paragraph: Intro", "paragraph: |alpha⏎beta"]
    );
}

#[test]
fn code_backspace_turns_an_empty_block_into_an_empty_paragraph() {
    let h = editor_md("Intro\n\n```\n```\n");
    h.caret_in(NodeType::Code, 0);
    h.key("Backspace", false);
    assert_eq!(h.blocks(), vec!["paragraph: Intro", "paragraph: |"]);
}

#[test]
fn code_backspace_leaves_the_code_block_alone_with_the_caret_inside_its_first_line() {
    let h = editor_md("```\nalpha\nbeta\n```\n");
    h.caret("alpha", 2);
    h.key("Backspace", false);
    let blocks = h.blocks();
    assert!(blocks[0].starts_with("code: "), "{blocks:?}");
    assert!(blocks[0].contains("a|pha"), "{blocks:?}");
}

#[test]
fn code_backspace_changes_nothing_in_a_read_only_editor() {
    let h = editor_md("```\nalpha\n```\n");
    h.caret_in(NodeType::Code, 0);
    // The plugin leaves the deletion alone (and a read-only surface sends no
    // keys at all).
    let editor = Editor::new(EditorConfig {
        nodes: rich_text_default_nodes(),
        ..EditorConfig::default()
    });
    editor.set_editor_state(h.editor.get_editor_state(), None);
    editor.set_editable(false);
    let unregister = super::code_backspace::register_code_backspace(&editor);
    assert!(!editor.dispatch_command(&crate::lexical::DELETE_CHARACTER_COMMAND, &true));
    unregister();
}

// ---------------------------------------------------------------------------
// CodeTabPlugin

#[test]
fn code_tab_indents_the_carets_line_and_shift_tab_outdents_it_with_the_caret_on_the_same_character()
{
    let h = editor_md("```\nalpha\n  beta\ngamma\n```\n");
    h.select_code(2, 2);
    assert!(h.key("Tab", false));
    assert_eq!(h.code_marked(), "  al|pha\n  beta\ngamma");
    assert!(h.key("Tab", true));
    assert_eq!(h.code_marked(), "al|pha\n  beta\ngamma");
    assert!(
        h.key("Tab", true),
        "nothing left to outdent: the key stays in the editor"
    );
    assert_eq!(h.code_marked(), "al|pha\n  beta\ngamma");
}

#[test]
fn code_tab_indents_and_outdents_every_line_a_selection_touches_keeping_the_selection() {
    let h = editor_md("```\nalpha\n  beta\ngamma\n```\n");
    h.select_code(1, "alpha\n  beta\ngam".len());
    assert!(h.key("Tab", false));
    assert_eq!(h.code_marked(), "  a[lpha\n    beta\n  gam]ma");
    assert!(h.key("Tab", true));
    assert_eq!(h.code_marked(), "a[lpha\n  beta\ngam]ma");
}

#[test]
fn code_tab_keeps_a_backward_selection_backward() {
    let h = editor_md("```\nalpha\nbeta\n```\n");
    h.select_code("alpha\nbe".len(), 2);
    h.key("Tab", false);
    assert_eq!(h.code_marked(), "  al]pha\n  be[ta");
}

#[test]
fn code_tab_leaves_alone_a_line_the_selection_only_reaches_the_start_of() {
    let h = editor_md("```\none\ntwo\nthree\n```\n");
    h.select_code(0, "one\n".len());
    h.key("Tab", false);
    assert_eq!(h.code_marked(), "  [one\n]two\nthree");
}

#[test]
fn code_tab_undoes_each_press_on_its_own() {
    let h = editor_md("```\nalpha\n```\n");
    h.select_code(0, 0);
    h.key("Tab", false);
    h.key("Tab", false);
    assert_eq!(h.code_marked(), "    |alpha");
    h.editor.dispatch_command(&UNDO_COMMAND, &());
    let md = h.md();
    assert!(md.contains("  alpha") && !md.contains("    alpha"), "{md}");
}

#[test]
fn code_tab_still_lets_escape_then_tab_move_focus_out() {
    let h = editor_md("```\nalpha\n```\n");
    h.select_code(0, 0);
    h.key("Escape", false);
    assert!(
        !h.key("Tab", false),
        "an armed Tab is left to focus movement"
    );
    assert_eq!(h.code_marked(), "|alpha");
}

#[test]
fn code_tab_keeps_tabs_meaning_outside_a_code_block() {
    let h = editor_md("- item\n- next\n");
    h.caret("next", 0);
    assert!(h.key("Tab", false));
    assert!(h.md().trim_end().starts_with("- item\n"), "{}", h.md());
    let depth = h.editor.read(|cx| {
        let (k, _) = (
            cx.dfs(None, None)
                .into_iter()
                .map(|d| d.node)
                .find(|k| cx.node(*k).text().is_some_and(|t| t.text == "next"))
                .unwrap(),
            0,
        );
        cx.dfs(None, None)
            .iter()
            .find(|d| d.node == k)
            .unwrap()
            .depth
    });
    assert!(depth > 3, "the item nests");
}

// ---------------------------------------------------------------------------
// TabFocusEscapePlugin (RichTextEditor.test.tsx's Tab trap escape)

#[test]
fn tab_escape_re_arms_indentation_when_another_key_is_pressed() {
    let h = editor_md("- item\n- next\n");
    h.caret("next", 0);
    h.key("Escape", false);
    h.key("ArrowRight", false);
    h.caret("next", 0);
    assert!(h.key("Tab", false), "indents again");
}

#[test]
fn tab_escape_survives_a_bare_modifier_so_escape_then_shift_tab_escapes() {
    let h = editor_md("- item\n- next\n");
    h.caret("next", 0);
    h.key("Escape", false);
    h.key("Shift", true);
    assert!(!h.key("Tab", true));
}

// ---------------------------------------------------------------------------
// SelectAllScopePlugin

fn selected_text(h: &H) -> String {
    h.editor.read(|cx| match cx.get_selection() {
        Some(Selection::Range(_)) => cx.selection_get_text_content(),
        _ => String::new(),
    })
}

#[test]
fn select_all_selects_the_code_block_holding_the_caret_then_the_whole_document() {
    let h = editor_md("Intro\n\n```\nalpha\nbeta\n```\n");
    h.caret("alpha", 1);
    h.editor
        .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
    assert_eq!(selected_text(&h), "alpha\nbeta");
    h.editor
        .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
    assert!(
        selected_text(&h).starts_with("Intro"),
        "{}",
        selected_text(&h)
    );
}

#[test]
fn select_all_selects_the_table_cell_holding_the_caret_then_the_whole_document() {
    let h = editor_md("| Name | Role |\n| --- | --- |\n| Ada | Engineer |\n");
    h.caret("Engineer", 2);
    h.editor
        .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
    assert_eq!(selected_text(&h), "Engineer");
    h.editor
        .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
    let whole = h.editor.read(|cx| match cx.get_selection() {
        Some(Selection::Range(_)) => cx.selection_get_text_content().contains("Name"),
        Some(Selection::Table(_)) => true,
        _ => false,
    });
    assert!(whole, "the second press takes the whole document");
}

#[test]
fn select_all_selects_the_whole_document_at_once_from_a_paragraph() {
    let h = editor_md("One\n\nTwo\n");
    h.caret("One", 1);
    h.editor
        .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
    assert_eq!(selected_text(&h), "One\nTwo");
}

#[test]
fn select_all_keeps_select_all_whole_in_a_read_only_editor() {
    let h = editor_md("Intro\n\n```\nalpha\n```\n");
    h.caret("alpha", 1);
    h.editor.set_editable(false);
    h.editor
        .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
    assert!(selected_text(&h).starts_with("Intro"));
}

// ---------------------------------------------------------------------------
// CodePastePlugin

fn paste(h: &H, data: &[(&str, &str)]) {
    let mut d = DataTransfer::new();
    for (mime, value) in data {
        d.set_data(mime, value);
    }
    h.editor
        .dispatch_command(&PASTE_COMMAND, &ClipboardEvent::new(d));
}

#[test]
fn code_paste_pastes_rich_content_as_the_plain_text_on_the_clipboard() {
    let h = editor_md("```\nx\n```\n");
    h.caret("x", 1);
    paste(
        &h,
        &[
            ("text/html", "<p><b>bold</b> words</p><p>second</p>"),
            ("text/plain", "bold words\nsecond"),
        ],
    );
    assert_eq!(h.code_marked(), "xbold words\nsecond|");
}

#[test]
fn code_paste_keeps_copied_code_exactly_indentation_included() {
    let h = editor_md("```\nx\n```\n");
    h.caret("x", 1);
    paste(
        &h,
        &[
            ("text/html", "<pre>if a:\n    b</pre>"),
            ("text/plain", "if a:\n    b"),
        ],
    );
    assert_eq!(h.code_marked(), "xif a:\n    b|");
}

#[test]
fn code_paste_pastes_html_with_no_plain_text_as_the_text_of_its_blocks_one_line_each() {
    let h = editor_md("```\nx\n```\n");
    h.caret("x", 1);
    paste(
        &h,
        &[(
            "text/html",
            "<h1>Title</h1><p>one <i>two</i></p><ul><li>three</li></ul>",
        )],
    );
    assert_eq!(h.code_marked(), "xTitle\none two\nthree|");
}

#[test]
fn code_paste_still_pastes_rich_content_as_blocks_outside_a_code_block() {
    let h = editor_md("Start\n");
    h.caret("Start", 5);
    paste(
        &h,
        &[
            ("text/html", "<h2>Title</h2><p>body</p>"),
            ("text/plain", "Title\nbody"),
        ],
    );
    assert!(h.blocks().len() >= 2, "{:?}", h.blocks());
}

// ---------------------------------------------------------------------------
// TablePastePlugin

fn copied(md: &str) -> String {
    // Lexical's clipboard JSON of the document's top-level blocks.
    let src = editor_md(md);
    let state: serde_json::Value =
        serde_json::from_str(&src.editor.get_editor_state().to_json_string()).unwrap();
    serde_json::json!({"namespace": "", "nodes": state["root"]["children"]}).to_string()
}

#[test]
fn table_paste_pastes_a_table_over_the_cells_cell_by_cell() {
    let h = editor_md("| A | B |\n| --- | --- |\n| 1 | 2 |\n");
    h.caret("1", 0);
    let json = copied("| x | y |\n| --- | --- |\n| z | w |\n");
    paste(&h, &[("application/x-lexical-editor", &json)]);
    let text = h.editor.read(|cx| cx.get_text_content(cx.get_root()));
    assert!(
        text.contains('x') && text.contains('w') && text.contains('A'),
        "{text:?}"
    );
    let tables = h.editor.read(|cx| {
        cx.dfs(None, None)
            .iter()
            .filter(|d| cx.node(d.node).node_type() == NodeType::Table)
            .count()
    });
    assert_eq!(tables, 1, "no table inside the table");
}

#[test]
fn table_paste_pastes_a_table_among_other_content_into_the_cell_as_text() {
    let h = editor_md("| A | B |\n| --- | --- |\n| 1 | 2 |\n");
    h.caret("2", 1);
    let json = copied("Lead\n\n| x | y |\n| --- | --- |\n| z | w |\n");
    paste(&h, &[("application/x-lexical-editor", &json)]);
    let text = h.editor.read(|cx| cx.get_text_content(cx.get_root()));
    assert!(text.contains("x\ty") && text.contains("z\tw"), "{text:?}");
}

#[test]
fn table_paste_leaves_a_paste_without_a_table_to_the_editor() {
    let h = editor_md("| A | B |\n| --- | --- |\n| 1 | 2 |\n");
    h.caret("1", 1);
    paste(&h, &[("text/plain", "pasted")]);
    assert!(h.md().contains("1pasted"), "{}", h.md());
}

// ---------------------------------------------------------------------------
// ListItemShortcutsPlugin

fn type_at(md: &str, before: &str, marker: &str) -> H {
    type_at_with(md, before, marker, default_transformers())
}

fn type_at_with(md: &str, before: &str, marker: &str, transformers: Vec<Transformer>) -> H {
    let h = editor_with(md, transformers);
    h.caret(before, 0);
    h.type_str(marker);
    h
}

#[test]
fn list_item_shortcuts_switch_the_list_of_an_item() {
    let cases = [
        ("1. ", "- Plan the launch\n", "Plan", "1. Plan the launch"),
        ("- ", "1. Plan the launch\n", "Plan", "- Plan the launch"),
        ("* ", "1. Plan the launch\n", "Plan", "- Plan the launch"),
        (
            "[ ] ",
            "- Plan the launch\n",
            "Plan",
            "- [ ] Plan the launch",
        ),
        ("3. ", "- One\n- Two\n", "One", "3. One\n4. Two"),
        (
            "[ ] ",
            "- First item\n- Second item\n",
            "Second",
            "- [ ] First item\n- [ ] Second item",
        ),
        (
            "[x] ",
            "- First item\n- Second item\n",
            "Second",
            "- [ ] First item\n- [x] Second item",
        ),
        ("[ ] ", "1. One\n2. Two\n", "Two", "- [ ] One\n- [ ] Two"),
        ("- ", "- [ ] One\n- [x] Two\n", "One", "- One\n- Two"),
        ("1. ", "- [ ] One\n- [x] Two\n", "Two", "1. One\n2. Two"),
        (
            "1. ",
            "- Outer\n  - Inner\n",
            "Inner",
            "- Outer\n  1. Inner",
        ),
    ];
    for (marker, md, before, expected) in cases {
        let h = type_at(md, before, marker);
        assert_eq!(h.md().trim_end(), expected, "{marker:?} in {md:?}");
    }
}

#[test]
fn list_item_shortcuts_take_an_item_out_of_its_list_which_continues_after_it() {
    let cases = [
        ("# ", "- First item\n", "First", "# First item"),
        ("> ", "- First item\n", "First", "> First item"),
        (
            "### ",
            "- First item\n- Second item\n- Third item\n",
            "Second",
            "- First item\n\n### Second item\n\n- Third item",
        ),
        (
            "> ",
            "1. One\n2. Two\n3. Three\n",
            "Two",
            "1. One\n\n> Two\n\n3. Three",
        ),
        (
            "## ",
            "- One\n- Two\n  - Two a\n- Three\n",
            "Two",
            "- One\n\n## Two\n\n- Two a\n- Three",
        ),
    ];
    for (marker, md, before, expected) in cases {
        let h = type_at(md, before, marker);
        assert_eq!(h.md().trim_end(), expected, "{marker:?} in {md:?}");
    }
}

#[test]
fn list_item_shortcuts_with_check_list_make_the_check_list_it_writes() {
    let mut transformers = vec![check_list()];
    transformers.extend(crate::markdown::lexical_markdown::transformers());
    let h = type_at_with(
        "- Plan the launch\n- Ship it\n",
        "Ship",
        "[x] ",
        transformers,
    );
    let ty = h.editor.read(|cx| {
        let list = cx.get_first_child(cx.get_root()).unwrap();
        cx.list_get_list_type(list)
    });
    assert_eq!(ty, crate::lexical::ListType::Check);
}

#[test]
fn list_item_shortcuts_are_one_undo_step_back_to_the_typed_marker() {
    let h = type_at("- Plan\n", "Plan", "1. ");
    assert_eq!(h.md().trim_end(), "1. Plan");
    h.editor.dispatch_command(&UNDO_COMMAND, &());
    let text = h.editor.read(|cx| cx.get_text_content(cx.get_root()));
    assert_eq!(text, "1. Plan");
}

#[test]
fn list_item_shortcuts_keep_the_caret_at_the_start_of_the_text_they_re_marked() {
    let h = type_at("- Plan\n", "Plan", "1. ");
    let at = h.editor.read(|cx| {
        let r = cx.range_selection().unwrap();
        (
            cx.get_text_content(cx.point_node(&r.anchor)),
            r.anchor.offset,
        )
    });
    assert_eq!(at, ("Plan".to_string(), 0));
}

#[test]
fn list_item_shortcuts_leave_a_heading_marker_in_a_nested_list_as_typed() {
    let h = type_at("- Outer\n  - Inner\n", "Inner", "# ");
    let text = h.editor.read(|cx| cx.get_text_content(cx.get_root()));
    assert!(text.contains("# Inner"), "{text:?}");
}

#[test]
fn list_item_shortcuts_leave_a_marker_typed_after_the_start_as_typed() {
    let h = editor_md("- Plan\n");
    h.caret("Plan", 2);
    h.type_str("1. ");
    assert_eq!(h.md().trim_end(), "- Pl1. an");
}

#[test]
fn list_item_shortcuts_change_nothing_with_transformers_that_make_no_such_block() {
    let h = type_at_with(
        "- Plan\n",
        "Plan",
        "1. ",
        vec![crate::markdown::lexical_markdown::unordered_list()],
    );
    let text = h.editor.read(|cx| cx.get_text_content(cx.get_root()));
    assert_eq!(text, "1. Plan");
}

#[test]
fn list_item_shortcuts_make_a_task_item_from_a_marker_typed_at_a_paragraphs_start() {
    let h = editor_md("Plan\n");
    h.caret("Plan", 0);
    h.type_str("- [ ] ");
    assert_eq!(h.md().trim_end(), "- [ ] Plan");
}

// ---------------------------------------------------------------------------
// BlockDirectionPlugin

fn directions(h: &H) -> Vec<Option<Direction>> {
    h.editor.read(|cx| {
        cx.get_children(cx.get_root())
            .into_iter()
            .map(|b| {
                if cx.node(b).is_element() {
                    cx.get_direction(b)
                } else {
                    None
                }
            })
            .collect()
    })
}

#[test]
fn block_direction_writes_ltr_rtl_or_auto_onto_each_block() {
    let h = editor_md("Hello\n\nשלום\n\n123\n");
    assert_eq!(
        directions(&h),
        vec![Some(Direction::Ltr), Some(Direction::Rtl), None]
    );
}

#[test]
fn block_direction_leaves_a_table_on_the_document_direction_cells_and_all() {
    let h = editor_md("| שלום | x |\n| --- | --- |\n| a | b |\n");
    let dirs = h.editor.read(|cx| {
        cx.dfs(None, None)
            .into_iter()
            .map(|d| d.node)
            .filter(|k| {
                matches!(
                    cx.node(*k).node_type(),
                    NodeType::Table | NodeType::TableRow | NodeType::TableCell
                )
            })
            .map(|k| cx.get_direction(k))
            .collect::<Vec<_>>()
    });
    assert!(dirs.iter().all(|d| d.is_none()), "{dirs:?}");
}

#[test]
fn block_direction_writes_every_prose_ancestor_inside_the_update_that_changed_the_text() {
    let h = editor_md("> x\n");
    h.caret("x", 1);
    h.editor.update(|cx| {
        let k = cx.range_selection().unwrap().anchor.key;
        cx.set_text_content(k, "שלום");
    });
    assert_eq!(directions(&h), vec![Some(Direction::Rtl)]);
}

#[test]
fn block_direction_writes_rtl_on_a_paragraph_whose_hebrew_text_opens_with_an_emoji() {
    let h = editor_md("😀 שלום\n");
    assert_eq!(directions(&h), vec![Some(Direction::Rtl)]);
}

#[test]
fn block_direction_clears_a_direction_that_arrives_on_a_container() {
    let h = editor_md("- a\n");
    h.editor.update(|cx| {
        let list = cx.get_first_child(cx.get_root()).unwrap();
        cx.element_set_direction(list, Some(Direction::Rtl));
    });
    let dir = h
        .editor
        .read(|cx| cx.get_direction(cx.get_first_child(cx.get_root()).unwrap()));
    assert_eq!(dir, None);
}

// ---------------------------------------------------------------------------
// ImageSourceCaretPlugin (markdownImages.test.tsx's caret cases)

const TITLED: &str = "![Logo](https://example.com/logo.png \"Logo\")";
const EMPTY_ALT: &str = "![](https://example.com/x.png)";

fn type_in_image(h: &H, image: &str, offset: usize, text: &str) {
    let (key, at) = h.find(image);
    h.editor
        .update(move |cx| cx.select(key, Some(at + offset), Some(at + offset)));
    let text = text.to_string();
    h.editor.update(move |cx| {
        cx.dispatch_command(&crate::lexical::SELECTION_CHANGE_COMMAND, &());
        cx.selection_insert_text(&text);
    });
}

#[test]
fn image_caret_moves_a_caret_placed_inside_an_image_to_its_edge() {
    let h = editor_md(&format!("Before {TITLED} after\n"));
    type_in_image(&h, TITLED, TITLED.len() - 3, "!");
    assert_eq!(h.md(), format!("Before {TITLED}! after\n"));
    type_in_image(&h, TITLED, 2, "x");
    assert_eq!(h.md(), format!("Before x{TITLED}! after\n"));
}

#[test]
fn image_caret_moves_a_caret_still_inside_an_image_when_a_key_arrives() {
    let h = editor_md(&format!("Before {EMPTY_ALT} after\n"));
    let (key, at) = h.find(EMPTY_ALT);
    h.editor
        .update(move |cx| cx.select(key, Some(at + 4), Some(at + 4)));
    h.editor
        .dispatch_command(&CONTROLLED_TEXT_INSERTION_COMMAND, &"k".to_string());
    assert_eq!(h.md(), format!("Before k{EMPTY_ALT} after\n"));
}

#[test]
fn image_caret_moves_an_arrowed_caret_on_past_the_image() {
    let h = editor_md(&format!("Before {EMPTY_ALT} after\n"));
    let (key, at) = h.find(EMPTY_ALT);
    // The caret at the image's start; ArrowRight puts it one character in.
    h.editor
        .update(move |cx| cx.select(key, Some(at), Some(at)));
    h.editor
        .dispatch_command(&KEY_DOWN_COMMAND, &KeyEvent::new("ArrowRight"));
    h.editor.update(move |cx| {
        cx.select(key, Some(at + 1), Some(at + 1));
        cx.dispatch_command(&crate::lexical::SELECTION_CHANGE_COMMAND, &());
    });
    let offset = h
        .editor
        .read(|cx| cx.range_selection().unwrap().anchor.offset);
    assert_eq!(
        offset,
        at + EMPTY_ALT.len(),
        "an arrow key moves it past the image"
    );
}

// ---------------------------------------------------------------------------
// The view's document (markdownRefusedLinks, markdownTable)

#[test]
fn a_refused_link_renders_no_anchor() {
    let h = editor_md("Go [here](javascript:alert(1)) now\n");
    let options = crate::editor::ReconcileOptions {
        disabled_links: false,
        code_languages: Rc::from(Vec::new()),
        decorate: None,
    };
    let r = crate::editor::reconcile(&h.editor, &options, &Default::default());
    let crate::surface::Block::Paragraph(p) = &r.document.blocks[0] else {
        panic!("a paragraph");
    };
    assert!(
        p.inlines
            .iter()
            .all(|i| !matches!(i, crate::surface::Inline::Link(_)))
    );
    assert!(
        r.map.entries[0]
            .text
            .contains("[here](javascript:alert(1))")
    );
}

// ---------------------------------------------------------------------------
// Upstream's own plugins under Node (tests/editor_gen): the goldens replayed.

fn bare_editor() -> (Editor, Vec<Unregister>) {
    let editor = Editor::new(EditorConfig {
        nodes: rich_text_default_nodes(),
        headless: false,
        ..EditorConfig::default()
    });
    let regs = vec![
        crate::lexical::rich_text::register_rich_text(&editor),
        crate::lexical::list::register_list(&editor, false),
    ];
    (editor, regs)
}

#[test]
fn code_tab_matches_upstream_on_400_random_blocks() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/code_tab.json")).unwrap();
    let mut checked = 0;
    for case in cases.as_array().unwrap() {
        let text = case["text"].as_str().unwrap().to_string();
        let anchor = case["anchor"].as_u64().unwrap() as usize;
        let focus = case["focus"].as_u64().unwrap() as usize;
        let (editor, mut regs) = bare_editor();
        regs.push(super::code_tab::register_code_tab(&editor));
        let t = text.clone();
        editor.update(move |cx| {
            let code = cx.create_code_node(None);
            let node = cx.create_text_node(&t);
            cx.append(code, &[node]);
            let root = cx.get_root();
            cx.append(root, &[code]);
            cx.select(node, Some(anchor), Some(focus));
        });
        let h = H {
            editor: editor.clone(),
            transformers: Vec::new(),
            regs,
        };
        for (press, result) in case["presses"]
            .as_array()
            .unwrap()
            .iter()
            .zip(case["results"].as_array().unwrap())
        {
            let event = KeyEvent::new("Tab").with_shift(press.as_bool().unwrap());
            editor.dispatch_command(&crate::lexical::KEY_TAB_COMMAND, &event);
            assert_eq!(
                event.default_prevented(),
                result["prevented"].as_bool().unwrap(),
                "{case}"
            );
            let marked = h.code_marked();
            let out = result["text"].as_str().unwrap();
            let (a, f) = (
                result["anchor"].as_u64().unwrap() as usize,
                result["focus"].as_u64().unwrap() as usize,
            );
            let expected = if a == f {
                format!("{}|{}", &out[..a], &out[a..])
            } else {
                let (s, e) = (a.min(f), a.max(f));
                let (open, close) = if a <= f { ('[', ']') } else { (']', '[') };
                format!("{}{open}{}{close}{}", &out[..s], &out[s..e], &out[e..])
            };
            assert_eq!(marked, expected, "{case}");
            checked += 1;
        }
    }
    assert!(checked >= 400);
}

#[test]
fn list_item_shortcuts_match_upstream_on_300_random_lists() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/list_item_shortcuts.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let md = case["md"].as_str().unwrap();
        let target = case["target"].as_str().unwrap().to_string();
        let marker = case["marker"].as_str().unwrap();
        let (editor, mut regs) = bare_editor();
        let json =
            markdown_to_editor_state_json(md, &MarkdownSerializerOptions::default()).unwrap();
        let state = editor.parse_editor_state_str(&json).unwrap();
        editor.set_editor_state(state, Some(crate::lexical::HISTORY_MERGE_TAG));
        regs.push(super::list_item_shortcuts::register_list_item_shortcuts(
            &editor,
            default_transformers(),
        ));
        editor.update(move |cx| {
            let t = cx
                .dfs(None, None)
                .into_iter()
                .map(|d| d.node)
                .find(|k| cx.node(*k).text().is_some_and(|t| t.text == target))
                .expect("the target text");
            cx.select(t, Some(0), Some(0));
        });
        for ch in marker.chars() {
            editor.dispatch_command(&CONTROLLED_TEXT_INSERTION_COMMAND, &ch.to_string());
        }
        let out = crate::markdown::serializers::editor_state_json_to_markdown(
            &editor.get_editor_state().to_json_string(),
            &MarkdownSerializerOptions::default(),
        )
        .unwrap();
        assert_eq!(out, case["result"].as_str().unwrap(), "{case}");
        for f in regs.drain(..) {
            f();
        }
    }
}
