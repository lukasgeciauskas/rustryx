//! The editable surface: the document drawn by [DocumentSurface] with the
//! selection, the caret and the composition, focusable under the editor's key
//! context, with the pointer, the platform's text input, the on-screen
//! keyboard's field registration, the touch hit-area probe, the rings on
//! selected blocks and table cells, and the spelling underline drawn over it.

use std::rc::Rc;

use gpui::{
    App, BorderStyle, Bounds, CursorStyle, DispatchPhase, Div, ElementId, ElementInputHandler,
    Entity, Focusable as _, Hsla, InteractiveElement as _, IntoElement, Length, MouseButton,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder, Pixels, SharedString, Stateful,
    Styled as _, Window, canvas, div, point, px, quad, transparent_black,
};
use rustryx_primitives::editing::{
    Copy, Cut, DocumentEnd, DocumentStart, Down, End, Home, Left, Paste, Right, SelectAll,
    SelectDocumentEnd, SelectDocumentStart, SelectDown, SelectEnd, SelectHome, SelectLeft,
    SelectRight, SelectUp, SelectWordLeft, SelectWordRight, ShowCharacterPalette, Up, WordLeft,
    WordRight,
};

use super::document::{EntryKind, LeafKind, key_of, node_id};
use super::keys::{
    KEY_CONTEXT, PageDown, PageUp, ScrollPageDown, ScrollPageUp, SelectPageDown, SelectPageUp,
};
use super::state::{RichTextEditorState, SelectionLook, SelectionOverlay, can_show_placeholder};
use crate::lexical::{Granularity, NodeType};
use crate::markdown::task_list::{TaskState, set_task_state};
use crate::surface::{DocumentSurface, LinkBehavior};

/// How the editable surface looks, from its component.
#[derive(Clone)]
pub struct SurfaceStyle {
    /// Upstream minHeight: the content surface is at least this tall.
    pub min_height: Length,
    /// Upstream placeholder, shown while the document is empty.
    pub placeholder: Option<SharedString>,
    /// The placeholder's color.
    pub placeholder_color: Hsla,
    /// The selection's and the caret's colors.
    pub look: SelectionLook,
    /// The spelling underline's color.
    pub spelling_color: Hsla,
}

