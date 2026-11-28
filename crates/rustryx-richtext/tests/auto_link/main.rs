//! Replays the auto-link golden sequences recorded from Lexical 0.52 under
//! Node (gen/gen.ts: registerAutoLink with upstream's DEFAULT_LINK_MATCHERS,
//! code blocks excluded) through the Rust engine and the plugin's matchers,
//! and compares the editor state JSON, the selection and the onChange calls
//! after every step.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rustryx_richtext::auto_link::default_link_matchers;
use rustryx_richtext::lexical::auto_link::{AutoLinkConfig, register_auto_link};
use rustryx_richtext::lexical::history::{create_empty_history_state, register_history};
use rustryx_richtext::lexical::link::{LinkPayload, TOGGLE_LINK_COMMAND, register_link};
use rustryx_richtext::lexical::list::register_list;
use rustryx_richtext::lexical::rich_text::register_rich_text;
use rustryx_richtext::lexical::*;
use serde_json::Value;

type Changes = Rc<RefCell<Vec<(Option<String>, Option<String>)>>>;

struct Harness {
    editor: Editor,
    clock: Rc<Cell<f64>>,
    changes: Changes,
}

fn make_editor() -> Harness {
    let editor = Editor::new(EditorConfig {
        namespace: "autolink".into(),
        nodes: default_nodes(),
        on_error: Some(Rc::new(|e: &EditorError| panic!("editor error: {e}"))),
        ..EditorConfig::default()
    });
    let clock = Rc::new(Cell::new(1000.0));
    let changes: Changes = Rc::default();
    let _ = register_rich_text(&editor);
    let _ = register_list(&editor, false);
    let _ = register_link(&editor, None, None);
    let c = clock.clone();
    let _ = register_history(
        &editor,
        create_empty_history_state(),
        1000.0,
        Rc::new(move || c.get()),
    );
    let log = changes.clone();
    let _ = register_auto_link(
        &editor,
        AutoLinkConfig {
            change_handlers: vec![Rc::new(move |url: Option<&str>, prev: Option<&str>| {
                log.borrow_mut()
                    .push((url.map(str::to_string), prev.map(str::to_string)))
            })],
            exclude_parents: vec![Rc::new(|cx: &Cx, parent: NodeKey| cx.is_code_node(parent))],
            matchers: default_link_matchers(),
            ..AutoLinkConfig::default()
        },
    );
    Harness {
        editor,
        clock,
        changes,
    }
}

fn node_at(cx: &Cx, path: &[Value]) -> NodeKey {
    let mut n = cx.get_root();
    for i in path {
        let i = i.as_u64().expect("index") as usize;
        n = cx
            .get_child_at_index(n, i)
            .unwrap_or_else(|| panic!("bad path {path:?}"));
    }
    n
}

fn point_of(cx: &Cx, v: &[Value]) -> Point {
    let n = v.len();
    let key = node_at(cx, &v[..n - 2]);
    let off = v[n - 2].as_u64().expect("offset") as usize;
    match v[n - 1].as_str() {
        Some("text") => Point::text(key, utf16_to_utf8_offset(cx.node(key).text_str(), off)),
        _ => Point::element(key, off),
    }
}

fn path_of(cx: &Cx, key: NodeKey) -> Vec<Value> {
    let mut p = Vec::new();
    let mut n = key;
    while let Some(parent) = cx.get_parent(n) {
        p.insert(
            0,
            Value::from(cx.get_index_within_parent(n).expect("index")),
        );
        n = parent;
    }
    p
}

fn point_json(cx: &Cx, p: &Point) -> Value {
    let mut v = path_of(cx, p.key);
    let off = if p.ty == PointType::Text {
        utf8_to_utf16_offset(cx.node(p.key).text_str(), p.offset)
    } else {
        p.offset
    };
    v.push(Value::from(off));
    v.push(Value::from(p.ty.name()));
    Value::Array(v)
}

fn selection_string(editor: &Editor) -> String {
    editor.read(|cx| match cx.get_selection() {
        None => "null".to_string(),
        Some(Selection::Range(r)) => {
            let mut m = serde_json::Map::new();
            m.insert("t".into(), Value::from("range"));
            m.insert("a".into(), point_json(cx, &r.anchor));
            m.insert("f".into(), point_json(cx, &r.focus));
            m.insert("fmt".into(), Value::from(r.format));
            m.insert("st".into(), Value::from(r.style.clone()));
            json::stringify(&Value::Object(m))
        }
        Some(Selection::Node(n)) => {
            let mut m = serde_json::Map::new();
            m.insert("t".into(), Value::from("node"));
            let paths: Vec<Value> = n
                .keys()
                .iter()
                .filter(|k| cx.has_node(**k))
                .map(|k| Value::Array(path_of(cx, *k)))
                .collect();
            m.insert("n".into(), Value::Array(paths));
            json::stringify(&Value::Object(m))
        }
        Some(_) => "{\"t\":\"other\"}".to_string(),
    })
}

