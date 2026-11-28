//! Gallery examples for RichTextEditor and RichTextView, the code
//! `rustryx component RichTextEditor --package richtext` prints.

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use rustryx_components::field::{InputStatus, StatusPlacement};
use rustryx_components::text::{Heading, HeadingLevel};
use rustryx_primitives::ElementSize;

use crate::markdown::serializers::{MarkdownSerializerOptions, markdown_to_editor_state_json};
use crate::{RichTextEditor, RichTextView};

/// A document that shows what the editor draws.
const SAMPLE: &str = "# Release notes\n\nThe editor keeps **bold**, *italic*, ~~struck~~ and \x60code\x60 text, and [links](https://example.com).\n\n- A bulleted list\n  - nested one level\n- [ ] a task\n- [x] a done task\n\n1. Numbered\n2. Items\n\n> A quote reads in its own block.\n\n\x60\x60\x60rust\nfn main() {\n    println!(\"hello\");\n}\n\x60\x60\x60\n\n| Name | Role |\n| :--- | ---: |\n| Ada | Engineer |\n| Grace | Admiral |\n\n---\n\nThe end.\n";

fn sample_json() -> String {
    markdown_to_editor_state_json(SAMPLE, &MarkdownSerializerOptions::default()).unwrap_or_default()
}

fn section(title: &'static str, child: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(Heading::new(HeadingLevel::H3, title))
        .child(child)
        .into_any_element()
}

/// Every example.
pub fn examples(_window: &mut Window, _cx: &mut App) -> AnyElement {
    let json = sample_json();
    div()
        .flex()
        .flex_col()
        .gap(px(40.))
        .max_w(px(760.))
        .child(section(
            "RichTextEditor",
            RichTextEditor::new("rte-basic", "Notes")
                .description("Markdown shortcuts work: type # for a heading, - for a list.")
                .placeholder("Write something..."),
        ))
        .child(section(
            "With content",
            RichTextEditor::new("rte-content", "Release notes").default_value(json.clone()),
        ))
        .child(section(
            "Counter and status",
            div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .child(
                    RichTextEditor::new("rte-count", "Summary")
                        .max_length(40)
                        .placeholder("At most 40 characters"),
                )
                .child(
                    RichTextEditor::new("rte-error", "Abstract")
                        .required(true)
                        .status(InputStatus::error("An abstract is required."))
                        .size(ElementSize::Lg),
                )
                .child(
                    RichTextEditor::new("rte-tooltip", "Comment")
                        .status(InputStatus::warning("Check the tone."))
                        .status_placement(StatusPlacement::Tooltip),
                ),
        ))
        .child(section(
            "Read-only and disabled",
            div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .child(
                    RichTextEditor::new("rte-read-only", "Read-only")
                        .read_only(true)
                        .default_value(json.clone()),
                )
                .child(
                    RichTextEditor::new("rte-disabled", "Disabled")
                        .disabled(true)
                        .placeholder("Not now"),
                ),
        ))
        .child(section("RichTextView", RichTextView::new("rtv", json)))
        .into_any_element()
}
