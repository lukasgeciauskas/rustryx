//! NodeState: typed per-node values stored beside a node's fields and
//! serialized under its "$" key (createState, $getState, $setState).
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalNodeState.ts.

use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Map, Value};

/// A NodeState config of any value type, as the engine stores it.
pub trait AnyStateConfig {
    /// The key it serializes under.
    fn key(&self) -> &str;
    /// parse, boxed.
    fn parse_any(&self, json: Option<&Value>) -> Rc<dyn Any>;
    /// unparse of a boxed value.
    fn unparse_any(&self, value: &dyn Any) -> Value;
    /// isEqual of two boxed values.
    fn is_equal_any(&self, a: &dyn Any, b: &dyn Any) -> bool;
    /// The default value, boxed.
    fn default_any(&self) -> Rc<dyn Any>;
    /// resetOnCopyNode.
    fn reset_on_copy_node(&self) -> bool;
}

type ParseFn<V> = Rc<dyn Fn(Option<&Value>) -> V>;
type UnparseFn<V> = Rc<dyn Fn(&V) -> Value>;
type EqualFn<V> = Rc<dyn Fn(&V, &V) -> bool>;

/// A typed NodeState config (createState(key, {parse, unparse, isEqual})).
/// The default value is parse(undefined), as in Lexical.
pub struct StateConfig<V> {
    key: String,
    parse: ParseFn<V>,
    unparse: UnparseFn<V>,
    is_equal: EqualFn<V>,
    default: V,
    reset_on_copy_node: bool,
}

impl<V: Clone + PartialEq + 'static> StateConfig<V> {
    /// createState(key, {parse, unparse}): isEqual is structural equality.
    pub fn new(
        key: impl Into<String>,
        parse: impl Fn(Option<&Value>) -> V + 'static,
        unparse: impl Fn(&V) -> Value + 'static,
    ) -> Rc<Self> {
        let parse: ParseFn<V> = Rc::new(parse);
        let default = parse(None);
        Rc::new(Self {
            key: key.into(),
            parse,
            unparse: Rc::new(unparse),
            is_equal: Rc::new(|a: &V, b: &V| a == b),
            default,
            reset_on_copy_node: false,
        })
    }
}

impl<V: Clone + 'static> StateConfig<V> {
    /// createState with every option: a custom isEqual and resetOnCopyNode.
    pub fn with_options(
        key: impl Into<String>,
        parse: impl Fn(Option<&Value>) -> V + 'static,
        unparse: impl Fn(&V) -> Value + 'static,
        is_equal: impl Fn(&V, &V) -> bool + 'static,
        reset_on_copy_node: bool,
    ) -> Rc<Self> {
        let parse: ParseFn<V> = Rc::new(parse);
        let default = parse(None);
        Rc::new(Self {
            key: key.into(),
            parse,
            unparse: Rc::new(unparse),
            is_equal: Rc::new(is_equal),
            default,
            reset_on_copy_node,
        })
    }

    /// The key.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The default value.
    pub fn default_value(&self) -> &V {
        &self.default
    }

    /// parse.
    pub fn parse(&self, json: Option<&Value>) -> V {
        (self.parse)(json)
    }

    /// unparse.
    pub fn unparse(&self, value: &V) -> Value {
        (self.unparse)(value)
    }

    /// isEqual.
    pub fn is_equal(&self, a: &V, b: &V) -> bool {
        (self.is_equal)(a, b)
    }
}

impl StateConfig<bool> {
    /// A boolean state (booleanValue()): JSON booleans parse as themselves,
    /// anything else as false.
    pub fn boolean(key: impl Into<String>) -> Rc<Self> {
        Self::new(
            key,
            |v| matches!(v, Some(Value::Bool(true))),
            |b| Value::Bool(*b),
        )
    }
}

impl StateConfig<Value> {
    /// A state holding raw JSON (parse: v => v ?? null).
    pub fn json(key: impl Into<String>) -> Rc<Self> {
        Self::new(key, |v| v.cloned().unwrap_or(Value::Null), |v| v.clone())
    }
}

