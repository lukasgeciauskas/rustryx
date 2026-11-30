//! The editor: its registered node types, its committed state, the update
//! cycle (updates, nested updates, transforms to a fixpoint, text
//! normalization, garbage collection, commit), listeners and commands.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalEditor.ts,
//! lexical/src/LexicalUpdates.ts, lexical/src/LexicalGC.ts,
//! lexical/src/LexicalNormalization.ts, lexical/src/utils/mergeRegister.ts.

use std::any::{Any, TypeId};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::rc::{Rc, Weak};

use serde_json::Value;

use super::class::{NodeBase, NodeClass, NodeRegistration, Transform};
use super::commands::{Command, normalize_priority};
use super::cx::{Cx, DirtyElements, DirtyType, KeySet, Work};
use super::editor_state::EditorState;
use super::node::*;
use super::selection::Selection;
use super::state::SharedNodeState;

/// An error an update or a parse reports (Lexical's invariant errors that
/// reach onError).
#[derive(Clone, Debug, PartialEq)]
pub struct EditorError {
    /// The message.
    pub message: String,
}

impl EditorError {
    /// An error with this message.
    pub fn new(message: String) -> Self {
        Self { message }
    }
}

impl fmt::Display for EditorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EditorError {}

/// The function that receives errors.
pub type ErrorHandler = Rc<dyn Fn(&EditorError)>;

/// createEditor's options.
#[derive(Clone)]
pub struct EditorConfig {
    /// The namespace.
    pub namespace: String,
    /// The node types beyond the core five (root, text, line break, tab,
    /// paragraph).
    pub nodes: Vec<NodeRegistration>,
    /// Whether the editor starts editable.
    pub editable: bool,
    /// A headless editor (createHeadlessEditor) skips SELECTION_CHANGE_COMMAND
    /// notifications, as Lexical does with no root element. An editor with a
    /// view sets this false.
    pub headless: bool,
    /// onError (by default errors are logged and the update rolls back).
    pub on_error: Option<ErrorHandler>,
    /// The initial editor state.
    pub editor_state: Option<EditorState>,
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            namespace: String::new(),
            nodes: Vec::new(),
            editable: true,
            headless: true,
            on_error: None,
            editor_state: None,
        }
    }
}

/// update's options (EditorUpdateOptions).
#[derive(Default)]
pub struct UpdateOptions {
    /// Tags for this update (tag).
    pub tags: Vec<String>,
    /// Commit synchronously at the end of the update (discrete).
    pub discrete: bool,
    /// Skip node transforms (skipTransforms).
    pub skip_transforms: bool,
    /// Runs after the commit (onUpdate).
    pub on_update: Option<Box<dyn FnOnce()>>,
}

impl UpdateOptions {
    /// Options with one tag.
    pub fn tag(tag: &str) -> Self {
        Self {
            tags: vec![tag.to_string()],
            ..Self::default()
        }
    }

    /// Discrete options.
    pub fn discrete() -> Self {
        Self {
            discrete: true,
            ..Self::default()
        }
    }

    /// These options plus a tag.
    #[must_use]
    pub fn with_tag(mut self, tag: &str) -> Self {
        self.tags.push(tag.to_string());
        self
    }
}

/// What happened to a node in a commit (NodeMutation).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum NodeMutation {
    /// 'created'
    Created,
    /// 'updated'
    Updated,
    /// 'destroyed'
    Destroyed,
}

/// The mutations of one node type in a commit, in key order.
pub type MutatedNodes = HashMap<String, Vec<(NodeKey, NodeMutation)>>;

/// What update listeners receive (UpdateListenerPayload).
pub struct UpdateListenerPayload {
    /// The committed state.
    pub editor_state: EditorState,
    /// The state before.
    pub prev_editor_state: EditorState,
    /// Elements marked dirty (true when on purpose).
    pub dirty_elements: DirtyElements,
    /// Leaves marked dirty.
    pub dirty_leaves: KeySet,
    /// Text nodes merged by normalization.
    pub normalized_nodes: KeySet,
    /// The update's tags.
    pub tags: Vec<String>,
    /// Mutations by type, when mutation listeners exist.
    pub mutated_nodes: Option<MutatedNodes>,
}

impl UpdateListenerPayload {
    /// Whether the update carried tag.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }
}

/// What mutation listeners receive beside the mutations.
pub struct MutationPayload {
    /// The update's tags.
    pub update_tags: Vec<String>,
    /// The dirty leaves.
    pub dirty_leaves: KeySet,
    /// The state before.
    pub prev_editor_state: EditorState,
}

/// An update listener.
pub type UpdateListener = Rc<dyn Fn(&UpdateListenerPayload)>;
/// A text content listener.
pub type TextContentListener = Rc<dyn Fn(&str)>;
/// An editable listener.
pub type EditableListener = Rc<dyn Fn(bool)>;
/// A mutation listener.
pub type MutationListener = Rc<dyn Fn(&[(NodeKey, NodeMutation)], &MutationPayload)>;
/// A command listener over any payload.
pub type AnyCommandListener = Rc<dyn Fn(&mut Cx, &dyn Any) -> bool>;
/// An update closure.
pub type UpdateFn = Box<dyn FnOnce(&mut Cx)>;
/// The function a registration returns to undo itself.
pub type Unregister = Box<dyn FnOnce()>;

/// mergeRegister: one unregister that runs several, last first.
pub fn merge_register(funcs: Vec<Unregister>) -> Unregister {
    Box::new(move || {
        for f in funcs.into_iter().rev() {
            f();
        }
    })
}

pub(crate) struct RegisteredNode {
    pub(crate) builtin: Option<NodeType>,
    pub(crate) class: Option<Rc<dyn NodeClass>>,
    pub(crate) transforms: RefCell<Vec<(u64, Transform)>>,
    pub(crate) shared_state: Rc<SharedNodeState>,
}

pub(crate) struct Pending {
    pub(crate) state: EditorState,
    pub(crate) work: Work,
}

type CommandSlots = [Vec<(u64, AnyCommandListener)>; 5];

#[derive(Default)]
pub(crate) struct Listeners {
    pub(crate) update: Vec<(u64, UpdateListener)>,
    pub(crate) text_content: Vec<(u64, TextContentListener)>,
    pub(crate) editable: Vec<(u64, EditableListener)>,
    pub(crate) mutation: Vec<(u64, String, MutationListener)>,
}

