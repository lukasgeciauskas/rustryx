//! Upstream: markdownSource.test.tsx (spec AST-062). The cases that mount
//! RichTextEditor run here on a headless editor with the rich text, list and
//! history plugins, reading getMarkdown()'s export; the one that needs the
//! autolink plugin belongs to the surface's tests.

use super::support::*;
use rustryx_richtext::lexical::history::{
    create_empty_history_state, default_clock, register_history,
};
use rustryx_richtext::lexical::list::register_list;
use rustryx_richtext::lexical::rich_text::register_rich_text;
use rustryx_richtext::lexical::{
    Cx, Editor, INSERT_LINE_BREAK_COMMAND, NodeType, REDO_COMMAND, UNDO_COMMAND, UpdateOptions,
};
use rustryx_richtext::markdown::character_references::{
    protect_character_references, protect_code_spans, restore_character_references,
    restore_code_spans,
};
use rustryx_richtext::markdown::lexical_markdown::{
    bold_star, convert_from_markdown_string, italic_star, unordered_list,
};
use rustryx_richtext::markdown::list_indentation::normalize_list_indentation;
use rustryx_richtext::markdown::source::{
    absent_token, export_markdown_keeping_source, join_soft_line_breaks, nest_following_lists,
    split_markdown_chunks,
};
use rustryx_richtext::markdown::table::default_transformers;
use rustryx_richtext::markdown::util::NodeKinds;
use serde_json::Value;

fn corpus() -> Vec<(String, String)> {
    let path = format!("{}/tests/markdown/corpus.json", env!("CARGO_MANIFEST_DIR"));
    let value: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("corpus")).expect("JSON");
    value
        .as_object()
        .expect("an object")
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
        .collect()
}

/// Upstream's own corpus: the entries up to mixedDocument.
fn upstream_corpus() -> Vec<(String, String)> {
    let all = corpus();
    let end = all
        .iter()
        .position(|(k, _)| k == "mixedDocument")
        .expect("mixedDocument")
        + 1;
    all[..end].to_vec()
}

fn corpus_doc(name: &str) -> String {
    corpus()
        .into_iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
        .expect(name)
}

fn append_to_block(cx: &mut Cx, index: usize, text: &str) {
    let block = cx.get_children(cx.get_root())[index];
    assert!(
        cx.is_element_node(Some(block)),
        "block {index} is not an element"
    );
    let t = cx.get_all_text_nodes(block)[0];
    let next = format!("{}{text}", cx.get_text_content(t));
    cx.set_text_content(t, &next);
}

fn append_to_text_containing(cx: &mut Cx, needle: &str, text: &str) {
    if let Some(node) = cx
        .get_all_text_nodes(cx.get_root())
        .into_iter()
        .find(|t| cx.get_text_content(*t).contains(needle))
    {
        let next = format!("{}{text}", cx.get_text_content(node));
        cx.set_text_content(node, &next);
    }
}

fn append_to_block_containing(cx: &mut Cx, needle: &str, text: &str) {
    let index = cx
        .get_children(cx.get_root())
        .into_iter()
        .position(|b| cx.get_text_content(b).contains(needle))
        .expect("a block");
    append_to_block(cx, index, text);
}

fn paragraph_with(cx: &mut Cx, text: &str) -> rustryx_richtext::lexical::NodeKey {
    let p = cx.create_paragraph_node();
    let t = cx.create_text_node(text);
    cx.append(p, &[t]);
    p
}

/// A headless stand-in for a mounted RichTextEditor: rich text, lists and
/// history registered, loaded with markdown's state.
fn mounted(markdown: &str) -> Editor {
    let e = editor();
    std::mem::forget(register_rich_text(&e));
    std::mem::forget(register_list(&e, false));
    std::mem::forget(register_history(
        &e,
        create_empty_history_state(),
        1000.0,
        default_clock(),
    ));
    let state = e
        .parse_editor_state_str(&to_state(markdown))
        .expect("state");
    e.set_editor_state(state, None);
    e
}

fn get_markdown(e: &Editor) -> String {
    e.read(|cx| export_markdown_keeping_source(cx, &default_transformers()))
}

/// Markdown source preservation (spec:AST-062).
#[test]
fn has_at_least_30_corpus_documents() {
    assert!(corpus().len() >= 30);
}

