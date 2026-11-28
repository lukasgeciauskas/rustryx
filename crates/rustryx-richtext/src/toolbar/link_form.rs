//! The link form (upstream linkForm.tsx's LinkForm): one URL field, then
//! Apply, Remove (only when editing a link) and Cancel as icon buttons.
//! Enter in the field applies, Escape anywhere in the form cancels, and a
//! refused address shows the field's error and keeps focus in it (spec
//! component:RichTextEditorToolbar FR4, FR6).

use gpui::prelude::*;
use gpui::{App, ElementId, SharedString, Window, div, relative};
use rustryx_components::button::{ButtonVariant, IconButton};
use rustryx_components::field::{InputStatus, StatusPlacement};
use rustryx_components::icon::Icon;
use rustryx_components::input::TextInput;
use rustryx_primitives::ElementSize;
use rustryx_theme::current;

use super::icons::RemoveLinkGlyph;
use super::link::ToolbarLink;

/// The link form inside the popover. See the module docs.
#[derive(IntoElement)]
pub(crate) struct LinkForm {
    pub id: ElementId,
    pub link: ToolbarLink,
    pub url: SharedString,
    pub error: SharedString,
    pub editing: bool,
    pub size: ElementSize,
}

impl LinkForm {
    /// The URL field's element id.
    pub fn field_id(id: &ElementId) -> ElementId {
        ElementId::Name(format!("{id}-url").into())
    }
}

impl RenderOnce for LinkForm {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let i18n = rustryx_i18n::current(cx);
        let field_id = Self::field_id(&self.id);
        let apply = {
            let (link, field_id) = (self.link.clone(), field_id.clone());
            move |window: &mut Window, cx: &mut App| {
                if !link.apply(window, cx) {
                    rustryx_primitives::request_focus(&field_id, cx);
                    window.refresh();
                }
            }
        };
        let apply_label = if self.editing {
            i18n.t("@astryx.richTextEditor.link.update")
        } else {
            i18n.t("@astryx.richTextEditor.link.add")
        };
        let remove_label = i18n.t("@astryx.richTextEditor.link.remove");
        let cancel_label = i18n.t("@astryx.richTextEditor.link.cancel");
        let mut field = TextInput::new(
            field_id.clone(),
            i18n.t("@astryx.richTextEditor.link.url"),
            self.url.clone(),
        )
        .label_hidden(true)
        .size(self.size)
        .width(relative(1.))
        // A URL keyboard on touch screens and no spelling marks under an
        // address; the field stays plain text, so a bare domain reaches the
        // link rules.
        .input_mode(gpui::TextInputMode::Url)
        .spell_check(false)
        .placeholder(i18n.t("@astryx.richTextEditor.link.urlPlaceholder"))
        .status_placement(StatusPlacement::Detached)
        .on_change({
            let link = self.link.clone();
            move |value, _, cx| link.on_url_change(&value, cx)
        })
        .on_enter({
            let apply = apply.clone();
            move |window, cx| apply(window, cx)
        });
        if !self.error.is_empty() {
            field = field.status(InputStatus::error(self.error.clone()));
        }
        let button_id = |name: &str| ElementId::Name(format!("{}-{name}", self.id).into());
        let apply_button = IconButton::new(
            button_id("apply"),
            apply_label.clone(),
            marked(format!("{}-apply-icon", self.id), Icon::new("check")),
        )
        .variant(ButtonVariant::Ghost)
        .size(self.size)
        .tooltip(apply_label)
        .on_click(move |_, window, cx| apply(window, cx));
        let remove_button = self.editing.then(|| {
            let link = self.link.clone();
            IconButton::new(
                button_id("remove"),
                remove_label.clone(),
                marked(format!("{}-remove-icon", self.id), RemoveLinkGlyph),
            )
            .variant(ButtonVariant::Ghost)
            .size(self.size)
            .tooltip(remove_label)
            .on_click(move |_, window, cx| link.remove(window, cx))
        });
        let cancel_button = {
            let link = self.link.clone();
            IconButton::new(
                button_id("cancel"),
                cancel_label.clone(),
                marked(format!("{}-cancel-icon", self.id), Icon::new("close")),
            )
            .variant(ButtonVariant::Ghost)
            .size(self.size)
            .tooltip(cancel_label)
            .on_click(move |_, window, cx| link.cancel(window, cx))
        };
        let link = self.link.clone();
        let selector = format!("{}-form", self.id);
        div()
            .id(ElementId::Name(format!("{}-form", self.id).into()))
            .debug_selector(move || selector)
            .flex()
            .flex_row()
            .items_start()
            .gap(t.spacing.s1)
            // Escape anywhere in the form is Cancel's, which also gives the
            // editor back its selection; claimed here, so the popover's own
            // Escape handling leaves it alone.
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    link.cancel(window, cx);
                }
            })
            .child(div().flex_1().min_w_0().child(field))
            .child(apply_button)
            .children(remove_button)
            .child(cancel_button)
    }
}

/// A glyph in a box tests find by name.
fn marked(name: String, glyph: impl IntoElement) -> impl IntoElement {
    div()
        .flex()
        .flex_none()
        .debug_selector(move || name)
        .child(glyph)
}
