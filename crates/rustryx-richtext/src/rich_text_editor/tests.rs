//! Tests of RichTextEditor, numbered after upstream RichTextEditor.test.tsx's
//! cases (and the internal plugins' own tests).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div, px,
};
use rustryx_primitives::announcer;

use super::*;

pub(crate) struct Host(pub Rc<dyn Fn() -> RichTextEditor>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // A button after the editor, so Tab has somewhere to go.
        div()
            .p(px(20.))
            .w(px(640.))
            .child((self.0)())
            .child(rustryx_components::button::Button::new("after", "after"))
            .child(announcer())
    }
}

pub(crate) fn setup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        rustryx_primitives::editing::init(cx);
        crate::init(cx);
    });
}

/// An editor built by build, with its handle.
pub(crate) fn host(
    cx: &mut TestAppContext,
    build: impl Fn(&RichTextEditorRef) -> RichTextEditor + 'static,
) -> (&mut VisualTestContext, RichTextEditorRef) {
    setup(cx);
    let r = RichTextEditorRef::new();
    let r2 = r.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        let r = r2.clone();
        Host(Rc::new(move || build(&r).handle(&r)))
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (cx, r)
}

pub(crate) fn handle(r: &RichTextEditorRef) -> RichTextEditorHandle {
    r.get().expect("the editor rendered")
}

pub(crate) fn text(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| {
        h.get_editor(cx)
            .read(|cx| cx.get_text_content(cx.get_root()))
    })
}

pub(crate) fn focus(cx: &mut VisualTestContext, r: &RichTextEditorRef) {
    let h = handle(r);
    cx.update(|window, cx| h.focus(window, cx));
    cx.run_until_parked();
}

pub(crate) fn type_text(cx: &mut VisualTestContext, s: &str) {
    cx.simulate_input(s);
    cx.run_until_parked();
}

pub(crate) fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

/// The platform's editing keys, as the editor binds them: Cmd for shortcuts,
/// Option for word moves and Cmd with the arrows for line ends on macOS, Ctrl
/// and Home and End elsewhere. Tests type these rather than Ctrl keys, so they
/// hold on a Mac too (and on any host that reports one).
pub(crate) struct PlatformKeys {
    /// The shortcut modifier ("cmd" or "ctrl").
    pub shortcut: &'static str,
    /// The word-move modifier ("alt" or "ctrl").
    pub word: &'static str,
    /// The line's start.
    pub line_start: &'static str,
    /// The line's end.
    pub line_end: &'static str,
}

impl PlatformKeys {
    /// The shortcut modifier with key ("cmd-b", "ctrl-b").
    pub fn shortcut(&self, key: &str) -> String {
        format!("{}-{key}", self.shortcut)
    }

    /// Shift with the line's start ("cmd-shift-left", "shift-home").
    pub fn select_to_line_start(&self) -> String {
        match self.line_start {
            "cmd-left" => "cmd-shift-left".into(),
            other => format!("shift-{other}"),
        }
    }
}

pub(crate) fn platform_keys(cx: &mut VisualTestContext) -> PlatformKeys {
    let mac = cx.update(|_, cx| cx.platform_info().os == gpui::OperatingSystem::Mac);
    if mac {
        PlatformKeys {
            shortcut: "cmd",
            word: "alt",
            line_start: "cmd-left",
            line_end: "cmd-right",
        }
    } else {
        PlatformKeys {
            shortcut: "ctrl",
            word: "ctrl",
            line_start: "home",
            line_end: "end",
        }
    }
}

/// Reports a Mac, before the editor binds its keys (they follow the
/// platform's conventions), so a test checks the macOS keys on any host.
pub(crate) fn as_a_mac(cx: &mut TestAppContext) {
    cx.set_platform_info(gpui::PlatformInfo {
        os: gpui::OperatingSystem::Mac,
        target: gpui::PlatformTarget::Native,
    });
}

pub(crate) fn markdown(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| h.get_markdown(cx))
}

/// "Hello world" in one paragraph (upstream HELLO_STATE).
pub(crate) const HELLO_STATE: &str = r#"{"root":{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"Hello world","type":"text","version":1}],"direction":null,"format":"","indent":0,"type":"paragraph","version":1,"textFormat":0,"textStyle":""}],"direction":null,"format":"","indent":0,"type":"root","version":1}}"#;

#[gpui::test]
fn renders_the_initial_value_from_default_value(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    assert_eq!(text(cx, &r), "Hello world");
}

#[gpui::test]
fn typing_enter_and_backspace_edit_the_document(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes"));
    focus(cx, &r);
    type_text(cx, "one");
    press(cx, "enter");
    type_text(cx, "two");
    assert_eq!(text(cx, &r), "one\n\ntwo");
    press(cx, "backspace");
    assert_eq!(text(cx, &r), "one\n\ntw");
    press(cx, "left left");
    type_text(cx, "X");
    assert_eq!(text(cx, &r), "one\n\nXtw");
}

#[gpui::test]
fn fires_on_change_when_content_changes(cx: &mut TestAppContext) {
    let seen: Rc<RefCell<Vec<String>>> = Rc::default();
    let s = seen.clone();
    let (cx, r) = host(cx, move |_| {
        let s = s.clone();
        RichTextEditor::new("e", "Notes").on_change(move |state, _, _, _| {
            s.borrow_mut().push(state.text_content());
        })
    });
    assert!(
        seen.borrow().is_empty(),
        "the initial state is not a change"
    );
    focus(cx, &r);
    assert!(
        seen.borrow().is_empty(),
        "a selection change is not a change"
    );
    type_text(cx, "a");
    assert_eq!(seen.borrow().last().map(String::as_str), Some("a"));
}