/// The editable surface for state. See the module docs.
#[must_use]
pub fn editing_surface(
    id: impl Into<ElementId>,
    state: &Entity<RichTextEditorState>,
    style: SurfaceStyle,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id: ElementId = id.into();
    let focus = state.read(cx).focus_handle(cx);
    let focused = focus.is_focused(window);
    let (settings, editable, reconciled, decorations, overlay, show_placeholder) =
        state.update(cx, |s, _| {
            let settings = s.settings;
            let editable = s.editor.is_editable();
            let reconciled = s.reconciled();
            let (decorations, overlay) = s.decorations(style.look, focused && editable);
            let composing = s.marked.is_some();
            let show_placeholder = style.placeholder.is_some()
                && s.editor.read(|cx| can_show_placeholder(cx, composing));
            (
                settings,
                editable,
                reconciled,
                decorations,
                overlay,
                show_placeholder,
            )
        });
    let registry = state.read(cx).registry.clone();

    let links = if editable {
        LinkBehavior::Inert
    } else {
        LinkBehavior::Navigate
    };
    let mut surface = DocumentSurface::new(
        ElementId::Name(format!("{id}-document").into()),
        reconciled.document.clone(),
    )
    .registry(&registry)
    .decorations(decorations)
    .links(links)
    .tasks_read_only(!editable)
    // The caret scrolls a wide table; a stop there would break Escape-then-Tab
    // (upstream renders TableScrollRegionPlugin in RichTextView only).
    .table_tab_stops(false)
    .code_languages(state.read(cx).options.code_languages.iter().cloned());
    if editable {
        let s = state.clone();
        surface = surface.on_task_toggle(move |item, checked, window, cx| {
            let key = key_of(item);
            s.update(cx, |s, cx| {
                s.editor.update(move |cx| {
                    if !cx.has_node(key) {
                        return;
                    }
                    let list = cx.get_parent(key);
                    let check = list.is_some_and(|l| {
                        cx.node(l).node_type() == NodeType::List
                            && cx.list_get_list_type(l) == crate::lexical::ListType::Check
                    });
                    if check {
                        cx.list_item_set_checked(key, Some(checked));
                    } else {
                        set_task_state(
                            cx,
                            key,
                            Some(if checked {
                                TaskState::Checked
                            } else {
                                TaskState::Unchecked
                            }),
                        );
                    }
                });
                s.after_dispatch(window, cx);
            });
        });
    }

    let selector = id.to_string();
    let mut el = div()
        .id(id.clone())
        .debug_selector(move || selector)
        .relative()
        .w_full()
        .key_context(KEY_CONTEXT);
    el.style().min_size.height = Some(style.min_height);
    if !settings.disabled {
        el = el
            .track_focus(&focus.clone().tab_stop(true))
            .cursor(CursorStyle::IBeam);
    } else {
        el = el.cursor(CursorStyle::Arrow);
    }

    macro_rules! on {
        ($el:expr, $action:ty, |$st:ident, $window:ident, $cx:ident| $body:expr) => {{
            let s = state.clone();
            $el.on_action(move |_: &$action, $window: &mut Window, cx: &mut App| {
                let handled = s.update(cx, |$st, $cx| $body);
                if !handled {
                    cx.propagate();
                }
            })
        }};
    }
    use Granularity::{Character, LineBoundary, Word};
    el = on!(el, Left, |st, window, cx| st
        .move_by(Character, true, false, window, cx));
    el = on!(el, Right, |st, window, cx| st
        .move_by(Character, false, false, window, cx));
    el = on!(el, WordLeft, |st, window, cx| st
        .move_by(Word, true, false, window, cx));
    el = on!(el, WordRight, |st, window, cx| st
        .move_by(Word, false, false, window, cx));
    el = on!(el, SelectLeft, |st, window, cx| st
        .move_by(Character, true, true, window, cx));
    el = on!(el, SelectRight, |st, window, cx| st
        .move_by(Character, false, true, window, cx));
    el = on!(el, SelectWordLeft, |st, window, cx| st
        .move_by(Word, true, true, window, cx));
    el = on!(el, SelectWordRight, |st, window, cx| st
        .move_by(Word, false, true, window, cx));
    el = on!(el, Home, |st, window, cx| st.move_by(
        LineBoundary,
        true,
        false,
        window,
        cx
    ));
    el = on!(el, End, |st, window, cx| st.move_by(
        LineBoundary,
        false,
        false,
        window,
        cx
    ));
    el = on!(el, SelectHome, |st, window, cx| st.move_by(
        LineBoundary,
        true,
        true,
        window,
        cx
    ));
    el = on!(el, SelectEnd, |st, window, cx| st.move_by(
        LineBoundary,
        false,
        true,
        window,
        cx
    ));
    el = on!(el, PageUp, |st, window, cx| st
        .move_by_page(false, false, window, cx));
    el = on!(el, PageDown, |st, window, cx| st
        .move_by_page(true, false, window, cx));
    el = on!(el, SelectPageUp, |st, window, cx| st
        .move_by_page(false, true, window, cx));
    el = on!(el, SelectPageDown, |st, window, cx| st
        .move_by_page(true, true, window, cx));
    el = on!(el, ScrollPageUp, |st, window, cx| st
        .scroll_by_page(false, window, cx));
    el = on!(el, ScrollPageDown, |st, window, cx| st
        .scroll_by_page(true, window, cx));
    el = on!(el, Up, |st, window, cx| st
        .move_vertically(true, false, window, cx));
    el = on!(el, Down, |st, window, cx| st
        .move_vertically(false, false, window, cx));
    el = on!(el, SelectUp, |st, window, cx| st
        .move_vertically(true, true, window, cx));
    el = on!(el, SelectDown, |st, window, cx| st
        .move_vertically(false, true, window, cx));
    el = on!(el, DocumentStart, |st, window, cx| st
        .move_to_document_edge(false, false, window, cx));
    el = on!(el, DocumentEnd, |st, window, cx| st
        .move_to_document_edge(true, false, window, cx));
    el = on!(el, SelectDocumentStart, |st, window, cx| st
        .move_to_document_edge(false, true, window, cx));
    el = on!(el, SelectDocumentEnd, |st, window, cx| st
        .move_to_document_edge(true, true, window, cx));
    el = on!(el, SelectAll, |st, window, cx| {
        st.select_all(window, cx);
        true
    });
    el = on!(el, Copy, |st, window, cx| {
        st.copy(false, window, cx);
        true
    });
    el = on!(el, Cut, |st, window, cx| {
        st.copy(true, window, cx);
        true
    });
    el = on!(el, Paste, |st, window, cx| {
        st.paste(window, cx);
        true
    });
    el = el.on_action(
        |_: &ShowCharacterPalette, window: &mut Window, _: &mut App| {
            window.show_character_palette();
        },
    );

    if !settings.disabled {
        let (down, focus_down) = (state.clone(), focus.clone());
        el = el.on_mouse_down(MouseButton::Left, move |event, window, cx| {
            window.focus(&focus_down, cx);
            down.update(cx, |s, cx| {
                s.mouse_down(
                    event.position,
                    event.click_count,
                    event.modifiers.shift,
                    window,
                    cx,
                )
            });
        });
    }

    let placeholder = style
        .placeholder
        .clone()
        .filter(|_| show_placeholder)
        .map(|text| {
            div()
                .absolute()
                .top_0()
                .left_0()
                .text_color(style.placeholder_color)
                .child(text)
                .into_any_element()
        });

    let probe_state = state.clone();
    let paint_state = state.clone();
    let paint_focus = focus.clone();
    let spelling_color = style.spelling_color;
    let overlay = Rc::new(overlay);
    let overlay_canvas = canvas(
        move |bounds, window, cx| {
            let scroller = rustryx_primitives::keyboard::nearest_scroller();
            let s = probe_state.read(cx);
            *s.scroller.borrow_mut() = scroller;
            let focus = s.focus_handle(cx);
            let kind = rustryx_primitives::keyboard::FieldKind {
                text_entry: s.editor.is_editable(),
                ..Default::default()
            };
            rustryx_primitives::keyboard::register_field(&focus, kind, bounds, true, window, cx);
            bounds
        },
        move |_, bounds, window, cx| {
            paint_overlay(&paint_state, &overlay, spelling_color, window, cx);
            let editable = paint_state.read(cx).editor.is_editable();
            if editable && paint_focus.is_focused(window) {
                window.handle_input(
                    &paint_focus,
                    ElementInputHandler::new(bounds, paint_state.clone()),
                    cx,
                );
            }
            // The pointer's drag follows it out of the surface, as a browser's
            // selection does.
            let moved = paint_state.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && e.dragging() {
                    moved.update(cx, |s, cx| s.mouse_drag(e.position, window, cx));
                }
            });
            let released = paint_state.clone();
            window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                    released.update(cx, |s, cx| s.mouse_up(window, cx));
                }
            });
            if paint_state.read(cx).reveal.get() {
                let reveal = paint_state.clone();
                window.defer(cx, move |_, cx| reveal.update(cx, |s, _| s.reveal_caret()));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();

    el.child(surface)
        .children(placeholder)
        .child(overlay_canvas)
        .child(rustryx_primitives::gestures::hit_area::target_probe(
            state.entity_id().as_u64(),
        ))
}