#[test]
fn splits_into_chunks_that_join_back_to_the_input() {
    for (name, markdown) in corpus() {
        let chunks = split_markdown_chunks(&markdown);
        let joined: String = chunks
            .iter()
            .map(|c| format!("{}{}{}", c.leading, c.content, c.trailing))
            .collect();
        if chunks.is_empty() {
            assert_eq!(
                rustryx_richtext::markdown::js::trim(&markdown),
                "",
                "{name}"
            );
        } else {
            assert_eq!(joined, markdown, "{name}");
        }
    }
}

#[test]
fn returns_byte_for_byte_from_a_no_op_round_trip() {
    for (name, markdown) in corpus() {
        assert_eq!(round_trip(&markdown), markdown, "{name}");
    }
}

#[test]
fn keeps_every_untouched_block_when_the_first_a_middle_or_the_last_block_changes() {
    let source = "# Title\n\nFirst  paragraph\n\n- One\n  - Two\n\n\\# escaped\n\nLast &#169;\n";
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| append_to_block(cx, 0, " edited")),
        "# Title edited\n\nFirst  paragraph\n\n- One\n  - Two\n\n\\# escaped\n\nLast &#169;\n"
    );
    let middle = edit_and_export(source, |cx: &mut Cx| append_to_block(cx, 1, " edited"));
    assert!(middle.starts_with("# Title\n\n"));
    assert!(middle.ends_with("\n\n- One\n  - Two\n\n\\# escaped\n\nLast &#169;\n"));
    assert!(middle.contains("edited"));
    let last = edit_and_export(source, |cx: &mut Cx| {
        let block = cx.get_last_child(cx.get_root()).expect("a block");
        cx.clear(block);
        let t = cx.create_text_node("Changed last");
        cx.append(block, &[t]);
    });
    assert_eq!(
        last,
        "# Title\n\nFirst  paragraph\n\n- One\n  - Two\n\n\\# escaped\n\nChanged last\n"
    );
}

#[test]
fn keeps_every_untouched_block_when_a_block_is_inserted_or_deleted() {
    let source = "Alpha  \n\n\\# Beta\n\nGamma &copy;\n";
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| {
            let p = paragraph_with(cx, "Inserted");
            let first = cx.get_children(cx.get_root())[0];
            cx.insert_after(first, p);
        }),
        "Alpha  \n\nInserted\n\n\\# Beta\n\nGamma &copy;\n"
    );
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| {
            let second = cx.get_children(cx.get_root())[1];
            cx.remove(second);
        }),
        "Alpha  \n\nGamma &copy;\n"
    );
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| {
            let p = paragraph_with(cx, "Appended");
            let root = cx.get_root();
            cx.append(root, &[p]);
        }),
        "Alpha  \n\n\\# Beta\n\nGamma &copy;\n\nAppended\n"
    );
}

#[test]
fn keeps_unsupported_source_when_other_blocks_change_and_keeps_its_characters_when_it_changes() {
    let source = "<div align=\"center\">\n  <b>HTML</b>\n</div>\n\n[docs]: https://example.com/docs\n\nEdit me\n";
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| append_to_block_containing(
            cx, "Edit me", " now"
        )),
        "<div align=\"center\">\n  <b>HTML</b>\n</div>\n\n[docs]: https://example.com/docs\n\nEdit me now\n"
    );
    let edited_html = edit_and_export(source, |cx: &mut Cx| {
        append_to_block_containing(cx, "HTML", " x")
    });
    for fragment in ["<div align=\"center\">", "<b>HTML</b>", "</div>"] {
        assert!(edited_html.contains(fragment), "{fragment}");
    }
    assert!(edited_html.ends_with("\n\n[docs]: https://example.com/docs\n\nEdit me\n"));
}

#[test]
fn writes_a_regenerated_block_so_it_imports_again_as_what_the_editor_showed() {
    let source = "\\# not a heading\n\nKeep\n";
    let edited = edit_and_export(source, |cx: &mut Cx| {
        append_to_block_containing(cx, "not a heading", " [x] 1. *y* &copy;")
    });
    assert_eq!(
        edited,
        "\\# not a heading \\[x\\] 1. \\*y\\* \\&copy;\n\nKeep\n"
    );
    let types: Vec<String> = root_children(&edited)
        .iter()
        .map(|n| ty(n).to_string())
        .collect();
    assert_eq!(types, vec!["paragraph", "paragraph"]);
    assert_eq!(
        edit_and_export("Lead\n", |cx: &mut Cx| {
            let p = paragraph_with(cx, "1. not a list");
            let root = cx.get_root();
            cx.append(root, &[p]);
        }),
        "Lead\n\n1\\. not a list\n"
    );
}

