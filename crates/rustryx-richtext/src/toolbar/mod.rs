//! RichTextEditorToolbar (upstream packages/richtext/src/RichTextEditorToolbar.tsx):
//! a compact formatting toolbar for RichTextEditor's toolbar slot, built
//! from core Toolbar, IconButton, Selector, ToggleButton and Divider as
//! upstream composes them: undo and redo, a block-format selector, the
//! inline formats, the link control with its popover ([link]) and the
//! caller's end content, in a row that scrolls sideways when it runs out of
//! room. It reads the editor through [use_rich_text_editor], keeps its
//! controls in step with the selection and dispatches the standard Lexical
//! commands.
//!
//! ```
//! # use rustryx_richtext::{RichTextEditor, RichTextEditorToolbar};
//! # fn example() -> impl gpui::IntoElement {
//! RichTextEditor::new("notes", "Notes").toolbar(RichTextEditorToolbar::new())
//! # }
//! ```

pub mod icons;
pub mod link;
mod link_form;

#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ElementId, Entity, HasPopup, Length, Role, ScrollHandle, SharedString,
    StyleRefinement, Window, canvas, div, px,
};
use rustryx_components::button::{ButtonVariant, IconButton, ToggleButton};
use rustryx_components::layout::{Divider, Orientation, SpacingStep};
use rustryx_components::overlay::{Disclosure, Popover};
use rustryx_components::selector::{
    Selector, SelectorEntry, SelectorOption, SelectorOptionData, SelectorVariant,
};
use rustryx_components::toolbar::Toolbar;
use rustryx_primitives::{ElementSize, LayerAlign, Placement, provide};
use rustryx_theme::current;

pub use icons::{
    REMOVE_LINK_GLYPH, RICHTEXT_ICON_KEYS, ToolbarIcon, ToolbarIconName, richtext_icon_keys,
};
pub use link::{LINK_POPOVER_WIDTH, LinkContext, PromptFn, is_insert_link};

use crate::lexical::list::{INSERT_ORDERED_LIST_COMMAND, INSERT_UNORDERED_LIST_COMMAND};
use crate::lexical::{
    Cx, Editor, FORMAT_TEXT_COMMAND, HeadingTag, ListType, NodeKey, NodeType, REDO_COMMAND,
    Selection, TextFormatType, UNDO_COMMAND, Unregister,
};
use crate::markdown::extension_node::{extension_has_format, selected_extension_nodes_only};
use crate::rich_text_editor::{RichTextEditorHandle, use_rich_text_editor};
use link::{LinkGeometry, LinkMemory, LinkPopoverState, ToolbarLink};
use link_form::LinkForm;

/// Opens or closes the link popover (the Link button's disclosure).
type ToggleFn = Rc<dyn Fn(&mut Window, &mut App)>;

/// Upstream BlockType: the block formats the selector shows. A heading the
/// selector does not offer (h4 to h6) shows as itself, with no option.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlockType {
    #[default]
    /// A paragraph.
    Paragraph,
    /// A heading of a level.
    Heading(HeadingTag),
    /// A quote.
    Quote,
    /// A bulleted list.
    Bullet,
    /// A numbered list.
    Number,
}

impl BlockType {
    /// The selector value ("paragraph", "h1".."h6", "quote", "bullet",
    /// "number").
    pub fn value(self) -> &'static str {
        match self {
            BlockType::Paragraph => "paragraph",
            BlockType::Heading(tag) => tag.name(),
            BlockType::Quote => "quote",
            BlockType::Bullet => "bullet",
            BlockType::Number => "number",
        }
    }

    /// The block type of a selector value.
    pub fn from_value(value: &str) -> Option<Self> {
        Some(match value {
            "paragraph" => BlockType::Paragraph,
            "quote" => BlockType::Quote,
            "bullet" => BlockType::Bullet,
            "number" => BlockType::Number,
            other => BlockType::Heading(HeadingTag::from_name(other)?),
        })
    }

    /// Its glyph (upstream icon(blockType)); h4 to h6 have none.
    pub fn icon(self) -> Option<ToolbarIconName> {
        Some(match self {
            BlockType::Paragraph => ToolbarIconName::Paragraph,
            BlockType::Heading(HeadingTag::H1) => ToolbarIconName::H1,
            BlockType::Heading(HeadingTag::H2) => ToolbarIconName::H2,
            BlockType::Heading(HeadingTag::H3) => ToolbarIconName::H3,
            BlockType::Heading(_) => return None,
            BlockType::Quote => ToolbarIconName::Quote,
            BlockType::Bullet => ToolbarIconName::Bullet,
            BlockType::Number => ToolbarIconName::Number,
        })
    }
}

