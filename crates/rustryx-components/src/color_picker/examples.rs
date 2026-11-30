//! ColorPicker examples: the gallery's color pickers and the doc example. ColorPicker is a
//! Rustryx extension; Astryx has no color picker.

use gpui::{AnyElement, App, IntoElement, ParentElement, Window};

use crate::button::{Button, ButtonVariant};
use crate::color_picker::{ColorPicker, ColorSwatch, RgbColor};
use crate::layout::{SpacingStep, Stack, StackAlign};
use crate::text::{Text, TextType};

/// Eight presets, as a settings page offers them.
fn presets() -> Vec<ColorSwatch> {
    [
        (0x22d3ee, "Cyan"),
        (0x3b82f6, "Blue"),
        (0x8b5cf6, "Violet"),
        (0xec4899, "Pink"),
        (0xf43f5e, "Rose"),
        (0xf97316, "Orange"),
        (0xeab308, "Yellow"),
        (0x22c55e, "Green"),
    ]
    .into_iter()
    .map(|(rgb, name)| ColorSwatch::new(RgbColor::from_u32(rgb), name))
    .collect()
}

/// Builds the gallery's color pickers, which are also ColorPicker's doc example.
#[must_use]
pub fn examples(window: &mut Window, cx: &mut App) -> AnyElement {
    const CYAN: RgbColor = RgbColor::from_u32(0x22d3ee);
    let accent = window.use_keyed_state("color-picker-accent", cx, |_, _| CYAN);
    let shown = *accent.read(cx);
    let label = |text: &'static str| Text::new(text).text_type(TextType::Supporting);
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(label(
            "ColorPicker (a Rustryx extension): controlled, with presets and a reset",
        ))
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::End)
                .child(
                    ColorPicker::new("color-picker-accent", "Accent color")
                        .value(shown)
                        .swatches(presets())
                        .description("Buttons, links, selection and focus")
                        .on_change({
                            let accent = accent.clone();
                            move |color, window, cx| {
                                accent.update(cx, |c, _| *c = color);
                                window.refresh();
                            }
                        }),
                )
                .child(
                    Button::new("color-picker-reset", "Reset to cyan")
                        .variant(ButtonVariant::Ghost)
                        .disabled(shown == CYAN)
                        .on_click(move |_, window, cx| {
                            accent.update(cx, |c, _| *c = CYAN);
                            window.refresh();
                        }),
                ),
        )
        .child(label("Uncontrolled, no hex field"))
        .child(
            ColorPicker::new("color-picker-live", "LIVE color")
                .default_value(RgbColor::from_u32(0x8b5cf6))
                .hex_field(false),
        )
        .child(label("Inline: the panel on the page"))
        .child(
            ColorPicker::new("color-picker-inline", "Chart color")
                .inline(true)
                .default_value(RgbColor::from_u32(0xf97316))
                .swatches(presets()),
        )
        .child(label("Disabled"))
        .child(
            ColorPicker::new("color-picker-disabled", "Brand color")
                .default_value(RgbColor::from_u32(0x3b82f6))
                .disabled(true),
        )
        .into_any_element()
}
