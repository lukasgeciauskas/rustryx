//! The element tree: what a screen reader gets from the window (each element's role, name,
//! value, states and bounds), with every debug selector's bounds.

use std::collections::HashMap;

use gpui::{Bounds, Pixels, accesskit, point, px, size};
use serde_json::{Value, json};

/// One element of the accessibility tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The node's id, stable while its element keeps its id.
    pub id: u64,
    /// Its role (`Button`, `TextInput`, `Heading`, …), AccessKit's name for it.
    pub role: String,
    /// Its accessible name, what a screen reader announces.
    pub name: Option<String>,
    /// Its value (a field's text, a slider's value as text).
    pub value: Option<String>,
    /// Its description.
    pub description: Option<String>,
    /// A field's placeholder.
    pub placeholder: Option<String>,
    /// A numeric value (a slider, a progress bar).
    pub numeric_value: Option<f64>,
    /// Its bounds in the window, in logical pixels.
    pub bounds: Bounds<Pixels>,
    /// Whether it has the keyboard focus (or is the focused element's active descendant).
    pub focused: bool,
    /// Whether it is disabled.
    pub disabled: bool,
    /// Whether it is selected, for elements that can be.
    pub selected: Option<bool>,
    /// Whether it is expanded, for elements that expand.
    pub expanded: Option<bool>,
    /// Its toggled state (`true`, `false`, `mixed`), for checkboxes and switches.
    pub toggled: Option<String>,
    /// The nodes it controls (`aria-controls`), by id.
    pub controls: Vec<u64>,
    /// The nodes whose text names it (`aria-labelledby`), by id.
    pub labelled_by: Vec<u64>,
    /// The nodes whose text describes it (`aria-describedby`), by id.
    pub described_by: Vec<u64>,
    /// Its live region's politeness (`polite`, `assertive`), if it is one.
    pub live: Option<String>,
    /// How deep it sits under the window's root (the root is 0).
    pub depth: usize,
    /// Its children's ids.
    pub children: Vec<u64>,
}

/// The accessibility tree of a frame, in tree order, with every debug selector's bounds.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    /// Every node, depth first from the window's root.
    pub nodes: Vec<Node>,
    /// The focused node's id.
    pub focus: Option<u64>,
    /// Every debug selector of the frame with its bounds, by name.
    pub selectors: Vec<(String, Bounds<Pixels>)>,
}

impl Tree {
    pub(crate) fn new(
        update: Option<accesskit::TreeUpdate>,
        selectors: Vec<(String, Bounds<Pixels>)>,
        scale: f32,
    ) -> Self {
        let Some(update) = update else {
            return Tree {
                selectors,
                ..Tree::default()
            };
        };
        let focus = update.focus.0;
        let root = update
            .tree
            .as_ref()
            .map(|tree| tree.root)
            .or_else(|| update.nodes.first().map(|(id, _)| *id));
        let by_id: HashMap<u64, &accesskit::Node> =
            update.nodes.iter().map(|(id, node)| (id.0, node)).collect();
        let mut nodes = Vec::with_capacity(update.nodes.len());
        let mut stack: Vec<(u64, usize)> = root.map(|root| vec![(root.0, 0)]).unwrap_or_default();
        while let Some((id, depth)) = stack.pop() {
            let Some(node) = by_id.get(&id) else {
                continue;
            };
            let children: Vec<u64> = node.children().iter().map(|child| child.0).collect();
            for child in children.iter().rev() {
                stack.push((*child, depth + 1));
            }
            let bounds = node
                .bounds()
                .map(|rect| {
                    let s = scale.max(f32::EPSILON) as f64;
                    Bounds::new(
                        point(px((rect.x0 / s) as f32), px((rect.y0 / s) as f32)),
                        size(
                            px(((rect.x1 - rect.x0) / s) as f32),
                            px(((rect.y1 - rect.y0) / s) as f32),
                        ),
                    )
                })
                .unwrap_or_default();
            nodes.push(Node {
                id,
                role: format!("{:?}", node.role()),
                name: node.label().map(str::to_string),
                value: node.value().map(str::to_string),
                description: node.description().map(str::to_string),
                placeholder: node.placeholder().map(str::to_string),
                numeric_value: node.numeric_value(),
                bounds,
                focused: id == focus,
                disabled: node.is_disabled(),
                selected: node.is_selected(),
                expanded: node.is_expanded(),
                toggled: node.toggled().map(|toggled| match toggled {
                    accesskit::Toggled::True => "true".to_string(),
                    accesskit::Toggled::False => "false".to_string(),
                    accesskit::Toggled::Mixed => "mixed".to_string(),
                }),
                controls: node.controls().iter().map(|id| id.0).collect(),
                labelled_by: node.labelled_by().iter().map(|id| id.0).collect(),
                described_by: node.described_by().iter().map(|id| id.0).collect(),
                live: node.live().and_then(|live| match live {
                    accesskit::Live::Off => None,
                    accesskit::Live::Polite => Some("polite".to_string()),
                    accesskit::Live::Assertive => Some("assertive".to_string()),
                }),
                depth,
                children,
            });
        }
        Tree {
            nodes,
            focus: Some(focus),
            selectors,
        }
    }

