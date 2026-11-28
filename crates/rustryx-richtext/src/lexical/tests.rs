//! Unit tests of the engine against outputs of Lexical 0.52 under Node.

use super::*;

fn editor() -> Editor {
    Editor::new(EditorConfig {
        nodes: default_nodes(),
        ..EditorConfig::default()
    })
}

#[test]
fn every_node_type_exports_as_lexical() {
    let e = editor();
    e.update_with(
        |cx| {
            let root = cx.get_root();
            let p = cx.create_paragraph_node();
            let t = cx.create_text_node("hi");
            cx.text_set_format(t, 3);
            cx.text_set_style(t, "color: red");
            let lb = cx.create_line_break_node();
            let tab = cx.create_tab_node();
            cx.append(p, &[t, lb, tab]);
            let l = cx.create_link_node(
                "https://x.com",
                LinkAttributes {
                    rel: Some("noopener".into()),
                    target: Some("_blank".into()),
                    title: Some("T".into()),
                },
            );
            let lt = cx.create_text_node("link");
            cx.append(l, &[lt]);
            let al = cx.create_auto_link_node("https://y.com", LinkAttributes::default(), false);
            let alt = cx.create_text_node("auto");
            cx.append(al, &[alt]);
            cx.append(p, &[l, al]);
            let h = cx.create_heading_node(HeadingTag::H2);
            let ht = cx.create_text_node("head");
            cx.append(h, &[ht]);
            let q = cx.create_quote_node();
            let qt = cx.create_text_node("quote");
            cx.append(q, &[qt]);
            let list = cx.create_list_node(ListType::Number, 3.0);
            let li = cx.create_list_item_node(None);
            let lit = cx.create_text_node("item");
            cx.append(li, &[lit]);
            cx.append(list, &[li]);
            let cl = cx.create_list_node(ListType::Check, 1.0);
            let cli = cx.create_list_item_node(Some(true));
            let clit = cx.create_text_node("task");
            cx.append(cli, &[clit]);
            cx.append(cl, &[cli]);
            let code = cx.create_code_node(Some("js"));
            let kw = cx.create_code_highlight_node("let", Some("keyword"));
            let x = cx.create_text_node(" x");
            cx.append(code, &[kw, x]);
            let table = cx.create_table_node();
            let row = cx.create_table_row_node(None);
            let cell = cx.create_table_cell_node(1, 1, None);
            let cp = cx.create_paragraph_node();
            let ct = cx.create_text_node("c");
            cx.append(cp, &[ct]);
            cx.append(cell, &[cp]);
            cx.append(row, &[cell]);
            cx.append(table, &[row]);
            let hr = cx.create_horizontal_rule_node();
            cx.append(root, &[p, h, q, list, cl, code, table, hr]);
        },
        UpdateOptions::discrete(),
    );
    let expected = r#"{"root":{"children":[{"children":[{"detail":0,"format":3,"mode":"normal","style":"color: red","text":"hi","type":"text","version":1},{"type":"linebreak","version":1},{"detail":2,"mode":"normal","text":"\t","format":0,"style":"","type":"tab","version":1},{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"link","type":"text","version":1}],"rel":"noopener","target":"_blank","title":"T","url":"https://x.com","direction":null,"format":"","indent":0,"type":"link","version":1},{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"auto","type":"text","version":1}],"isUnlinked":false,"rel":null,"target":null,"title":null,"url":"https://y.com","direction":null,"format":"","indent":0,"type":"autolink","version":1}],"direction":null,"format":"","indent":0,"textFormat":3,"textStyle":"color: red","type":"paragraph","version":1},{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"head","type":"text","version":1}],"tag":"h2","direction":null,"format":"","indent":0,"type":"heading","version":1},{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"quote","type":"text","version":1}],"direction":null,"format":"","indent":0,"type":"quote","version":1},{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"item","type":"text","version":1}],"indent":0,"value":3,"direction":null,"format":"","type":"listitem","version":1}],"listType":"number","start":3,"tag":"ol","direction":null,"format":"","indent":0,"type":"list","version":1},{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"task","type":"text","version":1}],"checked":true,"indent":0,"value":1,"direction":null,"format":"","type":"listitem","version":1}],"listType":"check","start":1,"tag":"ul","direction":null,"format":"","indent":0,"type":"list","version":1},{"children":[{"highlightType":"keyword","detail":0,"format":0,"mode":"normal","style":"","text":"let","type":"code-highlight","version":1},{"detail":0,"format":0,"mode":"normal","style":"","text":" x","type":"text","version":1}],"language":"js","direction":null,"format":"","indent":0,"type":"code","version":1},{"children":[{"children":[{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"c","type":"text","version":1}],"direction":null,"format":"","indent":0,"textFormat":0,"textStyle":"","type":"paragraph","version":1}],"backgroundColor":null,"colSpan":1,"headerState":1,"rowSpan":1,"direction":null,"format":"","indent":0,"type":"tablecell","version":1}],"direction":null,"format":"","indent":0,"type":"tablerow","version":1}],"direction":null,"format":"","indent":0,"type":"table","version":1},{"type":"horizontalrule","version":1}],"direction":null,"format":"","indent":0,"type":"root","version":1}}"#;
    assert_eq!(e.get_editor_state().to_json_string(), expected);
    let text = e.read(|cx| cx.get_text_content(cx.get_root()));
    assert_eq!(
        text,
        "hi\n\tlinkauto\n\nhead\n\nquote\n\nitem\n\ntask\n\nlet x\n\nc\n\n\n"
    );
    // A round trip through parse and set keeps the JSON.
    let state = e.parse_editor_state_str(expected).unwrap();
    let e2 = editor();
    e2.set_editor_state(state, None);
    assert_eq!(e2.get_editor_state().to_json_string(), expected);
}