pub(crate) struct EditorInner {
    pub(crate) namespace: String,
    pub(crate) types: HashMap<String, RegisteredNode>,
    pub(crate) committed: RefCell<EditorState>,
    pub(crate) pending: RefCell<Option<Pending>>,
    pub(crate) updating: Cell<bool>,
    pub(crate) active: Cell<bool>,
    pub(crate) queued: RefCell<VecDeque<(UpdateFn, UpdateOptions)>>,
    pub(crate) cascade_count: Cell<u32>,
    pub(crate) batch_depth: Cell<u32>,
    pub(crate) commit_scheduled: Cell<bool>,
    pub(crate) composition_key: Cell<Option<NodeKey>>,
    pub(crate) editable: Cell<bool>,
    pub(crate) headless: Cell<bool>,
    pub(crate) last_notified_selection: RefCell<Option<Selection>>,
    pub(crate) listeners: RefCell<Listeners>,
    pub(crate) commands: RefCell<HashMap<&'static str, CommandSlots>>,
    pub(crate) next_id: Cell<u64>,
    pub(crate) on_error: Option<ErrorHandler>,
    pub(crate) data: RefCell<HashMap<TypeId, Rc<dyn Any>>>,
    pub(crate) hooks: RefCell<Option<Rc<dyn super::modify::SelectionLayout>>>,
    pub(crate) blur_handler: RefCell<Option<Rc<dyn Fn()>>>,
    pub(crate) deferred_set_state: RefCell<Option<(EditorState, Option<String>)>>,
}

/// A Lexical editor. Cheap to clone (a shared handle).
#[derive(Clone)]
pub struct Editor {
    pub(crate) inner: Rc<EditorInner>,
}

thread_local! {
    static NULL_EDITOR: Editor = Editor::new(EditorConfig {
        nodes: super::class::default_nodes(),
        ..EditorConfig::default()
    });
}

/// An editor used for reads that have no editor (toJSON of a bare state).
pub(crate) fn null_editor() -> Editor {
    NULL_EDITOR.with(|e| e.clone())
}

fn builtin_transforms(ty: NodeType) -> Vec<Transform> {
    let mut out: Vec<Transform> = Vec::new();
    match ty {
        NodeType::List => out.push(Rc::new(|cx: &mut Cx, k: NodeKey| cx.list_node_transform(k))),
        NodeType::ListItem => out.push(Rc::new(|cx: &mut Cx, k: NodeKey| {
            cx.list_item_node_transform(k)
        })),
        _ => {}
    }
    out
}

fn normalize_shadow_root_children_transform() -> Transform {
    Rc::new(|cx: &mut Cx, k: NodeKey| cx.normalize_shadow_root_children(k))
}

impl Editor {
    /// createEditor(config).
    pub fn new(config: EditorConfig) -> Self {
        let mut types: HashMap<String, RegisteredNode> = HashMap::new();
        let mut next_id = 1u64;
        let register_builtin =
            |types: &mut HashMap<String, RegisteredNode>, ty: NodeType, next_id: &mut u64| {
                let mut transforms = Vec::new();
                for t in builtin_transforms(ty) {
                    transforms.push((*next_id, t));
                    *next_id += 1;
                }
                let is_element = !matches!(
                    ty,
                    NodeType::Text
                        | NodeType::Tab
                        | NodeType::CodeHighlight
                        | NodeType::LineBreak
                        | NodeType::HorizontalRule
                );
                if is_element {
                    transforms.push((*next_id, normalize_shadow_root_children_transform()));
                    *next_id += 1;
                }
                let mut shared = SharedNodeState::default();
                if ty == NodeType::Quote {
                    let cfg = super::behavior::quote_shadow_root_state();
                    shared.flat_keys.push("shadowRoot".into());
                    shared.flat_configs.push(cfg.clone());
                    shared.configs.borrow_mut().insert("shadowRoot".into(), cfg);
                }
                types.insert(
                    ty.builtin_name().to_string(),
                    RegisteredNode {
                        builtin: Some(ty),
                        class: None,
                        transforms: RefCell::new(transforms),
                        shared_state: Rc::new(shared),
                    },
                );
            };
        for ty in [
            NodeType::Root,
            NodeType::Text,
            NodeType::LineBreak,
            NodeType::Tab,
            NodeType::Paragraph,
        ] {
            register_builtin(&mut types, ty, &mut next_id);
        }
        for reg in &config.nodes {
            match reg {
                NodeRegistration::Builtin(ty) => register_builtin(&mut types, *ty, &mut next_id),
                NodeRegistration::Custom(class) => {
                    let mut transforms = Vec::new();
                    if let Some(t) = class.transform() {
                        transforms.push((next_id, t));
                        next_id += 1;
                    }
                    if class.base() == NodeBase::Element {
                        transforms.push((next_id, normalize_shadow_root_children_transform()));
                        next_id += 1;
                    }
                    let shared = SharedNodeState::default();
                    let mut shared = shared;
                    for rs in class.state_configs() {
                        if rs.flat {
                            shared.flat_keys.push(rs.config.key().to_string());
                            shared.flat_configs.push(rs.config.clone());
                        }
                        shared
                            .configs
                            .borrow_mut()
                            .insert(rs.config.key().to_string(), rs.config.clone());
                    }
                    types.insert(
                        class.node_type().to_string(),
                        RegisteredNode {
                            builtin: None,
                            class: Some(class.clone()),
                            transforms: RefCell::new(transforms),
                            shared_state: Rc::new(shared),
                        },
                    );
                }
            }
        }
        let inner = EditorInner {
            namespace: config.namespace.clone(),
            types,
            committed: RefCell::new({
                let mut s = EditorState::empty();
                s.read_only = true;
                s
            }),
            pending: RefCell::new(None),
            updating: Cell::new(false),
            active: Cell::new(false),
            queued: RefCell::new(VecDeque::new()),
            cascade_count: Cell::new(0),
            batch_depth: Cell::new(0),
            commit_scheduled: Cell::new(false),
            composition_key: Cell::new(None),
            editable: Cell::new(config.editable),
            headless: Cell::new(config.headless),
            last_notified_selection: RefCell::new(None),
            listeners: RefCell::new(Listeners::default()),
            commands: RefCell::new(HashMap::new()),
            next_id: Cell::new(next_id),
            on_error: config.on_error.clone(),
            data: RefCell::new(HashMap::new()),
            hooks: RefCell::new(None),
            blur_handler: RefCell::new(None),
            deferred_set_state: RefCell::new(None),
        };
        let editor = Editor {
            inner: Rc::new(inner),
        };
        if let Some(initial) = config.editor_state {
            *editor.inner.pending.borrow_mut() = Some(Pending {
                state: initial,
                work: Work {
                    dirty_type: DirtyType::FullReconcile,
                    ..Work::default()
                },
            });
        }
        super::events::register_default_command_handlers(&editor);
        editor
    }