    /// The first node, in tree order, whose accessible name is `name` (exactly, then
    /// ignoring case), else whose value is. A table's row or cell that takes its name from
    /// a control inside it gives way to that control: a click on the name is a click on
    /// the button, not on the middle of the cell around it.
    pub fn find(&self, name: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .position(|node| node.name.as_deref() == Some(name))
            .map(|at| self.named_inside(at))
            .or_else(|| {
                self.nodes.iter().find(|node| {
                    node.name
                        .as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(name))
                })
            })
            .or_else(|| {
                self.nodes
                    .iter()
                    .find(|node| node.value.as_deref() == Some(name))
            })
    }

    /// The node at `at`, or for a table's row or cell the first other element in it of the
    /// same name. The nodes are in tree order, so what it holds follows it, deeper.
    fn named_inside(&self, at: usize) -> &Node {
        let holder = |node: &Node| matches!(node.role.as_str(), "Row" | "Cell" | "GridCell");
        let outer = &self.nodes[at];
        if !holder(outer) {
            return outer;
        }
        self.nodes[at + 1..]
            .iter()
            .take_while(|node| node.depth > outer.depth)
            .find(|node| node.name == outer.name && !holder(node))
            .unwrap_or(outer)
    }

    /// The node with keyboard focus.
    pub fn focused(&self) -> Option<&Node> {
        self.nodes.iter().find(|node| node.focused)
    }

    /// The tree as JSON: `{"focus", "nodes": [{"id", "role", "name", "bounds": [x, y, w, h],
    /// …}], "selectors": [{"selector", "bounds"}]}`, with only the fields a node has.
    pub fn to_json(&self) -> Value {
        let rect = |b: &Bounds<Pixels>| {
            json!([
                round(f32::from(b.origin.x)),
                round(f32::from(b.origin.y)),
                round(f32::from(b.size.width)),
                round(f32::from(b.size.height))
            ])
        };
        let nodes: Vec<Value> = self
            .nodes
            .iter()
            .map(|node| {
                let mut object = serde_json::Map::new();
                object.insert("id".into(), json!(node.id));
                object.insert("role".into(), json!(node.role));
                if let Some(name) = &node.name {
                    object.insert("name".into(), json!(name));
                }
                if let Some(value) = &node.value {
                    object.insert("value".into(), json!(value));
                }
                if let Some(description) = &node.description {
                    object.insert("description".into(), json!(description));
                }
                if let Some(placeholder) = &node.placeholder {
                    object.insert("placeholder".into(), json!(placeholder));
                }
                if let Some(value) = node.numeric_value {
                    object.insert("numericValue".into(), json!(value));
                }
                object.insert("bounds".into(), rect(&node.bounds));
                object.insert("depth".into(), json!(node.depth));
                if node.focused {
                    object.insert("focused".into(), json!(true));
                }
                if node.disabled {
                    object.insert("disabled".into(), json!(true));
                }
                if let Some(selected) = node.selected {
                    object.insert("selected".into(), json!(selected));
                }
                if let Some(expanded) = node.expanded {
                    object.insert("expanded".into(), json!(expanded));
                }
                if let Some(toggled) = &node.toggled {
                    object.insert("toggled".into(), json!(toggled));
                }
                for (key, ids) in [
                    ("controls", &node.controls),
                    ("labelledBy", &node.labelled_by),
                    ("describedBy", &node.described_by),
                ] {
                    if !ids.is_empty() {
                        object.insert(key.into(), json!(ids));
                    }
                }
                if let Some(live) = &node.live {
                    object.insert("live".into(), json!(live));
                }
                Value::Object(object)
            })
            .collect();
        let selectors: Vec<Value> = self
            .selectors
            .iter()
            .map(|(selector, bounds)| json!({ "selector": selector, "bounds": rect(bounds) }))
            .collect();
        json!({ "focus": self.focus, "nodes": nodes, "selectors": selectors })
    }
}

fn round(v: f32) -> f64 {
    ((v as f64) * 100.0).round() / 100.0
}
