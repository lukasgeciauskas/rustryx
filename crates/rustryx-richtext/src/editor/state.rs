//! The editing state of one rich text surface: an entity holding the engine's
//! editor, the surface's focus, the geometry of the last frame, the display
//! tree reconciled from the committed state, the IME composition and the
//! pointer's drag. It turns GPUI's input into what Lexical's DOM listeners
//! dispatch (keydown, beforeinput, composition, pointer, clipboard, focus and
//! blur) and does the browser's default action when Lexical leaves a key alone.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardEntry, ClipboardItem, Context, FocusHandle, Focusable, Hsla, Keystroke,
    OperatingSystem, Pixels, Point as GPoint, ScrollHandle, Subscription, Window, point, px,
};
use web_time::Instant;

use super::document::{
    CodeTokens, DocumentMap, LeafKind, ReconcileOptions, Reconciled, TextPos, node_id, reconcile,
};
use super::keys::key_event;
use super::layout::ViewLayout;
use crate::lexical::{
    Alter, BLUR_COMMAND, CAN_REDO_COMMAND, CAN_UNDO_COMMAND, CLICK_COMMAND,
    COMMAND_PRIORITY_CRITICAL, COPY_COMMAND, CUT_COMMAND, ClickEvent, ClipboardEvent, Cx,
    DataTransfer, Editor, EditorState, FOCUS_COMMAND, FocusEvent, Granularity, KEY_DOWN_COMMAND,
    NodeKey, NodeType, PASTE_COMMAND, Point, PointRef, PointType, RangeSelection, Selection,
    TableSelection, Unregister,
};
use crate::surface::{Affinity, Caret, Decoration, NodeId, ParagraphRegistry};

/// The innermost scroller around a surface and where it shows.
pub(crate) type ScrollerSlot = Rc<RefCell<Option<(ScrollHandle, Bounds<Pixels>)>>>;

/// Upstream onChange(editorState, editor).
pub type ChangeFn = Rc<dyn Fn(&EditorState, &Editor, &mut Window, &mut App)>;

/// The MIME type of Lexical's own clipboard JSON.
pub const LEXICAL_MIME: &str = "application/x-lexical-editor";

/// How the surface behaves, set by its component each render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfaceSettings {
    /// Upstream isReadOnly: focusable, selectable and copyable, never changed.
    pub read_only: bool,
    /// Upstream isDisabled: out of the tab order, inert, dimmed by its chrome.
    pub disabled: bool,
    /// Misspelled words are underlined once the surface has had focus.
    pub spell_check: bool,
}

/// The pointer's selection in progress.
#[derive(Clone, Copy, Debug)]
struct Drag {
    /// Where the press landed.
    anchor: TextPos,
    /// The table cell the press landed in, for a cell selection.
    cell: Option<NodeKey>,
    /// A node the press hit (a rule, an inline decorator), clicked on release.
    target: Option<NodeKey>,
    clicks: usize,
    shift: bool,
}

/// What the overlay draws besides the paragraphs' own decorations: rings on
/// selected blocks and inline decorators, and on selected table cells.
#[derive(Clone, Debug, Default)]
pub struct SelectionOverlay {
    /// Node-selected blocks (rules, atomic blocks) and inline boxes.
    pub nodes: Vec<NodeKey>,
    /// Cells of a table selection.
    pub cells: Vec<NodeKey>,
}

/// The selection's look: its color, the caret's.
#[derive(Clone, Copy, Debug)]
pub struct SelectionLook {
    /// The selection highlight.
    pub selection: Hsla,
    /// The caret.
    pub caret: Hsla,
}

/// Facts about the selection a toolbar reads (upstream's toolbar reads them in
/// its update listener).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelectionFacts {
    /// The text formats on at the selection (Lexical's format bits).
    pub format: u32,
    /// The block the selection starts in: "paragraph", "h1".."h6", "quote",
    /// "code", "bullet", "number" or "check".
    pub block_type: String,
    /// Whether the selection is in a link.
    pub is_link: bool,
    /// The link's URL, when it is.
    pub link_url: Option<String>,
    /// The code block's language, when the selection is in one.
    pub code_language: Option<String>,
    /// Whether the selection is collapsed.
    pub collapsed: bool,
    /// Whether there is a selection at all.
    pub has_selection: bool,
}

/// The editing state of one rich text surface. See the module docs.
pub struct RichTextEditorState {
    pub(crate) editor: Editor,
    focus: FocusHandle,
    pub(crate) registry: ParagraphRegistry,
    pub(crate) layout: Rc<ViewLayout>,
    pub(crate) options: ReconcileOptions,
    tokens: RefCell<CodeTokens>,
    reconciled: Option<(EditorState, Reconciled)>,
    /// The IME composition: its paragraph and range.
    pub(crate) marked: Option<(NodeId, Range<usize>)>,
    pub(crate) caret_since: Option<Instant>,
    drag: Option<Drag>,
    pub(crate) settings: SurfaceSettings,
    blur_requested: Rc<Cell<bool>>,
    pub(crate) can_undo: Rc<Cell<bool>>,
    pub(crate) can_redo: Rc<Cell<bool>>,
    /// The innermost scroller around the surface in the last frame.
    pub(crate) scroller: ScrollerSlot,
    /// Scroll the caret into view after the next frame.
    pub(crate) reveal: Rc<Cell<bool>>,
    /// Whether the surface has had focus (spell checking starts then).
    pub(crate) spell_armed: bool,
    /// Misspellings found per paragraph text.
    pub(crate) spelling: RefCell<HashMap<String, Vec<Range<usize>>>>,
    /// Registrations that live as long as the editor (its plugins).
    owned: Vec<Unregister>,
    /// Committed changes the caller has not heard yet (OnChangePlugin).
    pub(crate) changes: Rc<RefCell<Vec<EditorState>>>,
    /// Upstream onChange, set by the component each render.
    pub(crate) on_change: Option<ChangeFn>,
    _subscriptions: Vec<Subscription>,
}

