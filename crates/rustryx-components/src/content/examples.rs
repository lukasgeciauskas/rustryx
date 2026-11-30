//! Content examples: the gallery's Content page and the doc example of
//! Code, Kbd, Blockquote and Citation.

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled as _, Window, div};

use crate::content::{Blockquote, Citation, CitationSource, CitationVariant, Code, Kbd};
use crate::layout::{SpacingStep, Stack, StackAlign};
use crate::text::{Text, TextType};

/// Builds the gallery's Content page, which is also the doc example of Code, Kbd, Blockquote
/// and Citation.
#[must_use]
pub fn examples(window: &mut Window, cx: &mut App) -> AnyElement {
    let label = |text: &'static str| Text::new(text).text_type(TextType::Supporting);
    let row = || {
        Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Center)
    };
    let source = CitationSource {
        title: Some("Astryx design guidelines".into()),
        url: Some("https://example.com/guidelines".into()),
        src: None,
        icon: Some("externalLink".into()),
    };
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(label("Code"))
        .child({
            // One line of English text with inline code: the bidirectional algorithm keeps
            // it left to right in a right-to-left page, at the inline start, where a mirrored
            // row would reverse its words.
            let mut line = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(rustryx_theme::current(window, cx).tokens().spacing.s2)
                .child(Text::new("Run"))
                .child(Code::new("cargo xtask dev"))
                .child(Text::new("to start the edit loop."));
            if rustryx_i18n::use_direction(cx).is_rtl() {
                line.style().justify_content = Some(gpui::JustifyContent::FlexEnd);
            }
            line
        })
        .child(label("Kbd"))
        .child(
            row()
                .child(Kbd::new("mod+k").id("kbd-palette"))
                .child(Kbd::new("shift+?"))
                .child(Kbd::new("esc"))
                .child(Kbd::new("mod+shift+enter")),
        )
        .child(label("Blockquote"))
        .child(
            Blockquote::new()
                .child(Text::new(
                    "Design is not just what it looks like and feels like. Design is how it works.",
                ))
                .cite("Steve Jobs"),
        )
        .child(label("Citations"))
        .child(
            row()
                .child(Text::new("Spacing follows the scale"))
                .child(Citation::new("cite-1", source.clone(), 1))
                .child(Citation::new("cite-2", source, 2).variant(CitationVariant::Number)),
        )
        .into_any_element()
}