fn snapshot(h: &Harness) -> String {
    let changes: Vec<Value> = h
        .changes
        .borrow_mut()
        .drain(..)
        .map(|(a, b)| Value::Array(vec![Value::from(a), Value::from(b)]))
        .collect();
    format!(
        "{}\n{}\n{}",
        h.editor.to_json_string(),
        selection_string(&h.editor),
        json::stringify(&Value::Array(changes))
    )
}

fn fnv(s: &str) -> u64 {
    let mut h: u32 = 0x811c9dc5;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h as u64
}

fn key_event(op: &Value) -> KeyEvent {
    let b = |k: &str| op.get(k).and_then(Value::as_bool).unwrap_or(false);
    KeyEvent::new(op["key"].as_str().expect("key"))
        .with_shift(b("shift"))
        .with_ctrl(b("ctrl"))
        .with_alt(b("alt"))
        .with_meta(b("meta"))
}

fn run(h: &mut Harness, op: &Value) {
    let e = h.editor.clone();
    match op["op"].as_str().expect("op") {
        "init" => {
            let st = e.parse_editor_state(&op["json"]).expect("parse");
            e.set_editor_state(st, None);
            e.update_with(|_| {}, UpdateOptions::discrete());
        }
        "select" => {
            let a: Vec<Value> = op["a"].as_array().expect("a").clone();
            let f: Vec<Value> = op["f"].as_array().expect("f").clone();
            e.update_with(
                move |cx| {
                    let ap = point_of(cx, &a);
                    let fp = point_of(cx, &f);
                    cx.set_selection(Some(Selection::Range(RangeSelection::new(ap, fp))));
                },
                UpdateOptions::discrete(),
            );
        }
        "text" => {
            e.dispatch_command(
                &CONTROLLED_TEXT_INSERTION_COMMAND,
                &op["v"].as_str().expect("v").to_string(),
            );
        }
        "key" => {
            e.dispatch_command(&KEY_DOWN_COMMAND, &key_event(op));
        }
        "format" => {
            e.dispatch_command(
                &FORMAT_TEXT_COMMAND,
                &TextFormatType::from_name(op["v"].as_str().expect("v")).expect("format"),
            );
        }
        "link" => {
            let p = match op["v"].as_str() {
                Some(u) => LinkPayload::url(u),
                None => LinkPayload::unlink(),
            };
            e.dispatch_command(&TOGGLE_LINK_COMMAND, &p);
        }
        "undo" => {
            e.dispatch_command(&UNDO_COMMAND, &());
        }
        "redo" => {
            e.dispatch_command(&REDO_COMMAND, &());
        }
        "tick" => h.clock.set(h.clock.get() + op["ms"].as_f64().expect("ms")),
        "blocks" => {
            let v = op["v"].as_str().expect("v").to_string();
            e.update(move |cx| {
                let v = v.clone();
                cx.set_blocks_type(&move |cx| match v.as_str() {
                    "paragraph" => cx.create_paragraph_node(),
                    "quote" => cx.create_quote_node(),
                    "code" => cx.create_code_node(None),
                    t => cx.create_heading_node(HeadingTag::from_name(t).expect("tag")),
                });
            });
        }
        "paste" => {
            let mut d = DataTransfer::new();
            if let Some(Value::Object(m)) = op.get("data") {
                for (k, v) in m {
                    d.set_data(k, v.as_str().unwrap_or(""));
                }
            }
            e.dispatch_command(&PASTE_COMMAND, &ClipboardEvent::new(d));
        }
        other => panic!("unknown op {other}"),
    }
    e.read(|_| {});
}

#[test]
fn auto_links_match_lexical() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/auto_link/golden.json");
    let text = std::fs::read_to_string(&path).expect("golden");
    let golden: Value = serde_json::from_str(&text).expect("golden json");
    let cases = golden["cases"].as_array().expect("cases");
    let mut failures = Vec::new();
    let mut steps = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap_or("?").to_string();
        let ops = case["ops"].as_array().expect("ops");
        let hashes = case["h"].as_array().expect("h");
        steps += ops.len();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut h = make_editor();
            for (i, op) in ops.iter().enumerate() {
                run(&mut h, op);
                let s = snapshot(&h);
                if fnv(&s) != hashes[i].as_u64().expect("hash") {
                    let want = case
                        .get("json")
                        .and_then(|j| j.get(i))
                        .and_then(Value::as_str)
                        .unwrap_or("(regenerate with FULL=1)")
                        .to_string();
                    return Err(format!(
                        "{name}: step {i} ({op}) differs\n  rust:    {s}\n  lexical: {want}"
                    ));
                }
            }
            Ok(())
        }));
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => failures.push(e),
            Err(p) => {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                failures.push(format!("{name}: panicked: {msg}"));
            }
        }
    }
    assert!(steps > 0);
    if !failures.is_empty() {
        let n = failures.len();
        panic!(
            "{n} of {} cases differ from Lexical:\n{}",
            cases.len(),
            failures
                .into_iter()
                .take(4)
                .collect::<Vec<_>>()
                .join("\n\n")
        );
    }
}