impl Drop for RichTextEditorState {
    fn drop(&mut self) {
        for f in self.owned.drain(..).rev() {
            f();
        }
    }
}

impl Focusable for RichTextEditorState {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Whether the editor shows its placeholder: Lexical's $canShowPlaceholder
/// (one empty, unindented paragraph, nothing being composed).
pub fn can_show_placeholder(cx: &Cx, composing: bool) -> bool {
    if composing {
        return false;
    }
    let root = cx.get_root();
    if !cx.get_text_content(root).is_empty() {
        return false;
    }
    let children = cx.get_children(root);
    if children.len() > 1 {
        return false;
    }
    children.iter().all(|&block| {
        let node = cx.node(block);
        if node.is_decorator() {
            return false;
        }
        if node.is_element() {
            return node.node_type() == NodeType::Paragraph
                && cx.get_indent(block) == 0
                && cx.get_children(block).iter().all(|c| cx.node(*c).is_text());
        }
        true
    })
}

impl RichTextEditorState {
    /// The state of a surface over editor.
    pub fn new(
        editor: Editor,
        options: ReconcileOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        let registry = ParagraphRegistry::new();
        let layout = Rc::new(ViewLayout::new(registry.clone()));
        editor.set_selection_layout(Some(layout.clone()));
        editor.set_headless(false);
        let blur_requested = Rc::new(Cell::new(false));
        editor.set_blur_handler(Some({
            let flag = blur_requested.clone();
            Rc::new(move || flag.set(true))
        }));
        let can_undo = Rc::new(Cell::new(false));
        let can_redo = Rc::new(Cell::new(false));
        let mut owned = Vec::new();
        owned.push(editor.register_command(
            &CAN_UNDO_COMMAND,
            {
                let c = can_undo.clone();
                move |_: &mut Cx, v: &bool| {
                    c.set(*v);
                    false
                }
            },
            COMMAND_PRIORITY_CRITICAL,
        ));
        owned.push(editor.register_command(
            &CAN_REDO_COMMAND,
            {
                let c = can_redo.clone();
                move |_: &mut Cx, v: &bool| {
                    c.set(*v);
                    false
                }
            },
            COMMAND_PRIORITY_CRITICAL,
        ));

        // Key bindings stop a key before element listeners see it, so the
        // surface reads every key first, as Lexical's keydown listener does,
        // and cancels the binding when Lexical prevented the default.
        let weak = cx.weak_entity();
        let keys = cx.intercept_keystrokes({
            let focus = focus.clone();
            move |event, window, cx| {
                if !focus.is_focused(window) {
                    return;
                }
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let stop = state.update(cx, |s, cx| s.key_down(&event.keystroke, window, cx));
                if stop {
                    cx.stop_propagation();
                }
            }
        });
        let on_focus = cx.on_focus(&focus, window, |this, window, cx| {
            this.spell_armed = true;
            this.editor.dispatch_command(&FOCUS_COMMAND, &FocusEvent);
            // Tabbing in puts the caret at the document's start, as a
            // browser's contenteditable does; a press places it itself.
            let none = this.editor.read(|cx| cx.get_selection().is_none());
            if none && this.editor.is_editable() {
                this.editor.update(|cx| {
                    let root = cx.get_root();
                    cx.select_start(root);
                });
            }
            this.touched(cx);
            this.after_dispatch(window, cx);
        });
        let on_blur = cx.on_blur(&focus, window, |this, window, cx| {
            this.drag = None;
            this.editor.dispatch_command(&BLUR_COMMAND, &FocusEvent);
            this.after_dispatch(window, cx);
        });
        RichTextEditorState {
            editor,
            focus,
            registry,
            layout,
            options,
            tokens: RefCell::new(CodeTokens::default()),
            reconciled: None,
            marked: None,
            caret_since: None,
            drag: None,
            settings: SurfaceSettings::default(),
            blur_requested,
            can_undo,
            can_redo,
            scroller: Rc::new(RefCell::new(None)),
            reveal: Rc::new(Cell::new(false)),
            spell_armed: false,
            spelling: RefCell::new(HashMap::new()),
            owned,
            changes: Rc::new(RefCell::new(Vec::new())),
            on_change: None,
            _subscriptions: vec![keys, on_focus, on_blur],
        }
    }

    /// The engine's editor.
    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// Keeps a registration for as long as the editor lives.
    pub fn own(&mut self, unregister: Unregister) {
        self.owned.push(unregister);
    }

    /// The paragraphs' geometry from the last frame.
    pub fn registry(&self) -> &ParagraphRegistry {
        &self.registry
    }

    /// Sets how the surface behaves (each render).
    pub fn set_settings(&mut self, settings: SurfaceSettings) {
        self.settings = settings;
    }

