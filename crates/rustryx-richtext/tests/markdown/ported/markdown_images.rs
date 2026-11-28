//! Upstream: markdownImages.test.tsx. The cases that mount RichTextEditor
//! (the caret kept out of an image by ImageSourceCaretPlugin) belong to the
//! editor surface's tests.

use super::support::*;
use rustryx_richtext::lexical::{Cx, LinkAttributes, NodeKey, PointRef, PointType};
use rustryx_richtext::markdown::util::NodeKinds;
use serde_json::Value;

fn append_to_block_containing(cx: &mut Cx, needle: &str, text: &str) {
    let block = cx
        .get_children(cx.get_root())
        .into_iter()
        .find(|b| cx.get_text_content(*b).contains(needle))
        .unwrap_or_else(|| panic!("no block contains {needle}"));
    assert!(cx.is_element_node(Some(block)));
    let t = cx.create_text_node(text);
    cx.append(block, &[t]);
}

fn image_text(cx: &Cx, image: &str) -> NodeKey {
    cx.get_all_text_nodes(cx.get_root())
        .into_iter()
        .find(|t| cx.get_text_content(*t) == image)
        .unwrap_or_else(|| panic!("no text holds {image}"))
}

const IMAGES: [(&str, &str); 5] = [
    ("named", "![A chart](https://example.com/chart.png)"),
    ("emptyAlt", "![](https://example.com/chart.png)"),
    (
        "titled",
        "![A chart](https://example.com/chart.png \"Weekly chart\")",
    ),
    (
        "quotedTitle",
        "![A (chart)](https://example.com/chart.png \"Weekly \\\"chart\\\" (draft)\")",
    ),
    (
        "angleDestination",
        "![A chart](<https://example.com/my chart.png> 'Weekly')",
    ),
];

const EMPTY_ALT: &str = "![](https://example.com/chart.png)";
const NAMED: &str = "![A chart](https://example.com/chart.png)";
const TITLED: &str = "![A chart](https://example.com/chart.png \"Weekly chart\")";

/// image Markdown through edits (spec:AST-062).
#[test]
fn keeps_an_image_on_its_own_line_when_the_next_paragraph_changes() {
    for (name, image) in IMAGES {
        let source = format!("{image}\n\nEdit me\n");
        let got = edit_and_export(&source, |cx: &mut Cx| {
            append_to_block_containing(cx, "Edit me", " now")
        });
        assert_eq!(got, format!("{image}\n\nEdit me now\n"), "{name}");
    }
}

#[test]
fn keeps_an_image_inline_when_the_paragraph_beside_it_changes() {
    for (name, image) in IMAGES {
        let source = format!("Before {image} after\n\nEdit me\n");
        let got = edit_and_export(&source, |cx: &mut Cx| {
            append_to_block_containing(cx, "Edit me", " now")
        });
        assert_eq!(
            got,
            format!("Before {image} after\n\nEdit me now\n"),
            "{name}"
        );
    }
}

#[test]
fn keeps_every_character_of_an_image_when_its_own_paragraph_changes() {
    for (name, image) in IMAGES {
        let source = format!("Before {image} after\n");
        let got = edit_and_export(&source, |cx: &mut Cx| {
            append_to_block_containing(cx, "after", " now")
        });
        assert_eq!(got, format!("Before {image} after now\n"), "{name}");
    }
}

#[test]
fn keeps_every_character_of_an_image_on_its_own_line_when_text_is_added_after_it() {
    for (name, image) in IMAGES {
        let source = format!("{image}\n");
        let got = edit_and_export(&source, |cx: &mut Cx| {
            append_to_block_containing(cx, "chart", " caption")
        });
        assert_eq!(got, format!("{image} caption\n"), "{name}");
    }
}

#[test]
fn keeps_a_reference_image_as_written_when_its_paragraph_changes() {
    for image in ["![A chart][chart]", "![chart][]", "![chart]"] {
        let source = format!("Before {image} after\n\n[chart]: https://example.com/chart.png\n");
        let got = edit_and_export(&source, |cx: &mut Cx| {
            append_to_block_containing(cx, "Before", " now")
        });
        assert_eq!(
            got,
            format!("Before {image} after now\n\n[chart]: https://example.com/chart.png\n"),
            "{image}"
        );
    }
}

#[test]
fn keeps_an_image_inside_a_link_and_the_link_around_it_through_an_edit() {
    let badge = "[![Build](https://example.com/badge.svg)](https://example.com/ci)";
    let got = edit_and_export(&format!("{badge} status\n"), |cx: &mut Cx| {
        append_to_block_containing(cx, "status", " now")
    });
    assert_eq!(got, format!("{badge} status now\n"));
}