#[test]
fn keeps_the_byte_order_mark_leading_bytes_and_line_endings() {
    let crlf = "\u{FEFF}\r\n# Title\r\n\r\nFirst\r\nsecond line\r\n\r\nLast\r\n";
    assert_eq!(round_trip(crlf), crlf);
    assert_eq!(
        edit_and_export(crlf, |cx: &mut Cx| append_to_block_containing(
            cx, "Title", "!"
        )),
        "\u{FEFF}\r\n# Title!\r\n\r\nFirst\r\nsecond line\r\n\r\nLast\r\n"
    );
    assert_eq!(
        edit_and_export(crlf, |cx: &mut Cx| append_to_block_containing(
            cx, "First", " one"
        )),
        "\u{FEFF}\r\n# Title\r\n\r\nFirst second line one\r\n\r\nLast\r\n"
    );
    assert_eq!(
        edit_and_export(crlf, |cx: &mut Cx| {
            let p = paragraph_with(cx, "Added");
            let root = cx.get_root();
            cx.append(root, &[p]);
        }),
        "\u{FEFF}\r\n# Title\r\n\r\nFirst\r\nsecond line\r\n\r\nLast\r\n\r\nAdded\r\n"
    );
    assert!(
        edit_and_export(crlf, |cx: &mut Cx| {
            let first = cx.get_children(cx.get_root())[0];
            cx.remove(first);
        })
        .starts_with('\u{FEFF}')
    );
}

#[test]
fn regenerates_only_an_edited_table_in_canonical_form_and_keeps_the_rest() {
    let source = "Intro  \n\nArea|Owner\n:-|-:\nSearch|Ada\n\n\\# Outro\n";
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| append_to_text_containing(
            cx, "Search", " 2"
        )),
        "Intro  \n\n| Area | Owner |\n| :--- | ---: |\n| Search 2 | Ada |\n\n\\# Outro\n"
    );
}