impl<V: Clone + 'static> AnyStateConfig for StateConfig<V> {
    fn key(&self) -> &str {
        &self.key
    }
    fn parse_any(&self, json: Option<&Value>) -> Rc<dyn Any> {
        Rc::new((self.parse)(json))
    }
    fn unparse_any(&self, value: &dyn Any) -> Value {
        match value.downcast_ref::<V>() {
            Some(v) => (self.unparse)(v),
            None => Value::Null,
        }
    }
    fn is_equal_any(&self, a: &dyn Any, b: &dyn Any) -> bool {
        match (a.downcast_ref::<V>(), b.downcast_ref::<V>()) {
            (Some(a), Some(b)) => (self.is_equal)(a, b),
            _ => false,
        }
    }
    fn default_any(&self) -> Rc<dyn Any> {
        Rc::new(self.default.clone())
    }
    fn reset_on_copy_node(&self) -> bool {
        self.reset_on_copy_node
    }
}

/// The state configs every node of one type shares (Lexical's
/// SharedNodeState): the configs seen so far by key, and the flat keys.
#[derive(Default)]
pub struct SharedNodeState {
    pub(crate) configs: RefCell<HashMap<String, Rc<dyn AnyStateConfig>>>,
    pub(crate) flat_keys: Vec<String>,
    pub(crate) flat_configs: Vec<Rc<dyn AnyStateConfig>>,
}

const UNSAFE_STATE_KEYS: [&str; 3] = ["__proto__", "constructor", "prototype"];

type KnownEntry = (Rc<dyn AnyStateConfig>, Rc<dyn Any>);

#[derive(Clone)]
pub(crate) struct NodeStateInner {
    pub(crate) shared: Rc<SharedNodeState>,
    pub(crate) unknown: Option<Map<String, Value>>,
    pub(crate) known: Vec<KnownEntry>,
}

/// A node's NodeState: the values it holds, known (parsed by a config) and
/// unknown (raw JSON no config has read yet).
#[derive(Clone)]
pub struct NodeState {
    pub(crate) inner: Rc<RefCell<NodeStateInner>>,
}

impl std::fmt::Debug for NodeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NodeState(")?;
        f.write_str(&Value::Object(self.to_json()).to_string())?;
        f.write_str(")")
    }
}

impl NodeState {
    pub(crate) fn new(shared: Rc<SharedNodeState>) -> Self {
        Self {
            inner: Rc::new(RefCell::new(NodeStateInner {
                shared,
                unknown: None,
                known: Vec::new(),
            })),
        }
    }