#[test]
fn leaves_an_escaped_image_marker_and_an_image_in_code_as_they_were() {
    let source = "\\![not an image](https://example.com/a.png) and \x60![code](x)\x60\n";
    let got = edit_and_export(source, |cx: &mut Cx| {
        append_to_block_containing(cx, "code", " now")
    });
    assert_eq!(
        got,
        "\\![not an image](https://example.com/a.png) and \x60![code](x)\x60 now\n"
    );
}

#[test]
fn shows_an_image_as_its_source_text_one_token_a_person_deletes_whole() {
    let state = state_json(&format!("Before {EMPTY_ALT} after\n"));
    let texts = children(&children(&state["root"])[0]);
    let text: Vec<&str> = texts
        .iter()
        .map(|n| n["text"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(text, vec!["Before ", EMPTY_ALT, " after"]);
    assert_eq!(texts[1]["mode"], Value::from("token"));
}

#[test]
fn copies_an_image_within_the_editor_as_the_same_source() {
    let source = format!("Before {TITLED} after\n\nTarget\n");
    let got = edit_and_export(&source, |cx: &mut Cx| {
        let image = image_text(cx, TITLED);
        let json = Value::Object(cx.export_node_json(image));
        let copy = cx.parse_serialized_node(&json).expect("a copy");
        let target = cx.get_children(cx.get_root())[1];
        let space = cx.create_text_node(" ");
        cx.append(target, &[space, copy]);
    });
    assert_eq!(got, format!("Before {TITLED} after\n\nTarget {TITLED}\n"));
}

#[test]
fn deletes_an_image_whole_when_a_selection_takes_part_of_it_and_keeps_the_text_around_it() {
    let source = format!("Before {NAMED} after\n");
    let got = edit_and_export(&source, |cx: &mut Cx| {
        let image = image_text(cx, NAMED);
        let after = cx.get_next_sibling(image).expect("no text after the image");
        cx.select(image, Some(5), Some(5));
        cx.set_selection_point(PointRef::Focus, after, 0, PointType::Text);
        cx.selection_remove_text();
    });
    assert_eq!(got, "Before  after\n");
}

#[test]
fn keeps_an_image_whole_when_enter_splits_its_paragraph_before_or_after_it() {
    let source = format!("Before {EMPTY_ALT} after\n");
    let split_at = |at_start: bool| {
        edit_and_export(&source, move |cx: &mut Cx| {
            let image = image_text(cx, EMPTY_ALT);
            let neighbour = if at_start {
                cx.get_previous_sibling(image)
            } else {
                cx.get_next_sibling(image)
            }
            .expect("no text beside the image");
            if at_start {
                cx.select_end(neighbour);
            } else {
                cx.select_start(neighbour);
            }
            assert!(cx.range_selection().is_some(), "no range selection");
            cx.selection_insert_paragraph();
        })
    };
    assert_eq!(split_at(true), format!("Before \n\n{EMPTY_ALT} after\n"));
    assert_eq!(split_at(false), format!("Before {EMPTY_ALT}\n\n after\n"));
}

#[test]
fn keeps_an_image_whole_when_its_paragraph_joins_the_one_before() {
    let source = format!("Lead\n\n{EMPTY_ALT} after\n");
    let got = edit_and_export(&source, |cx: &mut Cx| {
        let blocks = cx.get_children(cx.get_root());
        let (lead, image_paragraph) = (blocks[0], blocks[1]);
        let space = cx.create_text_node(" ");
        let mut nodes = vec![space];
        nodes.extend(cx.get_children(image_paragraph));
        cx.append(lead, &nodes);
        cx.remove(image_paragraph);
    });
    assert_eq!(got, format!("Lead {EMPTY_ALT} after\n"));
}

#[test]
fn escapes_a_paren_typed_right_after_a_reference_image_so_it_never_becomes_its_destination() {
    let source = "See ![logo] here\n\n[logo]: https://example.com/logo.png\n";
    let got = edit_and_export(source, |cx: &mut Cx| {
        let image = image_text(cx, "![logo]");
        let t = cx.create_text_node("(beta)");
        cx.insert_after(image, t);
    });
    assert_eq!(
        got,
        "See ![logo]\\(beta) here\n\n[logo]: https://example.com/logo.png\n"
    );
}

#[test]
fn writes_a_shortcut_reference_image_before_a_link_in_its_collapsed_form_so_the_link_stays_a_link()
{
    let source = "See ![logo] here\n\n[logo]: https://example.com/logo.png\n";
    let got = edit_and_export(source, |cx: &mut Cx| {
        let link = cx.create_link_node("https://example.com/site", LinkAttributes::default());
        let t = cx.create_text_node("site");
        cx.append(link, &[t]);
        let image = image_text(cx, "![logo]");
        cx.insert_after(image, link);
    });
    assert_eq!(
        got,
        "See ![logo][][site](https://example.com/site) here\n\n[logo]: https://example.com/logo.png\n"
    );
}