    /// The reconciliation options (each render).
    pub fn set_options(&mut self, options: ReconcileOptions) {
        let languages_changed = !crate::surface::same_languages(
            Some(&self.options.code_languages),
            Some(&options.code_languages),
        );
        let links_changed = self.options.disabled_links != options.disabled_links;
        self.options = options;
        if languages_changed {
            self.tokens.borrow_mut().clear();
        }
        if languages_changed || links_changed {
            self.reconciled = None;
        }
    }

    /// Forgets the display tree, so the next frame draws the state again (a
    /// decorator's renderer changed).
    pub fn invalidate(&mut self) {
        self.reconciled = None;
    }

    /// The display tree and map of the committed state.
    pub fn reconciled(&mut self) -> Reconciled {
        let state = self.editor.get_editor_state();
        let fresh =
            matches!(&self.reconciled, Some((s, _)) if EditorState::same_snapshot(s, &state));
        if !fresh {
            let r = reconcile(&self.editor, &self.options, &self.tokens);
            *self.layout.map.borrow_mut() = r.map.clone();
            self.reconciled = Some((state, r));
        }
        self.reconciled
            .as_ref()
            .map(|(_, r)| r.clone())
            .expect("reconciled")
    }

    pub(crate) fn map(&mut self) -> Rc<DocumentMap> {
        self.reconciled().map
    }

    pub(crate) fn now(cx: &App) -> Instant {
        cx.background_executor().now()
    }

    /// The caret shows solid for a moment after the selection or the text
    /// changes.
    pub(crate) fn touched(&mut self, cx: &mut Context<Self>) {
        self.caret_since = Some(Self::now(cx));
        cx.notify();
    }

    /// After anything that may have dispatched to the editor: a requested
    /// blur, the redraw.
    pub(crate) fn after_dispatch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.blur_requested.replace(false) && self.focus.is_focused(window) {
            window.blur(cx);
        }
        window.invalidate_character_coordinates();
        self.flush_changes(window, cx);
        cx.notify();
    }

    /// Tells the caller about committed changes, after this update.
    pub(crate) fn flush_changes(&mut self, window: &mut Window, cx: &mut App) {
        if self.changes.borrow().is_empty() {
            return;
        }
        let changes: Vec<EditorState> = self.changes.borrow_mut().drain(..).collect();
        let Some(f) = self.on_change.clone() else {
            return;
        };
        let editor = self.editor.clone();
        window.defer(cx, move |window, cx| {
            for state in &changes {
                f(state, &editor, window, cx);
            }
        });
    }

    fn is_apple(cx: &App) -> bool {
        cx.platform_info().os == OperatingSystem::Mac
    }

    // ------------------------------------------------------------------
    // Keys

    /// A key pressed while the surface has focus: Lexical's keydown. Returns
    /// whether the default action is cancelled.
    pub(crate) fn key_down(
        &mut self,
        keystroke: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.marked.is_some() || !self.editor.is_editable() {
            return false;
        }
        let _ = self.reconciled();
        let apple = Self::is_apple(cx);
        let event = key_event(keystroke, apple, false);
        if !matches!(event.key.as_str(), "ArrowUp" | "ArrowDown") {
            self.layout.goal_x.set(None);
        }
        // Lexical's keydown copies a node or table selection itself (its
        // range selections copy on the platform's copy event).
        let modifier = if apple {
            event.meta_key
        } else {
            event.ctrl_key
        };
        let copy_like = modifier
            && !event.alt_key
            && (event.key.eq_ignore_ascii_case("c") || event.key.eq_ignore_ascii_case("x"));
        let captured = copy_like
            .then(|| {
                self.editor.read(|cx| {
                    cx.get_selection()
                        .filter(|s| !matches!(s, Selection::Range(_)))
                        .map(|_| cx.get_clipboard_data_from_selection())
                })
            })
            .flatten();
        self.editor.dispatch_command(&KEY_DOWN_COMMAND, &event);
        let prevented = event.default_prevented();
        if prevented && let Some(data) = captured {
            write_clipboard(&data, cx);
        }
        if prevented {
            self.reveal.set(true);
            self.touched(cx);
        }
        self.after_dispatch(window, cx);
        prevented
    }

    /// The caret moves by granularity (the browser's default for the arrow
    /// keys and Home and End). Returns false when the surface leaves the key
    /// to others (a read-only or disabled surface).
    pub(crate) fn move_by(
        &mut self,
        granularity: Granularity,
        left: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editor.is_editable() {
            return false;
        }
        let _ = self.reconciled();
        self.layout.goal_x.set(None);
        let affinity = self.layout.affinity.clone();
        affinity.set(Affinity::Downstream);
        self.editor.update(move |cx| {
            let Some(sel) = cx.range_selection().cloned() else {
                return;
            };
            // Arrows move visually: left goes back in a left-to-right block and
            // on in a right-to-left one. Home and End go to the line's start and
            // end.
            let backward = if granularity == Granularity::LineBoundary {
                left
            } else {
                left != cx.is_parent_rtl(sel.focus.key)
            };
            if !extend && !sel.is_collapsed() && granularity == Granularity::Character {
                // A plain arrow collapses a selection to its side.
                let (start, end) = if cx.point_is_before(&sel.anchor, &sel.focus) {
                    (sel.anchor, sel.focus)
                } else {
                    (sel.focus, sel.anchor)
                };
                let to = if backward { start } else { end };
                cx.set_selection_point(PointRef::Anchor, to.key, to.offset, to.ty);
                cx.set_selection_point(PointRef::Focus, to.key, to.offset, to.ty);
                sync_format(cx);
                return;
            }
            let alter = if extend { Alter::Extend } else { Alter::Move };
            cx.selection_modify(alter, backward, granularity);
            sync_format(cx);
        });
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
        true
    }

