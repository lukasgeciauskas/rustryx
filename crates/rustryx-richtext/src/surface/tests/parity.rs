//! AST-061 FR9's check against core Markdown: the same document through core
//! `Markdown` and through the surface, every block's top and height within 2px
//! and every paragraph's line count the same, in both densities, at a phone and
//! a desktop width.

use gpui::{
    Bounds, InteractiveElement, IntoElement, ParentElement, Pixels, Styled, TestAppContext, div, px,
};
use rustryx_components::markdown::{Markdown, MarkdownDensity};

use super::from_markdown::document;
use super::host;
use crate::surface::paragraph::ParagraphRegistry;
use crate::surface::render::DocumentSurface;
use crate::surface::tree::{Block, Document, NodeId};

/// The parity fixture: every construct both surfaces draw.
pub(crate) const FIXTURE: &str = "# Heading one\n\nA paragraph with **bold text**, *emphasis*, ~~struck words~~, `inline code`, a [link to somewhere](https://example.com) and enough words that it wraps across several lines at a phone width and probably at a desktop width too, which is the point of it.\n\n## Heading two\n\n> A quote that continues\n> on a second line of its source.\n>\n> And a second paragraph inside the quote, long enough to wrap at a phone width as well.\n\n- First item\n- Second item with more text, so that it wraps when the column is narrow like a phone\n  - Nested item\n    - Deeper item with **bold**\n- Third item\n\n9. Nine\n10. Ten\n11. Eleven with a longer label that wraps on a phone\n\n- [ ] A task to do\n- [x] A task done\n\n```ts\nconst value = call(1, \"row\"); // a long line that wraps when the code block is narrower than its text, as it is on a phone\nconst other = 2;\n```\n\n```\nplain fence with no language\n```\n\n| Name | Value |\n| --- | ---: |\n| alpha | 1 |\n| beta with a longer cell | 22 |\n\n---\n\n### Heading three\n\n#### Heading four\n\n##### Heading five\n\n###### Heading six\n\nThe last paragraph.";