#[gpui::test]
fn applies_the_default_transformers_to_convert_markdown_to_a_heading(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes"));
    focus(cx, &r);
    for ch in ["#", " ", "T", "i", "t", "l", "e"] {
        type_text(cx, ch);
    }
    assert_eq!(markdown(cx, &r), "# Title");
}

#[gpui::test]
fn leaves_markdown_untransformed_when_given_an_empty_transformers_array(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").transformers(Vec::new())
    });
    focus(cx, &r);
    for ch in ["#", " ", "T"] {
        type_text(cx, ch);
    }
    let h = handle(&r);
    let ty = cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let first = cx.get_first_child(cx.get_root()).unwrap();
            cx.node(first).node_type()
        })
    });
    assert_eq!(ty, crate::lexical::NodeType::Paragraph);
    assert_eq!(text(cx, &r), "# T");
}

fn format_shortcut_bolds_the_selection(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let keys = platform_keys(cx);
    focus(cx, &r);
    press(cx, "shift-left shift-left shift-left shift-left shift-left");
    press(cx, &keys.shortcut("b"));
    assert_eq!(markdown(cx, &r), "Hello **world**");
}

#[gpui::test]
fn the_format_shortcut_bolds_the_selection(cx: &mut TestAppContext) {
    format_shortcut_bolds_the_selection(cx);
}

#[gpui::test]
fn the_format_shortcut_bolds_the_selection_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    format_shortcut_bolds_the_selection(cx);
}

#[gpui::test]
fn ref_get_html_serializes_content(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let h = handle(&r);
    let html = cx.update(|_, cx| h.get_html(cx));
    assert!(html.contains("Hello world"), "{html}");
}

#[gpui::test]
fn ref_clear_resets_to_one_empty_paragraph(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let h = handle(&r);
    cx.update(|window, cx| h.clear(window, cx));
    cx.run_until_parked();
    let json = cx.update(|_, cx| h.get_editor_state(cx).to_json_string());
    assert_eq!(text(cx, &r), "");
    assert!(json.contains(r#""type":"paragraph""#), "{json}");
}

#[gpui::test]
fn ref_clear_and_focus_are_no_ops_when_read_only(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes")
            .default_value(HELLO_STATE)
            .read_only(true)
    });
    let h = handle(&r);
    cx.update(|window, cx| {
        h.clear(window, cx);
        h.focus(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "Hello world");
    let focused = cx.update(|window, cx| h.state().read(cx).focus_handle(cx).is_focused(window));
    assert!(!focused);
}

// ---------------------------------------------------------------------------
// Editable state, read-only and disabled

fn editable(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> bool {
    let h = handle(r);
    cx.update(|_, cx| h.get_editor(cx).is_editable())
}

fn surface_focused(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> bool {
    let h = handle(r);
    cx.update(|window, cx| h.state().read(cx).focus_handle(cx).is_focused(window))
}

#[gpui::test]
fn is_not_editable_when_read_only_or_disabled(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes").read_only(true));
    assert!(!editable(cx, &r));
    let mut app = gpui::TestAppContext::single();
    let (cx2, r2) = host(&mut app, |_| {
        RichTextEditor::new("e", "Notes").disabled(true)
    });
    assert!(!editable(cx2, &r2));
}

#[gpui::test]
fn keeps_a_read_only_editor_reachable_by_tab(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes")
            .read_only(true)
            .default_value(HELLO_STATE)
    });
    press(cx, "tab");
    assert!(surface_focused(cx, &r), "a read-only editor is a tab stop");
    // Tab leaves it at once: no Escape step without indentation.
    press(cx, "tab");
    assert!(!surface_focused(cx, &r));
}

#[gpui::test]
fn skips_a_disabled_editor_entirely(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes").disabled(true));
    press(cx, "tab");
    assert!(!surface_focused(cx, &r));
}

#[gpui::test]
fn keeps_a_link_in_a_disabled_editor_inert(cx: &mut TestAppContext) {
    const LINKED: &str = r#"{"root":{"children":[{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"site","type":"text","version":1}],"direction":null,"format":"","indent":0,"type":"link","version":1,"rel":null,"target":null,"title":null,"url":"https://example.com"}],"direction":null,"format":"","indent":0,"type":"paragraph","version":1,"textFormat":0,"textStyle":""}],"direction":null,"format":"","indent":0,"type":"root","version":1}}"#;
    let disabled = Rc::new(std::cell::Cell::new(true));
    let d = disabled.clone();
    let (cx, r) = host(cx, move |_| {
        RichTextEditor::new("e", "Notes")
            .default_value(LINKED)
            .disabled(d.get())
    });
    let link_disabled = |cx: &mut VisualTestContext| {
        let h = handle(&r);
        cx.update(|_, cx| {
            h.state().update(cx, |s, _| {
                let doc = s.reconciled().document;
                match &doc.blocks[0] {
                    crate::surface::Block::Paragraph(p) => match &p.inlines[0] {
                        crate::surface::Inline::Link(l) => l.disabled,
                        _ => panic!("a link"),
                    },
                    _ => panic!("a paragraph"),
                }
            })
        })
    };
    assert!(
        link_disabled(cx),
        "a disabled editor's link takes no tab stop and never navigates"
    );
    disabled.set(false);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(!link_disabled(cx), "an enabled editor gives the link back");
}

#[gpui::test]
fn editable_state_follows_prop_changes_after_mount(cx: &mut TestAppContext) {
    let read_only = Rc::new(std::cell::Cell::new(true));
    let ro = read_only.clone();
    let (cx, r) = host(cx, move |_| {
        RichTextEditor::new("e", "Notes").read_only(ro.get())
    });
    assert!(!editable(cx, &r));
    read_only.set(false);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        editable(cx, &r),
        "becomes editable when isReadOnly turns off"
    );
}

/// A plugin that disables editing as it registers.
struct DisableOnMount;

impl RichTextPlugin for DisableOnMount {
    fn key(&self) -> SharedString {
        "disable".into()
    }
    fn register(&self, _: &RichTextEditorHandle) -> crate::lexical::Unregister {
        Box::new(|| {})
    }
}

#[gpui::test]
fn keeps_a_plugin_that_disables_editing_during_mount_in_charge(cx: &mut TestAppContext) {
    struct Disabler;
    impl RichTextPlugin for Disabler {
        fn key(&self) -> SharedString {
            "disabler".into()
        }
        fn register(&self, _: &RichTextEditorHandle) -> crate::lexical::Unregister {
            Box::new(|| {})
        }
    }
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes")
            .plugin(Disabler)
            .plugin(DisableOnMount)
    });
    let h = handle(&r);
    cx.update(|_, cx| h.get_editor(cx).set_editable(false));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(
        !editable(cx, &r),
        "a render with unchanged props never re-asserts editability"
    );
}

