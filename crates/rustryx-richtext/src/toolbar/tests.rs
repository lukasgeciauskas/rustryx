//! Tests of RichTextEditorToolbar and its link popover, named after
//! upstream RichTextEditorToolbarLink.test.tsx, the toolbar cases of
//! RichTextEditor.test.tsx, the spec's FR items
//! (component:RichTextEditorToolbar) and
//! __tests__/RichTextEditorToolbar.a11y.chromium.spec.ts. Accessibility
//! attributes (aria-haspopup, aria-expanded, the dialog's name, the field's
//! input hints) have no reader in GPUI's test platform; the tests check the
//! behaviour they come with.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::RichTextEditor;
use crate::rich_text_editor::RichTextEditorRef;
use crate::rich_text_editor::tests::{
    HELLO_STATE, as_a_mac, focus, handle, host, platform_keys, press, setup, text, type_text,
};

thread_local! {
    /// The state of the toolbar that rendered last.
    pub(super) static LAST_STATE: RefCell<Option<Entity<ToolbarState>>> = const { RefCell::new(None) };
}

fn toolbar_state(cx: &mut VisualTestContext) -> LinkPopoverState {
    let state = LAST_STATE
        .with(|s| s.borrow().clone())
        .expect("a toolbar rendered");
    cx.update(|_, cx| state.read(cx).link.clone())
}

/// Lets a few frames pass: probes measure, focus moves after the frame
/// that draws a popover.
fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn bounds(cx: &mut VisualTestContext, selector: &str) -> Option<gpui::Bounds<gpui::Pixels>> {
    cx.debug_bounds(Box::leak(selector.to_string().into_boxed_str()))
}

fn click_at(cx: &mut VisualTestContext, selector: &str) {
    let b = bounds(cx, selector).unwrap_or_else(|| panic!("{selector} is drawn"));
    cx.simulate_click(b.center(), Modifiers::none());
    settle(cx);
}

/// A key's press and release (GPUI clicks a focused button on the release).
fn key(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    settle(cx);
}

fn glyph(key: &str) -> String {
    format!("toolbar-glyph-richtext:{key}")
}

/// An editor with a toolbar built by toolbar.
fn editor_with<'a>(
    cx: &'a mut TestAppContext,
    toolbar: impl Fn() -> RichTextEditorToolbar + 'static,
    value: Option<&'static str>,
) -> (&'a mut VisualTestContext, RichTextEditorRef) {
    let (cx, r) = host(cx, move |_| {
        let mut e = RichTextEditor::new("e", "Notes").toolbar(toolbar());
        if let Some(v) = value {
            e = e.default_value(v);
        }
        e
    });
    settle(cx);
    (cx, r)
}

fn markdown_of(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| h.get_markdown(cx))
}

/// Runs an update on the editor and draws it.
fn update(cx: &mut VisualTestContext, r: &RichTextEditorRef, f: impl FnOnce(&mut Cx) + 'static) {
    let h = handle(r);
    cx.update(|window, cx| h.update(f, window, cx));
    settle(cx);
}

/// One paragraph, "Ship it today." with "Ship" selected, or "See the docs
/// today." with "the docs" linked to https://example.com/docs and selected
/// (upstream's seed).
fn seed(cx: &mut VisualTestContext, r: &RichTextEditorRef, link: bool) {
    focus(cx, r);
    update(cx, r, move |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        cx.append(root, &[p]);
        if link {
            let words = cx.create_text_node("the docs");
            let l = cx.create_link_node("https://example.com/docs", Default::default());
            cx.append(l, &[words]);
            let a = cx.create_text_node("See ");
            let b = cx.create_text_node(" today.");
            cx.append(p, &[a, l, b]);
            cx.select(words, Some(0), Some(8));
        } else {
            let t = cx.create_text_node("Ship it today.");
            cx.append(p, &[t]);
            cx.select(t, Some(0), Some(4));
        }
    });
    assert_eq!(selected_text(cx, r), if link { "the docs" } else { "Ship" });
}

/// One paragraph of text with the selection from a to f (bytes).
fn seed_text(
    cx: &mut VisualTestContext,
    r: &RichTextEditorRef,
    text: &'static str,
    a: usize,
    f: usize,
) {
    focus(cx, r);
    update(cx, r, move |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        cx.append(root, &[p]);
        if text.is_empty() {
            cx.select(p, None, None);
        } else {
            let t = cx.create_text_node(text);
            cx.append(p, &[t]);
            cx.select(t, Some(a), Some(f));
        }
    });
}

