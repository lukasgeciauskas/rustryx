//! SelectableText: a Rustryx extension. Astryx runs in a browser, whose pages let their
//! reader select and copy what they show; a canvas does not. This wraps content so the
//! text painted inside it is selected by pressing on it and dragging, by a double or
//! triple click and by Shift+click, copied with Ctrl/Cmd+C or from a right click's menu,
//! and all selected with Ctrl/Cmd+A. It is `rustryx::primitives::selection_area` in the
//! theme's selection color, with that menu; the primitive's notes say what is selectable,
//! what a copy holds and what a selection cannot do.
//!
//! Put one around a window's content. A popover or a dialog draws above the tree, outside
//! it, so its content takes one of its own where its text should be selectable.

pub mod examples;

use gpui::{
    AnyElement, App, ClipboardItem, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, StyleRefinement, Styled, Window, div,
};
use rustryx_primitives::selection::{has_selection, selection_area};
use rustryx_theme::current;
use smallvec::SmallVec;

use crate::doc::{ComponentDoc, PropMapping, RustApi};
use crate::input::selection_color;
use crate::overlay::{ContextMenuOptions, MenuItem, use_context_menu};

/// Content whose text can be selected and copied. It is a box around its children, styled
/// as any box is (`size_full()` around a window's content).
///
/// ```
/// # use gpui::{IntoElement, ParentElement, Styled};
/// # use rustryx_components_core::selectable::SelectableText;
/// # fn page(content: impl IntoElement) -> impl IntoElement {
/// SelectableText::new("page-text").size_full().child(content)
/// # }
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct SelectableText {
    id: ElementId,
    base: Div,
    children: SmallVec<[AnyElement; 2]>,
    context_menu: bool,
}

impl SelectableText {
    /// Selectable content; `id` names its selection area.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            base: div(),
            children: SmallVec::new(),
            context_menu: true,
        }
    }

    /// Whether a right click on a selection opens a menu with Copy (on by default). Off,
    /// a right click is left to the content, or on the web to the browser's own menu.
    pub fn context_menu(mut self, context_menu: bool) -> Self {
        self.context_menu = context_menu;
        self
    }
}

impl ParentElement for SelectableText {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for SelectableText {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for SelectableText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let color = selection_color(theme.tokens());
        // What a right click copies: the selection as the last frame painted it. A change
        // of selection draws the window again, so this is never an older one.
        let selected = has_selection(window)
            .then(|| window.selected_text())
            .flatten();
        let content = self
            .base
            .id(ElementId::Name(format!("{}-content", self.id).into()))
            .relative()
            .children(self.children);
        let content = if self.context_menu {
            let copy = rustryx_i18n::current(cx).t("@astryx.textField.copy");
            let text = selected.clone();
            let options = ContextMenuOptions::default()
                .items([MenuItem::new("copy", copy)
                    .on_click(move |_, cx| {
                        if let Some(text) = &text {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        }
                    })
                    .into()])
                // Without a selection the right click is the content's, or the browser's.
                .disabled(selected.is_none());
            use_context_menu(
                ElementId::Name(format!("{}-menu", self.id).into()),
                options,
                window,
                cx,
            )
            .attach(content, window, cx)
        } else {
            content
        };
        selection_area(self.id, color, content)
    }
}

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `SelectableText`, a Rustryx extension: its props and its example.
pub const SELECTABLE_TEXT_DOC: ComponentDoc = ComponentDoc {
    name: "SelectableText",
    rust_type: "rustryx::components::selectable::SelectableText",
    props: &[
        p("id", RustApi::Argument("id")),
        p("children", RustApi::Trait("ParentElement")),
        p("hasContextMenu", RustApi::Method("context_menu")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};