// ---------------------------------------------------------------------------
// Tab keyboard trap escape (WCAG 2.1.2)

const LIST_STATE_MD: &str = "- one\n- two\n";

fn list_editor(cx: &mut TestAppContext) -> (&mut VisualTestContext, RichTextEditorRef) {
    let json = crate::markdown::serializers::markdown_to_editor_state_json(
        LIST_STATE_MD,
        &crate::markdown::serializers::MarkdownSerializerOptions::default(),
    )
    .unwrap();
    host(cx, move |_| {
        RichTextEditor::new("e", "Notes").default_value(json.clone())
    })
}

#[gpui::test]
fn indents_the_list_item_on_tab_and_keeps_focus_in_the_editor(cx: &mut TestAppContext) {
    let (cx, r) = list_editor(cx);
    focus(cx, &r);
    press(cx, "home");
    press(cx, "tab");
    assert!(surface_focused(cx, &r));
    assert_eq!(markdown(cx, &r).trim_end(), "- one\n  - two");
}

#[gpui::test]
fn moves_focus_out_without_indenting_on_tab_after_escape(cx: &mut TestAppContext) {
    let (cx, r) = list_editor(cx);
    focus(cx, &r);
    press(cx, "home");
    press(cx, "escape");
    press(cx, "tab");
    assert!(!surface_focused(cx, &r), "focus leaves the editor");
    assert_eq!(markdown(cx, &r).trim_end(), "- one\n- two");
}

#[gpui::test]
fn re_arms_indentation_when_another_key_is_pressed_after_escape(cx: &mut TestAppContext) {
    let (cx, r) = list_editor(cx);
    focus(cx, &r);
    press(cx, "escape");
    press(cx, "left");
    press(cx, "end");
    press(cx, "tab");
    assert!(surface_focused(cx, &r));
}

// ---------------------------------------------------------------------------
// The caret, the pointer and the clipboard

fn arrow_keys_and_line_ends_move_the_caret(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let keys = platform_keys(cx);
    focus(cx, &r);
    press(cx, keys.line_start);
    type_text(cx, "a");
    press(cx, keys.line_end);
    type_text(cx, "z");
    press(cx, &format!("{}-left", keys.word));
    type_text(cx, "^");
    assert_eq!(text(cx, &r), "aHello ^worldz");
}

#[gpui::test]
fn arrow_keys_home_and_end_move_the_caret(cx: &mut TestAppContext) {
    arrow_keys_and_line_ends_move_the_caret(cx);
}

#[gpui::test]
fn arrow_keys_home_and_end_move_the_caret_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    arrow_keys_and_line_ends_move_the_caret(cx);
}

#[gpui::test]
fn up_and_down_move_between_paragraphs(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes"));
    focus(cx, &r);
    type_text(cx, "first");
    press(cx, "enter");
    type_text(cx, "second");
    press(cx, "up");
    type_text(cx, "!");
    let t = text(cx, &r);
    assert!(
        t.starts_with("first") && t.contains('!') && t.ends_with("second"),
        "{t:?}"
    );
    assert!(!t.ends_with("second!"), "the caret went up a line: {t:?}");
}

#[gpui::test]
fn a_click_places_the_caret_and_a_double_click_selects_a_word(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let bounds = cx.debug_bounds("e-surface").expect("the surface is drawn");
    // Far right of the first line: the paragraph's end.
    let at = gpui::point(bounds.right() - gpui::px(4.), bounds.top() + gpui::px(8.));
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    type_text(cx, "!");
    assert_eq!(text(cx, &r), "Hello world!");
    // The left edge: the start.
    let start = gpui::point(bounds.left() + gpui::px(1.), bounds.top() + gpui::px(8.));
    cx.simulate_click(start, gpui::Modifiers::none());
    cx.run_until_parked();
    type_text(cx, "¡");
    assert_eq!(text(cx, &r), "¡Hello world!");
}

