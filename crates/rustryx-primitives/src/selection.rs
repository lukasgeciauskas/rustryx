//! Selecting and copying the text an app shows, as a browser's page lets its reader.
//!
//! A canvas has no selection of its own: GPUI paints glyphs, and nothing in them can be
//! dragged over. [`selection_area`] gives the text painted inside it back to the pointer
//! and the keyboard:
//!
//! - **Press on text and drag** to select from there to the text nearest the pointer, across
//!   paragraphs, table cells and rows. **Double click** selects a word, **triple click** a
//!   whole text, **Shift+click** extends the selection to the click.
//! - **Ctrl/Cmd+C** copies it and **Ctrl/Cmd+A** selects all the area's text, unless a text
//!   field is being typed in (its own selection and shortcuts win).
//! - What is copied reads as a browser's copy does: a line break between two texts, a tab
//!   between a table row's cells (so rows paste into a spreadsheet), all of a text that was
//!   cut with an ellipsis when the selection reaches its end.
//! - The pointer is an I-beam over text that can be selected.
//!
//! What is selectable follows GPUI's fork (patch R54): every text a text element paints,
//! except a control's (the roles of buttons, tabs, menu items, options, checkboxes,
//! switches, sliders and text fields) and whatever `user_select(false)` keeps out
//! (`user-select: none`); `user_select(true)` lets a control's text back in.
//!
//! A selection is of texts, not of places: it scrolls and moves with them. It reaches as
//! far as what is drawn, so in a windowed table it holds the rows that are built: copying
//! a whole long table is an export's job, not a selection's.
//!
//! A press beside text lets the selection go; a press on a control leaves it, so a button
//! can act on what is selected.
//!
//! A drag that selected text is not a click: the release is kept from the elements under
//! it, as upstream guards a row's activation with `getSelection()`.
//!
//! One area usually wraps a window's whole content. Text drawn in a layer above the tree
//! (a popover, a dialog) is painted outside it, so a layer that wants its text selectable
//! wraps its own content in an area of its own.

use std::cell::RefCell;
use std::panic::Location;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, CursorStyle, DispatchPhase, Element, ElementId,
    GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TextPosition, Window,
    px,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::gestures::selection_lock::any_selection_locked;
use crate::hotkeys::{Hotkey, hotkeys};

/// How far a press travels before it is a drag that selects.
const DRAG_SLOP: Pixels = px(3.);

/// Wraps `child` so the text painted inside it can be selected and copied; `color` is
/// painted behind what is selected. See the module's notes.
#[track_caller]
pub fn selection_area(
    id: impl Into<ElementId>,
    color: Hsla,
    child: impl IntoElement,
) -> SelectionArea {
    let area: Rc<RefCell<Option<GlobalElementId>>> = Rc::default();
    let (copy, all) = (area.clone(), area.clone());
    let shortcuts = [
        Hotkey::new("mod+c", move |_, window, cx| {
            if let Some(area) = copy.borrow().as_ref() {
                copy_selection(area, window, cx);
            }
        }),
        Hotkey::new("mod+a", move |_, window, _| {
            if let Some(area) = all.borrow().as_ref() {
                select_all(area, color, window);
            }
        }),
    ];
    SelectionArea {
        id: id.into(),
        color,
        child: hotkeys(shortcuts, child).into_any_element(),
        area,
        source: Location::caller(),
    }
}

/// Copies the area's selection to the clipboard; `false` when it has none. What a "Copy"
/// menu item calls.
pub fn copy_selection(area: &GlobalElementId, window: &Window, cx: &mut App) -> bool {
    let selected = window
        .text_selection()
        .is_some_and(|selection| selection.is_in(area) && !selection.is_collapsed());
    let Some(text) = selected.then(|| window.selected_text()).flatten() else {
        return false;
    };
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    true
}

/// Selects all the selectable text the area painted.
pub fn select_all(area: &GlobalElementId, color: Hsla, window: &mut Window) {
    if let Some((first, last)) = window.text_range(area) {
        window.select_text(area, first, last, color);
    }
}

/// Whether the window has a selection that holds text: what a row's activation checks
/// before it takes a click, as upstream checks `getSelection()`.
pub fn has_selection(window: &Window) -> bool {
    window
        .text_selection()
        .is_some_and(|selection| !selection.is_collapsed())
}

/// The element [`selection_area`] returns. It takes its child's box.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
pub struct SelectionArea {
    id: ElementId,
    color: Hsla,
    child: AnyElement,
    /// The element's global id, for the shortcuts' handlers.
    area: Rc<RefCell<Option<GlobalElementId>>>,
    source: &'static Location<'static>,
}

/// A press that may become a selection.
#[derive(Clone, Copy)]
struct Press {
    origin: Point<Pixels>,
    /// What the press itself took: a place, or the ends of the word or the text a double
    /// or triple click selected, which a drag keeps selected whichever way it goes.
    anchor: (TextPosition, TextPosition),
    /// It has selected: by travelling past the slop, or by a double or triple click.
    selected: bool,
    /// It has travelled past the slop.
    dragged: bool,
}

#[derive(Default)]
struct AreaState {
    press: Option<Press>,
    /// The pointer is over text that can be selected.
    over_text: bool,
}

/// The word of `text` that holds the byte `index`, or the whole text for one without
/// words there.
fn word_at(text: &str, index: usize) -> (usize, usize) {
    text.split_word_bound_indices()
        .map(|(start, word)| (start, start + word.len()))
        .find(|(start, end)| (*start..*end).contains(&index))
        .or_else(|| {
            // At the very end: the last word.
            text.split_word_bound_indices()
                .next_back()
                .map(|(start, word)| (start, start + word.len()))
        })
        .unwrap_or((0, text.len()))
}