fn selected_text(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> String {
    let h = handle(r);
    cx.update(|_, cx| h.get_editor(cx).read(|cx| cx.selection_get_text_content()))
}

type LinkRow = (String, Option<String>, Option<String>, String);

/// The links in the document: (url, target, rel, text).
fn links_in(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> Vec<LinkRow> {
    let h = handle(r);
    cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let mut out = Vec::new();
            let mut stack = vec![cx.get_root()];
            while let Some(n) = stack.pop() {
                if cx.is_link_node(n) {
                    let l = cx.node(n).link().unwrap();
                    out.push((
                        l.url.clone(),
                        l.target.clone(),
                        l.rel.clone(),
                        cx.get_text_content(n),
                    ));
                }
                if cx.node(n).is_element() {
                    let mut kids = cx.get_children(n);
                    kids.reverse();
                    stack.extend(kids);
                }
            }
            out
        })
    })
}

/// The first paragraph's children as text or "link:<href>:<text>"
/// (upstream paragraphParts).
fn paragraph_parts(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> Vec<String> {
    let h = handle(r);
    cx.update(|_, cx| {
        h.get_editor(cx).read(|cx| {
            let p = cx.get_first_child(cx.get_root()).unwrap();
            cx.get_children(p)
                .into_iter()
                .map(|c| {
                    if cx.is_link_node(c) {
                        format!("link:{}:{}", cx.link_get_url(c), cx.get_text_content(c))
                    } else {
                        cx.get_text_content(c)
                    }
                })
                .collect()
        })
    })
}

const FORM: &str = "e-toolbar-link-form-form";
const FIELD: &str = "e-toolbar-link-form-url-control";

fn popover_open(cx: &mut VisualTestContext) -> bool {
    settle(cx);
    bounds(cx, FORM).is_some()
}

fn editor_focused(cx: &mut VisualTestContext, r: &RichTextEditorRef) -> bool {
    let h = handle(r);
    cx.update(|window, cx| h.state().read(cx).focus_handle(cx).is_focused(window))
}

fn open_from_link_button(cx: &mut VisualTestContext, r: &RichTextEditorRef) {
    click_at(cx, &glyph("link"));
    assert!(popover_open(cx), "the Link button opens the popover");
    assert!(!editor_focused(cx, r), "the URL field takes focus");
}

/// Types into whatever has focus, as a person does (the field's text).
fn type_into(cx: &mut VisualTestContext, s: &str) {
    type_text(cx, s);
    settle(cx);
}

fn links(rows: &[(&str, Option<&str>, &str)]) -> Vec<(String, Option<String>, String)> {
    rows.iter()
        .map(|(u, t, x)| (u.to_string(), t.map(str::to_string), x.to_string()))
        .collect()
}

fn without_rel(rows: Vec<LinkRow>) -> Vec<(String, Option<String>, String)> {
    rows.into_iter().map(|(u, t, _, x)| (u, t, x)).collect()
}

// ---------------------------------------------------------------------------
// The link popover (RichTextEditorToolbarLink.test.tsx)

#[gpui::test]
fn fr1_ar1_opens_a_non_modal_popover_anchored_to_the_link_button_outside_the_toolbar(
    cx: &mut TestAppContext,
) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    let anchor = bounds(cx, "e-toolbar-link-anchor").unwrap();
    let form = bounds(cx, FORM).unwrap();
    // FR2: above the button, flipped below when there is no room above
    // (the editor sits at the window's top), start-aligned with it.
    assert!(
        form.top() >= anchor.bottom() || form.bottom() <= anchor.top(),
        "beside the button, not over it: {form:?} {anchor:?}"
    );
    assert!(
        (form.left() - anchor.left()).abs() < gpui::px(16.),
        "start-aligned with the button: {form:?} {anchor:?}"
    );
    // FR5: at most 320 px wide.
    assert!(form.size.width <= gpui::px(LINK_POPOVER_WIDTH));
    // Outside the toolbar's roving tab stop: Tab moves from the field to
    // Apply, which Enter presses.
    type_into(cx, "example.com");
    key(cx, "tab");
    key(cx, "enter");
    assert_eq!(
        without_rel(links_in(cx, &r)),
        links(&[("https://example.com/", Some("_blank"), "Ship")])
    );
    // Non-modal: the editor underneath stays usable once it has focus back.
    assert!(!popover_open(cx));
    assert!(editor_focused(cx, &r));
}