fn copy_and_paste_carry_the_lexical_json(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let keys = platform_keys(cx);
    focus(cx, &r);
    press(cx, "shift-left shift-left shift-left shift-left shift-left");
    press(cx, &keys.shortcut("b"));
    press(cx, &keys.select_to_line_start());
    press(cx, &keys.shortcut("c"));
    let item = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
    assert_eq!(item.text().as_deref(), Some("Hello world"));
    let data = crate::editor::read_clipboard(&item);
    assert!(
        !data.get_data(crate::editor::LEXICAL_MIME).is_empty(),
        "the editor's own JSON rides along"
    );
    press(cx, keys.line_end);
    press(cx, "enter");
    press(cx, &keys.shortcut("v"));
    assert_eq!(
        markdown(cx, &r).trim_end(),
        "Hello **world**\n\nHello **world**"
    );
}

#[gpui::test]
fn copy_and_paste_carry_the_lexical_json_between_editors(cx: &mut TestAppContext) {
    copy_and_paste_carry_the_lexical_json(cx);
}

#[gpui::test]
fn copy_and_paste_carry_the_lexical_json_between_editors_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    copy_and_paste_carry_the_lexical_json(cx);
}

fn cut_removes_the_selected_text(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let keys = platform_keys(cx);
    focus(cx, &r);
    press(cx, &keys.select_to_line_start());
    press(cx, &keys.shortcut("x"));
    assert_eq!(text(cx, &r), "");
    let item = cx.update(|_, cx| cx.read_from_clipboard()).expect("cut");
    assert_eq!(item.text().as_deref(), Some("Hello world"));
}

#[gpui::test]
fn cut_removes_the_selection(cx: &mut TestAppContext) {
    cut_removes_the_selected_text(cx);
}

#[gpui::test]
fn cut_removes_the_selection_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    cut_removes_the_selected_text(cx);
}

#[gpui::test]
fn ime_composition_writes_marked_text_and_commits_it(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes"));
    focus(cx, &r);
    let h = handle(&r);
    let state = h.state().clone();
    cx.update(|window, cx| {
        state.update(cx, |s, cx| {
            gpui::EntityInputHandler::replace_and_mark_text_in_range(
                s, None, "n", None, window, cx,
            );
            gpui::EntityInputHandler::replace_and_mark_text_in_range(
                s, None, "ni", None, window, cx,
            );
        })
    });
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "ni");
    let marked = cx.update(|window, cx| {
        state.update(cx, |s, cx| {
            gpui::EntityInputHandler::marked_text_range(s, window, cx)
        })
    });
    assert_eq!(marked, Some(0..2));
    cx.update(|window, cx| {
        state.update(cx, |s, cx| {
            gpui::EntityInputHandler::replace_text_in_range(s, None, "に", window, cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(text(cx, &r), "に");
    let composing = cx.update(|_, cx| h.get_editor(cx).is_composing());
    assert!(!composing);
}

// ---------------------------------------------------------------------------
// The counter (maxLength)

#[gpui::test]
fn renders_a_character_counter_and_announces_past_the_threshold(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes")
            .default_value(HELLO_STATE)
            .max_length(12)
    });
    let count = |cx: &mut VisualTestContext| {
        let h = handle(&r);
        cx.update(|_, cx| {
            crate::rich_text_editor::plugins::char_count::content_length(&h.get_editor(cx))
        })
    };
    assert_eq!(count(cx), 11);
    focus(cx, &r);
    type_text(cx, "ab");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let polite = cx.update(|window, cx| {
        rustryx_primitives::announce::announcement(
            rustryx_primitives::Politeness::Polite,
            window,
            cx,
        )
    });
    assert_eq!(polite, "1 character over the limit");
}

fn mod_enter_checks_the_task(cx: &mut TestAppContext) {
    let json = crate::markdown::serializers::markdown_to_editor_state_json(
        "- [ ] Open task\n",
        &crate::markdown::serializers::MarkdownSerializerOptions::default(),
    )
    .unwrap();
    let (cx, r) = host(cx, move |_| {
        RichTextEditor::new("e", "Notes").default_value(json.clone())
    });
    let keys = platform_keys(cx);
    focus(cx, &r);
    press(cx, &keys.shortcut("enter"));
    assert_eq!(markdown(cx, &r).trim_end(), "- [x] Open task");
}

#[gpui::test]
fn mod_enter_checks_the_task_holding_the_caret(cx: &mut TestAppContext) {
    mod_enter_checks_the_task(cx);
}

#[gpui::test]
fn mod_enter_checks_the_task_holding_the_caret_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    mod_enter_checks_the_task(cx);
}

#[gpui::test]
fn the_macos_bindings_use_cmd(cx: &mut TestAppContext) {
    as_a_mac(cx);
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    focus(cx, &r);
    press(cx, "cmd-left");
    type_text(cx, "a");
    press(cx, "alt-shift-right");
    press(cx, "cmd-b");
    assert_eq!(markdown(cx, &r).trim_end(), "a**Hello** world");
}

/// A plugin that draws an overlay and registers a command.
struct Counter(Rc<std::cell::Cell<u32>>);

impl RichTextPlugin for Counter {
    fn key(&self) -> SharedString {
        "counter".into()
    }
    fn register(&self, handle: &RichTextEditorHandle) -> crate::lexical::Unregister {
        let seen = self.0.clone();
        let editor = handle.shared_editor();
        editor.register_update_listener(move |_| seen.set(seen.get() + 1))
    }
    fn render(
        &self,
        _: &RichTextEditorHandle,
        _: &mut Window,
        _: &mut gpui::App,
    ) -> Option<gpui::AnyElement> {
        Some(
            div()
                .debug_selector(|| "plugin-overlay".into())
                .w(px(4.))
                .h(px(4.))
                .into_any_element(),
        )
    }
}

#[gpui::test]
fn renders_custom_plugins_passed_via_the_plugins_prop(cx: &mut TestAppContext) {
    let seen = Rc::new(std::cell::Cell::new(0));
    let s = seen.clone();
    let (cx, r) = host(cx, move |_| {
        RichTextEditor::new("e", "Notes").plugin(Counter(s.clone()))
    });
    assert!(
        cx.debug_bounds("plugin-overlay").is_some(),
        "the plugin draws over the document"
    );
    focus(cx, &r);
    type_text(cx, "a");
    assert!(seen.get() > 0, "the plugin's listener hears the editor");
}

#[gpui::test]
fn ref_get_markdown_honors_a_custom_transformers_prop(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes")
            .transformers(vec![crate::markdown::lexical_markdown::heading()])
    });
    focus(cx, &r);
    for ch in ["#", " ", "T"] {
        type_text(cx, ch);
    }
    assert_eq!(markdown(cx, &r).trim_end(), "# T");
}

