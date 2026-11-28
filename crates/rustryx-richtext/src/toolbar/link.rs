//! The toolbar's link popover (upstream internal/ToolbarLinkPopover.tsx):
//! its state and actions for one editor (useToolbarLink), the Cmd/Ctrl+K
//! test (isInsertLink), and the non-modal popover beside the toolbar that
//! holds the URL form (ToolbarLinkPopover; spec
//! component:RichTextEditorToolbar FR1-FR6, AR1).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{App, Bounds, Context, Pixels, ScrollHandle, SharedString, Window};

use crate::lexical::link::{LinkPayload, TOGGLE_LINK_COMMAND};
use crate::lexical::{Cx, Editor, KeyEvent, LinkAttributes, RangeSelection, Selection, Unregister};
use crate::link_utils::to_link_href;
use crate::markdown::js;
use crate::rich_text_editor::RichTextEditorHandle;

/// Upstream LINK_POPOVER_WIDTH: room for a typical address beside the form's
/// icon buttons (FR5).
pub const LINK_POPOVER_WIDTH: f32 = 320.;

/// Upstream isInsertLink: whether the key is Cmd+K on Apple platforms, Ctrl+K
/// elsewhere, with no other modifier (Lexical's isExactShortcutMatch with the
/// playground's CONTROL_OR_META).
pub fn is_insert_link(event: &KeyEvent) -> bool {
    let (ctrl, meta) = (!event.is_apple, event.is_apple);
    if event.alt_key || event.shift_key || event.ctrl_key != ctrl || event.meta_key != meta {
        return false;
    }
    if event.key.to_lowercase() == "k" {
        return true;
    }
    let ascii = event.key.chars().count() == 1 && event.key.is_ascii();
    !ascii && event.code == "KeyK"
}

/// What the popover acts on (upstream LinkContext).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkContext {
    /// The selected text.
    pub selected_text: String,
    /// The URL of the link the selection is in, or empty.
    pub url: String,
    /// Whether the selection is in a link.
    pub is_link: bool,
}

/// The selection the popover remembers between the editor's updates.
#[derive(Default)]
pub(crate) struct LinkMemory {
    /// The last range selection (upstream savedSelectionRef).
    pub saved: RefCell<Option<RangeSelection>>,
    /// What it held (upstream lastLinkContextRef).
    pub last: RefCell<LinkContext>,
    /// Cmd/Ctrl+K asked to open the popover; the next render does.
    pub toggle_requested: Cell<bool>,
}

impl LinkMemory {
    /// Upstream $noteSelection: remembers a range selection and what it is in.
    pub fn note(&self, cx: &Cx) -> Option<LinkContext> {
        let Some(Selection::Range(selection)) = cx.get_selection().cloned() else {
            return None;
        };
        let node = selection.anchor.key;
        if !cx.has_node(node) {
            return None;
        }
        let parent = cx.get_parent(node);
        let link = if cx.is_link_node(node) {
            Some(node)
        } else {
            parent.filter(|p| cx.is_link_node(*p))
        };
        let context = LinkContext {
            selected_text: cx.selection_get_text_content(),
            url: link
                .map(|l| cx.link_get_url(l).to_string())
                .unwrap_or_default(),
            is_link: link.is_some(),
        };
        *self.saved.borrow_mut() = Some(selection);
        *self.last.borrow_mut() = context.clone();
        Some(context)
    }
}

/// The popover's open state (upstream useToolbarLink's useState).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkPopoverState {
    /// Whether the popover is open.
    pub open: bool,
    /// Whether it opened for a link, which Remove then unlinks.
    pub editing: bool,
    /// The field's value.
    pub url: String,
    /// The message for an address the rules refused, or empty.
    pub error: SharedString,
}

/// Upstream promptForUrl.
pub type PromptFn = Rc<dyn Fn(&str) -> Option<String>>;

/// Registers what keeps memory current: the editor's updates and selection
/// changes (upstream's update listener and SELECTION_CHANGE_COMMAND).
pub(crate) fn register_memory(editor: &Editor, memory: &Rc<LinkMemory>) -> Unregister {
    let on_update = {
        let (editor, memory) = (editor.clone(), memory.clone());
        editor.clone().register_update_listener(move |payload| {
            editor.read_state(&payload.editor_state, |cx| {
                memory.note(cx);
            });
        })
    };
    let on_selection = {
        let memory = memory.clone();
        editor.register_command(
            &crate::lexical::SELECTION_CHANGE_COMMAND,
            move |cx: &mut Cx, _: &()| {
                memory.note(cx);
                false
            },
            crate::lexical::COMMAND_PRIORITY_CRITICAL,
        )
    };
    crate::lexical::merge_register(vec![on_update, on_selection])
}