#[gpui::test]
fn fr6_holds_one_url_field_that_starts_empty(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    assert!(bounds(cx, FIELD).is_some(), "one URL field");
    assert_eq!(
        toolbar_state(cx).url,
        "",
        "it starts empty, showing its placeholder"
    );
    // It took focus: typing lands in it, not in the editor.
    type_into(cx, "x");
    assert_eq!(toolbar_state(cx).url, "x");
    assert_eq!(text(cx, &r), "Ship it today.");
}

#[gpui::test]
fn fr4_offers_apply_and_cancel_as_icon_buttons_and_no_remove_outside_a_link(
    cx: &mut TestAppContext,
) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    assert!(bounds(cx, "e-toolbar-link-form-apply-icon").is_some());
    assert!(bounds(cx, "e-toolbar-link-form-cancel-icon").is_some());
    assert!(bounds(cx, "e-toolbar-link-form-remove-icon").is_none());
    assert!(!toolbar_state(cx).editing, "an Insert link popover");
}

#[gpui::test]
fn fr1_edits_a_link_the_selection_is_in_and_remove_unlinks_it_keeping_the_text(
    cx: &mut TestAppContext,
) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, true);
    open_from_link_button(cx, &r);
    let state = toolbar_state(cx);
    assert!(state.editing, "an Edit link popover");
    assert_eq!(state.url, "https://example.com/docs");
    click_at(cx, "e-toolbar-link-form-remove-icon");
    assert!(links_in(cx, &r).is_empty());
    assert_eq!(text(cx, &r), "See the docs today.");
    assert!(!popover_open(cx));
    assert!(editor_focused(cx, &r));
}

#[gpui::test]
fn fr1_applies_the_url_on_enter_and_gives_the_editor_back_its_focus(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    type_into(cx, "example.com");
    press(cx, "enter");
    settle(cx);
    assert_eq!(
        links_in(cx, &r),
        [(
            "https://example.com/".to_string(),
            Some("_blank".to_string()),
            Some("noopener noreferrer".to_string()),
            "Ship".to_string()
        )]
    );
    assert!(!popover_open(cx));
    assert!(editor_focused(cx, &r));
    // The Enter is claimed: it typed no new line over the linked words.
    assert_eq!(text(cx, &r), "Ship it today.");
}

#[gpui::test]
fn writes_same_tab_links_when_new_tab_links_is_off(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(
        cx,
        || RichTextEditorToolbar::new().new_tab_links(false),
        None,
    );
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    type_into(cx, "https://example.com/a");
    press(cx, "enter");
    settle(cx);
    assert_eq!(
        without_rel(links_in(cx, &r)),
        links(&[("https://example.com/a", None, "Ship")])
    );
}

fn dismiss_returns_focus_and_selection(cx: &mut TestAppContext, cancel: bool) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    type_into(cx, "example.com");
    if cancel {
        click_at(cx, "e-toolbar-link-form-cancel-icon");
    } else {
        key(cx, "escape");
    }
    assert!(!popover_open(cx));
    assert!(editor_focused(cx, &r));
    assert_eq!(selected_text(cx, &r), "Ship");
    assert!(links_in(cx, &r).is_empty());
}

#[gpui::test]
fn fr1_escape_closes_it_and_returns_focus_and_the_selection_to_the_editor(cx: &mut TestAppContext) {
    dismiss_returns_focus_and_selection(cx, false);
}

#[gpui::test]
fn fr1_cancel_closes_it_and_returns_focus_and_the_selection_to_the_editor(cx: &mut TestAppContext) {
    dismiss_returns_focus_and_selection(cx, true);
}

#[gpui::test]
fn fr6_shows_an_inline_error_for_an_invalid_url_and_keeps_focus_in_the_field(
    cx: &mut TestAppContext,
) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    type_into(cx, "javascript:alert(1)");
    press(cx, "enter");
    settle(cx);
    let message = "Enter a valid http, https, mailto, or tel URL.";
    assert_eq!(toolbar_state(cx).error, message);
    assert!(popover_open(cx), "it stays open");
    assert!(links_in(cx, &r).is_empty());
    // Focus stays in the field: typing goes on there, and clears the error.
    type_into(cx, "x");
    assert_eq!(toolbar_state(cx).url, "javascript:alert(1)x");
    assert_eq!(toolbar_state(cx).error, "");
    // Applying from the button sends focus back to the field to fix it.
    press(cx, "enter");
    settle(cx);
    click_at(cx, "e-toolbar-link-form-apply-icon");
    assert_eq!(toolbar_state(cx).error, message);
    type_into(cx, "y");
    assert_eq!(toolbar_state(cx).url, "javascript:alert(1)xy");
    assert_eq!(text(cx, &r), "Ship it today.");
}