// ---------------------------------------------------------------------------
// Indent and alignment (Lexical's setElementIndent and setElementFormat)

fn first_block_geometry(
    cx: &mut VisualTestContext,
    r: &RichTextEditorRef,
) -> (
    gpui::Bounds<gpui::Pixels>,
    crate::surface::ParagraphGeometry,
) {
    let h = handle(r);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let key = h
            .get_editor(cx)
            .read(|cx| cx.get_first_child(cx.get_root()).unwrap());
        let geo = h
            .state()
            .read(cx)
            .registry()
            .get(crate::editor::node_id(key))
            .expect("the paragraph is drawn");
        (geo.bounds, geo)
    })
}

#[gpui::test]
fn draws_a_blocks_indent_and_alignment_as_lexicals_reconciler_does(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    let surface = cx.debug_bounds("e-surface").unwrap();
    let (before, _) = first_block_geometry(cx, &r);
    focus(cx, &r);
    press(cx, "home");
    press(cx, "tab");
    let h = handle(&r);
    let indent = cx.update(|_, cx| {
        h.get_editor(cx)
            .read(|cx| cx.get_indent(cx.get_first_child(cx.get_root()).unwrap()))
    });
    assert_eq!(indent, 1, "Tab at a paragraph's start indents it");
    let (after, _) = first_block_geometry(cx, &r);
    assert_eq!(
        after.left() - before.left(),
        gpui::px(crate::surface::INDENT_UNIT),
        "one level of padding-inline-start"
    );
    assert!(after.left() >= surface.left());
    // FORMAT_ELEMENT_COMMAND: centered lines.
    cx.update(|window, cx| {
        h.dispatch(
            &crate::lexical::FORMAT_ELEMENT_COMMAND,
            &crate::lexical::ElementFormat::Center,
            window,
            cx,
        )
    });
    let (bounds, geo) = first_block_geometry(cx, &r);
    let line = geo.layout.lines()[0].width;
    let offset = geo.layout.lines()[0].left;
    assert!(
        (offset - (bounds.size.width - line) / 2.).abs() < gpui::px(1.),
        "centered: {offset:?} in {:?} for {line:?}",
        bounds.size.width
    );
    cx.update(|window, cx| {
        h.dispatch(
            &crate::lexical::FORMAT_ELEMENT_COMMAND,
            &crate::lexical::ElementFormat::Right,
            window,
            cx,
        )
    });
    let (bounds, geo) = first_block_geometry(cx, &r);
    assert!(
        (geo.layout.lines()[0].left + geo.layout.lines()[0].width - bounds.size.width).abs()
            < gpui::px(1.),
        "right-aligned"
    );
}

#[gpui::test]
fn a_cell_selection_rings_the_whole_cell_box(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes"));
    focus(cx, &r);
    let h = handle(&r);
    let slot = Rc::new(std::cell::Cell::new((
        crate::lexical::NodeKey::ROOT,
        crate::lexical::NodeKey::ROOT,
    )));
    let s = slot.clone();
    {
        cx.update(|window, cx| {
            h.update(
                move |cx| {
                    let root = cx.get_root();
                    cx.clear(root);
                    let table = cx.create_table_node();
                    let row = cx.create_table_row_node(None);
                    let mut cells = Vec::new();
                    for lines in [1, 3] {
                        let cell = cx.create_table_cell_node(0, 1, None);
                        let p = cx.create_paragraph_node();
                        for i in 0..lines {
                            if i > 0 {
                                let br = cx.create_line_break_node();
                                cx.append(p, &[br]);
                            }
                            let t = cx.create_text_node("x");
                            cx.append(p, &[t]);
                        }
                        cx.append(cell, &[p]);
                        cells.push(cell);
                    }
                    cx.append(row, &cells);
                    cx.append(table, &[row]);
                    let after = cx.create_paragraph_node();
                    cx.append(root, &[table, after]);
                    let mut ts = crate::lexical::TableSelection::new();
                    ts.set(table, cells[0], cells[1]);
                    cx.set_selection(Some(crate::lexical::Selection::Table(ts)));
                    s.set((cells[0], cells[1]));
                },
                window,
                cx,
            )
        });
    }
    let (short, tall) = slot.get();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (a, b) = cx.update(|_, cx| {
        let reg = h.state().read(cx).registry().clone();
        (
            reg.block_bounds(crate::editor::node_id(short)),
            reg.block_bounds(crate::editor::node_id(tall)),
        )
    });
    let (a, b) = (a.expect("the cell's box"), b.expect("the cell's box"));
    assert_eq!(a.size.height, b.size.height, "both cells span the row");
    assert_eq!(a.top(), b.top());
    assert!(a.right() <= b.left() + gpui::px(1.), "side by side");
}

