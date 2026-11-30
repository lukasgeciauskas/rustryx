//! HoldButton examples: the gallery's hold buttons and the doc example. HoldButton is a
//! Rustryx extension; Astryx has no press-and-hold confirmation.

use std::time::Duration;

use gpui::{AnyElement, App, IntoElement, ParentElement, Window};

use crate::button::ButtonVariant;
use crate::hold_button::HoldButton;
use crate::layout::{SpacingStep, Stack, StackAlign};
use crate::text::{Text, TextType};

/// Builds the gallery's hold buttons, which are also HoldButton's doc example.
#[must_use]
pub fn examples(window: &mut Window, cx: &mut App) -> AnyElement {
    let done = window.use_keyed_state("hold-button-done", cx, |_, _| 0u32);
    let count = *done.read(cx);
    let label = |text: &'static str| Text::new(text).text_type(TextType::Supporting);
    let confirm = move |window: &mut Window, cx: &mut App| {
        done.update(cx, |n, _| *n += 1);
        window.refresh();
    };
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(label(
            "HoldButton (a Rustryx extension): acts only once held for 1.5 s, with the pointer or Space or Enter",
        ))
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(
                    HoldButton::new("hold-close-all", "Hold to close all trades")
                        .confirmed_message("All trades closed.")
                        .on_confirm(confirm.clone()),
                )
                .child(
                    HoldButton::new("hold-reset", "Hold 3 s to reset the hub")
                        .variant(ButtonVariant::Secondary)
                        .duration(Duration::from_secs(3))
                        .on_confirm(confirm),
                )
                .child(HoldButton::new("hold-disabled", "Hold to delete").disabled(true)),
        )
        .child(Text::new(format!("Confirmed {count} times")).text_type(TextType::Body))
        .into_any_element()
}