    /// The value a config reads (NodeState.getValue). Reading unknown JSON
    /// parses it and keeps the parsed value, as Lexical does.
    pub fn get_value<V: Clone + 'static>(&self, config: &Rc<StateConfig<V>>) -> V {
        let any = self.get_any(config.clone());
        any.downcast_ref::<V>()
            .cloned()
            .unwrap_or_else(|| config.default_value().clone())
    }

    pub(crate) fn get_any(&self, config: Rc<dyn AnyStateConfig>) -> Rc<dyn Any> {
        {
            let inner = self.inner.borrow();
            if let Some((_, v)) = inner.known.iter().find(|(c, _)| c.key() == config.key()) {
                return v.clone();
            }
        }
        let mut inner = self.inner.borrow_mut();
        inner
            .shared
            .configs
            .borrow_mut()
            .insert(config.key().to_string(), config.clone());
        let mut parsed = config.default_any();
        let raw = inner
            .unknown
            .as_ref()
            .and_then(|u| u.get(config.key()))
            .cloned();
        if let Some(raw) = raw {
            parsed = config.parse_any(Some(&raw));
            inner.update_from_known(config, parsed.clone());
        }
        parsed
    }

    /// The JSON Lexical writes for this state (toJSON): flat keys at the top
    /// and the rest under "$", values equal to their default left out.
    pub fn to_json(&self) -> Map<String, Value> {
        let inner = self.inner.borrow();
        let mut state = inner.unknown.clone().unwrap_or_default();
        for (config, v) in &inner.known {
            let default = config.default_any();
            if config.is_equal_any(v.as_ref(), default.as_ref()) {
                state.shift_remove(config.key());
            } else {
                state.insert(config.key().to_string(), config.unparse_any(v.as_ref()));
            }
        }
        let mut flat = Map::new();
        for key in &inner.shared.flat_keys {
            if let Some(v) = state.shift_remove(key) {
                flat.insert(key.clone(), v);
            }
        }
        if !state.is_empty() {
            flat.insert(
                super::node::NODE_STATE_KEY.to_string(),
                Value::Object(state),
            );
        }
        flat
    }

    /// A copy for a node being written (NodeState.getWritable): unknown
    /// values whose config is known by now are parsed.
    pub(crate) fn writable_copy(&self) -> NodeState {
        let inner = self.inner.borrow();
        let mut known = inner.known.clone();
        let mut next_unknown: Option<Map<String, Value>> = None;
        if let Some(unknown) = &inner.unknown {
            let configs = inner.shared.configs.borrow();
            for (k, v) in unknown {
                if UNSAFE_STATE_KEYS.contains(&k.as_str()) {
                    continue;
                }
                if let Some(config) = configs.get(k) {
                    if !known.iter().any(|(c, _)| c.key() == k) {
                        known.push((config.clone(), config.parse_any(Some(v))));
                    }
                } else {
                    next_unknown
                        .get_or_insert_with(Map::new)
                        .insert(k.clone(), v.clone());
                }
            }
        }
        NodeState {
            inner: Rc::new(RefCell::new(NodeStateInner {
                shared: inner.shared.clone(),
                unknown: next_unknown,
                known,
            })),
        }
    }

    /// resetOnCopyNode: configs that ask for it go back to their default.
    pub(crate) fn reset_on_copy_node(&self) {
        let mut inner = self.inner.borrow_mut();
        for (config, v) in inner.known.iter_mut() {
            if config.reset_on_copy_node() {
                *v = config.default_any();
            }
        }
    }

    pub(crate) fn update_from_known(&self, config: Rc<dyn AnyStateConfig>, value: Rc<dyn Any>) {
        self.inner.borrow_mut().update_from_known(config, value);
    }

    /// updateFromJSON: every known value back to its default, then the JSON
    /// object's entries (parsed when their config is known).
    pub(crate) fn update_from_json(&self, unknown: Option<&Value>) {
        let mut inner = self.inner.borrow_mut();
        for (config, v) in inner.known.iter_mut() {
            *v = config.default_any();
        }
        inner.unknown = None;
        let entries: Vec<(String, Value)> = match unknown {
            Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            Some(Value::String(s)) => s
                .encode_utf16()
                .enumerate()
                .map(|(i, u)| (i.to_string(), Value::String(String::from_utf16_lossy(&[u]))))
                .collect(),
            Some(Value::Array(a)) => a
                .iter()
                .enumerate()
                .map(|(i, v)| (i.to_string(), v.clone()))
                .collect(),
            _ => Vec::new(),
        };
        for (k, v) in entries {
            inner.update_from_unknown(k, v);
        }
    }

    /// Whether two states hold equal values (nodeStatesAreEquivalent).
    pub fn are_equivalent(a: Option<&NodeState>, b: Option<&NodeState>) -> bool {
        if let (Some(a), Some(b)) = (a, b)
            && Rc::ptr_eq(&a.inner, &b.inner)
        {
            return true;
        }
        if a.is_none() && b.is_none() {
            return true;
        }
        let mut keys: HashSet<String> = HashSet::new();
        !((a.is_some_and(|a| unequal_map(&mut keys, a, b)))
            || (b.is_some_and(|b| unequal_map(&mut keys, b, a)))
            || (a.is_some_and(|a| unequal_record(&mut keys, a, b)))
            || (b.is_some_and(|b| unequal_record(&mut keys, b, a))))
    }
}