#[test]
fn keeps_a_rule_beside_an_edited_block_as_written() {
    let contents = |md: &str| {
        split_markdown_chunks(md)
            .into_iter()
            .map(|c| c.content)
            .collect::<Vec<_>>()
    };
    assert_eq!(contents("- item\n---\n"), vec!["- item", "---"]);
    assert_eq!(
        contents("> quote\n***\nAfter\n"),
        vec!["> quote", "***", "After"]
    );
    assert_eq!(contents("- a\n- - -\n- b\n"), vec!["- a", "- - -", "- b"]);
    assert_eq!(contents("Para\n___\n"), vec!["Para", "___"]);
    assert_eq!(contents("Title\nmore\n---\n"), vec!["Title\nmore\n---"]);
    assert_eq!(
        contents("\x60\x60\x60\n---\n\x60\x60\x60\n"),
        vec!["\x60\x60\x60\n---\n\x60\x60\x60"]
    );
    let crlf = "- item\r\n---\r\nAfter\r\n";
    let joined: String = split_markdown_chunks(crlf)
        .iter()
        .map(|c| format!("{}{}{}", c.leading, c.content, c.trailing))
        .collect();
    assert_eq!(joined, crlf);
    let edit = |markdown: &str, needles: &'static [&'static str]| {
        edit_and_export(markdown, move |cx: &mut Cx| {
            for needle in needles {
                append_to_text_containing(cx, needle, "!");
            }
        })
    };
    assert_eq!(
        edit("- item\n* * *\nAfter\n", &["After"]),
        "- item\n* * *\nAfter!\n"
    );
    assert_eq!(
        edit("- item\n* * *\nAfter\n", &["item"]),
        "- item!\n* * *\nAfter\n"
    );
    assert_eq!(
        edit("- item\n* * *\nAfter\n", &["item", "After"]),
        "- item!\n* * *\nAfter!\n"
    );
    assert_eq!(edit("Para\n___\nAfter\n", &["Para"]), "Para!\n___\nAfter\n");
    assert_eq!(
        edit("- item\n---\nAfter\n", &["item", "After"]),
        "- item!\n\n---\nAfter!\n"
    );
    assert_eq!(
        edit("- item\n\n* * *\n\nAfter\n", &["item"]),
        "- item!\n\n* * *\n\nAfter\n"
    );
    assert_eq!(
        edit("- item\r\n* * *\r\nAfter\r\n", &["After"]),
        "- item\r\n* * *\r\nAfter!\r\n"
    );
    assert_eq!(
        edit("---\n***\n___\nText\n", &["Text"]),
        "---\n***\n___\nText!\n"
    );
    let rule_of = |cx: &Cx| {
        cx.get_children(cx.get_root())
            .into_iter()
            .find(|n| cx.node(*n).node_type() == NodeType::HorizontalRule)
    };
    assert_eq!(
        edit_and_export("- item\n* * *\nAfter\n", move |cx: &mut Cx| {
            let rule = rule_of(cx).expect("a rule");
            let p = paragraph_with(cx, "New");
            cx.insert_after(rule, p);
        }),
        "- item\n* * *\nNew\n\nAfter\n"
    );
    assert_eq!(
        edit_and_export("- item\n* * *\nAfter\n", move |cx: &mut Cx| {
            let rule = rule_of(cx).expect("a rule");
            let root = cx.get_root();
            cx.append(root, &[rule]);
        }),
        "- item\n\nAfter\n\n* * *\n"
    );
    assert_eq!(
        edit_and_export("Para\n\n* * *\n", |cx: &mut Cx| {
            let p = paragraph_with(cx, "More");
            let root = cx.get_root();
            cx.append(root, &[p]);
        }),
        "Para\n\n* * *\n\nMore\n"
    );
    assert_eq!(
        edit_and_export("- item\n---\nAfter\n", move |cx: &mut Cx| {
            if let Some(rule) = rule_of(cx) {
                cx.remove(rule);
            }
        }),
        "- item\n\nAfter\n"
    );
}

fn structure_of(json: &str) -> Value {
    fn strip(value: &Value) -> Value {
        match value {
            Value::Object(map) => Value::Object(
                map.iter()
                    .filter(|(k, _)| *k != "$")
                    .map(|(k, v)| (k.clone(), strip(v)))
                    .collect(),
            ),
            Value::Array(items) => Value::Array(items.iter().map(strip).collect()),
            other => other.clone(),
        }
    }
    strip(&serde_json::from_str(json).expect("JSON"))
}

#[test]
fn imports_the_same_structure_as_importing_the_whole_document_at_once() {
    for (name, markdown) in upstream_corpus() {
        let e = editor();
        let md = markdown.clone();
        e.update_with(
            move |cx| {
                let body = md
                    .strip_prefix('\u{FEFF}')
                    .unwrap_or(&md)
                    .replace("\r\n", "\n");
                let code = protect_code_spans(&normalize_list_indentation(&body));
                let referenced = protect_character_references(&code.markdown);
                convert_from_markdown_string(
                    cx,
                    &referenced.markdown,
                    &default_transformers(),
                    None,
                    false,
                    false,
                );
                let root = cx.get_root();
                restore_character_references(cx, root, &referenced.stand_ins);
                restore_code_spans(cx, root, &code.spans);
                nest_following_lists(cx, root);
                join_soft_line_breaks(cx, root);
            },
            UpdateOptions::discrete(),
        );
        assert_eq!(
            structure_of(&to_state(&markdown)),
            structure_of(&e.get_editor_state().to_json_string()),
            "{name}"
        );
    }
}

