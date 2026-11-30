//! Gallery examples for RichTextEditor and RichTextView, the code
//! `rustryx component RichTextEditor --package richtext` prints.

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px};
use rustryx_components::field::{InputStatus, StatusPlacement};
use rustryx_components::text::{Heading, HeadingLevel};
use rustryx_primitives::ElementSize;

use crate::markdown::serializers::{MarkdownSerializerOptions, markdown_to_editor_state_json};
use crate::toolbar::ToolbarHeading;
use crate::{RichTextEditor, RichTextEditorAutoLinkPlugin, RichTextEditorToolbar, RichTextView};

/// A document that shows what the editor draws.
const SAMPLE: &str = "# Release notes\n\nThe editor keeps **bold**, *italic*, ~~struck~~ and \x60code\x60 text, and [links](https://example.com).\n\n- A bulleted list\n  - nested one level\n- [ ] a task\n- [x] a done task\n\n1. Numbered\n2. Items\n\n> A quote reads in its own block.\n\n\x60\x60\x60rust\nfn main() {\n    println!(\"hello\");\n}\n\x60\x60\x60\n\n| Name | Role |\n| :--- | ---: |\n| Ada | Engineer |\n| Grace | Admiral |\n\n---\n\nThe end.\n";

fn sample_json() -> String {
    markdown_to_editor_state_json(SAMPLE, &MarkdownSerializerOptions::default()).unwrap_or_default()
}

/// A paragraph whose bare URL and email address the auto-link plugin links
/// as the editor loads.
fn autolink_json() -> String {
    markdown_to_editor_state_json(
        "Status at https://example.com/status today, or write to team@example.com.
",
        &MarkdownSerializerOptions::default(),
    )
    .unwrap_or_default()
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
#[must_use]
pub fn examples(_window: &mut Window, _cx: &mut App) -> AnyElement {
    let json = sample_json();
    div()
        .flex()
        .flex_col()
        .gap(px(40.))
        .max_w(px(760.))
        // Upstream's RichTextEditorShowcase.
        .child(section(
            "RichTextEditor with a toolbar",
            div().w(px(480.)).max_w_full().child(
                RichTextEditor::new("rte-showcase", "Release notes")
                    .description("Capture formatted context for your team.")
                    .placeholder("Write an update…")
                    .toolbar(RichTextEditorToolbar::new())
                    .min_height(px(112.)),
            ),
        ))
        .child(section(
            "RichTextEditor",
            RichTextEditor::new("rte-basic", "Notes")
                .description("Markdown shortcuts work: type # for a heading, - for a list.")
                .placeholder("Write something..."),
        ))
        .child(section(
            "With content and a toolbar",
            RichTextEditor::new("rte-content", "Release notes")
                .default_value(json.clone())
                .toolbar(RichTextEditorToolbar::new()),
        ))
        .child(section(
            "Auto-linking",
            RichTextEditor::new("rte-autolink", "Links")
                .description("Type or paste a URL or an email address; it links itself.")
                .default_value(autolink_json())
                .plugin(RichTextEditorAutoLinkPlugin::new())
                .toolbar(
                    RichTextEditorToolbar::new()
                        .heading_levels([ToolbarHeading::H1, ToolbarHeading::H2]),
                ),
        ))
        .child(section(
            "Toolbar sizes and same-tab links",
            div()
                .flex()
                .flex_col()
                .gap(px(24.))
                .child(
                    RichTextEditor::new("rte-toolbar-md", "Medium toolbar")
                        .toolbar(RichTextEditorToolbar::new().size(ElementSize::Md))
                        .placeholder("A medium toolbar"),
                )
                .child(
                    RichTextEditor::new("rte-toolbar-same-tab", "Same-tab links")
                        .toolbar(RichTextEditorToolbar::new().new_tab_links(false))
                        .placeholder("Links made here open in the same tab"),
                ),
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
                        .default_value(json.clone())
                        .toolbar(RichTextEditorToolbar::new()),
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
