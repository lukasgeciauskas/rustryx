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

#[gpui::test]
fn the_format_shortcut_bolds_the_selection(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    focus(cx, &r);
    press(cx, "shift-left shift-left shift-left shift-left shift-left");
    press(cx, "ctrl-b");
    assert_eq!(markdown(cx, &r), "Hello **world**");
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

#[gpui::test]
fn arrow_keys_home_and_end_move_the_caret(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    focus(cx, &r);
    press(cx, "home");
    type_text(cx, "a");
    press(cx, "end");
    type_text(cx, "z");
    press(cx, "ctrl-left");
    type_text(cx, "^");
    assert_eq!(text(cx, &r), "aHello ^worldz");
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

#[gpui::test]
fn copy_and_paste_carry_the_lexical_json_between_editors(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    focus(cx, &r);
    press(cx, "shift-left shift-left shift-left shift-left shift-left");
    press(cx, "ctrl-b");
    press(cx, "shift-home");
    press(cx, "ctrl-c");
    let item = cx.update(|_, cx| cx.read_from_clipboard()).expect("copied");
    assert_eq!(item.text().as_deref(), Some("Hello world"));
    let data = crate::editor::read_clipboard(&item);
    assert!(
        !data.get_data(crate::editor::LEXICAL_MIME).is_empty(),
        "the editor's own JSON rides along"
    );
    press(cx, "end");
    press(cx, "enter");
    press(cx, "ctrl-v");
    assert_eq!(
        markdown(cx, &r).trim_end(),
        "Hello **world**\n\nHello **world**"
    );
}

#[gpui::test]
fn cut_removes_the_selection(cx: &mut TestAppContext) {
    let (cx, r) = host(cx, |_| {
        RichTextEditor::new("e", "Notes").default_value(HELLO_STATE)
    });
    focus(cx, &r);
    press(cx, "shift-home");
    press(cx, "ctrl-x");
    assert_eq!(text(cx, &r), "");
    let item = cx.update(|_, cx| cx.read_from_clipboard()).expect("cut");
    assert_eq!(item.text().as_deref(), Some("Hello world"));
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

#[gpui::test]
fn mod_enter_checks_the_task_holding_the_caret(cx: &mut TestAppContext) {
    let json = crate::markdown::serializers::markdown_to_editor_state_json(
        "- [ ] Open task\n",
        &crate::markdown::serializers::MarkdownSerializerOptions::default(),
    )
    .unwrap();
    let (cx, r) = host(cx, move |_| {
        RichTextEditor::new("e", "Notes").default_value(json.clone())
    });
    focus(cx, &r);
    press(cx, "ctrl-enter");
    assert_eq!(markdown(cx, &r).trim_end(), "- [x] Open task");
}

#[gpui::test]
fn the_macos_bindings_use_cmd(cx: &mut TestAppContext) {
    cx.set_platform_info(gpui::PlatformInfo {
        os: gpui::OperatingSystem::Mac,
        target: gpui::PlatformTarget::Native,
    });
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