/// Upstream headingLevels' members: the heading levels the selector offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolbarHeading {
    /// Heading 1.
    H1,
    /// Heading 2.
    H2,
    /// Heading 3.
    H3,
}

impl ToolbarHeading {
    fn tag(self) -> HeadingTag {
        match self {
            ToolbarHeading::H1 => HeadingTag::H1,
            ToolbarHeading::H2 => HeadingTag::H2,
            ToolbarHeading::H3 => HeadingTag::H3,
        }
    }

    fn label_key(self) -> &'static str {
        match self {
            ToolbarHeading::H1 => "@astryx.richTextEditor.toolbar.heading1",
            ToolbarHeading::H2 => "@astryx.richTextEditor.toolbar.heading2",
            ToolbarHeading::H3 => "@astryx.richTextEditor.toolbar.heading3",
        }
    }
}

/// Upstream InlineFormat: the inline formats a toolbar offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InlineFormat {
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Underline.
    Underline,
    /// Strikethrough.
    Strikethrough,
    /// Inline code.
    Code,
}

/// Upstream INLINE_FORMAT_ACTIONS: the inline formats, in the order a
/// toolbar offers them.
pub const INLINE_FORMAT_ACTIONS: [InlineFormat; 5] = [
    InlineFormat::Bold,
    InlineFormat::Italic,
    InlineFormat::Underline,
    InlineFormat::Strikethrough,
    InlineFormat::Code,
];

impl InlineFormat {
    /// Lexical's text format.
    pub fn format_type(self) -> TextFormatType {
        match self {
            InlineFormat::Bold => TextFormatType::Bold,
            InlineFormat::Italic => TextFormatType::Italic,
            InlineFormat::Underline => TextFormatType::Underline,
            InlineFormat::Strikethrough => TextFormatType::Strikethrough,
            InlineFormat::Code => TextFormatType::Code,
        }
    }

    /// Its glyph.
    pub fn icon(self) -> ToolbarIconName {
        match self {
            InlineFormat::Bold => ToolbarIconName::Bold,
            InlineFormat::Italic => ToolbarIconName::Italic,
            InlineFormat::Underline => ToolbarIconName::Underline,
            InlineFormat::Strikethrough => ToolbarIconName::Strikethrough,
            InlineFormat::Code => ToolbarIconName::Code,
        }
    }

    /// Its button label's catalog key (upstream inlineFormatLabels).
    pub fn label_key(self) -> &'static str {
        match self {
            InlineFormat::Bold => "@astryx.richTextEditor.toolbar.bold",
            InlineFormat::Italic => "@astryx.richTextEditor.toolbar.italic",
            InlineFormat::Underline => "@astryx.richTextEditor.toolbar.underline",
            InlineFormat::Strikethrough => "@astryx.richTextEditor.toolbar.strikethrough",
            InlineFormat::Code => "@astryx.richTextEditor.toolbar.inlineCode",
        }
    }
}

/// Upstream inlineFormatLabels: each inline format's button label in the
/// active locale.
pub fn inline_format_labels(cx: &App) -> Vec<(InlineFormat, SharedString)> {
    let i18n = rustryx_i18n::current(cx);
    INLINE_FORMAT_ACTIONS
        .iter()
        .map(|f| (*f, i18n.t(f.label_key())))
        .collect()
}