fn unequal_map(keys: &mut HashSet<String>, src: &NodeState, other: Option<&NodeState>) -> bool {
    let known: Vec<KnownEntry> = src.inner.borrow().known.clone();
    for (config, value) in known {
        if keys.contains(config.key()) {
            continue;
        }
        keys.insert(config.key().to_string());
        let other_value = match other {
            Some(o) => o.get_any(config.clone()),
            None => config.default_any(),
        };
        if !Rc::ptr_eq(&other_value, &value)
            && !config.is_equal_any(other_value.as_ref(), value.as_ref())
        {
            return true;
        }
    }
    false
}

fn unequal_record(keys: &mut HashSet<String>, src: &NodeState, other: Option<&NodeState>) -> bool {
    let src_unknown = src.inner.borrow().unknown.clone();
    let other_unknown = other.and_then(|o| o.inner.borrow().unknown.clone());
    if let Some(unknown) = &src_unknown {
        for (key, value) in unknown {
            if keys.contains(key) {
                continue;
            }
            keys.insert(key.clone());
            let other_value = other_unknown.as_ref().and_then(|u| u.get(key));
            // JavaScript compares objects by identity: equal objects from two
            // parses differ.
            let same = match other_value {
                Some(o) => match value {
                    Value::Object(_) | Value::Array(_) => false,
                    _ => value == o,
                },
                None => false,
            };
            if !same {
                return true;
            }
        }
    }
    false
}

impl NodeStateInner {
    fn update_from_known(&mut self, config: Rc<dyn AnyStateConfig>, value: Rc<dyn Any>) {
        let key = config.key().to_string();
        self.shared
            .configs
            .borrow_mut()
            .insert(key.clone(), config.clone());
        if let Some(entry) = self.known.iter_mut().find(|(c, _)| c.key() == key) {
            entry.1 = value;
        } else {
            self.known.push((config, value));
        }
    }

    fn update_from_unknown(&mut self, k: String, v: Value) {
        if UNSAFE_STATE_KEYS.contains(&k.as_str()) {
            return;
        }
        let config = self.shared.configs.borrow().get(&k).cloned();
        if let Some(config) = config {
            let parsed = config.parse_any(Some(&v));
            self.update_from_known(config, parsed);
        } else {
            self.unknown.get_or_insert_with(Map::new).insert(k, v);
        }
    }
}

impl super::cx::Cx {
    /// $getState(node, config): the node's value for config (its default when
    /// the node has none).
    pub fn get_state<V: Clone + 'static>(
        &self,
        key: super::node::NodeKey,
        config: &Rc<StateConfig<V>>,
    ) -> V {
        match &self.node(key).state {
            Some(s) => s.get_value(config),
            None => config.default_value().clone(),
        }
    }

    /// $setState(node, config, value).
    pub fn set_state<V: Clone + 'static>(
        &mut self,
        key: super::node::NodeKey,
        config: &Rc<StateConfig<V>>,
        value: V,
    ) {
        self.error_on_read_only();
        let state = self.writable_node_state(key);
        state.update_from_known(config.clone(), Rc::new(value));
    }

    /// $setState(node, config, prev => next): no write when next equals prev.
    pub fn update_state<V: Clone + 'static>(
        &mut self,
        key: super::node::NodeKey,
        config: &Rc<StateConfig<V>>,
        f: impl FnOnce(&V) -> V,
    ) {
        self.error_on_read_only();
        let prev = self.get_state(key, config);
        let next = f(&prev);
        if config.is_equal(&prev, &next) {
            return;
        }
        self.set_state(key, config, next);
    }

    /// $getWritableNodeState: the node's state, made writable for this
    /// update (copied when it is shared with the node's earlier version).
    pub(crate) fn writable_node_state(&mut self, key: super::node::NodeKey) -> NodeState {
        let type_name = self.node(key).type_name().to_string();
        let shared = self.editor.shared_node_state(&type_name);
        let node = self.get_writable(key);
        let state = match &node.state {
            Some(s) if Rc::strong_count(&s.inner) == 1 => s.clone(),
            Some(s) => s.writable_copy(),
            None => NodeState::new(shared),
        };
        node.state = Some(state.clone());
        state
    }
}