fn opens_on_the_shortcut(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    let keys = platform_keys(cx);
    seed(cx, &r, false);
    press(cx, &format!("{}-shift-k", keys.shortcut));
    assert!(!popover_open(cx), "Cmd/Ctrl+Shift+K is another shortcut");
    press(cx, &keys.shortcut("k"));
    assert!(popover_open(cx), "Cmd/Ctrl+K opens it");
    type_into(cx, "example.com");
    press(cx, "enter");
    settle(cx);
    assert_eq!(
        without_rel(links_in(cx, &r)),
        links(&[("https://example.com/", Some("_blank"), "Ship")])
    );
}

#[gpui::test]
fn fr3_opens_on_cmd_or_ctrl_k_but_not_with_shift(cx: &mut TestAppContext) {
    opens_on_the_shortcut(cx);
}

#[gpui::test]
fn fr3_opens_on_cmd_k_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    opens_on_the_shortcut(cx);
}

#[gpui::test]
fn fr3_brings_the_link_button_into_view_in_the_toolbar_row(cx: &mut TestAppContext) {
    // A narrow editor: the row scrolls, the Link button starts out of view.
    setup(cx);
    let r = RichTextEditorRef::new();
    let r2 = r.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        crate::rich_text_editor::tests::Host(Rc::new({
            let r = r2.clone();
            move || {
                RichTextEditor::new("e", "Notes")
                    .toolbar(RichTextEditorToolbar::new())
                    .handle(&r)
                    .width(gpui::px(200.))
            }
        }))
    });
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let row = bounds(cx, "e-toolbar-actions").unwrap();
    let before = bounds(cx, "e-toolbar-link-anchor").unwrap();
    assert!(
        before.right() > row.right(),
        "out of view: {before:?} {row:?}"
    );
    let keys = platform_keys(cx);
    seed(cx, &r, false);
    press(cx, &keys.shortcut("k"));
    settle(cx);
    let after = bounds(cx, "e-toolbar-link-anchor").unwrap();
    assert!(
        after.right() <= row.right() + gpui::px(0.5) && after.left() >= row.left(),
        "brought into the row's view: {after:?} {row:?}"
    );
    assert!(popover_open(cx));
}

#[gpui::test]
fn leaves_the_built_in_popover_out_when_prompt_for_url_replaces_it(cx: &mut TestAppContext) {
    let asked: Rc<RefCell<Vec<String>>> = Rc::default();
    let a = asked.clone();
    let (cx, r) = editor_with(
        cx,
        move || {
            let a = a.clone();
            RichTextEditorToolbar::new().prompt_for_url(move |selected| {
                a.borrow_mut().push(selected.to_string());
                Some("example.com".into())
            })
        },
        None,
    );
    seed(cx, &r, false);
    click_at(cx, &glyph("link"));
    assert_eq!(*asked.borrow(), ["Ship"]);
    assert!(!popover_open(cx));
    assert_eq!(
        without_rel(links_in(cx, &r)),
        links(&[("https://example.com/", Some("_blank"), "Ship")])
    );
}

#[gpui::test]
fn a_press_outside_closes_it_and_focus_returns_to_the_editor(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    seed(cx, &r, false);
    open_from_link_button(cx, &r);
    let surface = cx.debug_bounds("e-surface").unwrap();
    // Below the editor, on the host's own space.
    let outside = gpui::point(
        surface.left() + gpui::px(4.),
        surface.bottom() + gpui::px(120.),
    );
    cx.simulate_click(outside, Modifiers::none());
    settle(cx);
    assert!(!popover_open(cx));
    assert!(
        editor_focused(cx, &r),
        "the Link button's press never took the editor's focus"
    );
}

// ---------------------------------------------------------------------------
// The toolbar (RichTextEditor.test.tsx)