    /// Up and Down: the line above or below at the goal x; on the first or
    /// last line, the line's start or end.
    pub(crate) fn move_vertically(
        &mut self,
        up: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editor.is_editable() {
            return false;
        }
        let _ = self.reconciled();
        let alter = if extend { Alter::Extend } else { Alter::Move };
        self.editor.update(move |cx| {
            if cx.range_selection().is_none() {
                return;
            }
            if !cx.selection_move_vertical(alter, up) {
                cx.selection_modify(alter, up, Granularity::LineBoundary);
            }
            sync_format(cx);
        });
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
        true
    }

    /// PageUp and PageDown (and with Shift, extending): the caret moves by a
    /// page of the nearest scroller (the window without one), at its goal x,
    /// and the scroller scrolls by as much, as a browser's contenteditable
    /// does (Chromium's step: the larger of 87.5% of the visible height and
    /// the height less 40 px). Past the document's first or last line the
    /// caret stops there.
    pub(crate) fn move_by_page(
        &mut self,
        down: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.page(down, Some(extend), window, cx)
    }

    /// macOS's PageUp and PageDown: the nearest scroller scrolls by a page,
    /// the caret staying where it is.
    pub(crate) fn scroll_by_page(
        &mut self,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.page(down, None, window, cx)
    }

    /// A page step; with Some(extend), the caret moves (extending or not).
    fn page(
        &mut self,
        down: bool,
        caret_move: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if caret_move.is_none() {
            let scroller = self.scroller.borrow().clone();
            let Some((handle, visible)) = scroller else {
                return false;
            };
            let step = (visible.size.height * 0.875)
                .max(visible.size.height - px(40.))
                .max(px(1.));
            let offset = handle.offset();
            let max = handle.max_offset();
            let y = if down {
                offset.y - step
            } else {
                offset.y + step
            };
            handle.set_offset(point(offset.x, y.min(px(0.)).max(-max.y)));
            cx.notify();
            return true;
        }
        let extend = caret_move.unwrap_or(false);
        if !self.editor.is_editable() {
            return false;
        }
        let _ = self.reconciled();
        let Some(caret) = self.caret_bounds() else {
            return false;
        };
        let scroller = self.scroller.borrow().clone();
        let visible = match &scroller {
            Some((_, visible)) => visible.size.height,
            None => window.viewport_size().height,
        };
        let step = (visible * 0.875).max(visible - px(40.)).max(px(1.));
        let x = match self.layout.goal_x.get() {
            Some(x) => x,
            None => {
                self.layout.goal_x.set(Some(caret.left()));
                caret.left()
            }
        };
        // The document's extent, so the target lands on its first or last line.
        let all = self.registry.all();
        let (top, bottom) = all
            .iter()
            .fold((None::<Pixels>, None::<Pixels>), |(t, b), (_, g)| {
                (
                    Some(t.map_or(g.bounds.top(), |t: Pixels| t.min(g.bounds.top()))),
                    Some(b.map_or(g.bounds.bottom(), |b: Pixels| b.max(g.bounds.bottom()))),
                )
            });
        let (Some(top), Some(bottom)) = (top, bottom) else {
            return false;
        };
        let center = caret.center().y;
        let target_y = if down { center + step } else { center - step }
            .max(top + px(1.))
            .min(bottom - px(1.));
        let Some((Some(pos), _, affinity)) = self.hit(point(x, target_y)) else {
            return false;
        };
        self.layout.affinity.set(affinity);
        let map = self.map();
        self.editor.update(move |cx| {
            let focus = map.point_at(cx, pos);
            match cx.get_selection().cloned() {
                Some(Selection::Range(r)) if extend => set_range(cx, r.anchor, focus),
                _ => set_range(cx, focus, focus),
            }
        });
        if let Some((handle, _)) = scroller {
            let offset = handle.offset();
            let max = handle.max_offset();
            let y = if down {
                offset.y - step
            } else {
                offset.y + step
            };
            handle.set_offset(point(offset.x, y.min(px(0.)).max(-max.y)));
        }
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
        true
    }

    /// The document's start or end (Ctrl+Home, Cmd+Up).
    pub(crate) fn move_to_document_edge(
        &mut self,
        end: bool,
        extend: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editor.is_editable() {
            return false;
        }
        self.layout.goal_x.set(None);
        self.editor.update(move |cx| {
            let root = cx.get_root();
            let anchor = cx.range_selection().map(|s| s.anchor);
            if end {
                cx.select_end(root);
            } else {
                cx.select_start(root);
            }
            if extend && let Some(a) = anchor {
                cx.set_selection_point(PointRef::Anchor, a.key, a.offset, a.ty);
            }
        });
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
        true
    }

    /// Selects the whole document: a read-only surface's Cmd+A (an editable
    /// one goes through Lexical's SELECT_ALL_COMMAND).
    pub(crate) fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.disabled {
            return;
        }
        self.editor.update(|cx| cx.select_all_root());
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    // ------------------------------------------------------------------
    // Clipboard