    /// createHeadlessEditor(config with these nodes).
    pub fn headless(nodes: Vec<NodeRegistration>) -> Self {
        Self::new(EditorConfig {
            nodes,
            headless: true,
            ..EditorConfig::default()
        })
    }

    pub(crate) fn next_id(&self) -> u64 {
        let id = self.inner.next_id.get();
        self.inner.next_id.set(id + 1);
        id
    }

    fn weak(&self) -> Weak<EditorInner> {
        Rc::downgrade(&self.inner)
    }

    /// The namespace.
    pub fn namespace(&self) -> &str {
        &self.inner.namespace
    }

    /// Whether two handles are the same editor.
    pub fn ptr_eq(&self, other: &Editor) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }

    /// hasNode: whether a type is registered.
    pub fn has_node(&self, type_name: &str) -> bool {
        self.inner.types.contains_key(type_name)
    }

    pub(crate) fn registered_type(
        &self,
        type_name: &str,
    ) -> Option<Result<NodeType, Rc<dyn NodeClass>>> {
        let r = self.inner.types.get(type_name)?;
        Some(match (&r.builtin, &r.class) {
            (Some(t), _) => Ok(*t),
            (None, Some(c)) => Err(c.clone()),
            _ => return None,
        })
    }

    /// The registered custom class of a type.
    pub fn custom_class(&self, type_name: &str) -> Option<Rc<dyn NodeClass>> {
        self.inner
            .types
            .get(type_name)
            .and_then(|r| r.class.clone())
    }

    pub(crate) fn shared_node_state(&self, type_name: &str) -> Rc<SharedNodeState> {
        match self.inner.types.get(type_name) {
            Some(r) => r.shared_state.clone(),
            None => Rc::new(SharedNodeState::default()),
        }
    }

    /// Plugin storage: a value of type T kept on the editor (as Lexical's
    /// plugins keep state in closures and WeakMaps keyed by editor).
    pub fn set_data<T: Any>(&self, value: Rc<T>) {
        self.inner
            .data
            .borrow_mut()
            .insert(TypeId::of::<T>(), value);
    }

    /// The value set_data stored for T.
    pub fn data<T: Any>(&self) -> Option<Rc<T>> {
        let v = self.inner.data.borrow().get(&TypeId::of::<T>()).cloned()?;
        v.downcast::<T>().ok()
    }

    /// The layout hooks the selection's line and vertical movement use.
    pub fn set_selection_layout(&self, layout: Option<Rc<dyn super::modify::SelectionLayout>>) {
        *self.inner.hooks.borrow_mut() = layout;
    }

    pub(crate) fn selection_layout(&self) -> Option<Rc<dyn super::modify::SelectionLayout>> {
        self.inner.hooks.borrow().clone()
    }

    /// What editor.blur() does: the view's handler (the rich text Escape
    /// handler calls it).
    pub fn set_blur_handler(&self, handler: Option<Rc<dyn Fn()>>) {
        *self.inner.blur_handler.borrow_mut() = handler;
    }

    /// blur(): calls the view's blur handler.
    pub fn request_blur(&self) {
        let h = self.inner.blur_handler.borrow().clone();
        if let Some(h) = h {
            h();
        }
    }

    /// setEditorState from inside an update (history's undo and redo): the
    /// running update commits first, then the state is set, as Lexical's
    /// setEditorState does when called from a command listener.
    pub fn request_set_editor_state(&self, state: EditorState, tag: Option<&str>) {
        if self.inner.active.get() {
            *self.inner.deferred_set_state.borrow_mut() = Some((state, tag.map(str::to_string)));
        } else {
            self.set_editor_state(state, tag);
        }
    }

    // -----------------------------------------------------------------------
    // State
    // -----------------------------------------------------------------------

    /// getEditorState: the committed state.
    pub fn get_editor_state(&self) -> EditorState {
        self.inner.committed.borrow().clone()
    }

    /// Whether an update is waiting to commit.
    pub fn has_pending_update(&self) -> bool {
        self.inner.pending.borrow().is_some()
    }

    /// isComposing.
    pub fn is_composing(&self) -> bool {
        self.inner.composition_key.get().is_some()
    }

    /// isEditable.
    pub fn is_editable(&self) -> bool {
        self.inner.editable.get()
    }

    /// setEditable: changes editability and tells the editable listeners.
    pub fn set_editable(&self, editable: bool) {
        if self.inner.editable.get() != editable {
            self.inner.editable.set(editable);
            let listeners: Vec<EditableListener> = self
                .inner
                .listeners
                .borrow()
                .editable
                .iter()
                .map(|(_, l)| l.clone())
                .collect();
            let prev = self.inner.updating.replace(true);
            for l in listeners {
                l(editable);
            }
            self.inner.updating.set(prev);
        }
    }

    /// Whether the editor is headless (no SELECTION_CHANGE notifications).
    pub fn is_headless(&self) -> bool {
        self.inner.headless.get()
    }

    /// Sets headlessness (a view attaching makes the editor non-headless,
    /// as setRootElement does).
    pub fn set_headless(&self, headless: bool) {
        self.inner.headless.set(headless);
    }

    /// parseEditorState(json): a state from serialized JSON.
    pub fn parse_editor_state(&self, json: &Value) -> Result<EditorState, EditorError> {
        super::serialize::parse_state(self, json)
    }

    /// parseEditorState(string): a state from a JSON string.
    pub fn parse_editor_state_str(&self, json: &str) -> Result<EditorState, EditorError> {
        let v: Value = serde_json::from_str(json).map_err(|e| EditorError::new(e.to_string()))?;
        self.parse_editor_state(&v)
    }

    /// setEditorState(state, {tag}): replaces the state; a parsed state has
    /// every node marked dirty so transforms run over it.
    pub fn set_editor_state(&self, state: EditorState, tag: Option<&str>) {
        self.batch(|| self.set_editor_state_inner(state, tag));
    }

    fn set_editor_state_inner(&self, state: EditorState, tag: Option<&str>) {
        let is_empty = state.is_empty();
        let parsed = state.parsed;
        let mut writable = state;
        if writable.read_only {
            writable.read_only = false;
            writable.selection = writable.selection.as_ref().map(Selection::clone_clean);
        }
        let has_pending = self
            .inner
            .pending
            .borrow()
            .as_ref()
            .is_some_and(|p| !p.state.is_empty());
        if has_pending {
            if let Some(t) = tag
                && let Some(p) = self.inner.pending.borrow_mut().as_mut()
            {
                p.work.add_tag(t);
            }
            self.commit_pending_updates();
        }
        let mut work = Work {
            dirty_type: DirtyType::FullReconcile,
            ..Work::default()
        };
        work.dirty_elements.set(NodeKey::ROOT, false);
        *self.inner.pending.borrow_mut() = Some(Pending {
            state: writable,
            work,
        });
        self.inner.composition_key.set(None);
        let tag = tag.map(str::to_string);
        let discrete = !self.inner.updating.get();
        self.begin_update(
            Box::new(move |cx: &mut Cx| {
                if let Some(t) = &tag {
                    cx.w.add_tag(t);
                }
                if is_empty {
                    let p = cx.create_paragraph_node();
                    cx.append(NodeKey::ROOT, &[p]);
                }
                if parsed {
                    let entries: Vec<(NodeKey, bool)> = cx
                        .state
                        .nodes
                        .iter()
                        .map(|n| (n.key, n.is_element()))
                        .collect();
                    for (k, is_element) in entries {
                        if is_element {
                            cx.w.dirty_elements.set(k, true);
                        } else {
                            cx.w.dirty_leaves.insert(k);
                        }
                    }
                }
            }),
            UpdateOptions {
                discrete,
                ..UpdateOptions::default()
            },
            false,
        );
    }

    /// read(fn): commits any pending update, then reads the committed state.
    pub fn read<R>(&self, f: impl FnOnce(&Cx) -> R) -> R {
        if !self.inner.active.get() && !self.inner.updating.get() {
            self.commit_pending_updates();
        }
        let cx = Cx::new_read(self.clone(), self.get_editor_state());
        f(&cx)
    }

    /// read('pending', fn): reads the pending state when there is one,
    /// without committing it.
    pub fn read_pending<R>(&self, f: impl FnOnce(&Cx) -> R) -> R {
        let state = match self.inner.pending.borrow().as_ref() {
            Some(p) => p.state.clone(),
            None => self.get_editor_state(),
        };
        let cx = Cx::new_read(self.clone(), state);
        f(&cx)
    }

    /// EditorState.read with this editor: reads any state.
    pub fn read_state<R>(&self, state: &EditorState, f: impl FnOnce(&Cx) -> R) -> R {
        let cx = Cx::new_read(self.clone(), state.clone());
        f(&cx)
    }

    /// toJSON of the committed state, as Lexical's JSON.stringify writes it.
    pub fn to_json_string(&self) -> String {
        self.get_editor_state().to_json_string()
    }

    // -----------------------------------------------------------------------
    // Updates
    // -----------------------------------------------------------------------

    /// Runs f with commits deferred to its end: every update f makes commits
    /// once, as updates in one JavaScript task commit in one microtask.
    pub fn batch<R>(&self, f: impl FnOnce() -> R) -> R {
        let inner = &self.inner;
        inner.batch_depth.set(inner.batch_depth.get() + 1);
        let r = f();
        inner.batch_depth.set(inner.batch_depth.get() - 1);
        if inner.batch_depth.get() == 0 && inner.commit_scheduled.get() {
            inner.commit_scheduled.set(false);
            self.commit_pending_updates();
        }
        r
    }

    /// update(fn): runs fn on the pending state. Inside another update or a
    /// listener it is queued and runs after (Lexical's nested updates). A
    /// non-discrete update commits at the end of the outermost editor call
    /// (or [Editor::batch]).
    pub fn update(&self, f: impl FnOnce(&mut Cx) + 'static) {
        self.update_with(f, UpdateOptions::default());
    }

    /// update(fn, options).
    pub fn update_with(&self, f: impl FnOnce(&mut Cx) + 'static, options: UpdateOptions) {
        if self.inner.updating.get() {
            self.inner
                .queued
                .borrow_mut()
                .push_back((Box::new(f), options));
        } else {
            self.batch(|| self.begin_update(Box::new(f), options, false));
        }
    }

    /// commitPendingUpdates: commits now (what the microtask does).
    pub fn commit_pending(&self) {
        if !self.inner.active.get() {
            self.commit_pending_updates();
        }
    }

    pub(crate) fn begin_update<F: FnOnce(&mut Cx)>(
        &self,
        f: F,
        options: UpdateOptions,
        skip_commit: bool,
    ) {
        let inner = &self.inner;
        if inner.active.get() {
            panic!(
                "An editor call that starts an update was made while an update is running on this editor; use the Cx methods inside updates"
            );
        }
        let committed = self.get_editor_state();
        let taken = inner.pending.borrow_mut().take();
        let (state, mut work, cloned) = match taken {
            Some(p) if !p.state.read_only => (p.state, p.work, false),
            other => {
                let (base, work) = match other {
                    Some(p) => (p.state, p.work),
                    None => (committed.clone(), Work::default()),
                };
                let mut s = base.clone();
                s.read_only = false;
                s.parsed = false;
                s.selection = None;
                (s, work, true)
            }
        };
        for t in &options.tags {
            work.add_tag(t);
        }
        if let Some(on_update) = options.on_update {
            work.deferred.push(on_update);
        }
        let mut skip_transforms = options.skip_transforms;
        let mut cx = Cx {
            editor: self.clone(),
            state,
            read_only: false,
            w: work,
            detached_selection: None,
        };
        cx.state.flush_sync = options.discrete;
        if cloned {
            cx.state.selection = committed.selection.as_ref().map(Selection::clone_clean);
        }
        let previously_updating = inner.updating.replace(true);
        inner.active.set(true);
        let starting_composition_key = inner.composition_key.get();
        f(&mut cx);
        skip_transforms = self.process_nested_updates(&mut cx, skip_transforms);
        if cx.w.dirty_type != DirtyType::NoDirtyNodes {
            if skip_transforms {
                cx.normalize_all_dirty_text_nodes();
            } else {
                cx.apply_all_transforms();
            }
            self.process_nested_updates(&mut cx, false);
            cx.garbage_collect_detached_nodes(&committed);
        }
        if starting_composition_key != inner.composition_key.get() {
            cx.state.flush_sync = true;
        }
        let mut error = None;
        match &cx.state.selection {
            Some(Selection::Range(r)) => {
                if !cx.state.nodes.contains(r.anchor.key) || !cx.state.nodes.contains(r.focus.key) {
                    error = Some(EditorError::new(
                        "updateEditor: selection has been lost because the previously selected nodes have been removed and selection wasn't moved to another node. Ensure selection changes after removing/replacing a selected node.".into(),
                    ));
                }
            }
            Some(Selection::Node(n)) if n.nodes.is_empty() => cx.state.selection = None,
            _ => {}
        }
        inner.active.set(false);
        inner.updating.set(previously_updating);
        cx.w.infinite_transform_count = 0;
        if let Some(e) = error {
            self.report_error(&e);
            *inner.last_notified_selection.borrow_mut() = committed.selection.clone();
            *inner.pending.borrow_mut() = None;
            return;
        }
        let Cx { state, w, .. } = cx;
        let flush_sync = state.flush_sync;
        let dirty_selection = {
            let current = committed.selection.as_ref();
            match &state.selection {
                Some(p) => p.is_dirty() || !p.is(current),
                None => current.is_some(),
            }
        };
        let should_update =
            w.dirty_type != DirtyType::NoDirtyNodes || !w.deferred.is_empty() || dirty_selection;
        *inner.pending.borrow_mut() = Some(Pending { state, work: w });
        let deferred_set = inner.deferred_set_state.borrow_mut().take();
        if let Some((s, tag)) = deferred_set {
            self.set_editor_state_inner(s, tag.as_deref());
            return;
        }
        if skip_commit {
            return;
        }
        if should_update {
            if flush_sync {
                if let Some(p) = inner.pending.borrow_mut().as_mut() {
                    p.state.flush_sync = false;
                }
                self.commit_pending_updates();
            } else if cloned {
                if inner.batch_depth.get() == 0 {
                    self.commit_pending_updates();
                } else {
                    inner.commit_scheduled.set(true);
                }
            }
        } else if cloned {
            *inner.pending.borrow_mut() = None;
        }
    }

    fn process_nested_updates(&self, cx: &mut Cx, initial_skip: bool) -> bool {
        let mut skip = initial_skip;
        loop {
            let next = self.inner.queued.borrow_mut().pop_front();
            let Some((f, options)) = next else {
                break;
            };
            if options.skip_transforms {
                skip = true;
            }
            if options.discrete {
                cx.state.flush_sync = true;
            }
            if let Some(on_update) = options.on_update {
                cx.w.deferred.push(on_update);
            }
            for t in &options.tags {
                cx.w.add_tag(t);
            }
            f(cx);
        }
        skip
    }

    pub(crate) fn report_error(&self, e: &EditorError) {
        if let Some(h) = &self.inner.on_error {
            h(e);
        }
    }

    fn notify_pending_selection_change(&self) {
        let inner = &self.inner;
        for count in 0..=100 {
            let selection = match inner.pending.borrow().as_ref() {
                Some(p) => p.state.selection.clone(),
                None => return,
            };
            let changed = match &selection {
                None => inner.last_notified_selection.borrow().is_some(),
                Some(s) => !s.is(inner.last_notified_selection.borrow().as_ref()),
            };
            if !changed {
                return;
            }
            let skip =
                matches!(selection, None | Some(Selection::Range(_))) && inner.headless.get();
            if skip || count == 100 {
                *inner.last_notified_selection.borrow_mut() =
                    selection.as_ref().map(Selection::clone_clean);
                return;
            }
            self.begin_update(
                Box::new(|cx: &mut Cx| {
                    cx.dispatch_command(&super::commands::SELECTION_CHANGE_COMMAND, &());
                }),
                UpdateOptions::default(),
                true,
            );
        }
    }

    pub(crate) fn commit_pending_updates(&self) {
        let inner = &self.inner;
        if inner.active.get() {
            return;
        }
        self.notify_pending_selection_change();
        let Some(pending) = inner.pending.borrow_mut().take() else {
            return;
        };
        let Pending { mut state, work } = pending;
        state.read_only = true;
        state.snapshot_id = super::editor_state::next_snapshot_id();
        state.flush_sync = false;
        let prev = inner.committed.replace(state.clone());
        let Work {
            dirty_type,
            dirty_leaves,
            dirty_elements,
            normalized_nodes,
            tags,
            deferred,
            ..
        } = work;
        let previously_updating = inner.updating.get();
        let has_mutation_listeners = !inner.listeners.borrow().mutation.is_empty();
        let mutated = if has_mutation_listeners && dirty_type != DirtyType::NoDirtyNodes {
            Some(compute_mutations(
                &prev,
                &state,
                dirty_type,
                &dirty_leaves,
                &dirty_elements,
            ))
        } else {
            None
        };
        if let Some(m) = &mutated {
            let listeners: Vec<(String, MutationListener)> = inner
                .listeners
                .borrow()
                .mutation
                .iter()
                .map(|(_, t, l)| (t.clone(), l.clone()))
                .collect();
            let payload = MutationPayload {
                update_tags: tags.clone(),
                dirty_leaves: dirty_leaves.clone(),
                prev_editor_state: prev.clone(),
            };
            let was = inner.updating.replace(true);
            for (ty, l) in listeners {
                if let Some(list) = m.get(&ty)
                    && !list.is_empty()
                {
                    l(list, &payload);
                }
            }
            inner.updating.set(was);
        }
        let text_listeners: Vec<TextContentListener> = inner
            .listeners
            .borrow()
            .text_content
            .iter()
            .map(|(_, l)| l.clone())
            .collect();
        if !text_listeners.is_empty() {
            let before = prev.text_content();
            let after = state.text_content();
            if before != after {
                let was = inner.updating.replace(true);
                for l in text_listeners {
                    l(&after);
                }
                inner.updating.set(was);
            }
        }
        let update_listeners: Vec<UpdateListener> = inner
            .listeners
            .borrow()
            .update
            .iter()
            .map(|(_, l)| l.clone())
            .collect();
        if !update_listeners.is_empty() {
            let payload = UpdateListenerPayload {
                editor_state: state,
                prev_editor_state: prev,
                dirty_elements,
                dirty_leaves,
                normalized_nodes,
                tags,
                mutated_nodes: mutated,
            };
            let was = inner.updating.replace(true);
            for l in update_listeners {
                l(&payload);
            }
            inner.updating.set(was);
        }
        if !previously_updating && !deferred.is_empty() {
            let was = inner.updating.replace(true);
            for d in deferred {
                d();
            }
            inner.updating.set(was);
        }
        self.trigger_enqueued_updates();
    }

    fn trigger_enqueued_updates(&self) {
        let inner = &self.inner;
        if inner.queued.borrow().is_empty() {
            inner.cascade_count.set(0);
            return;
        }
        let c = inner.cascade_count.get();
        inner.cascade_count.set(c + 1);
        if c > 99 {
            inner.queued.borrow_mut().clear();
            inner.cascade_count.set(0);
            self.report_error(&EditorError::new(format!(
                "One or more update listeners are endlessly enqueueing more updates. May have encountered infinite recursion caused by update listeners that trigger additional updates without a stop condition. Editor namespace: {}",
                inner.namespace
            )));
            return;
        }
        let next = inner.queued.borrow_mut().pop_front();
        if let Some((f, options)) = next {
            self.begin_update(f, options, false);
        }
    }

    // -----------------------------------------------------------------------
    // Listeners
    // -----------------------------------------------------------------------

    /// registerUpdateListener.
    pub fn register_update_listener(
        &self,
        f: impl Fn(&UpdateListenerPayload) + 'static,
    ) -> Unregister {
        let id = self.next_id();
        self.inner
            .listeners
            .borrow_mut()
            .update
            .push((id, Rc::new(f)));
        let weak = self.weak();
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner
                    .listeners
                    .borrow_mut()
                    .update
                    .retain(|(i, _)| *i != id);
            }
        })
    }

    /// registerTextContentListener.
    pub fn register_text_content_listener(&self, f: impl Fn(&str) + 'static) -> Unregister {
        let id = self.next_id();
        self.inner
            .listeners
            .borrow_mut()
            .text_content
            .push((id, Rc::new(f)));
        let weak = self.weak();
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner
                    .listeners
                    .borrow_mut()
                    .text_content
                    .retain(|(i, _)| *i != id);
            }
        })
    }

    /// registerEditableListener.
    pub fn register_editable_listener(&self, f: impl Fn(bool) + 'static) -> Unregister {
        let id = self.next_id();
        self.inner
            .listeners
            .borrow_mut()
            .editable
            .push((id, Rc::new(f)));
        let weak = self.weak();
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner
                    .listeners
                    .borrow_mut()
                    .editable
                    .retain(|(i, _)| *i != id);
            }
        })
    }

    /// registerMutationListener(type, listener, {skipInitialization}): calls
    /// the listener with the type's created, updated and destroyed nodes after
    /// each commit; without skip_initialization it first gets every existing
    /// node of the type as created.
    pub fn register_mutation_listener(
        &self,
        type_name: &str,
        f: impl Fn(&[(NodeKey, NodeMutation)], &MutationPayload) + 'static,
        skip_initialization: bool,
    ) -> Unregister {
        let id = self.next_id();
        let listener: MutationListener = Rc::new(f);
        self.inner.listeners.borrow_mut().mutation.push((
            id,
            type_name.to_string(),
            listener.clone(),
        ));
        if !skip_initialization {
            let prev = self.get_editor_state();
            let existing: Vec<(NodeKey, NodeMutation)> = prev
                .nodes
                .iter()
                .filter(|n| n.type_name() == type_name)
                .map(|n| (n.key, NodeMutation::Created))
                .collect();
            if !existing.is_empty() {
                listener(
                    &existing,
                    &MutationPayload {
                        update_tags: vec!["registerMutationListener".into()],
                        dirty_leaves: KeySet::default(),
                        prev_editor_state: prev,
                    },
                );
            }
        }
        let weak = self.weak();
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner
                    .listeners
                    .borrow_mut()
                    .mutation
                    .retain(|(i, _, _)| *i != id);
            }
        })
    }

    /// registerNodeTransform(type, transform): runs on dirty nodes of the
    /// type during updates; registering marks the type's nodes dirty.
    pub fn register_node_transform(
        &self,
        type_name: &str,
        f: impl Fn(&mut Cx, NodeKey) + 'static,
    ) -> Unregister {
        let id = self.next_id();
        let Some(reg) = self.inner.types.get(type_name) else {
            panic!(
                "Node {type_name} has not been registered. Ensure node has been passed to createEditor."
            );
        };
        reg.transforms.borrow_mut().push((id, Rc::new(f)));
        self.mark_nodes_with_type_as_dirty(type_name);
        let weak = self.weak();
        let ty = type_name.to_string();
        Box::new(move || {
            if let Some(inner) = weak.upgrade()
                && let Some(reg) = inner.types.get(&ty)
            {
                reg.transforms.borrow_mut().retain(|(i, _)| *i != id);
            }
        })
    }

    fn mark_nodes_with_type_as_dirty(&self, type_name: &str) {
        let state = self.get_editor_state();
        let keys: Vec<NodeKey> = state
            .nodes
            .iter()
            .filter(|n| n.type_name() == type_name)
            .map(|n| n.key)
            .collect();
        if keys.is_empty() {
            return;
        }
        let options = if self.has_pending_update() {
            UpdateOptions::default()
        } else {
            UpdateOptions::tag(super::HISTORY_MERGE_TAG)
        };
        self.update_with(
            move |cx: &mut Cx| {
                for k in keys {
                    if cx.has_node(k) {
                        cx.mark_dirty(k);
                    }
                }
            },
            options,
        );
    }

    pub(crate) fn transforms_for(&self, type_name: &str) -> Vec<Transform> {
        match self.inner.types.get(type_name) {
            Some(r) => r
                .transforms
                .borrow()
                .iter()
                .map(|(_, t)| t.clone())
                .collect(),
            None => Vec::new(),
        }
    }

    // -----------------------------------------------------------------------
    // Commands
    // -----------------------------------------------------------------------

    /// registerCommand(command, listener, priority): listeners run from the
    /// highest priority down until one returns true. A BEFORE_* priority
    /// runs ahead of the other listeners of its level.
    pub fn register_command<P: 'static>(
        &self,
        command: &Command<P>,
        f: impl Fn(&mut Cx, &P) -> bool + 'static,
        priority: i32,
    ) -> Unregister {
        let id = self.next_id();
        let listener: AnyCommandListener =
            Rc::new(
                move |cx: &mut Cx, payload: &dyn Any| match payload.downcast_ref::<P>() {
                    Some(p) => f(cx, p),
                    None => false,
                },
            );
        let level = normalize_priority(priority);
        {
            let mut commands = self.inner.commands.borrow_mut();
            let slots = commands.entry(command.name).or_default();
            if level as i32 != priority {
                slots[level].insert(0, (id, listener));
            } else {
                slots[level].push((id, listener));
            }
        }
        let weak = self.weak();
        let name = command.name;
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                let mut commands = inner.commands.borrow_mut();
                if let Some(slots) = commands.get_mut(name) {
                    for s in slots.iter_mut() {
                        s.retain(|(i, _)| *i != id);
                    }
                    if slots.iter().all(Vec::is_empty) {
                        commands.remove(name);
                    }
                }
            }
        })
    }

    pub(crate) fn command_listeners(&self, name: &str, level: usize) -> Vec<AnyCommandListener> {
        self.inner
            .commands
            .borrow()
            .get(name)
            .map(|s| s[level].iter().map(|(_, l)| l.clone()).collect())
            .unwrap_or_default()
    }

    /// dispatchCommand(command, payload) from outside an update: each
    /// priority level runs in an update; returns whether a listener handled
    /// it.
    pub fn dispatch_command<P: 'static>(&self, command: &Command<P>, payload: &P) -> bool {
        self.batch(|| {
            if command.name == super::commands::SELECTION_CHANGE_COMMAND.name {
                // Recorded as notified, as triggerCommandListeners does.
                let sel = self.get_editor_state().selection.clone();
                *self.inner.last_notified_selection.borrow_mut() = sel;
            }
            for level in (0..5).rev() {
                let listeners = self.command_listeners(command.name, level);
                if listeners.is_empty() {
                    continue;
                }
                let mut handled = false;
                self.begin_update(
                    |cx: &mut Cx| {
                        for l in listeners {
                            if l(cx, payload as &dyn Any) {
                                handled = true;
                                return;
                            }
                        }
                    },
                    UpdateOptions::default(),
                    false,
                );
                if handled {
                    return true;
                }
            }
            false
        })
    }
}

