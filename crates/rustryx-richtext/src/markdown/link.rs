//! LINK_KEEPING_DESTINATIONS: Lexical's link transformer, exporting a
//! destination that holds whitespace, opens with "<", holds a backslash or
//! unbalanced parentheses so it reads back as the same link (spec AST-062
//! FR3).
//!
//! Upstream: packages/richtext/src/markdownLink.ts.

use std::rc::Rc;

use super::js;
use super::lexical_markdown::transformers::{escape_character_references, link_export};
use super::lexical_markdown::{ExportCx, MdNode, TextMatchTransformer, Transformer, link};
use crate::lexical::NodeType;

fn is_balanced(url: &str) -> bool {
    let mut depth: i64 = 0;
    for c in url.chars() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
    }
    depth == 0
}

/// markdownDestination(url): url as a Markdown destination that reads back
/// as url.
pub fn markdown_destination(url: &str) -> String {
    if js::has_whitespace(url) || url.starts_with('<') {
        let mut out = String::from("<");
        for c in url.chars() {
            if matches!(c, '\\' | '<' | '>') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push('>');
        return out;
    }
    let balanced = is_balanced(url);
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        if c == '\\' || (!balanced && (c == '(' || c == ')')) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn escape_title(title: &str) -> String {
    let mut out = String::new();
    for c in escape_character_references(title).chars() {
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

thread_local! {
    static LINK_KEEPING_DESTINATIONS: Transformer = {
        let base = link().text_match().expect("LINK is a text match transformer");
        Transformer::from(TextMatchTransformer {
            export: Some(Rc::new(
                |ecx: &ExportCx<'_>, node: MdNode, export_children: &dyn Fn(MdNode) -> String, _: &dyn Fn(MdNode, &str) -> String| {
                    if !ecx.is_type(node, NodeType::Link) {
                        return None;
                    }
                    let fields = ecx.node(node).link()?;
                    let url = fields.url.clone();
                    let destination = markdown_destination(&url);
                    if destination == url {
                        return link_export(ecx, node, export_children);
                    }
                    let text = export_children(node);
                    let written = escape_character_references(&destination);
                    Some(match fields.title.as_deref() {
                        None | Some("") => format!("[{text}]({written})"),
                        Some(title) => format!("[{text}]({written} \"{}\")", escape_title(title)),
                    })
                },
            )),
            ..base
        })
    };
}

/// LINK_KEEPING_DESTINATIONS.
pub fn link_keeping_destinations() -> Transformer {
    LINK_KEEPING_DESTINATIONS.with(Transformer::clone)
}
