//! The editor state: an immutable snapshot of the node map and the
//! selection, cheap to clone (the map is a persistent, chunked vector shared
//! between snapshots and copied on write).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalEditorState.ts.

use std::rc::Rc;

use serde_json::Value;

use super::node::{Node, NodeKey};
use super::selection::Selection;

const CHUNK: usize = 64;
type Chunk = [Option<Rc<Node>>; CHUNK];

/// The nodes of a state by key: a persistent vector of chunks, so cloning a
/// state copies one pointer per 64 keys and writing a node copies its chunk
/// once per update.
#[derive(Clone, Default)]
pub struct NodeMap {
    chunks: Vec<Option<Rc<Chunk>>>,
    len: usize,
}

fn empty_chunk() -> Chunk {
    std::array::from_fn(|_| None)
}

impl NodeMap {
    /// The node with this key.
    pub fn get(&self, key: NodeKey) -> Option<&Node> {
        let i = key.0 as usize;
        self.chunks
            .get(i / CHUNK)
            .and_then(|c| c.as_ref())
            .and_then(|c| c[i % CHUNK].as_deref())
    }

    pub(crate) fn get_rc(&self, key: NodeKey) -> Option<&Rc<Node>> {
        let i = key.0 as usize;
        self.chunks
            .get(i / CHUNK)
            .and_then(|c| c.as_ref())
            .and_then(|c| c[i % CHUNK].as_ref())
    }

    /// Whether a node has this key.
    pub fn contains(&self, key: NodeKey) -> bool {
        self.get(key).is_some()
    }

    /// The number of nodes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the map is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn insert(&mut self, key: NodeKey, node: Rc<Node>) {
        let i = key.0 as usize;
        let ci = i / CHUNK;
        if self.chunks.len() <= ci {
            self.chunks.resize_with(ci + 1, || None);
        }
        let chunk = self.chunks[ci].get_or_insert_with(|| Rc::new(empty_chunk()));
        let slot = &mut Rc::make_mut(chunk)[i % CHUNK];
        if slot.is_none() {
            self.len += 1;
        }
        *slot = Some(node);
    }

    pub(crate) fn get_mut(&mut self, key: NodeKey) -> Option<&mut Node> {
        let i = key.0 as usize;
        let chunk = self.chunks.get_mut(i / CHUNK)?.as_mut()?;
        chunk[i % CHUNK].as_ref()?;
        let slot = Rc::make_mut(chunk)[i % CHUNK].as_mut()?;
        Some(Rc::make_mut(slot))
    }

    pub(crate) fn remove(&mut self, key: NodeKey) -> Option<Rc<Node>> {
        let i = key.0 as usize;
        let chunk = self.chunks.get_mut(i / CHUNK)?.as_mut()?;
        chunk[i % CHUNK].as_ref()?;
        let taken = Rc::make_mut(chunk)[i % CHUNK].take();
        if taken.is_some() {
            self.len -= 1;
        }
        taken
    }

    /// Every node, in key order.
    pub fn iter(&self) -> impl Iterator<Item = &Node> + '_ {
        self.chunks
            .iter()
            .flatten()
            .flat_map(|c| c.iter().flatten().map(|n| n.as_ref()))
    }

    /// Whether this map and another hold the very same node object for key
    /// (the node was not written between them).
    pub fn same_node(&self, other: &NodeMap, key: NodeKey) -> bool {
        match (self.get_rc(key), other.get_rc(key)) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// An editor state: the node map and the selection. Committed states are
/// read-only snapshots; clone one freely (history keeps them).
#[derive(Clone)]
pub struct EditorState {
    pub(crate) nodes: NodeMap,
    pub(crate) selection: Option<Selection>,
    pub(crate) read_only: bool,
    pub(crate) parsed: bool,
    pub(crate) flush_sync: bool,
    pub(crate) snapshot_id: u64,
}

thread_local! {
    static SNAPSHOT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
}

pub(crate) fn next_snapshot_id() -> u64 {
    SNAPSHOT.with(|c| {
        let v = c.get();
        c.set(v + 1);
        v
    })
}

impl EditorState {
    /// Whether two states are the same committed snapshot (JavaScript's
    /// identity of an EditorState object).
    pub fn same_snapshot(a: &EditorState, b: &EditorState) -> bool {
        a.snapshot_id != 0 && a.snapshot_id == b.snapshot_id
    }

    /// createEmptyEditorState: a root and nothing else.
    pub fn empty() -> Self {
        let mut nodes = NodeMap::default();
        nodes.insert(NodeKey::ROOT, Rc::new(super::cx::new_root_node()));
        Self {
            nodes,
            selection: None,
            read_only: false,
            parsed: false,
            flush_sync: false,
            snapshot_id: 0,
        }
    }

    /// The node map.
    pub fn nodes(&self) -> &NodeMap {
        &self.nodes
    }

    /// The selection.
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// isEmpty: only the root and no selection.
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1 && self.selection.is_none()
    }

    /// clone(selection): a read-only copy, with another selection when given.
    #[must_use]
    pub fn clone_with_selection(&self, selection: Option<Option<Selection>>) -> EditorState {
        let mut s = self.clone();
        if let Some(sel) = selection {
            s.selection = sel;
        }
        s.read_only = true;
        s
    }

    /// toJSON(): the serialized state ({root: ...}).
    pub fn to_json(&self) -> Value {
        super::serialize::export_state(self)
    }

    /// JSON.stringify(editorState.toJSON()), byte for byte as Lexical writes it.
    pub fn to_json_string(&self) -> String {
        super::json::stringify(&self.to_json())
    }

    /// The root's text content.
    pub fn text_content(&self) -> String {
        super::cx::state_text_content(self)
    }
}

impl std::fmt::Debug for EditorState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_json_string())
    }
}