impl Cx {
    /// dispatchCommand inside an update: runs the listeners in this update.
    pub fn dispatch_command<P: 'static>(&mut self, command: &Command<P>, payload: &P) -> bool {
        if command.name == super::commands::SELECTION_CHANGE_COMMAND.name {
            let sel = self.state.selection.as_ref().map(Selection::clone_clean);
            *self.editor.inner.last_notified_selection.borrow_mut() = sel;
        }
        let editor = self.editor.clone();
        for level in (0..5).rev() {
            for l in editor.command_listeners(command.name, level) {
                if l(self, payload as &dyn Any) {
                    return true;
                }
            }
        }
        false
    }

    /// $normalizeTextNode: removes an empty simple text node or merges it with
    /// compatible simple neighbours.
    pub fn normalize_text_node(&mut self, key: NodeKey) {
        let mut node = key;
        if self.node(node).text_str().is_empty()
            && self.is_simple_text(node)
            && !self.is_unmergeable(node)
        {
            self.remove(node);
            return;
        }
        while let Some(prev) = self.node(node).prev {
            if !(self.node(prev).is_text()
                && self.is_simple_text(prev)
                && !self.is_unmergeable(prev))
            {
                break;
            }
            if self.node(prev).text_str().is_empty() {
                self.remove(prev);
            } else if self.can_simple_text_nodes_be_merged(prev, node) {
                node = self.merge_text_nodes(prev, node);
                break;
            } else {
                break;
            }
        }
        while let Some(next) = self.node(node).next {
            if !(self.node(next).is_text()
                && self.is_simple_text(next)
                && !self.is_unmergeable(next))
            {
                break;
            }
            if self.node(next).text_str().is_empty() {
                self.remove(next);
            } else if self.can_simple_text_nodes_be_merged(node, next) {
                self.merge_text_nodes(node, next);
                break;
            } else {
                break;
            }
        }
    }

    fn can_simple_text_nodes_be_merged(&self, a: NodeKey, b: NodeKey) -> bool {
        let (na, nb) = (self.node(a), self.node(b));
        let (ta, tb) = (na.text().expect("text"), nb.text().expect("text"));
        ta.mode == tb.mode
            && ta.format == tb.format
            && ta.style == tb.style
            && (na.state.is_none()
                || super::state::NodeState::are_equivalent(na.state.as_ref(), nb.state.as_ref()))
    }

    fn merge_text_nodes(&mut self, a: NodeKey, b: NodeKey) -> NodeKey {
        let w = self.merge_with_sibling(a, b);
        self.w.normalized_nodes.insert(a);
        self.w.normalized_nodes.insert(b);
        w
    }

    fn is_valid_for_transform(&self, key: NodeKey) -> bool {
        self.has_node(key) && Some(key) != self.get_composition_key() && self.is_attached(key)
    }

    pub(crate) fn normalize_all_dirty_text_nodes(&mut self) {
        for k in self.w.dirty_leaves.to_vec() {
            if self.has_node(k)
                && self.node(k).is_text()
                && self.is_attached(k)
                && self.is_simple_text(k)
                && !self.is_unmergeable(k)
            {
                self.normalize_text_node(k);
            }
        }
    }

    fn apply_transforms(&mut self, key: NodeKey, cache: &mut HashMap<String, Vec<Transform>>) {
        let ty = self.node(key).type_name().to_string();
        let transforms = cache
            .entry(ty.clone())
            .or_insert_with(|| self.editor.transforms_for(&ty))
            .clone();
        for t in transforms {
            t(self, key);
            if !self.has_node(key) || !self.is_attached(key) {
                break;
            }
        }
    }

    /// $applyAllTransforms: normalizes dirty text and runs transforms on dirty
    /// nodes until no node is dirtied any more.
    pub(crate) fn apply_all_transforms(&mut self) {
        let mut cache: HashMap<String, Vec<Transform>> = HashMap::new();
        let mut acc_leaves = std::mem::take(&mut self.w.dirty_leaves);
        let mut acc_elements: Option<DirtyElements> = None;
        let mut ue = std::mem::take(&mut self.w.dirty_elements);
        let mut ul = acc_leaves.to_vec();
        while !ul.is_empty() || !ue.is_empty() {
            if !ul.is_empty() {
                self.w.dirty_leaves = KeySet::default();
                // Elements dirtied while leaves transform join the elements
                // still to transform (Lexical's live map).
                self.w.dirty_elements = std::mem::take(&mut ue);
                for k in ul {
                    if self.has_node(k)
                        && self.node(k).is_text()
                        && self.is_attached(k)
                        && self.is_simple_text(k)
                        && !self.is_unmergeable(k)
                    {
                        self.normalize_text_node(k);
                    }
                    if self.is_valid_for_transform(k) {
                        self.apply_transforms(k, &mut cache);
                    }
                    acc_leaves.insert(k);
                }
                ue = std::mem::take(&mut self.w.dirty_elements);
                ul = self.w.dirty_leaves.to_vec();
                if !ul.is_empty() {
                    self.w.infinite_transform_count += 1;
                    continue;
                }
            }
            self.w.dirty_leaves = KeySet::default();
            self.w.dirty_elements = DirtyElements::default();
            if ue.remove(NodeKey::ROOT) {
                ue.set(NodeKey::ROOT, true);
            }
            let list = ue.to_vec();
            match acc_elements.as_mut() {
                None => acc_elements = Some(ue.clone()),
                Some(acc) => {
                    for &(k, v) in &list {
                        acc.set(k, v);
                    }
                }
            }
            for (k, intentional) in list {
                if !intentional {
                    continue;
                }
                if self.is_valid_for_transform(k) {
                    self.apply_transforms(k, &mut cache);
                }
            }
            ul = self.w.dirty_leaves.to_vec();
            ue = std::mem::take(&mut self.w.dirty_elements);
            self.w.infinite_transform_count += 1;
            self.error_on_infinite_transforms();
        }
        self.w.dirty_leaves = acc_leaves;
        self.w.dirty_elements = acc_elements.unwrap_or(ue);
    }

    /// $garbageCollectDetachedNodes: drops detached nodes from the state.
    pub(crate) fn garbage_collect_detached_nodes(&mut self, prev: &EditorState) {
        let mut to_delete: Vec<NodeKey> = Vec::new();
        for (k, _) in self.w.dirty_elements.to_vec() {
            if self.has_node(k) && !self.is_attached(k) {
                if self.node(k).is_element() {
                    self.gc_deep_children(k, prev, &mut to_delete, true);
                }
                if !prev.nodes.contains(k) {
                    self.w.dirty_elements.remove(k);
                }
                to_delete.push(k);
            }
        }
        for k in self.w.dirty_leaves.to_vec() {
            if self.has_node(k) && !self.is_attached(k) {
                if !prev.nodes.contains(k) {
                    self.w.dirty_leaves.remove(k);
                }
                to_delete.push(k);
            }
        }
        for k in to_delete {
            self.state.nodes.remove(k);
        }
        if let Some(ck) = self.editor.inner.composition_key.get()
            && !self.state.nodes.contains(ck)
        {
            self.editor.inner.composition_key.set(None);
        }
    }

    fn gc_deep_children(
        &mut self,
        key: NodeKey,
        prev: &EditorState,
        to_delete: &mut Vec<NodeKey>,
        elements: bool,
    ) {
        let _ = elements;
        let mut child = self.get_first_child(key);
        while let Some(c) = child {
            if self.node(c).parent == Some(key) {
                if self.node(c).is_element() {
                    self.gc_deep_children(c, prev, to_delete, true);
                }
                if !prev.nodes.contains(c) {
                    // The child came and went in this update.
                    if self.node(c).is_element() {
                        self.w.dirty_elements.remove(c);
                    } else {
                        self.w.dirty_leaves.remove(c);
                    }
                }
                to_delete.push(c);
            }
            child = self.node(c).next;
        }
    }

    /// The ElementNode $transform: inline children of a root or shadow root
    /// get wrapped in their parent element node ($normalizeShadowRootChildren).
    pub(crate) fn normalize_shadow_root_children(&mut self, key: NodeKey) {
        if !self.is_root_or_shadow_root(Some(key)) {
            return;
        }
        let mut block: Option<NodeKey> = None;
        for child in self.get_children(key) {
            if self.is_inline(child) {
                let b = match block {
                    Some(b) => b,
                    None => {
                        let parent = self.create_parent_element_node(child);
                        self.replace(child, parent, false)
                    }
                };
                self.append(b, &[child]);
                block = Some(b);
            } else {
                block = None;
            }
        }
    }
}