/// Upstream $inlineFormatsOf: the inline formats a range or node selection
/// carries. A selection of Markdown plugin nodes alone shows their formats;
/// any other node selection has none.
pub fn inline_formats_of(cx: &Cx, selection: &Selection) -> Vec<InlineFormat> {
    let nodes_only = selected_extension_nodes_only(cx, selection);
    INLINE_FORMAT_ACTIONS
        .iter()
        .copied()
        .filter(|format| match &nodes_only {
            Some(nodes) => nodes
                .iter()
                .all(|&n| extension_has_format(cx, n, format.format_type())),
            None => match selection {
                Selection::Range(r) => r.has_format(format.format_type()),
                _ => false,
            },
        })
        .collect()
}

/// Upstream formatSelection: toggles an inline format over the selection.
pub fn format_selection(editor: &Editor, format: InlineFormat) {
    editor.dispatch_command(&FORMAT_TEXT_COMMAND, &format.format_type());
}

/// What the toolbar shows for the selection (upstream's activeFormats,
/// blockType and isLink).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ToolbarSync {
    pub formats: Vec<InlineFormat>,
    pub block: BlockType,
    pub is_link: bool,
}

/// Upstream $syncToolbar: what the toolbar shows for the selection; a
/// selection that is neither a range nor a node selection leaves it as it
/// was, and a node selection changes only the formats.
pub(crate) fn sync_toolbar(cx: &Cx, previous: &ToolbarSync) -> ToolbarSync {
    let mut next = previous.clone();
    let Some(selection) = cx.get_selection().cloned() else {
        return next;
    };
    if matches!(selection, Selection::Table(_)) {
        return next;
    }
    next.formats = inline_formats_of(cx, &selection);
    let Selection::Range(range) = selection else {
        return next;
    };
    let node = range.anchor.key;
    if !cx.has_node(node) {
        return next;
    }
    next.is_link = cx.is_link_node(node) || cx.is_link_node(cx.get_parent(node));
    let element = if node == NodeKey::ROOT {
        node
    } else {
        cx.get_top_level_element_or_throw(node)
    };
    next.block = match cx.node(element).node_type() {
        NodeType::List => {
            let list = cx
                .get_nearest_node_of_type(node, NodeType::List)
                .unwrap_or(element);
            if cx.list_get_list_type(list) == ListType::Number {
                BlockType::Number
            } else {
                BlockType::Bullet
            }
        }
        NodeType::Heading => BlockType::Heading(cx.node(element).heading_tag().unwrap_or_default()),
        NodeType::Quote => BlockType::Quote,
        _ => BlockType::Paragraph,
    };
    next
}

/// A toolbar's state between frames.
pub(crate) struct ToolbarState {
    /// The editor its listeners are on.
    editor: Option<Editor>,
    pub(crate) memory: Rc<LinkMemory>,
    listeners: Option<Unregister>,
    shortcut: Option<Unregister>,
    pub(crate) sync: ToolbarSync,
    pub(crate) link: LinkPopoverState,
    /// Opening asks for the Link button to be brought into view.
    pub(crate) reveal_link: bool,
    pub(crate) geometry: Rc<LinkGeometry>,
    pub(crate) scroll: ScrollHandle,
}

impl ToolbarState {
    fn new() -> Self {
        ToolbarState {
            editor: None,
            memory: Rc::default(),
            listeners: None,
            shortcut: None,
            sync: ToolbarSync::default(),
            link: LinkPopoverState::default(),
            reveal_link: false,
            geometry: Rc::default(),
            scroll: ScrollHandle::new(),
        }
    }

    /// Keeps the listeners on editor (upstream's effects): the selection's
    /// memory always, Cmd/Ctrl+K while the toolbar has its Link button.
    fn follow(&mut self, editor: &Editor, has_link: bool) {
        if self.editor.as_ref().is_none_or(|e| !e.ptr_eq(editor)) {
            self.teardown();
            self.editor = Some(editor.clone());
            self.listeners = Some(link::register_memory(editor, &self.memory));
            editor.read(|cx| {
                self.memory.note(cx);
            });
        }
        if has_link != self.shortcut.is_some() {
            match self.shortcut.take() {
                Some(f) => f(),
                None => self.shortcut = Some(link::register_shortcut(editor, &self.memory)),
            }
        }
    }