    /// The Copy and Cut commands: Lexical's COPY_COMMAND or CUT_COMMAND with
    /// a clipboard event, its data written to the platform clipboard (the
    /// plain text, and Lexical's JSON and the HTML in the entry's metadata).
    pub fn copy(&mut self, cut: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.disabled {
            return;
        }
        let has_selection = self.editor.read(|cx| match cx.get_selection() {
            Some(Selection::Range(r)) => !r.is_collapsed(),
            Some(_) => true,
            None => false,
        });
        if !has_selection {
            return;
        }
        let event = ClipboardEvent::default();
        if cut && self.editor.is_editable() {
            self.editor.dispatch_command(&CUT_COMMAND, &event);
        } else {
            self.editor.dispatch_command(&COPY_COMMAND, &event);
        }
        let data = event.clipboard_data.borrow().clone();
        write_clipboard(&data, cx);
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    /// The Paste command: Lexical's PASTE_COMMAND with the platform
    /// clipboard's text, and Lexical's JSON when an editor copied it.
    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor.is_editable() {
            return;
        }
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let data = read_clipboard(&item);
        if data.types().is_empty() {
            return;
        }
        let event = ClipboardEvent::new(data);
        self.editor.dispatch_command(&PASTE_COMMAND, &event);
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    // ------------------------------------------------------------------
    // Pointer

    /// What a window point hits: a block that draws no text (a rule, an
    /// atomic block), else the nearest paragraph position and the inline
    /// decorator under it, if any.
    pub(crate) fn hit(
        &mut self,
        position: GPoint<Pixels>,
    ) -> Option<(Option<TextPos>, Option<NodeKey>, Affinity)> {
        let map = self.map();
        for slot in &map.slots {
            if self
                .registry
                .block_bounds(node_id(slot.key))
                .is_some_and(|b| b.contains(&position))
            {
                let pos = (slot.next_entry < map.entries.len()).then_some(TextPos {
                    entry: slot.next_entry,
                    offset: 0,
                });
                return Some((pos, Some(slot.key), Affinity::Downstream));
            }
        }
        let (id, geo) = self.registry.hit(position)?;
        let entry = map.entry_index(id)?;
        let (offset, affinity) = geo.offset_for_point(position);
        let pos = TextPos { entry, offset };
        // An inline decorator under the pointer.
        let target = map.entries[entry]
            .leaves
            .iter()
            .filter(|l| l.kind == LeafKind::Box)
            .find(|l| {
                geo.layout
                    .range_bounds(l.range.clone())
                    .iter()
                    .any(|b| Bounds::new(b.origin + geo.bounds.origin, b.size).contains(&position))
            })
            .map(|l| l.key);
        Some((Some(pos), target, affinity))
    }

    fn cell_of(map: &DocumentMap, entry: usize) -> Option<NodeKey> {
        map.cells
            .iter()
            .find(|(_, range)| range.contains(&entry))
            .map(|(k, _)| *k)
    }

    /// A press: the caret (or a word, a paragraph, an extended selection) at
    /// the point.
    pub(crate) fn mouse_down(
        &mut self,
        position: GPoint<Pixels>,
        clicks: usize,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.disabled {
            return;
        }
        self.layout.goal_x.set(None);
        let map = self.map();
        let Some((pos, target, affinity)) = self.hit(position) else {
            return;
        };
        self.layout.affinity.set(affinity);
        let block_target = target.filter(|t| map.leaf(*t).is_none());
        if let Some(pos) = pos.filter(|_| block_target.is_none()) {
            let cell = Self::cell_of(&map, pos.entry);
            let entry = map.entries[pos.entry].clone();
            let layout = self.registry.get(entry.id).map(|g| g.layout.clone());
            let map2 = map.clone();
            self.editor.update(move |cx| {
                let range = match (clicks, &layout) {
                    (2, Some(layout)) => Some(layout.word_range(pos.offset)),
                    (n, _) if n >= 3 => Some(0..entry.len()),
                    _ => None,
                };
                if let Some(range) = range {
                    let a = map2.point_at(
                        cx,
                        TextPos {
                            entry: pos.entry,
                            offset: range.start,
                        },
                    );
                    let f = map2.point_at(
                        cx,
                        TextPos {
                            entry: pos.entry,
                            offset: range.end,
                        },
                    );
                    set_range(cx, a, f);
                    return;
                }
                let point = map2.point_at(cx, pos);
                match cx.get_selection().cloned() {
                    Some(Selection::Range(r)) if shift => set_range(cx, r.anchor, point),
                    _ => set_range(cx, point, point),
                }
            });
            self.drag = Some(Drag {
                anchor: pos,
                cell,
                target,
                clicks,
                shift,
            });
        } else {
            self.drag = Some(Drag {
                anchor: pos.unwrap_or(TextPos {
                    entry: 0,
                    offset: 0,
                }),
                cell: None,
                target: block_target,
                clicks,
                shift,
            });
        }
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    /// The pointer moves with the button down: the selection extends to it,
    /// and across table cells it becomes a cell selection
    /// (applyTableHandlers' pointer move).
    pub(crate) fn mouse_drag(
        &mut self,
        position: GPoint<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag else {
            return;
        };
        if drag.target.is_some_and(|t| self.map().leaf(t).is_none()) {
            return;
        }
        let map = self.map();
        let Some((Some(pos), _, affinity)) = self.hit(position) else {
            return;
        };
        self.layout.affinity.set(affinity);
        let cell = Self::cell_of(&map, pos.entry);
        // After a double or triple click the drag extends by words or
        // paragraphs (the browser's selection granularity): the selection
        // covers the word (paragraph) pressed and the one under the pointer.
        let granular = (drag.clicks >= 2).then(|| {
            let range = |p: TextPos| -> (TextPos, TextPos) {
                let entry = &map.entries[p.entry];
                let r = if drag.clicks >= 3 {
                    0..entry.len()
                } else {
                    self.registry
                        .get(entry.id)
                        .map(|g| g.layout.word_range(p.offset))
                        .unwrap_or(p.offset..p.offset)
                };
                (
                    TextPos {
                        entry: p.entry,
                        offset: r.start,
                    },
                    TextPos {
                        entry: p.entry,
                        offset: r.end,
                    },
                )
            };
            let (a_start, a_end) = range(drag.anchor);
            let (p_start, p_end) = range(pos);
            if p_start < a_start {
                (a_end, p_start)
            } else {
                (a_start, p_end.max(a_end))
            }
        });
        let map2 = map.clone();
        self.editor.update(move |cx| {
            if let (Some(a), Some(b)) = (drag.cell, cell)
                && a != b
                && let (Some(ta), Some(tb)) = (cx.find_table_node(a), cx.find_table_node(b))
                && ta == tb
            {
                let mut ts = TableSelection::new();
                ts.set(ta, a, b);
                cx.set_selection(Some(Selection::Table(ts)));
                return;
            }
            if let Some((anchor, focus)) = granular {
                let anchor = map2.point_at(cx, anchor);
                let focus = map2.point_at(cx, focus);
                set_range(cx, anchor, focus);
                return;
            }
            let anchor = map2.point_at(cx, drag.anchor);
            let focus = map2.point_at(cx, pos);
            let anchor = match cx.get_selection() {
                Some(Selection::Range(r)) if drag.shift => r.anchor,
                _ => anchor,
            };
            set_range(cx, anchor, focus);
        });
        self.drag = Some(Drag {
            target: None,
            ..drag
        });
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    /// The press ends: a click (Lexical's CLICK_COMMAND, which selects a rule
    /// or a Markdown plugin node).
    pub(crate) fn mouse_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let target = drag.target.or_else(|| {
            let map = self.map();
            self.editor.read(|cx| match cx.get_selection() {
                Some(Selection::Range(r)) => {
                    let _ = &map;
                    Some(cx.point_node(&r.focus))
                }
                _ => None,
            })
        });
        let event = ClickEvent {
            target,
            detail: drag.clicks as u32,
            shift_key: drag.shift,
            ..ClickEvent::default()
        };
        self.editor.dispatch_command(&CLICK_COMMAND, &event);
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    // ------------------------------------------------------------------
    // Drawing

    /// The focus paragraph of the selection and its position, if any.
    pub(crate) fn focus_pos(&mut self) -> Option<TextPos> {
        let map = self.map();
        self.editor.read(|cx| match cx.get_selection() {
            Some(Selection::Range(r)) => map.pos_of_point(&r.focus),
            _ => None,
        })
    }

    /// The selection's rectangle on screen, from the last frame: the caret's
    /// for a collapsed selection (a toolbar anchors its link popover here).
    pub fn selection_bounds(&mut self) -> Option<Bounds<Pixels>> {
        let map = self.map();
        let (start, end) = self.editor.read(|cx| match cx.get_selection() {
            Some(Selection::Range(r)) => {
                Some((map.pos_of_point(&r.anchor)?, map.pos_of_point(&r.focus)?))
            }
            _ => None,
        })?;
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        let mut rects = Vec::new();
        for (entry, e) in map
            .entries
            .iter()
            .enumerate()
            .take(end.entry + 1)
            .skip(start.entry)
        {
            let Some(geo) = self.registry.get(e.id) else {
                continue;
            };
            let from = if entry == start.entry {
                start.offset
            } else {
                0
            };
            let to = if entry == end.entry {
                end.offset
            } else {
                e.len()
            };
            if from == to {
                rects.push(geo.caret_bounds(from, self.layout.affinity.get()));
            } else {
                rects.extend(geo.selection_rects(from..to));
            }
        }
        rects.into_iter().reduce(|a, b| a.union(&b))
    }

    /// The paragraphs' selection, caret and composition, and what the overlay
    /// rings.
    pub(crate) fn decorations(
        &mut self,
        look: SelectionLook,
        show_caret: bool,
    ) -> (Rc<HashMap<NodeId, Decoration>>, SelectionOverlay) {
        let map = self.map();
        let mut out: HashMap<NodeId, Decoration> = HashMap::new();
        let mut overlay = SelectionOverlay::default();
        let since = self.caret_since;
        let affinity = self.layout.affinity.get();
        self.editor.read(|cx| match cx.get_selection() {
            Some(Selection::Range(r)) => {
                let (Some(a), Some(f)) = (map.pos_of_point(&r.anchor), map.pos_of_point(&r.focus))
                else {
                    return;
                };
                let (start, end) = if a <= f { (a, f) } else { (f, a) };
                if start != end {
                    for (entry, e) in map
                        .entries
                        .iter()
                        .enumerate()
                        .take(end.entry + 1)
                        .skip(start.entry)
                    {
                        let from = if entry == start.entry {
                            start.offset
                        } else {
                            0
                        };
                        let to = if entry == end.entry {
                            end.offset
                        } else {
                            e.len()
                        };
                        if from < to {
                            out.entry(e.id).or_default().selection =
                                Some((from..to, look.selection));
                        }
                    }
                    // Inline decorators inside the range ring as selected.
                    for node in cx.selection_nodes_of(&Selection::Range(r.clone())) {
                        if cx.node(node).is_decorator() {
                            overlay.nodes.push(node);
                        }
                    }
                } else if show_caret {
                    let e = &map.entries[f.entry];
                    out.entry(e.id).or_default().caret = Some(Caret {
                        offset: f.offset,
                        affinity,
                        color: look.caret,
                        since,
                    });
                }
            }
            Some(Selection::Node(ns)) => {
                overlay.nodes = ns
                    .keys()
                    .iter()
                    .copied()
                    .filter(|k| cx.has_node(*k))
                    .collect();
            }
            Some(Selection::Table(ts)) => {
                overlay.cells = cx
                    .table_selection_get_nodes(ts)
                    .into_iter()
                    .filter(|k| cx.node(*k).node_type() == NodeType::TableCell)
                    .collect();
            }
            None => {}
        });
        if let Some((id, range)) = &self.marked {
            out.entry(*id).or_default().marked = Some(range.clone());
        }
        (Rc::new(out), overlay)
    }

    /// Facts about the selection a toolbar reads.
    pub fn selection_facts(&self) -> SelectionFacts {
        self.editor.read(selection_facts)
    }

    /// Whether the editor can undo and redo (from history's CAN_UNDO_COMMAND
    /// and CAN_REDO_COMMAND).
    pub fn history_state(&self) -> (bool, bool) {
        (self.can_undo.get(), self.can_redo.get())
    }

    /// The caret's rectangle on screen in the last frame.
    pub(crate) fn caret_bounds(&mut self) -> Option<Bounds<Pixels>> {
        let pos = self.focus_pos()?;
        let map = self.map();
        let geo = self.registry.get(map.entries.get(pos.entry)?.id)?;
        Some(geo.caret_bounds(pos.offset, self.layout.affinity.get()))
    }

    /// Scrolls the nearest scroller so the caret shows (Lexical scrolls the
    /// selection into view after an update).
    pub(crate) fn reveal_caret(&mut self) {
        if !self.reveal.replace(false) {
            return;
        }
        let Some(caret) = self.caret_bounds().or_else(|| self.selection_bounds()) else {
            return;
        };
        let margin = px(4.);
        let scroller = self.scroller.borrow().clone();
        if let Some((handle, visible)) = scroller {
            let offset = handle.offset();
            let dy = if caret.top() < visible.top() + margin {
                caret.top() - visible.top() - margin
            } else if caret.bottom() > visible.bottom() - margin {
                caret.bottom() - visible.bottom() + margin
            } else {
                px(0.)
            };
            if dy != px(0.) {
                handle.set_offset(point(offset.x, offset.y - dy));
            }
        }
        // A caret in a wide table scrolls the table's region sideways.
        if let Some(handle) = self.caret_table_scroll() {
            let visible = handle.bounds();
            let offset = handle.offset();
            let max = handle.max_offset();
            let dx = if caret.left() < visible.left() + margin {
                caret.left() - visible.left() - margin
            } else if caret.right() > visible.right() - margin {
                caret.right() - visible.right() + margin
            } else {
                px(0.)
            };
            if dx != px(0.) {
                let x = (offset.x - dx).min(px(0.)).max(-max.x);
                handle.set_offset(point(x, offset.y));
            }
        }
    }

    /// The scroll region of the table the caret is in, if any.
    fn caret_table_scroll(&mut self) -> Option<ScrollHandle> {
        let pos = self.focus_pos()?;
        let map = self.map();
        let cell = Self::cell_of(&map, pos.entry)?;
        let table = self.editor.read(|cx| cx.find_table_node(cell))?;
        self.registry.table_scroll(node_id(table))
    }

    /// The misspelled ranges in a paragraph's text, found with checker and
    /// kept per text.
    pub(crate) fn misspellings(
        &self,
        text: &str,
        checker: &dyn rustryx_primitives::spell::SpellChecker,
    ) -> Vec<Range<usize>> {
        if !self.settings.spell_check || !self.spell_armed || text.is_empty() {
            return Vec::new();
        }
        if let Some(found) = self.spelling.borrow().get(text) {
            return found.clone();
        }
        let errors = checker.check(text);
        let mut cache = self.spelling.borrow_mut();
        if cache.len() > 512 {
            cache.clear();
        }
        cache.insert(text.to_string(), errors.clone());
        errors
    }

    /// Clears the spelling cache (a word added to the dictionary).
    pub(crate) fn forget_spelling(&self) {
        self.spelling.borrow_mut().clear();
    }

    /// The prose entry the selection's focus is in, for the IME.
    pub(crate) fn ime_entry(&mut self) -> Option<(usize, Rc<DocumentMap>)> {
        let map = self.map();
        if let Some((id, _)) = &self.marked {
            return map.entry_index(*id).map(|e| (e, map));
        }
        let pos = self.focus_pos()?;
        Some((pos.entry, map))
    }
}

/// Sets a range selection from anchor to focus, its format and style taken
/// from where it lands (Lexical's selectionchange listener).
pub(crate) fn set_range(cx: &mut Cx, anchor: Point, focus: Point) {
    if let Some(Selection::Range(old)) = cx.get_selection()
        && old.anchor.is(&anchor)
        && old.focus.is(&focus)
    {
        return;
    }
    cx.set_selection(Some(Selection::Range(RangeSelection::new(anchor, focus))));
    sync_format(cx);
}

/// A collapsed selection's format and style follow the text it sits in, as
/// Lexical's selectionchange listener sets them.
pub(crate) fn sync_format(cx: &mut Cx) {
    let Some(sel) = cx.range_selection().cloned() else {
        return;
    };
    if !sel.is_collapsed() {
        return;
    }
    let (format, style) = match sel.anchor.ty {
        PointType::Text => match cx.node(sel.anchor.key).text() {
            Some(t) => (t.format, t.style.clone()),
            None => return,
        },
        PointType::Element => {
            let root = cx.get_root();
            if cx.get_text_content(root).is_empty() && cx.get_children_size(root) <= 1 {
                return;
            }
            let node = cx.node(sel.anchor.key);
            match node.element() {
                Some(e) if node.node_type() == NodeType::Paragraph && e.size == 0 => {
                    (e.text_format, e.text_style.clone())
                }
                _ => (0, String::new()),
            }
        }
    };
    if let Some(r) = cx.range_selection_mut()
        && (r.format != format || r.style != style)
    {
        r.format = format;
        r.style = style;
    }
}

/// The facts a toolbar reads from a selection.
pub fn selection_facts(cx: &Cx) -> SelectionFacts {
    let mut facts = SelectionFacts {
        block_type: "paragraph".into(),
        collapsed: true,
        ..SelectionFacts::default()
    };
    let Some(selection) = cx.get_selection() else {
        return facts;
    };
    facts.has_selection = true;
    facts.collapsed = selection.is_collapsed();
    let anchor = match selection {
        Selection::Range(r) => {
            facts.format = r.format;
            cx.point_node(&r.anchor)
        }
        Selection::Node(n) => match n.keys().first() {
            Some(k) => *k,
            None => return facts,
        },
        Selection::Table(t) => {
            let Some((a, _)) = selection.start_end_points() else {
                return facts;
            };
            let _ = t;
            cx.point_node(&a)
        }
    };
    if let Some(link) = cx.find_matching_parent(anchor, |cx, k| {
        matches!(cx.node(k).node_type(), NodeType::Link | NodeType::AutoLink)
    }) {
        facts.is_link = true;
        facts.link_url = Some(cx.link_get_url(link).to_string());
    }
    let element = if anchor.is_root() {
        anchor
    } else {
        cx.find_matching_parent(anchor, |cx, k| {
            let p = cx.get_parent(k);
            p.is_some_and(|p| cx.is_root_or_shadow_root(Some(p)))
        })
        .unwrap_or(anchor)
    };
    let node = cx.node(element);
    facts.block_type = match node.node_type() {
        NodeType::Heading => match node.ext() {
            crate::lexical::NodeExt::Heading(tag) => format!("h{}", *tag as u8 + 1),
            _ => "h1".into(),
        },
        NodeType::Quote => "quote".into(),
        NodeType::Code => {
            facts.code_language = cx.code_get_language(element).map(str::to_string);
            "code".into()
        }
        NodeType::List => {
            // The innermost list holding the selection.
            let list = cx
                .find_matching_parent(anchor, |cx, k| cx.node(k).node_type() == NodeType::List)
                .unwrap_or(element);
            match cx.list_get_list_type(list) {
                crate::lexical::ListType::Bullet => "bullet".into(),
                crate::lexical::ListType::Number => "number".into(),
                crate::lexical::ListType::Check => "check".into(),
            }
        }
        _ => "paragraph".into(),
    };
    facts
}

/// The data a copy writes, on the platform clipboard: the plain text, with
/// Lexical's JSON and the HTML in the entry's metadata so another editor can
/// paste it whole. GPUI's clipboard carries text and images: the HTML another
/// app copies does not reach a paste.
pub fn write_clipboard(data: &DataTransfer, cx: &mut App) {
    let text = data.get_data("text/plain");
    let mut meta = serde_json::Map::new();
    for mime in [LEXICAL_MIME, "text/html"] {
        let value = data.get_data(mime);
        if !value.is_empty() {
            meta.insert(mime.to_string(), serde_json::Value::String(value));
        }
    }
    let item = if meta.is_empty() {
        ClipboardItem::new_string(text)
    } else {
        ClipboardItem::new_string_with_metadata(text, serde_json::Value::Object(meta).to_string())
    };
    cx.write_to_clipboard(item);
}

/// A platform clipboard entry as the DataTransfer a paste reads.
pub fn read_clipboard(item: &ClipboardItem) -> DataTransfer {
    let mut data = DataTransfer::new();
    for entry in item.entries() {
        if let ClipboardEntry::String(s) = entry {
            if let Some(meta) = s.metadata.as_deref()
                && let Ok(serde_json::Value::Object(map)) = serde_json::from_str(meta)
            {
                for (mime, value) in map {
                    if let serde_json::Value::String(v) = value
                        && (mime == LEXICAL_MIME || mime == "text/html")
                    {
                        data.set_data(&mime, &v);
                    }
                }
            }
            data.set_data("text/plain", s.text());
            break;
        }
    }
    data
}
