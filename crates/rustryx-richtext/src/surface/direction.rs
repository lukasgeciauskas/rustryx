//! Block direction (spec AST-061 FR6), upstream
//! `internal/firstStrongDirection.ts` and the rules of
//! `internal/BlockDirectionPlugin.tsx` and core Markdown's `blockDirection.ts`.
//!
//! - A prose block (a paragraph, heading, quote or list item, at any depth)
//!   reads in the direction of the first strongly directional character of its
//!   own text; a quote or a list item reads all the text under it, nested lists
//!   included. Inline code, atomic boxes (images, decorators), line breaks, tabs,
//!   code blocks, tables and rules decide nothing.
//! - A prose block whose text decides nothing takes the provider's direction:
//!   an empty block, digits, punctuation, an image.
//! - A container (a list, a table and its cells' frame, a code block's frame)
//!   takes its parent's direction whatever it holds: the provider's at the top
//!   level, its wrapper item's or quote's when nested.
//! - A code block's lines each read their own way, from that line's first strong
//!   character; a line with none reads left to right.
//!
//! The classifier is `rustryx_i18n::first_strong_direction`, core's copy, which
//! answers exactly as upstream's richtext copy for every code point (see the
//! `first_strong_matches_upstream_for_every_code_point` test).

use rustryx_i18n::Direction;

use super::tree::{Block, Inline, ListItem, TextFormat};

/// Upstream `firstStrongDirection`: the direction of `text`'s first strongly
/// directional character, or `None` when it has none.
pub fn first_strong_direction(text: &str) -> Option<Direction> {
    rustryx_i18n::first_strong_direction(text)
}

/// The direction of inline content's own text: its text runs, links included,
/// inline code, boxes, breaks and tabs skipped (core Markdown's `SKIPPED_TYPES`).
pub fn inline_direction(inlines: &[Inline]) -> Option<Direction> {
    inlines.iter().find_map(|inline| match inline {
        Inline::Text(run) if !run.format.contains(TextFormat::CODE) => {
            first_strong_direction(&run.text)
        }
        Inline::Link(link) => inline_direction(&link.children),
        _ => None,
    })
}

/// The direction of all the text under blocks, in order (upstream `nodeDirection`
/// over their children): code blocks, tables, rules and atomic blocks skipped.
pub fn blocks_direction(blocks: &[Block]) -> Option<Direction> {
    blocks.iter().find_map(block_text_direction)
}

/// The direction of all the text under one block.
fn block_text_direction(block: &Block) -> Option<Direction> {
    match block {
        Block::Paragraph(p) => p.direction.or_else(|| inline_direction(&p.inlines)),
        Block::Heading(h) => h.direction.or_else(|| inline_direction(&h.inlines)),
        Block::Quote(q) => q.direction.or_else(|| blocks_direction(&q.blocks)),
        Block::List(l) => l.items.iter().find_map(item_own_direction),
        Block::Code(_) | Block::Table(_) | Block::Rule(_) | Block::Atomic(_) => None,
    }
}

/// A list item's own direction: its stored one, else the first strong
/// character of all the text under it, nested lists included.
pub fn item_own_direction(item: &ListItem) -> Option<Direction> {
    item.direction.or_else(|| blocks_direction(&item.blocks))
}

/// A block's own direction: a prose block's stored or computed one; `None` for
/// a container, a code block, a rule or an atomic block, which have none.
pub fn block_own_direction(block: &Block) -> Option<Direction> {
    match block {
        Block::Paragraph(_) | Block::Heading(_) | Block::Quote(_) => block_text_direction(block),
        Block::List(_) | Block::Code(_) | Block::Table(_) | Block::Rule(_) | Block::Atomic(_) => {
            None
        }
    }
}

/// Where a block sits: the provider's direction, and the direction of the
/// prose block around it (upstream `BlockDirectionScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectionScope {
    /// The surrounding Internationalization provider's direction.
    pub provider: Direction,
    /// The direction of the prose block around this one; the provider's at the
    /// top level. A container inside takes it.
    pub around: Direction,
}

impl DirectionScope {
    /// The top level of a document under a provider reading `provider`.
    pub fn root(provider: Direction) -> Self {
        DirectionScope {
            provider,
            around: provider,
        }
    }

    /// The direction a prose block with `own` direction lays out in: its own,
    /// else the provider's (upstream `blockDirection`, resolved).
    pub fn prose(self, own: Option<Direction>) -> Direction {
        own.unwrap_or(self.provider)
    }

    /// The direction a container lays out in: its parent's.
    pub fn container(self) -> Direction {
        self.around
    }

    /// Whether a prose block needs a direction of its own here (upstream's
    /// explicit `dir`): it reads against the block around it.
    pub fn needs_own(self, own: Option<Direction>) -> bool {
        self.prose(own) != self.around
    }

    /// The scope inside a quote or a list item whose own direction is `own`
    /// (upstream `innerDirectionScope`).
    #[must_use]
    pub fn inner(self, own: Option<Direction>) -> Self {
        DirectionScope {
            provider: self.provider,
            around: own.unwrap_or(self.provider),
        }
    }
}

/// A code line's direction: its first strong character's, else left to right
/// (the theme's `unicode-bidi: plaintext`, CodeBlock's per-line `dir="auto"`).
pub fn code_line_direction(line: &str) -> Direction {
    first_strong_direction(line).unwrap_or(Direction::Ltr)
}

#[cfg(test)]
mod tests;