fn compute_mutations(
    prev: &EditorState,
    next: &EditorState,
    dirty_type: DirtyType,
    dirty_leaves: &KeySet,
    dirty_elements: &DirtyElements,
) -> MutatedNodes {
    let mut keys: Vec<NodeKey> = Vec::new();
    if dirty_type == DirtyType::FullReconcile {
        let mut set = std::collections::BTreeSet::new();
        for n in prev.nodes.iter() {
            set.insert(n.key);
        }
        for n in next.nodes.iter() {
            set.insert(n.key);
        }
        keys.extend(set);
    } else {
        let mut seen = std::collections::HashSet::new();
        for k in dirty_leaves
            .iter()
            .chain(dirty_elements.iter().map(|(k, _)| k))
        {
            if seen.insert(k) {
                keys.push(k);
            }
        }
    }
    let mut out: MutatedNodes = HashMap::new();
    let prev_cx = Cx::new_read(null_editor(), prev.clone());
    let next_cx = Cx::new_read(null_editor(), next.clone());
    let mut extra: Vec<NodeKey> = Vec::new();
    for &k in &keys {
        if prev.nodes.contains(k)
            && prev_cx.is_attached(k)
            && !(next.nodes.contains(k) && next_cx.is_attached(k))
            && prev_cx.node(k).is_element()
        {
            let mut stack = prev_cx.get_children(k);
            while let Some(c) = stack.pop() {
                extra.push(c);
                if prev_cx.node(c).is_element() {
                    stack.extend(prev_cx.get_children(c));
                }
            }
        }
    }
    let mut seen_all: std::collections::HashSet<NodeKey> = keys.iter().copied().collect();
    for e in extra {
        if seen_all.insert(e) {
            keys.push(e);
        }
    }
    for k in keys {
        let in_prev = prev.nodes.contains(k) && prev_cx.is_attached(k);
        let in_next = next.nodes.contains(k) && next_cx.is_attached(k);
        let mutation = match (in_prev, in_next) {
            (false, true) => NodeMutation::Created,
            (true, false) => NodeMutation::Destroyed,
            (true, true) if !prev.nodes.same_node(&next.nodes, k) => NodeMutation::Updated,
            _ => continue,
        };
        let ty = if in_next {
            next.nodes.get(k).map(|n| n.type_name().to_string())
        } else {
            prev.nodes.get(k).map(|n| n.type_name().to_string())
        };
        if let Some(ty) = ty {
            out.entry(ty).or_default().push((k, mutation));
        }
    }
    out
}