/// Registers Cmd/Ctrl+K in the editor (upstream's KEY_DOWN_COMMAND listener at
/// the normal priority): it claims the key and asks the toolbar to open.
pub(crate) fn register_shortcut(editor: &Editor, memory: &Rc<LinkMemory>) -> Unregister {
    let memory = memory.clone();
    editor.register_command(
        &crate::lexical::KEY_DOWN_COMMAND,
        move |_: &mut Cx, event: &KeyEvent| {
            if is_insert_link(event) {
                event.prevent_default();
                memory.toggle_requested.set(true);
                return true;
            }
            false
        },
        crate::lexical::COMMAND_PRIORITY_NORMAL,
    )
}

/// The geometry the popover is placed and scrolled by.
#[derive(Default)]
pub(crate) struct LinkGeometry {
    /// The Link button's anchor box, last frame.
    pub anchor: Cell<Option<Bounds<Pixels>>>,
    /// The toolbar slot's box, last frame.
    pub root: Cell<Option<Bounds<Pixels>>>,
    /// The action row's box, last frame.
    pub row: Cell<Option<Bounds<Pixels>>>,
}

/// The link popover's state and actions for one editor (upstream
/// ToolbarLink): cheap to clone into handlers.
#[derive(Clone)]
pub(crate) struct ToolbarLink {
    pub state: gpui::Entity<super::ToolbarState>,
    pub handle: RichTextEditorHandle,
    pub new_tab: bool,
    pub prompt: Option<PromptFn>,
    pub invalid_url: SharedString,
}

impl ToolbarLink {
    fn memory(&self, cx: &App) -> Rc<LinkMemory> {
        self.state.read(cx).memory.clone()
    }

    fn editor(&self) -> Editor {
        self.handle.shared_editor()
    }

    /// Upstream readLinkContext: the selection now, else the last one noted.
    fn read_context(&self, cx: &App) -> LinkContext {
        let memory = self.memory(cx);
        let now = self.editor().read(|cx| memory.note(cx));
        now.unwrap_or_else(|| memory.last.borrow().clone())
    }

    /// Upstream restoreLinkSelection.
    fn restore_selection(&self, window: &mut Window, cx: &mut App) {
        let Some(saved) = self.memory(cx).saved.borrow().clone() else {
            return;
        };
        self.handle.update(
            move |cx| {
                if cx.has_node(saved.anchor.key) && cx.has_node(saved.focus.key) {
                    cx.set_selection(Some(Selection::Range(saved)));
                }
            },
            window,
            cx,
        );
    }

    /// The attributes a toolbar link gets (upstream linkAttributes).
    fn attributes(&self) -> LinkAttributes {
        if self.new_tab {
            LinkAttributes {
                target: Some("_blank".into()),
                rel: Some("noopener noreferrer".into()),
                title: None,
            }
        } else {
            LinkAttributes::default()
        }
    }

    /// Upstream applyLinkValue: links the remembered selection to the
    /// entered address; false when the link rules refuse it.
    pub fn apply_link_value(&self, entered: &str, window: &mut Window, cx: &mut App) -> bool {
        let trimmed = js::trim(entered).to_string();
        let Some(href) = to_link_href(&trimmed) else {
            return false;
        };
        let attrs = self.attributes();
        let saved = self.memory(cx).saved.borrow().clone();
        let payload = LinkPayload {
            url: Some(href.clone()),
            rel: attrs.rel.clone().map(Some),
            target: attrs.target.clone().map(Some),
            title: None,
        };
        // One update restores the selection, decides and applies.
        self.handle.update(
            move |cx| {
                if let Some(saved) = saved
                    && cx.has_node(saved.anchor.key)
                    && cx.has_node(saved.focus.key)
                {
                    cx.set_selection(Some(Selection::Range(saved)));
                }
                if let Some(selection) = cx.range_selection().cloned()
                    && selection.is_collapsed()
                {
                    let node = selection.anchor.key;
                    let in_link = cx.is_link_node(node) || cx.is_link_node(cx.get_parent(node));
                    // At a caret outside a link there is no text to link, so
                    // the URL becomes the link's text.
                    if !in_link {
                        let link = cx.create_link_node(&href, attrs);
                        let text = cx.create_text_node(&trimmed);
                        cx.append(link, &[text]);
                        cx.selection_insert_nodes(&[link]);
                        return;
                    }
                }
                cx.dispatch_command(&TOGGLE_LINK_COMMAND, &payload);
            },
            window,
            cx,
        );
        true
    }