#[gpui::test]
fn renders_flush_at_the_top_before_the_editing_surface(cx: &mut TestAppContext) {
    let (cx, _) = editor_with(cx, RichTextEditorToolbar::new, None);
    let row = bounds(cx, "e-toolbar-actions").unwrap();
    let surface = cx.debug_bounds("e-surface").unwrap();
    assert!(row.bottom() <= surface.top(), "{row:?} above {surface:?}");
    for name in [
        "undo",
        "redo",
        "bold",
        "italic",
        "underline",
        "strikethrough",
        "code",
        "link",
    ] {
        let b = bounds(cx, &glyph(name)).unwrap_or_else(|| panic!("{name}"));
        assert!(
            row.contains(&b.center()) || b.left() >= row.right(),
            "{name} is in the row"
        );
    }
    assert!(
        cx.debug_bounds("e-toolbar-block-format-control").is_some(),
        "block formatting is one selector"
    );
}

#[gpui::test]
fn renders_configured_headings_and_block_formats_in_the_selector(cx: &mut TestAppContext) {
    let (cx, _) = editor_with(
        cx,
        || RichTextEditorToolbar::new().heading_levels([ToolbarHeading::H1, ToolbarHeading::H2]),
        None,
    );
    click_at(cx, "e-toolbar-block-format-control");
    for value in ["paragraph", "h1", "h2", "bullet", "number", "quote"] {
        assert!(
            bounds(cx, &format!("e-toolbar-block-format-option-{value}")).is_some(),
            "{value} is offered"
        );
    }
    assert!(bounds(cx, "e-toolbar-block-format-option-h3").is_none());
}

#[gpui::test]
fn the_selector_sets_the_block_format_and_follows_the_selection(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, Some(HELLO_STATE));
    focus(cx, &r);
    assert!(bounds(cx, "toolbar-glyph-bundled-richtext:paragraph").is_some());
    click_at(cx, "e-toolbar-block-format-control");
    click_at(cx, "e-toolbar-block-format-option-h2");
    assert_eq!(markdown_of(cx, &r).trim_end(), "## Hello world");
    click_at(cx, "e-toolbar-block-format-control");
    click_at(cx, "e-toolbar-block-format-option-bullet");
    assert_eq!(markdown_of(cx, &r).trim_end(), "- Hello world");
    click_at(cx, "e-toolbar-block-format-control");
    // Choosing the active format keeps it.
    click_at(cx, "e-toolbar-block-format-option-bullet");
    assert_eq!(markdown_of(cx, &r).trim_end(), "- Hello world");
    click_at(cx, "e-toolbar-block-format-control");
    click_at(cx, "e-toolbar-block-format-option-quote");
    assert_eq!(markdown_of(cx, &r).trim_end(), "> Hello world");
}

#[gpui::test]
fn renders_composed_end_content(cx: &mut TestAppContext) {
    let (cx, _) = editor_with(
        cx,
        || {
            RichTextEditorToolbar::new().end_content(
                div()
                    .debug_selector(|| "custom-end".into())
                    .w(gpui::px(20.))
                    .h(gpui::px(20.)),
            )
        },
        None,
    );
    assert!(bounds(cx, "custom-end").is_some());
}

#[gpui::test]
fn disables_formatting_controls_while_the_editor_is_read_only_and_follows_the_props(
    cx: &mut TestAppContext,
) {
    let read_only = Rc::new(std::cell::Cell::new(true));
    let ro = read_only.clone();
    let (cx, r) = host(cx, move |_| {
        RichTextEditor::new("e", "Notes")
            .default_value(HELLO_STATE)
            .read_only(ro.get())
            .toolbar(RichTextEditorToolbar::new())
    });
    settle(cx);
    update(cx, &r, |cx| {
        let root = cx.get_root();
        cx.select_start(root);
        let t = cx.get_first_descendant(root).unwrap();
        cx.select(t, Some(0), Some(5));
    });
    click_at(cx, &glyph("bold"));
    assert_eq!(
        markdown_of(cx, &r),
        "Hello world",
        "the Bold button is disabled"
    );
    read_only.set(false);
    settle(cx);
    click_at(cx, &glyph("bold"));
    assert_eq!(markdown_of(cx, &r), "**Hello** world", "and enabled again");
}