/// The rings on selected blocks, inline decorators and table cells (upstream
/// hrSelected, markdownExtensionSelected, tableCellSelected), and the
/// spelling underline.
fn paint_overlay(
    state: &Entity<RichTextEditorState>,
    overlay: &SelectionOverlay,
    spelling_color: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let theme = rustryx_theme::current(window, cx);
    let t = theme.tokens();
    let rem = window.rem_size();
    let width = t.focus.outline_width.to_pixels(rem);
    let offset = t.focus.outline_offset.to_pixels(rem);
    let color = t.focus.outline_color;
    let style = if t.focus.outline_style.0 == "dashed" {
        BorderStyle::Dashed
    } else {
        BorderStyle::Solid
    };
    let ring = |b: Bounds<Pixels>, grow: Pixels, window: &mut Window| {
        window.paint_quad(quad(
            b.dilate(grow),
            px(0.),
            transparent_black(),
            width,
            color,
            style,
        ));
    };
    let checker = rustryx_primitives::spell::spell_checker(cx);
    let s = state.read(cx);
    let map = s.layout.map.borrow().clone();
    for key in &overlay.nodes {
        if let Some(bounds) = s.registry.block_bounds(node_id(*key)) {
            ring(bounds, width + offset, window);
            continue;
        }
        if let Some((entry, leaf)) = map.leaf(*key)
            && let Some(geo) = s.registry.get(map.entries[entry].id)
        {
            let range = map.entries[entry].leaves[leaf].range.clone();
            for b in geo.layout.range_bounds(range) {
                ring(
                    Bounds::new(b.origin + geo.bounds.origin, b.size),
                    width + offset,
                    window,
                );
            }
        }
    }
    for cell in &overlay.cells {
        // The ring sits inside the cell's box (upstream's tableCellSelected:
        // an outline offset inward by its own width), measured by the cell's
        // probe.
        if let Some(b) = s.registry.block_bounds(node_id(*cell)) {
            ring(b, px(0.), window);
        }
    }
    // Misspelled words, once the surface has had focus.
    let editable = s.editor.is_editable();
    if editable && s.settings.spell_check && s.spell_armed {
        let entries: Vec<_> = map
            .entries
            .iter()
            .filter(|e| e.kind == EntryKind::Prose && !e.text.is_empty())
            .map(|e| {
                (
                    e.id,
                    e.text.clone(),
                    e.leaves.iter().any(|l| l.kind == LeafKind::Box),
                )
            })
            .collect();
        let registry = s.registry.clone();
        let Some(checker) = checker else {
            return;
        };
        for (id, text, _) in entries {
            let errors = state.read(cx).misspellings(&text, checker.as_ref());
            if errors.is_empty() {
                continue;
            }
            let Some(geo) = registry.get(id) else {
                continue;
            };
            for range in errors {
                for b in geo.layout.range_bounds(range) {
                    let b = Bounds::new(b.origin + geo.bounds.origin, b.size);
                    paint_wavy(b, spelling_color, window);
                }
            }
        }
    }
}

/// A wavy underline under rect, as browsers draw a misspelling.
fn paint_wavy(rect: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let y = rect.bottom() - px(1.5);
    let mut path = PathBuilder::stroke(px(1.));
    let step = px(2.);
    let mut x = rect.left();
    let mut up = true;
    path.move_to(point(x, y));
    while x < rect.right() {
        x += step;
        path.line_to(point(x.min(rect.right()), if up { y - px(1.5) } else { y }));
        up = !up;
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
