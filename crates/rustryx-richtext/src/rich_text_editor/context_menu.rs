//! The editor's context menu: what a browser shows on a right press in an
//! editable text surface (GPUI has none): spelling suggestions for the
//! misspelled word under the pointer and "Add to dictionary", then Cut, Copy,
//! Paste and Select all, each enabled as the editor allows. As TextArea's.

use std::ops::Range;
use std::rc::Rc;

use gpui::{App, Div, ElementId, Entity, FocusHandle, IntoElement as _, Stateful, Window};
use rustryx_components::content::Kbd;
use rustryx_components::overlay::{
    ContextSpec, InvokeFn, MenuEntry, MenuItem, MenuSize, PopoverPresentation, with_context_menu,
};
use rustryx_i18n::current as i18n;

use crate::editor::{RichTextEditorState, TextPos};
use crate::lexical::{
    CONTROLLED_TEXT_INSERTION_COMMAND, Cx, KeyEvent, SELECT_ALL_COMMAND, Selection,
};

/// How many suggestions the menu lists, as browsers do.
const SUGGESTIONS: usize = 5;

/// What the menu can offer, read as it is invoked.
#[derive(Clone, Debug, Default)]
struct MenuFacts {
    /// The misspelled word under the pointer: its paragraph, range, text and
    /// the checker's suggestions.
    misspelling: Option<(usize, Range<usize>, String, Vec<String>)>,
    can_cut: bool,
    can_copy: bool,
    can_paste: bool,
    can_select_all: bool,
}

/// A press invokes the menu: the caret moves to the pointer unless it is in
/// the selection, and a misspelled word under it is selected.
fn invoke(
    state: &mut RichTextEditorState,
    position: Option<gpui::Point<gpui::Pixels>>,
    cx: &mut App,
) -> MenuFacts {
    let editable = state.editor().is_editable();
    let mut facts = MenuFacts::default();
    let map = state.map();
    if let Some(position) = position
        && let Some((Some(pos), _, _)) = state.hit(position)
    {
        let inside = state.editor().read(|cx| match cx.get_selection() {
            Some(Selection::Range(r)) if !r.is_collapsed() => {
                let (Some(a), Some(f)) = (map.pos_of_point(&r.anchor), map.pos_of_point(&r.focus))
                else {
                    return false;
                };
                let (s, e) = if a <= f { (a, f) } else { (f, a) };
                s <= pos && pos <= e
            }
            _ => false,
        });
        let text = map.entries[pos.entry].text.clone();
        let checker = rustryx_primitives::spell::spell_checker(cx);
        let misspelled = checker.as_ref().and_then(|checker| {
            let range = state
                .misspellings(&text, checker.as_ref())
                .into_iter()
                .find(|r| r.start <= pos.offset && pos.offset <= r.end)?;
            let word = text[range.clone()].to_string();
            let suggestions = checker.suggest(&word);
            Some((pos.entry, range, word, suggestions))
        });
        let m = map.clone();
        let target = match &misspelled {
            Some((entry, range, _, _)) => Some((
                TextPos {
                    entry: *entry,
                    offset: range.start,
                },
                TextPos {
                    entry: *entry,
                    offset: range.end,
                },
            )),
            None if !inside => Some((pos, pos)),
            None => None,
        };
        if let Some((a, f)) = target {
            state.editor().update(move |cx: &mut Cx| {
                let a = m.point_at(cx, a);
                let f = m.point_at(cx, f);
                crate::editor::state::set_range(cx, a, f);
            });
        }
        facts.misspelling = misspelled.filter(|_| editable);
    }
    let (selected, empty) = state.editor().read(|cx| {
        let selected = match cx.get_selection() {
            Some(Selection::Range(r)) => !r.is_collapsed(),
            Some(_) => true,
            None => false,
        };
        (selected, cx.get_text_content(cx.get_root()).is_empty())
    });
    facts.can_cut = selected && editable;
    facts.can_copy = selected;
    facts.can_paste = editable;
    facts.can_select_all = !empty;
    facts
}

