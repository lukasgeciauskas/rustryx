//! Test support: the accessibility tree a test window exposes once a screen reader is
//! attached (fork patch R29), and the relations between its nodes (`aria-controls`,
//! `aria-labelledby`; fork patches R15 and R31). The core's tests use it, and the crates
//! above the core through the `test-support` feature.

use gpui::VisualTestContext;
use gpui::accesskit::{Node, NodeId, Role, TreeUpdate};

/// A node that controls others: its role and name, and theirs.
pub type Controller = (Role, Option<String>, Vec<(Role, Option<String>)>);

/// One frame's accessibility tree.
pub struct A11yTree(pub TreeUpdate);

/// Attaches a screen reader, draws a frame and reads the tree it built.
pub fn a11y_tree(cx: &mut VisualTestContext) -> A11yTree {
    cx.activate_accessibility();
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    A11yTree(
        cx.accessibility_tree()
            .expect("a screen reader is attached"),
    )
}

impl A11yTree {
    pub fn node(&self, id: NodeId) -> &Node {
        self.0
            .nodes
            .iter()
            .find(|(n, _)| *n == id)
            .map(|(_, node)| node)
            .unwrap_or_else(|| panic!("no node {id:?}"))
    }

    /// The first node with `role` named `label`, if any.
    pub fn try_find(&self, role: Role, label: &str) -> Option<(NodeId, &Node)> {
        self.0
            .nodes
            .iter()
            .find(|(_, node)| node.role() == role && node.label() == Some(label))
            .map(|(id, node)| (*id, node))
    }

    /// The first node with `role` named `label`.
    pub fn find(&self, role: Role, label: &str) -> (NodeId, &Node) {
        self.try_find(role, label).unwrap_or_else(|| {
            let named: Vec<_> = self
                .0
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == role)
                .map(|(_, node)| node.label())
                .collect();
            panic!("no {role:?} named {label:?}; the {role:?} nodes: {named:?}")
        })
    }

    /// The nodes with `role`.
    pub fn all(&self, role: Role) -> Vec<(NodeId, &Node)> {
        self.0
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == role)
            .map(|(id, node)| (*id, node))
            .collect()
    }

    /// The only node with `role`.
    pub fn only(&self, role: Role) -> (NodeId, &Node) {
        let all = self.all(role);
        assert_eq!(all.len(), 1, "one {role:?} node");
        all[0]
    }

    /// The role and name of each node `ids` points at.
    pub fn describe(&self, ids: &[NodeId]) -> Vec<(Role, Option<String>)> {
        ids.iter()
            .map(|id| {
                let node = self.node(*id);
                (node.role(), node.label().map(str::to_owned))
            })
            .collect()
    }

    /// What the node with `role` named `label` controls (`aria-controls`): each node's
    /// role and name.
    pub fn controls_of(&self, role: Role, label: &str) -> Vec<(Role, Option<String>)> {
        self.describe(self.find(role, label).1.controls())
    }

    /// Every node that controls others (`aria-controls`), in tree order: its role and
    /// name, and the role and name of each node it controls.
    pub fn controllers(&self) -> Vec<Controller> {
        self.0
            .nodes
            .iter()
            .filter(|(_, node)| !node.controls().is_empty())
            .map(|(_, node)| {
                (
                    node.role(),
                    node.label().map(str::to_owned),
                    self.describe(node.controls()),
                )
            })
            .collect()
    }

    /// The nodes that name `node` (`aria-labelledby`): each node's role and name.
    pub fn labelled_by(&self, node: &Node) -> Vec<(Role, Option<String>)> {
        self.describe(node.labelled_by())
    }
}