#[gpui::test]
fn the_buttons_show_the_selections_formats_pressed(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, Some(HELLO_STATE));
    focus(cx, &r);
    press(cx, "shift-left shift-left shift-left shift-left shift-left");
    click_at(cx, &glyph("italic"));
    let state = LAST_STATE.with(|s| s.borrow().clone()).unwrap();
    let formats = cx.update(|_, cx| state.read(cx).sync.formats.clone());
    assert_eq!(formats, [InlineFormat::Italic]);
    click_at(cx, &glyph("undo"));
    assert_eq!(markdown_of(cx, &r), "Hello world", "Undo undid it");
    click_at(cx, &glyph("redo"));
    assert_eq!(markdown_of(cx, &r), "Hello *world*", "Redo redid it");
}

#[gpui::test]
fn draws_a_glyph_an_app_registers_for_a_richtext_key(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        rustryx_components::icon::set_component_icon(
            richtext_icon_keys::BOLD,
            |_| {
                rustryx_components::icon::ComponentIconChoice::Icon(
                    rustryx_components::icon::IconSource::Named("check".into()),
                )
            },
            cx,
        )
    });
    let (cx, _) = editor_with(cx, RichTextEditorToolbar::new, None);
    assert!(bounds(cx, "toolbar-glyph-icon-richtext:bold").is_some());
    assert!(bounds(cx, "toolbar-glyph-bundled-richtext:italic").is_some());
}

#[gpui::test]
fn mirrors_only_undo_and_redo_under_rtl(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        rustryx_i18n::set_i18n(
            rustryx_i18n::I18n::new("ar").dir(rustryx_i18n::Direction::Rtl),
            cx,
        )
    });
    let (cx, _) = editor_with(cx, RichTextEditorToolbar::new, None);
    for name in ["undo", "redo"] {
        assert!(
            bounds(
                cx,
                &format!("toolbar-glyph-bundled-mirrored-richtext:{name}")
            )
            .is_some()
        );
    }
    for name in ["bold", "link", "italic"] {
        assert!(bounds(cx, &format!("toolbar-glyph-bundled-richtext:{name}")).is_some());
    }
}

#[gpui::test]
fn omits_the_link_button_when_link_is_off(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, || RichTextEditorToolbar::new().link(false), None);
    assert!(bounds(cx, &glyph("link")).is_none());
    let keys = platform_keys(cx);
    seed(cx, &r, false);
    press(cx, &keys.shortcut("k"));
    assert!(!popover_open(cx), "nor does Cmd/Ctrl+K open anything");
}

#[gpui::test]
fn opens_link_insertion_on_the_shortcut_with_prompt_for_url(cx: &mut TestAppContext) {
    let asked = Rc::new(std::cell::Cell::new(0));
    let a = asked.clone();
    let (cx, r) = editor_with(
        cx,
        move || {
            let a = a.clone();
            RichTextEditorToolbar::new().prompt_for_url(move |_| {
                a.set(a.get() + 1);
                None
            })
        },
        None,
    );
    let keys = platform_keys(cx);
    seed(cx, &r, false);
    press(cx, &keys.shortcut("k"));
    assert_eq!(asked.get(), 1);
    press(cx, &format!("{}-shift-k", keys.shortcut));
    assert_eq!(asked.get(), 1, "Shift makes it another shortcut");
}

fn prompt_editor<'a>(
    cx: &'a mut TestAppContext,
    url: &'static str,
) -> (&'a mut VisualTestContext, RichTextEditorRef) {
    editor_with(
        cx,
        move || RichTextEditorToolbar::new().prompt_for_url(move |_| Some(url.into())),
        None,
    )
}

#[gpui::test]
fn inserts_the_url_as_a_link_in_an_empty_paragraph(cx: &mut TestAppContext) {
    let (cx, r) = prompt_editor(cx, "example.com");
    seed_text(cx, &r, "", 0, 0);
    click_at(cx, &glyph("link"));
    assert_eq!(
        paragraph_parts(cx, &r),
        ["link:https://example.com/:example.com"]
    );
}

#[gpui::test]
fn inserts_the_link_at_a_caret_inside_text_linking_nothing_else(cx: &mut TestAppContext) {
    let (cx, r) = prompt_editor(cx, "example.com");
    seed_text(cx, &r, "hello world", 6, 6);
    click_at(cx, &glyph("link"));
    assert_eq!(
        paragraph_parts(cx, &r),
        ["hello ", "link:https://example.com/:example.com", "world"]
    );
}