/// Gives the editor's surface its context menu.
pub(crate) fn with_editor_menu(
    area: Stateful<Div>,
    id: &ElementId,
    state: &Entity<RichTextEditorState>,
    focus: &FocusHandle,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let found = window.use_keyed_state(
        ElementId::Name(format!("{id}-editor-menu").into()),
        cx,
        |_, _| MenuFacts::default(),
    );
    let on_invoke: InvokeFn = {
        let (state, found, focus) = (state.clone(), found.clone(), focus.clone());
        Rc::new(move |position, window: &mut Window, cx: &mut App| {
            window.focus(&focus, cx);
            let facts = state.update(cx, |s, cx| {
                let facts = invoke(s, position, cx);
                s.after_dispatch(window, cx);
                facts
            });
            found.update(cx, |f, _| *f = facts);
        })
    };
    let entries = {
        let (state, found) = (state.clone(), found.clone());
        Rc::new(move |_: &mut Window, cx: &mut App| entries(found.read(cx).clone(), &state, cx))
    };
    with_context_menu(
        area,
        ContextSpec {
            render: None,
            id: ElementId::Name(format!("{id}-menu").into()),
            entries: Vec::new(),
            entries_fn: Some(entries),
            menu_width: None,
            size: MenuSize::Md,
            label: None,
            on_open_change: None,
            on_invoke: Some(on_invoke),
            presentation: PopoverPresentation::Popover,
            disabled,
        },
        window,
        cx,
    )
}

fn entries(found: MenuFacts, state: &Entity<RichTextEditorState>, cx: &App) -> Vec<MenuEntry> {
    let t = i18n(cx);
    let mut out = Vec::new();
    if let Some((_, _, word, suggestions)) = &found.misspelling {
        if suggestions.is_empty() {
            out.push(
                MenuItem::new("no-suggestions", t.t("@astryx.textField.noSuggestions"))
                    .disabled(true)
                    .into(),
            );
        }
        for (i, suggestion) in suggestions.iter().take(SUGGESTIONS).enumerate() {
            let (state, with) = (state.clone(), suggestion.clone());
            out.push(
                MenuItem::new(format!("suggestion-{i}"), suggestion.clone())
                    .on_click(move |window, cx| {
                        state.update(cx, |s, cx| {
                            s.editor()
                                .dispatch_command(&CONTROLLED_TEXT_INSERTION_COMMAND, &with);
                            s.after_dispatch(window, cx);
                        })
                    })
                    .into(),
            );
        }
        let (state, word) = (state.clone(), word.clone());
        out.push(
            MenuItem::new(
                "add-to-dictionary",
                t.t("@astryx.textField.addToDictionary"),
            )
            .on_click(move |_, cx| {
                if let Some(checker) = rustryx_primitives::spell::spell_checker(cx) {
                    checker.add(&word);
                }
                state.update(cx, |s, cx| {
                    s.forget_spelling();
                    cx.notify();
                });
            })
            .into(),
        );
        out.push(MenuEntry::Divider);
    }
    let command = |id: &'static str, key: &str, shortcut: &'static str, enabled: bool| {
        let state = state.clone();
        MenuItem::new(id, t.t(key))
            .disabled(!enabled)
            .end_content(move |_, _| Kbd::new(shortcut).into_any_element())
            .on_click(move |window, cx| {
                state.update(cx, |s, cx| match id {
                    "cut" => s.copy(true, window, cx),
                    "copy" => s.copy(false, window, cx),
                    "paste" => s.paste(window, cx),
                    _ => {
                        if s.editor().is_editable() {
                            s.editor()
                                .dispatch_command(&SELECT_ALL_COMMAND, &KeyEvent::new("a"));
                            s.after_dispatch(window, cx);
                        } else {
                            s.select_all(window, cx);
                        }
                    }
                })
            })
    };
    out.push(command("cut", "@astryx.textField.cut", "mod+x", found.can_cut).into());
    out.push(command("copy", "@astryx.textField.copy", "mod+c", found.can_copy).into());
    out.push(command("paste", "@astryx.textField.paste", "mod+v", found.can_paste).into());
    out.push(MenuEntry::Divider);
    out.push(
        command(
            "select-all",
            "@astryx.textField.selectAll",
            "mod+a",
            found.can_select_all,
        )
        .into(),
    );
    out
}