fn shape(markdown: &str) -> String {
    fn describe(node: &Value) -> String {
        if let Some(Value::Array(kids)) = node.get("children") {
            return format!(
                "{}[{}]",
                ty(node),
                kids.iter().map(describe).collect::<Vec<_>>().join(",")
            );
        }
        if ty(node) == "text" {
            return Value::String(node["text"].as_str().unwrap_or("").to_string()).to_string();
        }
        ty(node).to_string()
    }
    root_children(markdown)
        .iter()
        .map(describe)
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn continues_a_block_across_soft_line_breaks_and_keeps_hard_breaks() {
    assert_eq!(
        shape("One line\nsame paragraph\nstill same\n"),
        "paragraph[\"One line same paragraph still same\"]"
    );
    assert_eq!(
        shape("Two spaces  \nand a backslash\\\nend\n"),
        "paragraph[\"Two spaces\",linebreak,\"and a backslash\",linebreak,\"end\"]"
    );
    assert_eq!(
        shape("- An item\n  that continues\n"),
        "list[listitem[\"An item that continues\"]]"
    );
    assert_eq!(
        shape("> A quote\n> on two lines\n"),
        "quote[\"A quote on two lines\"]"
    );
    assert_eq!(
        shape("**Bold**\nthen plain\n"),
        "paragraph[\"Bold\",\" then plain\"]"
    );
    assert_eq!(
        shape("\x60\x60\x60\nline one\nline two\n\x60\x60\x60\n"),
        "code[\"line one\\nline two\"]"
    );
    assert_eq!(
        edit_and_export("One line\nsame paragraph\n\nNext\n", |cx: &mut Cx| {
            append_to_text_containing(cx, "One line", " edited")
        }),
        "One line same paragraph edited\n\nNext\n"
    );
}

#[test]
fn writes_a_line_break_typed_in_the_editor_as_a_hard_break_that_survives_a_reload() {
    let markdown = "Ada Lovelace\n\n- item one\n\n> quoted text\n\nTwo spaces  \nkept\n\n\x60\x60\x60\ncode line\n\x60\x60\x60\n";
    let e = mounted(markdown);
    assert_eq!(get_markdown(&e), markdown);
    for text in ["Ada Lovelace", "item one", "quoted text", "code line"] {
        e.update_with(
            move |cx| {
                if let Some(node) = cx
                    .get_all_text_nodes(cx.get_root())
                    .into_iter()
                    .find(|t| cx.get_text_content(*t).starts_with(text))
                {
                    let at = text.find(' ').unwrap();
                    cx.select(node, Some(at), Some(at));
                }
            },
            UpdateOptions::discrete(),
        );
        e.dispatch_command(&INSERT_LINE_BREAK_COMMAND, &false);
    }
    let edited = "Ada\\\n Lovelace\n\n- item\\\n one\n\n> quoted\\\n>  text\n\nTwo spaces  \nkept\n\n\x60\x60\x60\ncode\n line\n\x60\x60\x60\n";
    assert_eq!(get_markdown(&e), edited);
    fn line_breaks(node: &Value) -> usize {
        usize::from(ty(node) == "linebreak") + children(node).iter().map(line_breaks).sum::<usize>()
    }
    assert_eq!(line_breaks(&state_json(edited)["root"]), 4);
    assert_eq!(round_trip(edited), edited);
    e.dispatch_command(&UNDO_COMMAND, &());
    assert_ne!(get_markdown(&e), edited);
    e.dispatch_command(&REDO_COMMAND, &());
    assert_eq!(get_markdown(&e), edited);
}

#[test]
fn leaves_a_line_break_typed_in_a_heading_as_lexical_writes_it() {
    let e = mounted("## Release title\n\nBody\n");
    assert_eq!(get_markdown(&e), "## Release title\n\nBody\n");
    e.update_with(
        |cx| {
            if let Some(node) = cx
                .get_all_text_nodes(cx.get_root())
                .into_iter()
                .find(|t| cx.get_text_content(*t) == "Release title")
            {
                cx.select(node, Some(7), Some(7));
            }
        },
        UpdateOptions::discrete(),
    );
    e.dispatch_command(&INSERT_LINE_BREAK_COMMAND, &false);
    let markdown = "## Release\n title\n\nBody\n";
    assert_eq!(get_markdown(&e), markdown);
    let root = state_json(markdown)["root"].clone();
    assert_eq!(ty(&children(&root)[0]), "heading");
    assert!(!root.to_string().contains("\\\\"));
}

#[test]
fn keeps_document_facts_at_the_document_when_blocks_move_repeat_or_go() {
    let source = "\u{FEFF}\n\nAlpha\n\n\\# Beta\n\nGamma\n\n";
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| {
            let alpha = cx.get_children(cx.get_root())[0];
            let root = cx.get_root();
            cx.append(root, &[alpha]);
        }),
        "\u{FEFF}\n\n\\# Beta\n\nGamma\n\nAlpha\n\n"
    );
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| {
            let alpha = cx.get_children(cx.get_root())[0];
            let json = Value::Object(cx.export_node_json(alpha));
            let copy = cx.parse_serialized_node(&json).expect("a copy");
            if cx.is_element_node(Some(alpha)) && cx.is_element_node(Some(copy)) {
                let text = cx.get_text_content(alpha);
                let t = cx.create_text_node(&text);
                cx.append(copy, &[t]);
            }
            let last = cx.get_last_child(cx.get_root()).expect("a block");
            cx.insert_after(last, copy);
        }),
        "\u{FEFF}\n\nAlpha\n\n\\# Beta\n\nGamma\n\nAlpha\n\n"
    );
    assert_eq!(
        edit_and_export(source, |cx: &mut Cx| {
            let first = cx.get_first_child(cx.get_root()).expect("a block");
            cx.remove(first);
        }),
        "\u{FEFF}\n\n\\# Beta\n\nGamma\n\n"
    );
}

