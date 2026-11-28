//! Upstream: markdownExtensionSelection.test.ts.

use super::support::*;
use rustryx_richtext::lexical::{Cx, NodeKey, Point, PointType, Selection, UpdateOptions};
use rustryx_richtext::markdown::extension_node::{
    ExtensionDisplayKind, RichTextExtensionNodeFacts, create_rich_text_extension_node,
    selected_extension_nodes_only,
};
use serde_json::json;

fn mention(cx: &mut Cx) -> NodeKey {
    create_rich_text_extension_node(
        cx,
        RichTextExtensionNodeFacts {
            plugin: "mentions".into(),
            api_version: 1.0,
            name: "mention".into(),
            display: ExtensionDisplayKind::Inline,
            data: json!({"label": "ada"}),
            source: "@{ada}".into(),
        },
        0,
    )
}

fn run(work: impl FnOnce(&mut Cx) -> Vec<Option<usize>> + 'static) -> Vec<Option<usize>> {
    let e = editor();
    let out = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let slot = out.clone();
    e.update_with(
        move |cx| *slot.borrow_mut() = work(cx),
        UpdateOptions::discrete(),
    );
    out.borrow().clone()
}

/// $selectedExtensionNodesOnly.
#[test]
fn returns_the_plugin_nodes_a_range_selects_when_it_selects_no_text() {
    let results = run(|cx| {
        let before = cx.create_text_node("Ping ");
        let node = mention(cx);
        let after = cx.create_text_node(" about");
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        cx.append(p, &[before, node, after]);
        cx.append(root, &[p]);
        let select = |cx: &mut Cx, a: (NodeKey, usize), f: (NodeKey, usize)| {
            let mut s = cx.create_range_selection();
            s.anchor = Point::new(a.0, a.1, PointType::Text);
            s.focus = Point::new(f.0, f.1, PointType::Text);
            cx.set_selection(Some(Selection::Range(s.clone())));
            selected_extension_nodes_only(cx, &Selection::Range(s)).map(|n| n.len())
        };
        vec![
            select(cx, (before, 5), (after, 0)),
            select(cx, (after, 0), (before, 5)),
            select(cx, (before, 4), (after, 0)),
            select(cx, (before, 5), (before, 5)),
        ]
    });
    assert_eq!(results, vec![Some(1), Some(1), None, None]);
}

#[test]
fn returns_the_plugin_nodes_a_node_selection_holds_when_it_holds_nothing_else() {
    let results = run(|cx| {
        let node = mention(cx);
        let text = cx.create_text_node("Ping ");
        let p = cx.create_paragraph_node();
        cx.append(p, &[text, node]);
        let root = cx.get_root();
        cx.clear(root);
        cx.append(root, &[p]);
        let select = |cx: &mut Cx, keys: &[NodeKey]| {
            let mut s = cx.create_node_selection();
            for k in keys {
                s.add(*k);
            }
            cx.set_selection(Some(Selection::Node(s.clone())));
            selected_extension_nodes_only(cx, &Selection::Node(s)).map(|n| n.len())
        };
        vec![
            select(cx, &[node]),
            select(cx, &[node, text]),
            select(cx, &[p]),
        ]
    });
    assert_eq!(results, vec![Some(1), None, None]);
}