impl Element for SelectionArea {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        Some(self.source)
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        // Under its child's hitboxes: a control's cursor wins over the I-beam.
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.child.prepaint(window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = id.expect("a selection area has an element id").clone();
        *self.area.borrow_mut() = Some(area.clone());
        let state = window.with_element_state::<Rc<RefCell<AreaState>>, _>(&area, |state, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let color = self.color;
        {
            let state = state.borrow();
            if state.over_text || state.press.is_some_and(|press| press.selected) {
                window.set_cursor_style(CursorStyle::IBeam, hitbox);
            }
        }

        // In the capture phase, so it hears a press before the elements around the text
        // do anything with it (a table row stops its presses).
        window.on_mouse_event({
            let (area, state, hitbox) = (area.clone(), state.clone(), hitbox.clone());
            move |event: &MouseDownEvent, phase, window, _| {
                // A hold that does something (a slider's thumb, a stepper's repeat) locks
                // selection while it lasts (upstream's selection lock).
                if phase != DispatchPhase::Capture
                    || event.button != MouseButton::Left
                    || !hitbox.is_hovered(window)
                    || any_selection_locked()
                {
                    return;
                }
                let own = window
                    .text_selection()
                    .filter(|selection| selection.is_in(&area))
                    .cloned();
                // Shift extends what is selected to the press.
                if let (true, Some(selection)) = (event.modifiers.shift, own.as_ref())
                    && let Some(focus) = window.closest_text_position(&area, event.position)
                {
                    let anchor = selection.anchor();
                    window.select_text(&area, anchor, focus, color);
                    state.borrow_mut().press = Some(Press {
                        origin: event.position,
                        anchor: (anchor, anchor),
                        selected: true,
                        dragged: false,
                    });
                    return;
                }
                let Some(at) = window.text_position_at(&area, event.position) else {
                    // Beside the text the selection goes, as a browser's does, unless
                    // the press is a control's: a button acts on what is selected.
                    if own.is_some() && !window.is_unselectable_at(&area, event.position) {
                        window.clear_text_selection();
                    }
                    state.borrow_mut().press = None;
                    return;
                };
                let whole = window.painted_text(at.run).unwrap_or_default();
                let range = match event.click_count {
                    0 | 1 => None,
                    2 => Some(word_at(&whole, at.index)),
                    _ => Some((0, whole.len())),
                };
                match range {
                    Some((start, end)) => {
                        let (anchor, focus) = (
                            TextPosition { index: start, ..at },
                            TextPosition { index: end, ..at },
                        );
                        window.select_text(&area, anchor, focus, color);
                        state.borrow_mut().press = Some(Press {
                            origin: event.position,
                            anchor: (anchor, focus),
                            selected: true,
                            dragged: false,
                        });
                    }
                    None => {
                        if own.is_some() {
                            window.clear_text_selection();
                        }
                        state.borrow_mut().press = Some(Press {
                            origin: event.position,
                            anchor: (at, at),
                            selected: false,
                            dragged: false,
                        });
                    }
                }
            }
        });

        self.child.paint(window, cx);

        window.on_mouse_event({
            let (area, state, hitbox) = (area.clone(), state.clone(), hitbox.clone());
            move |event: &MouseMoveEvent, phase, window, _| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let press = state.borrow().press;
                let Some(press) = press else {
                    // The I-beam follows the pointer on and off text.
                    let over = hitbox.is_hovered(window)
                        && window.text_position_at(&area, event.position).is_some();
                    if state.borrow().over_text != over {
                        state.borrow_mut().over_text = over;
                        window.refresh();
                    }
                    return;
                };
                if event.pressed_button != Some(MouseButton::Left) || any_selection_locked() {
                    // Released where no release was heard, or a hold took the press.
                    state.borrow_mut().press = None;
                    return;
                }
                let travelled = event.position - press.origin;
                if !press.dragged && travelled.x.abs().max(travelled.y.abs()) < DRAG_SLOP {
                    return;
                }
                if let Some(focus) = window.closest_text_position(&area, event.position) {
                    // What the press took stays selected: the drag extends from its far
                    // end.
                    let (start, end) = press.anchor;
                    let before_start = window
                        .compare_text_positions(&area, focus, start)
                        .is_some_and(std::cmp::Ordering::is_lt);
                    let after_end = window
                        .compare_text_positions(&area, focus, end)
                        .is_some_and(std::cmp::Ordering::is_gt);
                    let (anchor, focus) = match (before_start, after_end) {
                        (true, _) => (end, focus),
                        (false, true) => (start, focus),
                        (false, false) => (start, end),
                    };
                    window.select_text(&area, anchor, focus, color);
                    if let Some(press) = state.borrow_mut().press.as_mut() {
                        press.selected = true;
                        press.dragged = true;
                    }
                }
            }
        });
        // After the child's listeners, so in the capture phase it hears a release after
        // they have let go of their pressed states, and before any click is made of it.
        window.on_mouse_event({
            let state = state.clone();
            move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                    return;
                }
                let press = state.borrow_mut().press.take();
                if press.is_some_and(|press| press.selected) && has_selection(window) {
                    // A drag that selected text is not a click.
                    cx.stop_propagation();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::word_at;

    #[test]
    fn a_double_click_takes_the_word_under_it() {
        let text = "Net +1,204.50 USD today";
        let word = |index: usize| {
            let (start, end) = word_at(text, index);
            &text[start..end]
        };
        assert_eq!(word(0), "Net");
        assert_eq!(word(2), "Net");
        assert_eq!(word(3), " ");
        // A number keeps its separators.
        assert_eq!(word(7), "1,204.50");
        assert_eq!(word(15), "USD");
        assert_eq!(word(text.len()), "today");
        assert_eq!(word_at("", 0), (0, 0));
    }
}
