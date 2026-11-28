//! Replays the golden operation sequences recorded from Lexical 0.52 under
//! Node (harness/harness.ts) through the Rust engine and compares the editor
//! state JSON and the selection after every step.

use std::cell::Cell;
use std::rc::Rc;

use rustryx_richtext::lexical::history::{create_empty_history_state, register_history};
use rustryx_richtext::lexical::link::{LinkPayload, TOGGLE_LINK_COMMAND, register_link};
use rustryx_richtext::lexical::list::{
    INSERT_ORDERED_LIST_COMMAND, INSERT_UNORDERED_LIST_COMMAND, REMOVE_LIST_COMMAND, register_list,
};
use rustryx_richtext::lexical::rich_text::{
    register_horizontal_rule, register_rich_text, register_tab_indentation,
};
use rustryx_richtext::lexical::table::{
    INSERT_TABLE_COMMAND, InsertTablePayload, TableHeaders, register_table_plugin_with,
    set_scrollable_tables_active,
};
use rustryx_richtext::lexical::*;
use serde_json::Value;

struct Harness {
    editor: Editor,
    clock: Rc<Cell<f64>>,
    clipboard: Option<DataTransfer>,
}

fn make_editor() -> Harness {
    let editor = Editor::new(EditorConfig {
        namespace: "harness".into(),
        nodes: default_nodes(),
        on_error: Some(Rc::new(|e: &EditorError| panic!("editor error: {e}"))),
        ..EditorConfig::default()
    });
    let clock = Rc::new(Cell::new(1000.0));
    // The registrations live as long as the editor (no unregistering).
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
    let _ = register_tab_indentation(&editor, None);
    // TablePlugin as upstream's editor configures it.
    let _ = register_table_plugin_with(&editor, false, false);
    set_scrollable_tables_active(&editor, true);
    let _ = register_horizontal_rule(&editor);
    Harness {
        editor,
        clock,
        clipboard: None,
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
    format!(
        "{}\n{}",
        h.editor.to_json_string(),
        selection_string(&h.editor)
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

fn format_of(s: &str) -> TextFormatType {
    TextFormatType::from_name(s).expect("format")
}

fn run(h: &mut Harness, op: &Value) {
    let e = h.editor.clone();
    match op["op"].as_str().expect("op") {
        "init" => {
            let st = e.parse_editor_state(&op["json"]).expect("parse");
            e.set_editor_state(st, None);
        }
        "select" => {
            let a: Vec<Value> = op["a"].as_array().expect("a").clone();
            let f: Vec<Value> = op["f"].as_array().expect("f").clone();
            let fmt = op.get("fmt").and_then(Value::as_u64);
            e.update_with(
                move |cx| {
                    let ap = point_of(cx, &a);
                    let fp = point_of(cx, &f);
                    let mut sel = RangeSelection::new(ap, fp);
                    if let Some(f) = fmt {
                        sel.format = f as u32;
                    }
                    cx.set_selection(Some(Selection::Range(sel)));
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
                &format_of(op["v"].as_str().expect("v")),
            );
        }
        "align" => {
            e.dispatch_command(
                &FORMAT_ELEMENT_COMMAND,
                &ElementFormat::from_name(op["v"].as_str().expect("v")).expect("align"),
            );
        }
        "indent" => {
            e.dispatch_command(&INDENT_CONTENT_COMMAND, &());
        }
        "outdent" => {
            e.dispatch_command(&OUTDENT_CONTENT_COMMAND, &());
        }
        "tab" => {
            e.dispatch_command(&INSERT_TAB_COMMAND, &());
        }
        "list" => {
            let cmd = match op["v"].as_str() {
                Some("number") => &INSERT_ORDERED_LIST_COMMAND,
                Some("bullet") => &INSERT_UNORDERED_LIST_COMMAND,
                _ => &REMOVE_LIST_COMMAND,
            };
            e.dispatch_command(cmd, &());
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
        "table" => {
            let headers = match &op["headers"] {
                Value::Bool(b) => TableHeaders::All(*b),
                Value::Object(m) => TableHeaders::Some {
                    rows: m.get("rows").and_then(Value::as_bool).unwrap_or(false),
                    columns: m.get("columns").and_then(Value::as_bool).unwrap_or(false),
                },
                _ => TableHeaders::All(true),
            };
            e.dispatch_command(
                &INSERT_TABLE_COMMAND,
                &InsertTablePayload {
                    rows: op["rows"].to_string(),
                    columns: op["cols"].to_string(),
                    include_headers: Some(headers),
                },
            );
        }
        "tableEdit" => {
            let v = op["v"].as_str().expect("v").to_string();
            e.update(move |cx| match v.as_str() {
                "rowAfter" => {
                    cx.insert_table_row_at_selection(true);
                }
                "rowBefore" => {
                    cx.insert_table_row_at_selection(false);
                }
                "colAfter" => {
                    cx.insert_table_column_at_selection(true);
                }
                "colBefore" => {
                    cx.insert_table_column_at_selection(false);
                }
                "delRow" => cx.delete_table_row_at_selection(),
                _ => cx.delete_table_column_at_selection(),
            });
        }
        "hr" => {
            e.dispatch_command(&INSERT_HORIZONTAL_RULE_COMMAND, &());
        }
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
        "copy" => {
            let data = e.read(|cx| {
                let mut d = DataTransfer::new();
                let json = cx.generate_json_from_selected_nodes(cx.get_selection());
                d.set_data("application/x-lexical-editor", &json::stringify(&json));
                d.set_data("text/plain", &cx.selection_get_text_content());
                d
            });
            h.clipboard = Some(data);
        }
        "paste" => {
            let data = match op.get("data") {
                Some(Value::Object(m)) => {
                    let mut d = DataTransfer::new();
                    for (k, v) in m {
                        d.set_data(k, v.as_str().unwrap_or(""));
                    }
                    d
                }
                _ => h.clipboard.clone().unwrap_or_default(),
            };
            e.dispatch_command(&PASTE_COMMAND, &ClipboardEvent::new(data));
        }
        other => panic!("unknown op {other}"),
    }
    e.read(|_| {});
}

fn load(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/lexical/golden")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).expect("golden json")
}

fn replay_file(name: &str) {
    let golden = load(name);
    let cases = golden["cases"].as_array().expect("cases");
    let mut failures = Vec::new();
    for case in cases {
        let cname = case["name"].as_str().unwrap_or("?").to_string();
        let ops = case["ops"].as_array().expect("ops");
        let hashes = case["h"].as_array().expect("h");
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut h = make_editor();
            let debug = std::env::var("LEXICAL_DEBUG_CASE").ok().as_deref() == Some(cname.as_str());
            for (i, op) in ops.iter().enumerate() {
                run(&mut h, op);
                if debug {
                    eprintln!(
                        "step {i} {op}
{}
clipboard: {:?}",
                        snapshot(&h),
                        h.clipboard
                    );
                }
                let s = snapshot(&h);
                let expected = hashes[i].as_u64().expect("hash");
                if fnv(&s) != expected {
                    let full = case
                        .get("json")
                        .and_then(|j| j.get(i))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    return Err(format!(
                        "{cname}: step {i} ({op}) differs\n  rust: {s}\n  lexical: {}\n  final lexical: {}",
                        full.unwrap_or_else(|| "(run the harness with FULL=1)".into()),
                        case["final"].as_str().unwrap_or("")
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
                failures.push(format!("{cname}: panicked: {msg}"));
            }
        }
    }
    if !failures.is_empty() {
        let n = failures.len();
        let shown: Vec<String> = failures.into_iter().take(5).collect();
        panic!(
            "{n} of {} cases differ from Lexical:\n{}",
            cases.len(),
            shown.join("\n\n")
        );
    }
}

#[test]
fn scripted_sequences_match_lexical() {
    replay_file("scripted.json");
}

#[test]
fn random_sequences_match_lexical() {
    replay_file("random.json");
}

#[test]
fn random_table_sequences_match_lexical() {
    replay_file("tables.json");
}

#[test]
fn html_import_matches_lexical() {
    replay_file("html_import.json");
}

#[test]
fn html_export_matches_lexical() {
    let golden = load("html_export.json");
    let mut failures = Vec::new();
    let cases = golden["cases"].as_array().expect("cases");
    for (i, c) in cases.iter().enumerate() {
        let h = make_editor();
        let state = h.editor.parse_editor_state(&c["input"]).expect("parse");
        h.editor.set_editor_state(state, None);
        let html = h.editor.read(|cx| cx.generate_html_from_nodes(None));
        let want = c["html"].as_str().unwrap_or("");
        if html != want {
            failures.push(format!("case {i}:\n  rust:    {html}\n  lexical: {want}"));
        }
    }
    if !failures.is_empty() {
        let n = failures.len();
        panic!(
            "{n} of {} HTML exports differ:\n{}",
            cases.len(),
            failures.into_iter().take(6).collect::<Vec<_>>().join("\n")
        );
    }
}

#[test]
fn html_copy_matches_lexical() {
    let golden = load("html_copy.json");
    let docs = load("json.json");
    let cases = golden["cases"].as_array().expect("cases");
    let mut failures = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let mut h = make_editor();
        let doc = &docs["cases"][c["doc"].as_u64().expect("doc") as usize]["input"];
        run(&mut h, &serde_json::json!({"op": "init", "json": doc}));
        run(
            &mut h,
            &serde_json::json!({"op": "select", "a": c["a"], "f": c["f"]}),
        );
        let html = h
            .editor
            .read(|cx| cx.generate_html_from_nodes(cx.get_selection()));
        let want = c["html"].as_str().unwrap_or("");
        if html != want {
            failures.push(format!("case {i}:\n  rust:    {html}\n  lexical: {want}"));
        }
    }
    if !failures.is_empty() {
        let n = failures.len();
        panic!(
            "{n} of {} selection HTML exports differ:\n{}",
            cases.len(),
            failures.into_iter().take(6).collect::<Vec<_>>().join("\n")
        );
    }
}

#[test]
fn json_round_trips_match_lexical() {
    let golden = load("json.json");
    let mut failures = Vec::new();
    for (i, c) in golden["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .enumerate()
    {
        let h = make_editor();
        let parsed = h.editor.parse_editor_state(&c["input"]).expect("parse");
        let pj = parsed.to_json_string();
        if pj != c["parsed"].as_str().unwrap_or("") {
            failures.push(format!(
                "case {i} parse:\n  rust:    {pj}\n  lexical: {}",
                c["parsed"].as_str().unwrap_or("")
            ));
            continue;
        }
        h.editor.set_editor_state(parsed, None);
        let sj = h.editor.to_json_string();
        if sj != c["set"].as_str().unwrap_or("") {
            failures.push(format!(
                "case {i} set:\n  rust:    {sj}\n  lexical: {}",
                c["set"].as_str().unwrap_or("")
            ));
            continue;
        }
        let text = h.editor.read(|cx| cx.get_text_content(cx.get_root()));
        if text != c["text"].as_str().unwrap_or("") {
            failures.push(format!("case {i} text: {text:?} vs {:?}", c["text"]));
        }
    }
    if !failures.is_empty() {
        let n = failures.len();
        panic!(
            "{n} JSON cases differ:\n{}",
            failures.into_iter().take(5).collect::<Vec<_>>().join("\n")
        );
    }
}