// ---------------------------------------------------------------------------
// History's merge window (HistoryPlugin's 1000 ms delay, on the executor's
// clock)

fn history_merges_by_time(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| RichTextEditor::new("e", "Notes"));
    let keys = platform_keys(cx);
    focus(cx, &r);
    type_text(cx, "a");
    type_text(cx, "b");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(900));
    type_text(cx, "c");
    // Past the delay since the last change: a new undo step.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1001));
    type_text(cx, "d");
    type_text(cx, "e");
    assert_eq!(text(cx, &r), "abcde");
    press(cx, &keys.shortcut("z"));
    assert_eq!(
        text(cx, &r),
        "abc",
        "the typing after the pause is one step"
    );
    press(cx, &keys.shortcut("z"));
    assert_eq!(text(cx, &r), "", "the typing inside the window is one step");
    press(cx, &format!("{}-shift-z", keys.shortcut));
    assert_eq!(text(cx, &r), "abc");
}

#[gpui::test]
fn typing_inside_the_merge_window_undoes_as_one_step_and_a_pause_starts_another(
    cx: &mut TestAppContext,
) {
    history_merges_by_time(cx);
}

#[gpui::test]
fn the_merge_window_holds_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    history_merges_by_time(cx);
}

// ---------------------------------------------------------------------------
// PageUp and PageDown, drag granularity, wide tables, mixed task lists and
// counter columns

fn md_editor<'a>(
    cx: &'a mut TestAppContext,
    md: &str,
) -> (&'a mut VisualTestContext, RichTextEditorRef) {
    let json = crate::markdown::serializers::markdown_to_editor_state_json(
        md,
        &crate::markdown::serializers::MarkdownSerializerOptions::default(),
    )
    .unwrap();
    host(cx, move |_| {
        RichTextEditor::new("e", "Notes").default_value(json.clone())
    })
}

fn caret_paragraph(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| match cx.get_selection() {
            Some(crate::lexical::Selection::Range(s)) => {
                let block = cx.get_top_level_element_or_throw(s.focus.key);
                cx.get_text_content(block)
            }
            _ => String::new(),
        })
    })
}

fn pages(cx: &mut TestAppContext) {
    let md: String = (0..120).map(|i| format!("Line {i}\n\n")).collect();
    let (cx, r) = md_editor(cx, &md);
    let keys = platform_keys(cx);
    let page = if keys.shortcut == "cmd" { "alt-" } else { "" };
    focus(cx, &r);
    press(cx, &keys.shortcut("home").replace("cmd-home", "cmd-up"));
    assert_eq!(caret_paragraph(cx, &r), "Line 0");
    press(cx, &format!("{page}pagedown"));
    let after_one: usize = caret_paragraph(cx, &r)["Line ".len()..].parse().unwrap();
    assert!(after_one >= 5, "a page down: {after_one}");
    press(cx, &format!("{page}pagedown"));
    let after_two: usize = caret_paragraph(cx, &r)["Line ".len()..].parse().unwrap();
    assert!(
        after_two >= after_one * 2 - 1 && after_two <= after_one * 2 + 1,
        "the same step again: {after_one} then {after_two}"
    );
    press(cx, &format!("{page}shift-pageup"));
    let selected = {
        let h = handle(&r);
        cx.update(|_, cx| h.get_editor(cx).read(|cx| cx.selection_get_text_content()))
    };
    assert!(
        selected.starts_with(&format!("Line {after_one}"))
            || selected.contains(&format!("Line {}", after_one + 1)),
        "Shift extends back a page: {selected:?}"
    );
    press(cx, &format!("{page}pageup"));
    press(cx, &format!("{page}pageup"));
    press(cx, &format!("{page}pageup"));
    assert_eq!(
        caret_paragraph(cx, &r),
        "Line 0",
        "it stops on the first line"
    );
}

#[gpui::test]
fn page_up_and_page_down_move_the_caret_by_a_page(cx: &mut TestAppContext) {
    pages(cx);
}

#[gpui::test]
fn option_page_up_and_page_down_move_the_caret_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    pages(cx);
}

fn mouse(
    cx: &mut VisualTestContext,
    from: gpui::Point<gpui::Pixels>,
    to: gpui::Point<gpui::Pixels>,
    clicks: usize,
) {
    for n in 1..clicks {
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: from,
            modifiers: gpui::Modifiers::none(),
            click_count: n,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button: gpui::MouseButton::Left,
            position: from,
            modifiers: gpui::Modifiers::none(),
            click_count: n,
        });
    }
    cx.simulate_event(gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: from,
        modifiers: gpui::Modifiers::none(),
        click_count: clicks,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseMoveEvent {
        position: to,
        pressed_button: Some(gpui::MouseButton::Left),
        modifiers: gpui::Modifiers::none(),
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: gpui::MouseButton::Left,
        position: to,
        modifiers: gpui::Modifiers::none(),
        click_count: clicks,
    });
    cx.run_until_parked();
}