#[gpui::test]
fn inserts_the_link_at_a_caret_from_the_shortcut_with_prompt_for_url(cx: &mut TestAppContext) {
    let (cx, r) = prompt_editor(cx, "example.com");
    let keys = platform_keys(cx);
    seed_text(cx, &r, "hello world", 6, 6);
    press(cx, &keys.shortcut("k"));
    settle(cx);
    assert_eq!(
        paragraph_parts(cx, &r),
        ["hello ", "link:https://example.com/:example.com", "world"]
    );
}

#[gpui::test]
fn updates_the_link_around_a_caret_instead_of_splitting_it(cx: &mut TestAppContext) {
    updates_the_link_around_a_caret(cx);
}

#[gpui::test]
fn updates_the_link_around_a_caret_on_a_mac(cx: &mut TestAppContext) {
    as_a_mac(cx);
    updates_the_link_around_a_caret(cx);
}

fn updates_the_link_around_a_caret(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    let keys = platform_keys(cx);
    focus(cx, &r);
    update(cx, &r, |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        let link = cx.create_link_node("https://old.example/", Default::default());
        let words = cx.create_text_node("docs");
        cx.append(link, &[words]);
        let see = cx.create_text_node("see ");
        cx.append(p, &[see, link]);
        cx.append(root, &[p]);
        cx.select(words, Some(2), Some(2));
    });
    assert_eq!(
        paragraph_parts(cx, &r),
        ["see ", "link:https://old.example/:docs"]
    );
    open_from_link_button(cx, &r);
    assert!(toolbar_state(cx).editing, "Edit link");
    press(cx, &keys.shortcut("a"));
    press(cx, "backspace");
    type_into(cx, "https://new.example/");
    click_at(cx, "e-toolbar-link-form-apply-icon");
    assert_eq!(
        paragraph_parts(cx, &r),
        ["see ", "link:https://new.example/:docs"]
    );
}

#[gpui::test]
fn still_links_the_selected_text_when_the_selection_is_not_empty(cx: &mut TestAppContext) {
    let (cx, r) = prompt_editor(cx, "example.com");
    seed_text(cx, &r, "hello world", 0, 5);
    click_at(cx, &glyph("link"));
    assert_eq!(
        paragraph_parts(cx, &r),
        ["link:https://example.com/:hello", " world"]
    );
}

#[gpui::test]
fn does_not_create_a_link_when_prompt_for_url_returns_an_unsafe_scheme(cx: &mut TestAppContext) {
    let (cx, r) = prompt_editor(cx, "javascript:alert(1)");
    seed_text(cx, &r, "hello", 0, 5);
    click_at(cx, &glyph("link"));
    assert!(links_in(cx, &r).is_empty());
}

#[gpui::test]
fn bakes_target_and_rel_into_the_link_node_by_default_and_omits_them_when_off(
    cx: &mut TestAppContext,
) {
    let (cx, r) = prompt_editor(cx, "example.com");
    seed_text(cx, &r, "hello", 0, 5);
    click_at(cx, &glyph("link"));
    let rows = links_in(cx, &r);
    assert_eq!(rows[0].1.as_deref(), Some("_blank"));
    assert_eq!(rows[0].2.as_deref(), Some("noopener noreferrer"));
    let mut app = TestAppContext::single();
    let (cx2, r2) = editor_with(
        &mut app,
        || {
            RichTextEditorToolbar::new()
                .new_tab_links(false)
                .prompt_for_url(|_| Some("example.com".into()))
        },
        None,
    );
    seed_text(cx2, &r2, "hello", 0, 5);
    click_at(cx2, &glyph("link"));
    assert_eq!(links_in(cx2, &r2)[0].1, None, "no target");
}

#[gpui::test]
fn routes_the_toolbar_through_the_active_locale(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        rustryx_i18n::set_i18n(
            rustryx_i18n::I18n::new("fr").overrides(
                "fr",
                [
                    ("@astryx.richTextEditor.toolbar.bold", "Gras"),
                    ("@astryx.richTextEditor.toolbar.italic", "Italique"),
                ],
            ),
            cx,
        )
    });
    let labels = cx.update(|cx| inline_format_labels(cx));
    assert_eq!(labels[0], (InlineFormat::Bold, "Gras".into()));
    assert_eq!(labels[1], (InlineFormat::Italic, "Italique".into()));
}

// ---------------------------------------------------------------------------
// RichTextEditorToolbar.a11y.chromium.spec.ts