/// Every debug selector both surfaces give a block, by walking the document.
fn selectors(document: &Document) -> Vec<(String, Option<NodeId>)> {
    fn walk(blocks: &[Block], path: &str, out: &mut Vec<(String, Option<NodeId>)>) {
        for (i, block) in blocks.iter().enumerate() {
            let selector = format!("{path}-{i}");
            out.push((selector.clone(), None));
            match block {
                Block::Paragraph(p) => out.push((format!("{selector}-paragraph"), Some(p.id))),
                Block::Quote(q) => walk(&q.blocks, &selector, out),
                Block::List(l) => {
                    for (k, item) in l.items.iter().enumerate() {
                        let item_selector = format!("{selector}-item-{k}");
                        out.push((item_selector.clone(), None));
                        if !matches!(item.blocks.as_slice(), [Block::Paragraph(_)]) {
                            walk(&item.blocks, &item_selector, out);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&document.blocks, "doc-block", &mut out);
    out
}

type Measured = Vec<(String, Option<Bounds<Pixels>>)>;

fn measure(cx: &mut gpui::VisualTestContext, selectors: &[(String, Option<NodeId>)]) -> Measured {
    let root = cx.debug_bounds("root").expect("root");
    selectors
        .iter()
        .map(|(s, _)| {
            let leaked: &'static str = Box::leak(s.clone().into_boxed_str());
            let bounds = cx
                .debug_bounds(leaked)
                .map(|b| Bounds::new(b.origin - root.origin, b.size));
            (s.clone(), bounds)
        })
        .collect()
}

fn compare(cx: &mut TestAppContext, width: f32, density: MarkdownDensity) {
    compare_in(cx, width, density, rustryx_i18n::Direction::Ltr);
}

/// Both surfaces under a provider reading `direction`.
fn compare_in(
    cx: &mut TestAppContext,
    width: f32,
    density: MarkdownDensity,
    direction: rustryx_i18n::Direction,
) {
    let provide = move |el: gpui::AnyElement| {
        rustryx_i18n::provider(rustryx_i18n::english().dir(direction), el).into_any_element()
    };
    let doc = document(FIXTURE);
    let wanted = selectors(&doc);
    let markdown = {
        let cx = host(cx, move || {
            provide(
                div()
                    .debug_selector(|| "root".into())
                    .w(px(width))
                    .child(Markdown::new("doc", FIXTURE).density(density))
                    .into_any_element(),
            )
        });
        measure(cx, &wanted)
    };
    let registry = ParagraphRegistry::new();
    let surface = {
        let registry = registry.clone();
        let doc = std::rc::Rc::new(doc.clone());
        let cx = host(cx, move || {
            provide(
                div()
                    .debug_selector(|| "root".into())
                    .w(px(width))
                    .child(
                        DocumentSurface::new("doc", doc.clone())
                            .density(density)
                            .registry(&registry),
                    )
                    .into_any_element(),
            )
        });
        let line_height = cx.update(|window, app| {
            let theme = rustryx_theme::current(window, app);
            let body = &theme.tokens().text.body;
            window.pixel_snap(body.size.to_pixels(window.rem_size()) * body.leading)
        });
        (measure(cx, &wanted), line_height)
    };
    let (surface, line_height) = surface;
    let mut failures = Vec::new();
    for (((selector, node), (_, md)), (_, ours)) in wanted.iter().zip(&markdown).zip(&surface) {
        let (Some(md), Some(ours)) = (md, ours) else {
            failures.push(format!("{selector}: markdown {md:?}, surface {ours:?}"));
            continue;
        };
        let dt = (md.top() - ours.top()).abs();
        let dh = (md.size.height - ours.size.height).abs();
        if dt > px(2.) || dh > px(2.) {
            failures.push(format!(
                "{selector}: markdown top {} height {}, surface top {} height {}",
                md.top(),
                md.size.height,
                ours.top(),
                ours.size.height
            ));
        }
        // A paragraph keeps its line count.
        if let Some(node) = node {
            let lines = registry.get(*node).map(|g| g.layout.line_count());
            let md_lines = (md.size.height / line_height).round() as usize;
            if lines != Some(md_lines) {
                failures.push(format!(
                    "{selector}: markdown {md_lines} lines, surface {lines:?}"
                ));
            }
        }
    }
    if std::env::var("SURFACE_PARITY_DUMP").is_ok() {
        for (((selector, node), (_, md)), (_, ours)) in wanted.iter().zip(&markdown).zip(&surface) {
            let lines = node
                .and_then(|n| registry.get(n))
                .map(|g| g.layout.line_count());
            eprintln!(
                "{selector}: md {:?} ours {:?} lines {lines:?}",
                md.map(|b| (b.top(), b.size)),
                ours.map(|b| (b.top(), b.size))
            );
        }
    }
    assert!(
        failures.is_empty(),
        "at {width}px, {density:?}: {failures:#?}"
    );
}

#[gpui::test]
fn draws_as_core_markdown_at_a_desktop_width(cx: &mut TestAppContext) {
    compare(cx, 1440., MarkdownDensity::Default);
}

#[gpui::test]
fn draws_as_core_markdown_at_a_phone_width(cx: &mut TestAppContext) {
    compare(cx, 390., MarkdownDensity::Default);
}

#[gpui::test]
fn draws_as_core_markdown_in_compact_density(cx: &mut TestAppContext) {
    compare(cx, 900., MarkdownDensity::Compact);
    compare(cx, 390., MarkdownDensity::Compact);
}

#[gpui::test]
fn draws_as_core_markdown_under_a_right_to_left_provider(cx: &mut TestAppContext) {
    // Block geometry: the tops, heights and line counts (FR9) do not depend on
    // which edge a block starts at.
    compare_in(
        cx,
        900.,
        MarkdownDensity::Default,
        rustryx_i18n::Direction::Rtl,
    );
    compare_in(
        cx,
        390.,
        MarkdownDensity::Default,
        rustryx_i18n::Direction::Rtl,
    );
}