#[test]
fn writes_a_block_taken_from_another_document_in_the_line_endings_of_the_one_it_joins() {
    let lf = "One\n\nTwo\n";
    let crlf = "Uno\r\n\r\nDos\r\nmismo\r\n";
    let move_first_block = |from: &str, to: &str| {
        let state: Value = serde_json::from_str(&to_state(from)).expect("JSON");
        let block = state["root"]["children"][0].clone();
        edit_and_export(to, move |cx: &mut Cx| {
            let node = cx.parse_serialized_node(&block).expect("a node");
            let root = cx.get_root();
            cx.append(root, &[node]);
        })
    };
    assert_eq!(move_first_block(crlf, lf), "One\n\nTwo\n\nUno\n");
    assert_eq!(
        move_first_block(lf, crlf),
        "Uno\r\n\r\nDos\r\nmismo\r\n\r\nOne\r\n"
    );
}

#[test]
fn never_mistakes_text_for_an_escape_token_whatever_it_contains() {
    let tricky = "Keeps \u{FDD0} and \u{E000} and \u{F0000} as written";
    assert_eq!(
        edit_and_export(&format!("{tricky}\n\nNext\n"), |cx: &mut Cx| {
            append_to_text_containing(cx, "Keeps", " [x]")
        }),
        format!("{tricky} \\[x\\]\n\nNext\n")
    );
    assert_eq!(absent_token(""), "\u{E000}");
    assert_eq!(absent_token("\u{E000}"), "\u{E001}");
    let every_single: String = (0xE000..=0xF8FFu32)
        .map(|c| char::from_u32(c).unwrap())
        .collect();
    assert_eq!(absent_token(&every_single), "\u{F0000}");
}

#[test]
fn follows_edits_undo_and_redo_in_a_mounted_editor() {
    let markdown = "# Title\n\n- One\n  - Two\n\nLast &#169;\n";
    let e = mounted(markdown);
    assert_eq!(get_markdown(&e), markdown);
    e.update_with(
        |cx| append_to_text_containing(cx, "Last", " edited"),
        UpdateOptions::discrete(),
    );
    assert_eq!(
        get_markdown(&e),
        "# Title\n\n- One\n  - Two\n\nLast \u{a9} edited\n"
    );
    e.dispatch_command(&UNDO_COMMAND, &());
    assert_eq!(get_markdown(&e), markdown);
    e.dispatch_command(&REDO_COMMAND, &());
    assert_eq!(
        get_markdown(&e),
        "# Title\n\n- One\n  - Two\n\nLast \u{a9} edited\n"
    );
}

#[test]
fn gives_a_custom_transformer_array_the_same_preservation() {
    let custom = vec![bold_star(), italic_star(), unordered_list()];
    let source = "# Not a heading here\n\n- **bold** item\n  - nested\n";
    assert_eq!(round_trip_with(source, &custom), source);
}

#[test]
fn returns_the_authored_bytes_from_get_markdown_after_loading_imported_content() {
    for name in [
        "mixedDocument",
        "nestedListsThreeSpace",
        "fenceInfoAndMeta",
        "escapes",
        "characterReferences",
        "crlf",
    ] {
        let markdown = corpus_doc(name);
        let e = mounted(&markdown);
        assert_eq!(get_markdown(&e), markdown, "{name}");
    }
}