    fn teardown(&mut self) {
        if let Some(f) = self.listeners.take() {
            f();
        }
        if let Some(f) = self.shortcut.take() {
            f();
        }
    }
}

impl Drop for ToolbarState {
    fn drop(&mut self) {
        self.teardown();
    }
}

/// RichTextEditorToolbar. See the module docs.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct RichTextEditorToolbar {
    label: Option<SharedString>,
    heading_levels: Vec<ToolbarHeading>,
    size: ElementSize,
    link: bool,
    prompt_for_url: Option<PromptFn>,
    new_tab_links: bool,
    end_content: Option<AnyElement>,
    style: StyleRefinement,
}

impl Default for RichTextEditorToolbar {
    fn default() -> Self {
        Self::new()
    }
}

impl RichTextEditorToolbar {
    /// A toolbar with upstream's defaults: h1 to h3, small, with links that
    /// open in a new tab.
    pub fn new() -> Self {
        RichTextEditorToolbar {
            label: None,
            heading_levels: vec![ToolbarHeading::H1, ToolbarHeading::H2, ToolbarHeading::H3],
            size: ElementSize::Sm,
            link: true,
            prompt_for_url: None,
            new_tab_links: true,
            end_content: None,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream label: the toolbar's accessible name ("Text formatting",
        /// translated, by default).
        ?label: SharedString,
        /// Upstream size: the controls' size and the toolbar's padding (sm).
        size: ElementSize,
        /// Upstream hasLink: the Link button (on by default).
        link: bool,
        /// Upstream hasNewTabLinks: toolbar links carry target="_blank" and
        /// rel="noopener noreferrer" in the node (on by default).
        new_tab_links: bool,
    }

    /// Upstream headingLevels: the heading levels the selector offers, in
    /// order.
    pub fn heading_levels(mut self, levels: impl IntoIterator<Item = ToolbarHeading>) -> Self {
        self.heading_levels = levels.into_iter().collect();
        self
    }

    /// Upstream promptForUrl: asked for a URL, with the selected text, when the
    /// Link button is pressed on a selection that is not a link; None or an
    /// empty string cancels. It replaces the built-in popover.
    pub fn prompt_for_url(mut self, f: impl Fn(&str) -> Option<String> + 'static) -> Self {
        self.prompt_for_url = Some(Rc::new(f));
        self
    }

    /// Upstream endContent: extra items at the end, after a divider.
    pub fn end_content(mut self, content: impl IntoElement) -> Self {
        self.end_content = Some(content.into_any_element());
        self
    }
}

impl Styled for RichTextEditorToolbar {
    /// Upstream xstyle, className and style: the Toolbar's root.
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// A vertical group separator, named for assistive technology (upstream's
/// labelled Divider), stretched across the row's height.
fn separator(id: ElementId, label: Option<SharedString>) -> impl IntoElement {
    let mut line = Divider::new().orientation(Orientation::Vertical);
    line.style().size.height = Some(Length::Auto);
    let el = div()
        .id(id)
        .flex()
        .flex_none()
        .self_stretch()
        .role(Role::Splitter)
        .aria_orientation(gpui::Orientation::Vertical)
        .child(line.self_stretch());
    match label {
        Some(label) => el.aria_label(label),
        None => el,
    }
}

/// A probe that records its parent's box in window coordinates each frame,
/// and asks for another frame when it moved.
fn probe(
    slot: impl Fn(&LinkGeometry) -> &std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>> + 'static,
    geometry: Rc<LinkGeometry>,
) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let cell = slot(&geometry);
            if cell.get() != Some(bounds) {
                cell.set(Some(bounds));
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

impl RenderOnce for RichTextEditorToolbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(ctx) = use_rich_text_editor(cx) else {
            rustryx_primitives::dev_warn_once("rich-text-editor-toolbar-slot", || {
                "RichTextEditorToolbar: render it in RichTextEditor's toolbar slot".to_string()
            });
            return div().into_any_element();
        };
        let handle: RichTextEditorHandle = ctx.handle.clone();
        let editor = handle.shared_editor();
        let theme = current(window, cx);
        let t = theme.tokens().clone();
        let i18n = rustryx_i18n::current(cx);
        let id = format!("{}-toolbar", ctx.id);
        let el_id = |name: &str| ElementId::Name(format!("{id}-{name}").into());
        let state: Entity<ToolbarState> =
            window.use_keyed_state(el_id("state"), cx, |_, _| ToolbarState::new());
        #[cfg(test)]
        tests::LAST_STATE.with(|s| *s.borrow_mut() = Some(state.clone()));
        let has_link = self.link;
        let popover = has_link && self.prompt_for_url.is_none();
        state.update(cx, |s, _| {
            s.follow(&editor, has_link);
            let next = editor.read(|cx| sync_toolbar(cx, &s.sync));
            s.sync = next;
        });
        let link = ToolbarLink {
            state: state.clone(),
            handle: handle.clone(),
            new_tab: self.new_tab_links,
            prompt: self.prompt_for_url.clone(),
            invalid_url: i18n.t("@astryx.richTextEditor.link.invalidUrl"),
        };
        // Cmd/Ctrl+K, claimed by the editor's key listener, opens here.
        if state.read(cx).memory.toggle_requested.replace(false) {
            let link = link.clone();
            window.defer(cx, move |window, cx| link.toggle(window, cx));
        }
        // Opening brings the Link button into view, in the row and the page.
        if state.read(cx).reveal_link {
            let scroller = handle.state().read(cx).scroller.borrow().clone();
            state.update(cx, |s, cx| {
                s.reveal_link = false;
                link::reveal_link_button(&s.scroll, &s.geometry, scroller, window, cx);
            });
        }
        let (sync, popover_state, geometry, scroll) = {
            let s = state.read(cx);
            (
                s.sync.clone(),
                s.link.clone(),
                s.geometry.clone(),
                s.scroll.clone(),
            )
        };
        let (can_undo, can_redo) = handle.history_state(cx);
        let editable = editor.is_editable();
        let size = self.size;

        // Undo and redo.
        let history =
            |name: &str, label_key: &str, icon: ToolbarIconName, enabled: bool, redo: bool| {
                let label = i18n.t(label_key);
                let h = handle.clone();
                IconButton::new(el_id(name), label.clone(), ToolbarIcon::new(icon))
                    .variant(ButtonVariant::Ghost)
                    .tooltip(label)
                    .disabled(!editable || !enabled)
                    .on_click(move |_, window, cx| {
                        if redo {
                            h.dispatch(&REDO_COMMAND, &(), window, cx);
                        } else {
                            h.dispatch(&UNDO_COMMAND, &(), window, cx);
                        }
                    })
            };
        let undo = history(
            "undo",
            "@astryx.richTextEditor.toolbar.undo",
            ToolbarIconName::Undo,
            can_undo,
            false,
        );
        let redo = history(
            "redo",
            "@astryx.richTextEditor.toolbar.redo",
            ToolbarIconName::Redo,
            can_redo,
            true,
        );

        // The block-format selector.
        let mut options: Vec<SelectorEntry> = vec![SelectorEntry::Option(
            SelectorOptionData::new("paragraph")
                .label(i18n.t("@astryx.richTextEditor.toolbar.paragraph")),
        )];
        for level in &self.heading_levels {
            options.push(SelectorEntry::Option(
                SelectorOptionData::new(level.tag().name()).label(i18n.t(level.label_key())),
            ));
        }
        options.push(SelectorEntry::Option(
            SelectorOptionData::new("bullet")
                .label(i18n.t("@astryx.richTextEditor.toolbar.bulletedList")),
        ));
        options.push(SelectorEntry::Option(
            SelectorOptionData::new("number")
                .label(i18n.t("@astryx.richTextEditor.toolbar.numberedList")),
        ));
        options.push(SelectorEntry::Option(
            SelectorOptionData::new("quote")
                .label(i18n.t("@astryx.richTextEditor.toolbar.blockQuote")),
        ));
        let block = sync.block;
        let icon_secondary = t.color.icon_secondary;
        let mut selector = Selector::new(
            el_id("block-format"),
            i18n.t("@astryx.richTextEditor.toolbar.blockFormat"),
            options,
        )
        .label_hidden(true)
        .variant(SelectorVariant::Ghost)
        .size(size)
        .value(SharedString::new_static(block.value()))
        .disabled(!editable)
        .render_option(move |option, _, _| {
            let mut row = SelectorOption::new(option.label.clone());
            if let Some(icon) = BlockType::from_value(&option.value).and_then(BlockType::icon) {
                row = row.icon_element(
                    div()
                        .flex()
                        .text_color(icon_secondary)
                        .child(ToolbarIcon::new(icon)),
                );
            }
            row.into_any_element()
        })
        .on_change({
            let handle = handle.clone();
            move |value, window, cx| {
                let Some(next) = value.as_deref().and_then(BlockType::from_value) else {
                    return;
                };
                set_block(&handle, block, next, window, cx);
            }
        });
        selector = match block.icon() {
            Some(icon) => selector.start_icon(ToolbarIcon::new(icon)),
            None => selector.start_icon(div()),
        };

        // The inline formats.
        let formats = INLINE_FORMAT_ACTIONS.map(|format| {
            let label = i18n.t(format.label_key());
            let editor = editor.clone();
            let h = handle.clone();
            ToggleButton::new(el_id(format.format_type().name()), label)
                .icon(ToolbarIcon::new(format.icon()))
                .size(size)
                .icon_only(true)
                .pressed(sync.formats.contains(&format))
                .disabled(!editable)
                .on_pressed_change(move |_, _, window, cx| {
                    format_selection(&editor, format);
                    h.notify(cx);
                    let _ = window;
                })
        });

        // The Link button, in a box a press never scales, which anchors the
        // popover; its press keeps the editor's focus and selection.
        let link_control = has_link.then(|| {
            let mut button =
                ToggleButton::new(el_id("link"), i18n.t("@astryx.richTextEditor.toolbar.link"))
                    .icon(ToolbarIcon::new(ToolbarIconName::Link))
                    .size(size)
                    .icon_only(true)
                    .pressed(sync.is_link || popover_state.open)
                    .disabled(!editable);
            if self.prompt_for_url.is_some() {
                let link = link.clone();
                button = button.on_pressed_change(move |_, _, window, cx| link.toggle(window, cx));
            }
            // The popover owns a press on the button, and with it the
            // button's popup state.
            let button = if popover {
                let link = link.clone();
                let state = state.clone();
                let toggle: ToggleFn = Rc::new(move |window, cx| {
                    let open = state.read(cx).link.open;
                    link.on_open_change(!open, window, cx);
                });
                provide(
                    Disclosure::new(popover_state.open, HasPopup::Dialog, Some(toggle)),
                    button,
                )
                .into_any_element()
            } else {
                button.into_any_element()
            };
            let anchor_selector = format!("{id}-link-anchor");
            div()
                .id(el_id("link-anchor"))
                .debug_selector(move || anchor_selector)
                .relative()
                .flex()
                .flex_none()
                .capture_any_mouse_down(|_, window, _| window.prevent_default())
                .child(button)
                .child(probe(|g| &g.anchor, geometry.clone()))
        });

        let end = self.end_content.map(|content| {
            div()
                .flex()
                .flex_none()
                .self_stretch()
                .items_center()
                .gap(t.spacing.s1)
                .child(separator(el_id("end-divider"), None))
                .child(content)
        });

        // The action row scrolls when it runs out of room, so each control
        // keeps its width.
        let row_selector = format!("{id}-actions");
        let row = div()
            .id(el_id("actions"))
            .debug_selector(move || row_selector)
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(t.spacing.s1)
            .flex_1()
            .flex_basis(px(0.))
            .w_0()
            .min_w_0()
            .max_w_full()
            .overflow_x_scroll()
            .track_scroll(&scroll)
            .role(Role::Group)
            .aria_label(i18n.t("@astryx.richTextEditor.toolbar.actions"))
            .child(undo)
            .child(redo)
            .child(separator(
                el_id("history-divider"),
                Some(i18n.t("@astryx.richTextEditor.toolbar.historyDivider")),
            ))
            .child(div().flex().flex_none().child(selector))
            .child(separator(
                el_id("format-divider"),
                Some(i18n.t("@astryx.richTextEditor.toolbar.formatDivider")),
            ))
            .children(formats)
            .children(link_control)
            .children(end)
            .child(probe(|g| &g.row, geometry.clone()));

        let label = self
            .label
            .clone()
            .unwrap_or_else(|| i18n.t("@astryx.richTextEditor.toolbar.label"));
        // Core Toolbar's 8px block inset, overlapped by 4px at each edge, so
        // its controls and the body after it keep a 4px gutter.
        let mut toolbar = Toolbar::new(el_id("bar"), label)
            .size(size)
            .px(t.spacing.s1)
            .mt(-t.spacing.s1.to_pixels(window.rem_size()))
            .mb(-t.spacing.s1.to_pixels(window.rem_size()))
            .start_content(row);
        toolbar.style().refine(&self.style);

        // A sibling of the toolbar, not inside it: the toolbar is one roving
        // tab stop, which would leave the form's controls out of Tab.
        let popover_el = popover.then(|| {
            let (anchor, root) = (geometry.anchor.get(), geometry.root.get());
            let place = anchor.zip(root).map(|(a, r)| (a.origin - r.origin, a.size));
            let proxy = {
                let mut p = div().id(el_id("link-popover-anchor")).absolute();
                if let Some((offset, size)) = place {
                    p = p.left(offset.x).top(offset.y).w(size.width).h(size.height);
                }
                p
            };
            let title = if popover_state.editing {
                i18n.t("@astryx.richTextEditor.link.editTitle")
            } else {
                i18n.t("@astryx.richTextEditor.link.insertTitle")
            };
            let open = popover_state.open;
            let form = open.then(|| LinkForm {
                id: el_id("link-form"),
                link: link.clone(),
                url: popover_state.url.clone().into(),
                error: popover_state.error.clone(),
                editing: popover_state.editing,
                size,
            });
            let on_open = link.clone();
            let mut p = Popover::new(el_id("link-popover"), title)
                .open(open)
                .on_open_change(move |open, window, cx| on_open.on_open_change(open, window, cx))
                .modal(false)
                .close_button(false)
                .placement(Placement::Above)
                .alignment(LayerAlign::Start)
                .width(px(LINK_POPOVER_WIDTH))
                .padding(SpacingStep::S2)
                .child(proxy);
            if let Some(form) = form {
                p = p.content_fn(move |_, _| form.into_any_element());
            }
            p
        });

        div()
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .child(toolbar)
            .children(popover_el)
            .child(probe(|g| &g.root, geometry))
            .into_any_element()
    }
}

/// Upstream setBlock: choosing a block format (choosing the active one keeps
/// it).
fn set_block(
    handle: &RichTextEditorHandle,
    current: BlockType,
    next: BlockType,
    window: &mut Window,
    cx: &mut App,
) {
    if !handle.shared_editor().is_editable() || current == next {
        return;
    }
    match next {
        BlockType::Bullet => {
            handle.dispatch(&INSERT_UNORDERED_LIST_COMMAND, &(), window, cx);
        }
        BlockType::Number => {
            handle.dispatch(&INSERT_ORDERED_LIST_COMMAND, &(), window, cx);
        }
        _ => handle.update(
            move |cx| {
                if cx.range_selection().is_none() {
                    return;
                }
                cx.set_blocks_type(&move |cx| match next {
                    BlockType::Quote => cx.create_quote_node(),
                    BlockType::Heading(tag) => cx.create_heading_node(tag),
                    _ => cx.create_paragraph_node(),
                });
            },
            window,
            cx,
        ),
    }
}
