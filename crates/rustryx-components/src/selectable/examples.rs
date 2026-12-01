//! SelectableText's example: text, a table's rows and a number to drag over and copy.
//! It is a Rustryx extension: in a browser every page's text is selectable already.

use gpui::{AnyElement, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};
use rustryx_primitives::value_text;

use crate::button::{Button, ButtonVariant};
use crate::layout::{SpacingStep, Stack};
use crate::selectable::SelectableText;
use crate::text::{Text, TextType};

/// Builds the example: drag over the text, double click a number, press Ctrl/Cmd+C, or
/// right click what is selected.
#[must_use]
pub fn examples() -> AnyElement {
    let row = |id: &'static str, account: &'static str, balance: &'static str| {
        div()
            .id(id)
            .role(Role::Row)
            .flex()
            .gap(px(24.))
            .child(
                div()
                    .id((id, 0usize))
                    .role(Role::Cell)
                    .w(px(120.))
                    .child(account),
            )
            .child(
                div()
                    .id((id, 1usize))
                    .role(Role::Cell)
                    .w(px(120.))
                    .text_right()
                    // A number that changes in place is selected like any other.
                    .child(value_text(balance)),
            )
    };
    SelectableText::new("selectable-example")
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(Text::new(
                    "Drag over this text to select it, double click a word, triple click a \
                     line, then copy with Ctrl+C (Cmd+C on a Mac) or from a right click.",
                ))
                .child(
                    Text::new("Rows are copied a line each, with a tab between their cells.")
                        .text_type(TextType::Supporting),
                )
                .child(
                    div()
                        .id("selectable-rows")
                        .role(Role::Table)
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(row("selectable-row-1", "ACC-01", "102,480.25"))
                        .child(row("selectable-row-2", "ACC-02", "98,113.40")),
                )
                // A button's text is not part of a selection, as in a browser.
                .child(
                    Button::new("selectable-button", "A button").variant(ButtonVariant::Secondary),
                ),
        )
        .into_any_element()
}