fn the_action_row_scrolls_instead_of_squeezing(cx: &mut TestAppContext, width: f32, rtl: bool) {
    setup(cx);
    if rtl {
        cx.update(|cx| {
            rustryx_i18n::set_i18n(
                rustryx_i18n::I18n::new("ar").dir(rustryx_i18n::Direction::Rtl),
                cx,
            )
        });
    }
    let r = RichTextEditorRef::new();
    let r2 = r.clone();
    let (_, cx) = cx.add_window_view(move |_, _| {
        crate::rich_text_editor::tests::Host(Rc::new({
            let r = r2.clone();
            move || {
                RichTextEditor::new("e", "Notes")
                    .toolbar(RichTextEditorToolbar::new())
                    .handle(&r)
                    .width(gpui::px(width))
            }
        }))
    });
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let row = bounds(cx, "e-toolbar-actions").unwrap();
    let mut controls: Vec<gpui::Bounds<gpui::Pixels>> = [
        "undo",
        "redo",
        "bold",
        "italic",
        "underline",
        "strikethrough",
        "code",
        "link",
    ]
    .iter()
    .map(|n| bounds(cx, &glyph(n)).unwrap())
    .collect();
    controls.push(bounds(cx, "e-toolbar-block-format-control").unwrap());
    controls.sort_by(|a, b| a.left().partial_cmp(&b.left()).unwrap());
    for pair in controls.windows(2) {
        assert!(
            pair[0].right() <= pair[1].left() + gpui::px(0.5),
            "no overlap: {pair:?}"
        );
    }
    let selector = bounds(cx, "e-toolbar-block-format-control").unwrap();
    assert!(selector.size.height >= gpui::px(24.), "a 24px target");
    // The selector keeps its whole label: it is as wide at every width.
    assert!(selector.size.width >= gpui::px(90.), "{selector:?}");
    let last = controls
        .iter()
        .map(|b| b.right())
        .fold(gpui::px(f32::MIN), gpui::Pixels::max);
    let first = controls
        .iter()
        .map(|b| b.left())
        .fold(gpui::px(f32::MAX), gpui::Pixels::min);
    if width < 400. {
        assert!(
            last - first > row.size.width,
            "at phone width the row scrolls"
        );
    }
}

#[gpui::test]
fn the_action_row_scrolls_at_320_px(cx: &mut TestAppContext) {
    the_action_row_scrolls_instead_of_squeezing(cx, 320., false);
}

#[gpui::test]
fn the_action_row_scrolls_at_390_px_rtl(cx: &mut TestAppContext) {
    the_action_row_scrolls_instead_of_squeezing(cx, 390., true);
}

#[gpui::test]
fn the_action_row_keeps_every_control_at_desktop_width(cx: &mut TestAppContext) {
    the_action_row_scrolls_instead_of_squeezing(cx, 600., false);
}

#[gpui::test]
fn the_link_popover_keeps_the_selection_through_the_keyboard(cx: &mut TestAppContext) {
    let (cx, r) = editor_with(cx, RichTextEditorToolbar::new, None);
    focus(cx, &r);
    type_text(cx, "Ship the launch notes today.");
    let keys = platform_keys(cx);
    press(cx, keys.line_start);
    for _ in 0.."Ship the ".len() {
        press(cx, "right");
    }
    for _ in 0.."launch notes".len() {
        press(cx, "shift-right");
    }
    assert_eq!(selected_text(cx, &r), "launch notes");
    open_from_link_button(cx, &r);
    key(cx, "escape");
    assert!(!popover_open(cx));
    assert!(editor_focused(cx, &r));
    assert_eq!(selected_text(cx, &r), "launch notes");

    open_from_link_button(cx, &r);
    type_into(cx, "javascript:alert(1)");
    press(cx, "enter");
    settle(cx);
    assert_eq!(
        toolbar_state(cx).error,
        "Enter a valid http, https, mailto, or tel URL."
    );
    assert!(popover_open(cx));
    press(cx, &keys.shortcut("a"));
    type_into(cx, "example.com/launch");
    press(cx, "enter");
    settle(cx);
    assert!(!popover_open(cx));
    assert!(editor_focused(cx, &r));
    assert_eq!(
        without_rel(links_in(cx, &r)),
        links(&[("https://example.com/launch", Some("_blank"), "launch notes")])
    );
    assert_eq!(
        text(cx, &r),
        "Ship the launch notes today.",
        "one paragraph, unchanged"
    );
}