/// A custom decorator like upstream's RichTextExtensionNode.
#[derive(Clone, Debug, PartialEq)]
struct Facts {
    plugin: String,
    api_version: f64,
    name: String,
    display: String,
    data: serde_json::Value,
    source: String,
    format: u32,
}

struct ExtensionClass;

impl NodeClass for ExtensionClass {
    fn node_type(&self) -> &str {
        "astryx-markdown-extension"
    }
    fn base(&self) -> NodeBase {
        NodeBase::Decorator
    }
    fn import_json(&self, json: &JsonMap) -> Box<dyn CustomData> {
        let s = |k: &str| {
            json.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let display = if s("display") == "block" {
            "block"
        } else {
            "inline"
        };
        Box::new(Facts {
            plugin: s("plugin"),
            api_version: json
                .get("apiVersion")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0),
            name: s("name"),
            display: display.into(),
            data: json.get("data").cloned().unwrap_or(serde_json::Value::Null),
            source: s("source"),
            format: if display == "inline" {
                json.get("format").and_then(|v| v.as_u64()).unwrap_or(0) as u32
            } else {
                0
            },
        })
    }
    fn export_json(&self, cx: &Cx, key: NodeKey, json: &mut JsonMap) {
        let f = cx.node(key).custom_data::<Facts>().expect("facts");
        json.insert("plugin".into(), f.plugin.clone().into());
        json.insert("apiVersion".into(), json::number(f.api_version));
        json.insert("name".into(), f.name.clone().into());
        json.insert("display".into(), f.display.clone().into());
        json.insert("data".into(), f.data.clone());
        json.insert("source".into(), f.source.clone().into());
        json.insert("format".into(), f.format.into());
    }
    fn is_inline(&self, cx: &Cx, key: NodeKey) -> bool {
        cx.node(key)
            .custom_data::<Facts>()
            .is_some_and(|f| f.display == "inline")
    }
    fn text_content(&self, cx: &Cx, key: NodeKey) -> Option<String> {
        cx.node(key)
            .custom_data::<Facts>()
            .map(|f| f.source.clone())
    }
}

fn md_state() -> std::rc::Rc<StateConfig<serde_json::Value>> {
    StateConfig::new(
        "astryxMd",
        |v| match v {
            Some(v @ serde_json::Value::Object(_)) => v.clone(),
            _ => serde_json::Value::Null,
        },
        |v| v.clone(),
    )
}

#[test]
fn custom_node_and_node_state_export_as_lexical() {
    let class: std::rc::Rc<dyn NodeClass> = std::rc::Rc::new(ExtensionClass);
    let mut nodes = default_nodes();
    nodes.push(NodeRegistration::Custom(class.clone()));
    let e = Editor::new(EditorConfig {
        nodes,
        ..EditorConfig::default()
    });
    let st = md_state();
    let c2 = class.clone();
    let s2 = st.clone();
    e.update_with(
        move |cx| {
            let p = cx.create_paragraph_node();
            let d = cx.create_custom_node(
                c2.clone(),
                Box::new(Facts {
                    plugin: "math".into(),
                    api_version: 1.0,
                    name: "inline".into(),
                    display: "inline".into(),
                    data: serde_json::json!({"x": 1}),
                    source: "$x$".into(),
                    format: 3,
                }),
                "",
            );
            cx.set_state(d, &s2, serde_json::json!({"group": "g:0"}));
            let t = cx.create_text_node("a");
            cx.append(p, &[t, d]);
            cx.append(NodeKey::ROOT, &[p]);
        },
        UpdateOptions::discrete(),
    );
    let expected = r#"{"root":{"children":[{"children":[{"detail":0,"format":0,"mode":"normal","style":"","text":"a","type":"text","version":1},{"type":"astryx-markdown-extension","version":1,"$":{"astryxMd":{"group":"g:0"}},"plugin":"math","apiVersion":1,"name":"inline","display":"inline","data":{"x":1},"source":"$x$","format":3}],"direction":null,"format":"","indent":0,"textFormat":0,"textStyle":"","type":"paragraph","version":1}],"direction":null,"format":"","indent":0,"type":"root","version":1}}"#;
    assert_eq!(e.to_json_string(), expected);
    // Parse and set again; the state is read back through its config.
    let state = e.parse_editor_state_str(expected).unwrap();
    e.set_editor_state(state, None);
    assert_eq!(e.to_json_string(), expected);
    let group = e.read(|cx| {
        let p = cx.get_first_child(cx.get_root()).unwrap();
        let d = cx.get_last_child(p).unwrap();
        cx.get_state(d, &st)
    });
    assert_eq!(group, serde_json::json!({"group": "g:0"}));
    assert_eq!(e.read(|cx| cx.get_text_content(cx.get_root())), "a$x$");
}