    /// Upstream toggle: opens the popover for the selection; with
    /// promptForUrl, asks it instead, or unlinks a selection in a link.
    pub fn toggle(&self, window: &mut Window, cx: &mut App) {
        if !self.editor().is_editable() {
            return;
        }
        let context = self.read_context(cx);
        if let Some(prompt) = self.prompt.clone() {
            if context.is_link {
                self.restore_selection(window, cx);
                self.handle
                    .dispatch(&TOGGLE_LINK_COMMAND, &LinkPayload::unlink(), window, cx);
                return;
            }
            if let Some(entered) = prompt(&context.selected_text)
                && !js::trim(&entered).is_empty()
            {
                self.apply_link_value(&entered, window, cx);
            }
            return;
        }
        // The field starts from the link's address, or from selected text
        // that already reads as one.
        let url = if !context.url.is_empty() {
            context.url.clone()
        } else if context.selected_text.starts_with("http") {
            context.selected_text.clone()
        } else {
            String::new()
        };
        self.state.update(cx, |s, cx| {
            s.link.url = url;
            s.link.editing = context.is_link;
            s.link.error = SharedString::default();
            s.link.open = true;
            s.reveal_link = true;
            cx.notify();
        });
    }

    /// Upstream close.
    pub fn close(&self, cx: &mut App) {
        self.state.update(cx, |s, cx| {
            s.link.open = false;
            s.link.error = SharedString::default();
            cx.notify();
        });
    }

    /// Upstream onOpenChange: the popover's own open and close reports.
    pub fn on_open_change(&self, open: bool, window: &mut Window, cx: &mut App) {
        if open {
            self.toggle(window, cx);
        } else {
            self.close(cx);
        }
    }

    /// Upstream closeToEditor: closes and gives the editor back its focus.
    fn close_to_editor(&self, window: &mut Window, cx: &mut App) {
        self.close(cx);
        self.handle.focus(window, cx);
    }

    /// Upstream cancel: the selection back, focus back.
    pub fn cancel(&self, window: &mut Window, cx: &mut App) {
        self.restore_selection(window, cx);
        self.close_to_editor(window, cx);
    }

    /// Upstream apply: links the field's address; false (with the error
    /// shown) when refused.
    pub fn apply(&self, window: &mut Window, cx: &mut App) -> bool {
        let url = self.state.read(cx).link.url.clone();
        if !self.apply_link_value(&url, window, cx) {
            let message = self.invalid_url.clone();
            self.state.update(cx, |s, cx| {
                s.link.error = message;
                cx.notify();
            });
            return false;
        }
        self.close_to_editor(window, cx);
        true
    }

    /// Upstream remove: unlinks the remembered selection.
    pub fn remove(&self, window: &mut Window, cx: &mut App) {
        self.restore_selection(window, cx);
        self.handle
            .dispatch(&TOGGLE_LINK_COMMAND, &LinkPayload::unlink(), window, cx);
        self.close_to_editor(window, cx);
    }

    /// Upstream onUrlChange: the field's value, its error cleared.
    pub fn on_url_change(&self, url: &str, cx: &mut App) {
        let url = url.to_string();
        self.state.update(cx, |s, cx| {
            s.link.url = url;
            s.link.error = SharedString::default();
            cx.notify();
        });
    }
}

/// Scrolls the action row so the Link button shows (upstream
/// scrollIntoView({block: 'nearest', inline: 'nearest'}) on the button,
/// FR3): the row's own sideways scroll, then the editor's nearest scroller.
pub(crate) fn reveal_link_button(
    scroll: &ScrollHandle,
    geometry: &LinkGeometry,
    page: Option<(ScrollHandle, Bounds<Pixels>)>,
    window: &mut Window,
    cx: &mut Context<super::ToolbarState>,
) {
    let Some(anchor) = geometry.anchor.get() else {
        return;
    };
    let nearest = |start: Pixels, end: Pixels, from: Pixels, to: Pixels| {
        if start < from {
            start - from
        } else if end > to {
            (end - to).min(start - from)
        } else {
            gpui::px(0.)
        }
    };
    if let Some(row) = geometry.row.get() {
        let dx = nearest(anchor.left(), anchor.right(), row.left(), row.right());
        if dx != gpui::px(0.) {
            let offset = scroll.offset();
            scroll.set_offset(gpui::point(offset.x - dx, offset.y));
        }
    }
    if let Some((handle, visible)) = page {
        let dy = nearest(
            anchor.top(),
            anchor.bottom(),
            visible.top(),
            visible.bottom(),
        );
        if dy != gpui::px(0.) {
            let offset = handle.offset();
            handle.set_offset(gpui::point(offset.x, offset.y - dy));
        }
    }
    window.refresh();
    cx.notify();
}
