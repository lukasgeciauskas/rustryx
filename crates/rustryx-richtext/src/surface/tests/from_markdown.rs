//! A Markdown AST as a surface document, for the parity tests: what an
//! editor's import would map, without Lexical.

use std::cell::Cell;

use rustryx_markdown::ast::{self, Phrasing};
use rustryx_markdown::{ParseOptions, parse_markdown_ast};

use crate::surface::tree::{
    Block, CellAlign, CodeBlock, Document, Heading, Inline, Link, List, ListItem, ListKind, NodeId,
    Paragraph, Quote, Rule, Table, TableCell, TableRow, TextFormat, TextRun,
};

struct Ids(Cell<u64>);

impl Ids {
    fn next(&self) -> NodeId {
        let id = self.0.get() + 1;
        self.0.set(id);
        NodeId(id)
    }
}

/// The document `source` parses to.
pub(crate) fn document(source: &str) -> Document {
    let root = parse_markdown_ast(source, &ParseOptions::default());
    let ids = Ids(Cell::new(0));
    Document::new(root.children.iter().map(|b| block(b, &ids)))
}

fn phrasing(nodes: &[Phrasing], format: TextFormat, ids: &Ids) -> Vec<Inline> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Phrasing::Text(t) => out.push(Inline::Text(TextRun {
                id: ids.next(),
                text: t.value.clone().into(),
                format,
            })),
            Phrasing::Strong(p) => {
                out.extend(phrasing(&p.children, format | TextFormat::BOLD, ids))
            }
            Phrasing::Emphasis(p) => {
                out.extend(phrasing(&p.children, format | TextFormat::ITALIC, ids))
            }
            Phrasing::Delete(p) => out.extend(phrasing(
                &p.children,
                format | TextFormat::STRIKETHROUGH,
                ids,
            )),
            Phrasing::InlineCode(c) => out.push(Inline::Text(TextRun {
                id: ids.next(),
                text: c.value.clone().into(),
                format: format | TextFormat::CODE,
            })),
            Phrasing::Link(l) => out.push(Inline::Link(Link {
                id: ids.next(),
                href: l.url.clone().into(),
                title: None,
                target: None,
                disabled: false,
                children: phrasing(&l.children, format, ids),
            })),
            Phrasing::Break(_) => out.push(Inline::LineBreak(ids.next())),
            Phrasing::InlineMath(m) => out.push(Inline::Text(TextRun {
                id: ids.next(),
                text: format!("{d}{}{d}", m.value, d = '$').into(),
                format,
            })),
            Phrasing::Image(_) | Phrasing::Citation(_) | Phrasing::Extension(_) => {}
        }
    }
    out
}

fn block(node: &ast::Block, ids: &Ids) -> Block {
    match node {
        ast::Block::Heading(h) => Block::Heading(Heading {
            id: ids.next(),
            level: h.depth,
            inlines: phrasing(&h.children, TextFormat::empty(), ids),
            direction: None,
            layout: Default::default(),
        }),
        ast::Block::Paragraph(p) => Block::Paragraph(Paragraph {
            id: ids.next(),
            inlines: phrasing(&p.children, TextFormat::empty(), ids),
            direction: None,
            layout: Default::default(),
        }),
        ast::Block::Code(c) => Block::Code(CodeBlock {
            id: ids.next(),
            language: c.lang.clone().map(Into::into),
            text: c.value.clone().into(),
            tokens: None,
        }),
        ast::Block::Blockquote(q) => Block::Quote(Quote {
            id: ids.next(),
            blocks: q.children.iter().map(|b| block(b, ids)).collect(),
            direction: None,
            layout: Default::default(),
        }),
        ast::Block::List(l) => Block::List(List {
            id: ids.next(),
            kind: if l.ordered {
                ListKind::Number
            } else {
                ListKind::Bullet
            },
            start: l.start.unwrap_or(1),
            items: l
                .children
                .iter()
                .map(|item| ListItem {
                    id: ids.next(),
                    checked: item.checked,
                    blocks: item.children.iter().map(|b| block(b, ids)).collect(),
                    direction: None,
                    layout: Default::default(),
                })
                .collect(),
        }),
        ast::Block::Table(t) => Block::Table(Table {
            id: ids.next(),
            align: t
                .align
                .iter()
                .map(|a| match a {
                    Some(ast::TableAlign::Center) => CellAlign::Center,
                    Some(ast::TableAlign::Right) => CellAlign::End,
                    _ => CellAlign::Start,
                })
                .collect(),
            column_widths: Vec::new(),
            rows: t
                .children
                .iter()
                .enumerate()
                .map(|(r, row)| TableRow {
                    id: ids.next(),
                    min_height: None,
                    cells: row
                        .children
                        .iter()
                        .map(|cell| TableCell {
                            id: ids.next(),
                            header: r == 0,
                            blocks: vec![Block::Paragraph(Paragraph {
                                id: ids.next(),
                                inlines: phrasing(&cell.children, TextFormat::empty(), ids),
                                direction: None,
                                layout: Default::default(),
                            })],
                        })
                        .collect(),
                })
                .collect(),
        }),
        ast::Block::ThematicBreak(_) => Block::Rule(Rule { id: ids.next() }),
        ast::Block::Math(m) => Block::Paragraph(Paragraph {
            id: ids.next(),
            inlines: vec![Inline::text(
                ids.next().0,
                format!("{d}{d}{}{d}{d}", m.value, d = '$'),
                TextFormat::empty(),
            )],
            direction: None,
            layout: Default::default(),
        }),
        ast::Block::Image(_) | ast::Block::Extension(_) => Block::Paragraph(Paragraph {
            id: ids.next(),
            inlines: Vec::new(),
            direction: None,
            layout: Default::default(),
        }),
    }
}
