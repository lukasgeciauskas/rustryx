//! Test support: the accessibility tree a test window exposes once a screen reader is
//! attached (fork patch R29), and the relations between its nodes (`aria-controls`,
//! `aria-labelledby`; fork patches R15 and R31).

use gpui::VisualTestContext;
use gpui::accesskit::{NodeId, Role, TreeUpdate};

/// A node that controls others: its role and name, and theirs.
pub(crate) type Controller = (Role, Option<String>, Vec<(Role, Option<String>)>);

/// One frame's accessibility tree.
pub(crate) struct A11yTree(pub TreeUpdate);

/// Attaches a screen reader, draws a frame and reads the tree it built.
pub(crate) fn a11y_tree(cx: &mut VisualTestContext) -> A11yTree {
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
    /// The role and name of each node `ids` points at.
    pub(crate) fn describe(&self, ids: &[NodeId]) -> Vec<(Role, Option<String>)> {
        ids.iter()
            .map(|id| {
                let node = self
                    .0
                    .nodes
                    .iter()
                    .find(|(n, _)| n == id)
                    .map(|(_, node)| node)
                    .unwrap_or_else(|| panic!("no node {id:?}"));
                (node.role(), node.label().map(str::to_owned))
            })
            .collect()
    }

    /// Every node that controls others (`aria-controls`), in tree order: its role and
    /// name, and the role and name of each node it controls.
    pub(crate) fn controllers(&self) -> Vec<Controller> {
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
}