fn point_at(
    cx: &mut VisualTestContext,
    r: &RichTextEditorRef,
    block: usize,
    offset: usize,
) -> gpui::Point<gpui::Pixels> {
    let h = handle(r);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let key = h
            .get_editor(cx)
            .read(|cx| cx.get_children(cx.get_root())[block]);
        let geo = h
            .state()
            .read(cx)
            .registry()
            .get(crate::editor::node_id(key))
            .unwrap();
        geo.caret_bounds(offset, crate::surface::Affinity::Downstream)
            .center()
    })
}

fn selected_text_of(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| h.get_editor(cx).read(|cx| cx.selection_get_text_content()))
}

#[gpui::test]
fn a_drag_after_a_double_click_extends_by_words(cx: &mut TestAppContext) {
    let (cx, r) = md_editor(cx, "alpha beta gamma delta\n");
    focus(cx, &r);
    let from = point_at(cx, &r, 0, "alpha be".len());
    let to = point_at(cx, &r, 0, "alpha beta ga".len());
    mouse(cx, from, to, 2);
    assert_eq!(selected_text_of(cx, &r), "beta gamma");
    // Backward: the pressed word's end anchors it.
    let to = point_at(cx, &r, 0, "al".len());
    mouse(cx, from, to, 2);
    assert_eq!(selected_text_of(cx, &r), "alpha beta");
}

#[gpui::test]
fn a_drag_after_a_triple_click_extends_by_paragraphs(cx: &mut TestAppContext) {
    let (cx, r) = md_editor(cx, "one two\n\nthree four\n\nfive\n");
    focus(cx, &r);
    let from = point_at(cx, &r, 0, 2);
    let to = point_at(cx, &r, 1, 2);
    mouse(cx, from, to, 3);
    let selected = selected_text_of(cx, &r);
    assert!(
        selected.starts_with("one two") && selected.ends_with("three four"),
        "{selected:?}"
    );
}

const WIDE_TABLE: &str = "| a | b |\n| --- | --- |\n| Supercalifragilisticexpialidocious-and-then-some-more-words-without-spaces-so-it-cannot-wrap-at-all-anywhere | x |\n";

#[gpui::test]
fn the_caret_scrolls_a_wide_table_sideways(cx: &mut TestAppContext) {
    let (cx, r) = md_editor(cx, WIDE_TABLE);
    focus(cx, &r);
    let h = handle(&r);
    // Wide columns, the caret at the end of the long cell.
    cx.update(|window, cx| {
        h.update(
            |cx| {
                let table = cx
                    .dfs(None, None)
                    .into_iter()
                    .map(|d| d.node)
                    .find(|k| cx.node(*k).node_type() == crate::lexical::NodeType::Table)
                    .unwrap();
                cx.table_set_col_widths(table, Some(vec![1200., 300.]));
                let t = cx
                    .dfs(None, None)
                    .into_iter()
                    .map(|d| d.node)
                    .find(|k| {
                        cx.node(*k)
                            .text()
                            .is_some_and(|t| t.text.starts_with("Super"))
                    })
                    .unwrap();
                let len = cx.get_text_content(t).len();
                cx.select(t, Some(len), Some(len));
            },
            window,
            cx,
        )
    });
    type_text(cx, "!");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let offset = cx.update(|_, cx| {
        let table = h.get_editor(cx).read(|cx| {
            cx.dfs(None, None)
                .into_iter()
                .map(|d| d.node)
                .find(|k| cx.node(*k).node_type() == crate::lexical::NodeType::Table)
                .unwrap()
        });
        h.state()
            .read(cx)
            .registry()
            .table_scroll(crate::editor::node_id(table))
            .expect("the table's scroll region")
    });
    let (max, offset) = (offset.max_offset(), offset.offset());
    assert!(
        max.x > gpui::px(0.),
        "the table is wider than its region: {max:?}"
    );
    assert!(offset.x < gpui::px(0.), "scrolled to the caret: {offset:?}");
}

struct TabHost {
    after: gpui::FocusHandle,
    r: RichTextEditorRef,
    json: String,
}

impl Render for TabHost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .p(px(20.))
            .w(px(400.))
            .child(
                RichTextEditor::new("e", "Notes")
                    .default_value(self.json.clone())
                    .handle(&self.r),
            )
            .child(div().track_focus(&self.after).w(px(10.)).h(px(10.)))
    }
}

#[gpui::test]
fn a_wide_tables_scroll_region_takes_no_tab_stop_in_the_editor(cx: &mut TestAppContext) {
    setup(cx);
    let json = crate::markdown::serializers::markdown_to_editor_state_json(
        WIDE_TABLE,
        &crate::markdown::serializers::MarkdownSerializerOptions::default(),
    )
    .unwrap();
    let r = RichTextEditorRef::new();
    let r2 = r.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| TabHost {
        after: cx.focus_handle().tab_stop(true),
        r: r2,
        json,
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    focus(cx, &r);
    press(cx, "escape");
    press(cx, "tab");
    let after = cx.update(|_, cx| view.read(cx).after.clone());
    assert!(
        cx.update(|window, _| after.is_focused(window)),
        "Tab goes from the editor to what follows it"
    );
}

#[gpui::test]
fn a_task_item_among_plain_items_toggles(cx: &mut TestAppContext) {
    let (cx, r) = md_editor(cx, "- [ ] task\n- plain\n");
    let h = handle(&r);
    let item = cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let list = cx.get_first_child(cx.get_root()).unwrap();
            cx.get_first_child(list).unwrap()
        })
    });
    let selector = format!(
        "{}-task-box",
        gpui::ElementId::NamedInteger(
            "e-surface-document-item".into(),
            crate::editor::node_id(item).0
        )
    );
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let b = cx
        .debug_bounds(Box::leak(selector.clone().into_boxed_str()))
        .unwrap_or_else(|| panic!("{selector}"));
    cx.simulate_click(b.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(markdown(cx, &r).trim_end(), "- [x] task\n- plain");
}

