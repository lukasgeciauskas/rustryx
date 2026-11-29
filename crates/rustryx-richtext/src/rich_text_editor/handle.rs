//! The imperative handle (upstream RichTextEditorRef, EditorRefBridge): focus,
//! clear and read the editor without a plugin of one's own; and the context a
//! toolbar inside the editor reads (upstream's toolbar reads the composer's
//! editor).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{App, Bounds, ElementId, Entity, Focusable as _, Pixels, Window};

use crate::editor::{RichTextEditorState, SelectionFacts};
use crate::lexical::{Command, Cx, Editor, EditorState};
use crate::markdown::lexical_markdown::Transformer;
use crate::markdown::source::export_markdown_keeping_source;

/// Upstream EMPTY_EDITOR_STATE_JSON: a root holding one empty paragraph.
pub const EMPTY_EDITOR_STATE_JSON: &str = r#"{"root":{"children":[{"children":[],"direction":null,"format":"","indent":0,"type":"paragraph","version":1}],"direction":null,"format":"","indent":0,"type":"root","version":1}}"#;

/// What the handle shares with its editor's render.
#[derive(Default)]
pub(crate) struct HandleShared {
    pub editable: Cell<bool>,
    pub transformers: RefCell<Vec<Transformer>>,
    pub editor: RefCell<Option<Editor>>,
}

/// A RichTextEditor's (or RichTextView's) handle: the editor's state and what
/// the imperative API reads. Clone it freely.
#[derive(Clone)]
pub struct RichTextEditorHandle {
    state: Entity<RichTextEditorState>,
    pub(crate) shared: Rc<HandleShared>,
}

impl RichTextEditorHandle {
    pub(crate) fn new(state: Entity<RichTextEditorState>, shared: Rc<HandleShared>) -> Self {
        RichTextEditorHandle { state, shared }
    }

    /// The editing state entity (geometry, selection drawing).
    pub fn state(&self) -> &Entity<RichTextEditorState> {
        &self.state
    }

    /// Upstream getEditor: the engine's editor, for custom commands,
    /// listeners and transforms.
    pub fn get_editor(&self, cx: &App) -> Editor {
        self.state.read(cx).editor().clone()
    }

    /// The engine's editor, without an App: what a plugin registers on.
    pub fn shared_editor(&self) -> Editor {
        self.shared
            .editor
            .borrow()
            .clone()
            .expect("the editor is created with its handle")
    }

    /// Whether the editor takes edits (neither read-only nor disabled).
    pub fn is_editable(&self) -> bool {
        self.shared.editable.get()
    }

    /// Upstream focus: moves focus into the editable surface, the selection
    /// restored (or at the end). A no-op when read-only or disabled.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if !self.is_editable() {
            return;
        }
        let focus = self.state.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.state.update(cx, |s, cx| {
            let none = s.editor().read(|cx| cx.get_selection().is_none());
            if none {
                s.editor().update(|cx| {
                    let root = cx.get_root();
                    cx.select_end(root);
                });
            }
            s.after_dispatch(window, cx);
        });
    }

    /// Upstream clear: one empty paragraph, through a fresh editor state (so
    /// onChange fires). A no-op when read-only or disabled.
    pub fn clear(&self, window: &mut Window, cx: &mut App) {
        if !self.is_editable() {
            return;
        }
        self.state.update(cx, |s, cx| {
            if let Ok(state) = s.editor().parse_editor_state_str(EMPTY_EDITOR_STATE_JSON) {
                s.editor().set_editor_state(state, None);
            }
            s.after_dispatch(window, cx);
        });
    }

    /// Upstream getEditorState: the committed state (serialize it with
    /// to_json_string to persist).
    pub fn get_editor_state(&self, cx: &App) -> EditorState {
        self.state.read(cx).editor().get_editor_state()
    }

    /// Upstream getMarkdown: the content as Markdown with the editor's
    /// transformers, blocks nobody changed exactly as imported (AST-062).
    pub fn get_markdown(&self, cx: &App) -> String {
        let transformers = self.shared.transformers.borrow().clone();
        self.state
            .read(cx)
            .editor()
            .read(|cx| export_markdown_keeping_source(cx, &transformers))
    }

    /// Upstream getHTML: the whole document as HTML ($generateHtmlFromNodes).
    pub fn get_html(&self, cx: &App) -> String {
        self.state
            .read(cx)
            .editor()
            .read(|cx| cx.generate_html_from_nodes(None))
    }

    /// Runs an update on the editor and draws the result.
    pub fn update(&self, f: impl FnOnce(&mut Cx) + 'static, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |s, cx| {
            s.editor().update(f);
            s.after_dispatch(window, cx);
        });
    }

    /// Dispatches a command to the editor and draws the result.
    pub fn dispatch<P: 'static>(
        &self,
        command: &Command<P>,
        payload: &P,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.state.update(cx, |s, cx| {
            let handled = s.editor().dispatch_command(command, payload);
            s.after_dispatch(window, cx);
            handled
        })
    }

    /// What a toolbar reads at the selection: formats, block type, link.
    pub fn selection_facts(&self, cx: &App) -> SelectionFacts {
        self.state.read(cx).selection_facts()
    }

    /// Whether the editor can undo and redo.
    pub fn history_state(&self, cx: &App) -> (bool, bool) {
        self.state.read(cx).history_state()
    }

    /// The selection's rectangle on screen in the last frame (the caret's
    /// when collapsed), for anchoring a popover.
    pub fn selection_bounds(&self, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.state.update(cx, |s, _| s.selection_bounds())
    }

    /// Asks for a redraw (after an update made outside the handle).
    pub fn notify(&self, cx: &mut App) {
        self.state.update(cx, |_, cx| cx.notify());
    }
}

/// Upstream's ref prop: a slot the editor fills with its handle when it first
/// renders. Clone it to share.
#[derive(Clone, Default)]
pub struct RichTextEditorRef(Rc<RefCell<Option<RichTextEditorHandle>>>);

impl RichTextEditorRef {
    /// An empty ref.
    pub fn new() -> Self {
        Self::default()
    }

    /// The handle, once the editor has rendered.
    pub fn get(&self) -> Option<RichTextEditorHandle> {
        self.0.borrow().clone()
    }

    pub(crate) fn set(&self, handle: RichTextEditorHandle) {
        *self.0.borrow_mut() = Some(handle);
    }
}

/// What a toolbar in RichTextEditor's toolbar slot reads (upstream's toolbar
/// reads useLexicalComposerContext): the handle and whether the editor takes
/// edits. Read it with [use_rich_text_editor] while rendering.
#[derive(Clone)]
pub struct RichTextEditorContext {
    /// The editor's handle.
    pub handle: RichTextEditorHandle,
    /// Whether the editor takes edits (neither read-only nor disabled).
    pub editable: bool,
    /// The editor's element id.
    pub id: ElementId,
}

/// The editor a toolbar renders in, if any.
pub fn use_rich_text_editor(cx: &App) -> Option<RichTextEditorContext> {
    rustryx_primitives::use_context::<RichTextEditorContext>(cx)
}
