//! Upstream: markdownExtensionNode.test.ts. The Rust node has no
//! argument-less constructor; the empty facts are factsFrom({}), which the
//! node takes when created with them.

use super::support::*;
use rustryx_richtext::lexical::UpdateOptions;
use rustryx_richtext::markdown::extension_node::{
    ExtensionDisplayKind, RichTextExtensionNodeFacts, create_rich_text_extension_node,
    extension_facts, extension_format, facts_from,
};
use serde_json::json;

fn in_editor<T: 'static>(
    work: impl FnOnce(&mut rustryx_richtext::lexical::Cx) -> T + 'static,
) -> T {
    let e = editor();
    let out = std::rc::Rc::new(std::cell::RefCell::new(None));
    let slot = out.clone();
    e.update_with(
        move |cx| *slot.borrow_mut() = Some(work(cx)),
        UpdateOptions::discrete(),
    );
    out.borrow_mut().take().expect("ran")
}

/// RichTextExtensionNode construction.
#[test]
fn is_constructible_with_no_arguments() {
    in_editor(|cx| create_rich_text_extension_node(cx, facts_from(&serde_json::Map::new()), 0));
}

#[test]
fn reads_as_empty_facts_not_as_undefined() {
    let (facts, format) = in_editor(|cx| {
        let node = create_rich_text_extension_node(cx, facts_from(&serde_json::Map::new()), 0);
        (
            extension_facts(cx, node).expect("facts"),
            extension_format(cx, node),
        )
    });
    assert_eq!(facts, facts_from(&serde_json::Map::new()));
    assert_eq!(facts, RichTextExtensionNodeFacts::default());
    assert_eq!(facts.display, ExtensionDisplayKind::Inline);
    assert_eq!(format, 0);
}

#[test]
fn still_takes_the_facts_it_is_given() {
    let given = facts_from(
        json!({"display": "block", "name": "chart", "plugin": "demo", "source": "\x60\x60\x60chart\n\x60\x60\x60"})
            .as_object()
            .expect("an object"),
    );
    let (facts, format) = in_editor(move |cx| {
        let node = create_rich_text_extension_node(cx, given, 1);
        (
            extension_facts(cx, node).expect("facts"),
            extension_format(cx, node),
        )
    });
    assert_eq!(facts.name, "chart");
    assert_eq!(format, 0);
}
