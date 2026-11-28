//! Upstream: RichTextEditor.test.tsx, its "markdown serializers" cases (the
//! one that mounts RichTextEditor with the produced value belongs to the
//! surface's tests), and publicSurface.test.ts's list as it applies to the
//! headless Markdown entry.

use super::support::*;
use rustryx_richtext::markdown::serializers::MarkdownSerializerOptions;

/// markdown serializers.
#[test]
fn markdown_to_editor_state_json_produces_a_heading_node_from_hash_space() {
    let first = root_children("# Title")[0].clone();
    assert_eq!(ty(&first), "heading");
    assert_eq!(first["tag"], "h1");
    assert_eq!(children(&first)[0]["text"], "Title");
}

#[test]
fn editor_state_json_to_markdown_round_trips_a_heading_back_to_hash_space() {
    assert_eq!(round_trip("# Title"), "# Title");
}

#[test]
fn markdown_round_trips_through_both_helpers() {
    let md = "# Heading\n\nSome **bold** text";
    assert_eq!(round_trip(md), md);
}

#[test]
fn honors_a_custom_empty_transformers_set_no_heading_syntax() {
    let json = to_state_with("# Title", &[]);
    let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(value["root"]["children"][0]["type"], "paragraph");
    assert_eq!(
        value["root"]["children"][0]["children"][0]["text"],
        "# Title"
    );
}

#[test]
fn produces_json_consumable_as_rich_text_editor_default_value() {
    let e = editor();
    let state = e
        .parse_editor_state_str(&to_state("Hello world"))
        .expect("a state");
    e.set_editor_state(state, None);
    assert!(
        e.read(|cx| cx.get_text_content(cx.get_root()))
            .contains("Hello world")
    );
}

/// publicSurface.test.ts: the server-safe entry exports the serializers,
/// createRichTextExtension, RichTextExtensionError and their option types.
#[test]
fn exports_exactly_what_a_caller_builds_with() {
    use rustryx_richtext::markdown::{
        MarkdownSerializerOptions as Options, RichTextExtensionError, RichTextMarkdownExtension,
        create_rich_text_extension, editor_state_json_to_markdown, markdown_to_editor_state_json,
    };
    let _: fn(&str, &Options) -> _ = markdown_to_editor_state_json;
    let _: fn(&str, &Options) -> _ = editor_state_json_to_markdown;
    let _ = create_rich_text_extension;
    let _: Option<RichTextExtensionError> = None;
    let _: Option<RichTextMarkdownExtension> = None;
    let _ = MarkdownSerializerOptions::default();
}