fn cell_width(cx: &mut VisualTestContext, r: &RichTextEditorRef, column: usize) -> gpui::Pixels {
    let h = handle(r);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let cell = h.get_editor(cx).read(|cx| {
            let cells: Vec<_> = cx
                .dfs(None, None)
                .into_iter()
                .map(|d| d.node)
                .filter(|k| cx.node(*k).node_type() == crate::lexical::NodeType::TableCell)
                .collect();
            cells[column]
        });
        h.state()
            .read(cx)
            .registry()
            .block_bounds(crate::editor::node_id(cell))
            .unwrap()
            .size
            .width
    })
}

#[gpui::test]
fn a_set_column_among_unset_ones_gets_its_width(cx: &mut TestAppContext) {
    let (cx, r) = md_editor(cx, "| a | b | c |\n| --- | --- | --- |\n| 1 | 2 | 3 |\n");
    let h = handle(&r);
    cx.update(|window, cx| {
        h.update(
            |cx| {
                let table = cx
                    .dfs(None, None)
                    .into_iter()
                    .map(|d| d.node)
                    .find(|k| cx.node(*k).node_type() == crate::lexical::NodeType::Table)
                    .unwrap();
                cx.table_set_col_widths(table, Some(vec![200.]));
            },
            window,
            cx,
        )
    });
    let pad = cx.update(|window, cx| {
        rustryx_theme::current(window, cx)
            .tokens()
            .spacing
            .s2
            .to_pixels(window.rem_size())
    });
    // The cell's box inside its track (the grid's divider takes a pixel).
    let first = cell_width(cx, &r, 0);
    assert!(
        (first - (gpui::px(200.) + pad * 2.)).abs() <= gpui::px(1.5),
        "the set column's width: {first:?}"
    );
    assert!(cell_width(cx, &r, 1) > gpui::px(0.));
}

fn first_text_left(cx: &mut VisualTestContext, r: &RichTextEditorRef, item: usize) -> gpui::Pixels {
    let h = handle(r);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let entry = h.get_editor(cx).read(|cx| {
            let list = cx.get_first_child(cx.get_root()).unwrap();
            cx.get_children(list)[item]
        });
        let map = h.state().update(cx, |s, _| s.reconciled().map);
        let id = map.entries.iter().find(|e| e.element == entry).unwrap().id;
        h.state().read(cx).registry().get(id).unwrap().bounds.left()
    })
}

#[gpui::test]
fn fr11_an_item_reading_against_its_list_has_a_counter_column_of_its_own(cx: &mut TestAppContext) {
    // A hundred items: "100." is wider than the 16 px marker space.
    let all: String = (1..=100).map(|i| format!("{i}. item {i}\n")).collect();
    let (cx_all, r_all) = md_editor(cx, &all);
    let wide = first_text_left(cx_all, &r_all, 0);
    let mut app = TestAppContext::single();
    let mixed: String = (1..=100)
        .map(|i| {
            if i == 100 {
                format!("{i}. \u{5e9}\u{5dc}\u{5d5}\u{5dd}\n")
            } else {
                format!("{i}. item {i}\n")
            }
        })
        .collect();
    let (cx_mixed, r_mixed) = md_editor(&mut app, &mixed);
    let narrow = first_text_left(cx_mixed, &r_mixed, 0);
    assert!(
        narrow < wide,
        "the items that read with the list measure their column from their own counters: {narrow:?} vs {wide:?}"
    );
}

// Upstream's aria-labelledby (the field's label) and aria-describedby (its description,
// status message and counter, in order), as node relations (fork patches R15, R29, R31).
#[gpui::test]
fn the_editor_is_labelled_and_described_by_its_field(cx: &mut TestAppContext) {
    use gpui::accesskit::Role as A11yRole;
    let (cx, _) = host(cx, |_| {
        RichTextEditor::new("e", "Notes")
            .description("Shown under the label")
            .status(rustryx_components::field::InputStatus::error("Too long"))
            .placeholder("Write something")
            .max_length(200)
            .tab_escape_hint("Press Escape, then Tab, to leave")
    });
    cx.activate_accessibility();
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let tree = cx
        .accessibility_tree()
        .expect("a screen reader is attached");
    let label_of = |id: gpui::accesskit::NodeId| {
        tree.nodes
            .iter()
            .find(|(n, _)| *n == id)
            .and_then(|(_, node)| node.label().map(str::to_string))
    };
    let (_, editor) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == A11yRole::MultilineTextInput)
        .expect("the editor's node");
    let labelled: Vec<_> = editor
        .labelled_by()
        .iter()
        .map(|id| label_of(*id))
        .collect();
    assert_eq!(labelled, vec![Some("Notes".to_string())]);
    let described: Vec<_> = editor
        .described_by()
        .iter()
        .map(|id| label_of(*id))
        .collect();
    assert_eq!(
        described,
        vec![
            Some("Shown under the label".to_string()),
            Some("Too long".to_string()),
            Some("Write something".to_string()),
            Some("0/200".to_string()),
            Some("Press Escape, then Tab, to leave".to_string()),
        ]
    );
}