#[test]
fn listeners_transforms_and_nested_updates() {
    use std::cell::RefCell;
    use std::rc::Rc;
    let e = editor();
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let l1 = log.clone();
    let _u = e.register_update_listener(move |p| {
        l1.borrow_mut().push(format!(
            "update tags={:?} leaves={} elements={}",
            p.tags,
            p.dirty_leaves.len(),
            p.dirty_elements.len()
        ));
    });
    let l2 = log.clone();
    let _t = e.register_text_content_listener(move |t| l2.borrow_mut().push(format!("text {t:?}")));
    let l3 = log.clone();
    let _m = e.register_mutation_listener(
        "paragraph",
        move |m, _| l3.borrow_mut().push(format!("mutations {}", m.len())),
        true,
    );
    // Mutation listeners are this port's addition in headless mode (Lexical
    // reports mutations from its DOM reconciler).
    // A transform runs to a fixpoint: text is upper-cased.
    let _x = e.register_node_transform("text", |cx, k| {
        let t = cx.node(k).text_str().to_string();
        let up = t.to_uppercase();
        if t != up {
            cx.set_text_content(k, &up);
        }
    });
    let e2 = e.clone();
    e.update_with(
        move |cx| {
            let p = cx.create_paragraph_node();
            let t = cx.create_text_node("ab");
            cx.append(p, &[t]);
            cx.append(cx.get_root(), &[p]);
            cx.select_end(t);
            // Queued: runs inside this update (Lexical's nested update).
            e2.update(|cx| {
                let p = cx.get_first_child(cx.get_root()).unwrap();
                let t = cx.create_text_node("c");
                cx.append(p, &[t]);
            });
        },
        UpdateOptions::tag(HISTORY_MERGE_TAG),
    );
    assert_eq!(e.read(|cx| cx.get_text_content(cx.get_root())), "ABC");
    let got = log.borrow().clone();
    // Lexical 0.52 (headless, same steps) logs the text content and
    // "update tags=[history-merge] leaves=1 elements=2".
    assert_eq!(
        got,
        vec![
            "mutations 1".to_string(),
            "text \"ABC\"".to_string(),
            "update tags=[\"history-merge\"] leaves=1 elements=2".to_string()
        ]
    );
    // Editable listeners.
    let flag = Rc::new(RefCell::new(None));
    let f2 = flag.clone();
    let _ed = e.register_editable_listener(move |v| *f2.borrow_mut() = Some(v));
    e.set_editable(false);
    assert_eq!(*flag.borrow(), Some(false));
    assert!(!e.is_editable());
}

#[test]
fn commands_run_highest_priority_first_and_stop_at_true() {
    use std::cell::RefCell;
    use std::rc::Rc;
    const CMD: Command<u32> = Command::new("TEST_COMMAND");
    let e = editor();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (a, b, c) = (seen.clone(), seen.clone(), seen.clone());
    let _low = e.register_command(
        &CMD,
        move |_, p| {
            a.borrow_mut().push(("low", *p));
            true
        },
        COMMAND_PRIORITY_LOW,
    );
    let _high = e.register_command(
        &CMD,
        move |_, p| {
            b.borrow_mut().push(("high", *p));
            false
        },
        COMMAND_PRIORITY_HIGH,
    );
    let _editor = e.register_command(
        &CMD,
        move |_, p| {
            c.borrow_mut().push(("editor", *p));
            true
        },
        COMMAND_PRIORITY_EDITOR,
    );
    assert!(e.dispatch_command(&CMD, &7));
    assert_eq!(*seen.borrow(), vec![("high", 7), ("low", 7)]);
}

#[test]
fn offsets_convert_between_utf8_and_utf16() {
    let s = "a\u{1F600}é";
    assert_eq!(utf8_to_utf16_offset(s, 5), 3);
    assert_eq!(utf16_to_utf8_offset(s, 3), 5);
    assert_eq!(utf16_len(s), 4);
}

#[test]
fn html_export_writes_lexical_tags() {
    let e = editor();
    e.update_with(
        |cx| {
            let p = cx.create_paragraph_node();
            let t = cx.create_text_node("bold");
            cx.text_set_format(t, IS_BOLD);
            let l = cx.create_link_node("https://x.com", LinkAttributes::default());
            let lt = cx.create_text_node("x");
            cx.append(l, &[lt]);
            cx.append(p, &[t, l]);
            let h = cx.create_heading_node(HeadingTag::H2);
            cx.append(cx.get_root(), &[p, h]);
        },
        UpdateOptions::discrete(),
    );
    let html = e.read(|cx| cx.generate_html_from_nodes(None));
    assert_eq!(
        html,
        "<p><b><strong style=\"white-space: pre-wrap;\">bold</strong></b><a href=\"https://x.com\"><span style=\"white-space: pre-wrap;\">x</span></a></p><h2><br></h2>"
    );
}
