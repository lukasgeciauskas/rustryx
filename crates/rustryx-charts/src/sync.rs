//! Charts that share a cursor (recharts' `syncId`): every chart given the same sync id
//! shows its tooltip and cursor at the data index the pointer points at in any of them.
//! Recharts syncs on the index, so the charts of a group should hold the same rows.

use std::collections::HashMap;

use gpui::{App, ElementId, Global, SharedString};

/// The pointed-at index of each sync group, and the chart the pointer is in.
#[derive(Default)]
struct SyncGroups(HashMap<SharedString, SyncedIndex>);

impl Global for SyncGroups {}

/// A sync group's pointer: the data index pointed at, and the chart pointing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyncedIndex {
    /// The data index the pointer is over, `None` once it leaves.
    pub index: Option<usize>,
    /// The chart the pointer is in.
    pub source: Option<ElementId>,
}

/// The pointer of sync group `id`, as its charts last reported it.
pub fn synced_index(id: &str, cx: &App) -> SyncedIndex {
    cx.try_global::<SyncGroups>()
        .and_then(|groups| groups.0.get(id).cloned())
        .unwrap_or_default()
}

/// Reports that the pointer in chart `source` of group `id` points at `index`; every
/// window redraws when the group's pointer changes, so its other charts follow.
pub(crate) fn report(id: &SharedString, source: &ElementId, index: Option<usize>, cx: &mut App) {
    let next = SyncedIndex {
        index,
        source: Some(source.clone()),
    };
    let groups = cx.default_global::<SyncGroups>();
    if groups.0.get(id) == Some(&next) {
        return;
    }
    // A chart the pointer left only clears the group it was pointing in.
    if index.is_none()
        && groups
            .0
            .get(id)
            .is_some_and(|current| current.source.as_ref() != Some(source))
    {
        return;
    }
    groups.0.insert(id.clone(), next);
    cx.refresh_windows();
}
