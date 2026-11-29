//! Text semantics (spec AST-061 FR7), upstream `textSemantics.ts` and the elements
//! Lexical draws for a text node's formats: struck text is a deletion and bold
//! italic text is emphasis around its strong text, as core Markdown exposes
//! them, around the element Lexical itself draws (`<code>`, `<mark>`, `<sub>`,
//! `<sup>` outside `<strong>`, `<em>` or a plain span). A link sits outside all of
//! them: struck text inside a link is a deletion inside the link.
//!
//! The renderer applies this as data: each text run's paragraph exposes it to
//! assistive technology as an AccessKit node (see [RunSemantics::accesskit_node]).
//!
//! What AccessKit cannot carry here: GPUI's synthetic accessibility children
//! are leaves, so the nesting (a deletion around emphasis around strong text)
//! cannot be a tree. Each run is one node whose role is its outermost semantic
//! element, with the inner ones as its text attributes (italic, the semibold
//! weight, the strikethrough and underline decorations). AccessKit has no role
//! for `<sub>` and `<sup>`; they are reported through the node's description.

use gpui::accesskit::{self, Role};

use super::tree::TextFormat;

/// One element a text run sits inside, as HTML names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SemanticTag {
    /// `<del>`: struck text (TextSemanticsExtension adds it).
    Deletion,
    /// `<em>`: emphasis, Lexical's own for italic text and the one
    /// TextSemanticsExtension adds around bold italic text.
    Emphasis,
    /// `<strong>`: bold text, Lexical's own.
    Strong,
    /// `<code>`: the inline code chip.
    Code,
    /// `<mark>`: highlighted text.
    Mark,
    /// `<sub>`: subscript.
    Subscript,
    /// `<sup>`: superscript.
    Superscript,
    /// A plain `<span>`: Lexical's own element for text neither bold nor italic.
    Span,
}

impl SemanticTag {
    /// The HTML element's name.
    pub fn tag(self) -> &'static str {
        match self {
            SemanticTag::Deletion => "del",
            SemanticTag::Emphasis => "em",
            SemanticTag::Strong => "strong",
            SemanticTag::Code => "code",
            SemanticTag::Mark => "mark",
            SemanticTag::Subscript => "sub",
            SemanticTag::Superscript => "sup",
            SemanticTag::Span => "span",
        }
    }

    /// The AccessKit role that exposes it, where AccessKit has one.
    pub fn role(self) -> Option<Role> {
        match self {
            SemanticTag::Deletion => Some(Role::ContentDeletion),
            SemanticTag::Emphasis => Some(Role::Emphasis),
            SemanticTag::Strong => Some(Role::Strong),
            SemanticTag::Code => Some(Role::Code),
            SemanticTag::Mark => Some(Role::Mark),
            SemanticTag::Subscript | SemanticTag::Superscript | SemanticTag::Span => None,
        }
    }
}

/// Upstream `wrappersOf`: the elements TextSemanticsExtension puts a run inside,
/// outermost first: a deletion for struck text, then emphasis for bold italic
/// text (Lexical draws that as a `<strong>` alone).
pub fn wrappers_of(format: TextFormat) -> Vec<SemanticTag> {
    let mut wrappers = Vec::new();
    if format.contains(TextFormat::STRIKETHROUGH) {
        wrappers.push(SemanticTag::Deletion);
    }
    if format.contains(TextFormat::BOLD | TextFormat::ITALIC) {
        wrappers.push(SemanticTag::Emphasis);
    }
    wrappers
}

/// Lexical's `getElementOuterTag`: the element outside a run's own, for code,
/// highlight, subscript and superscript (the first that applies).
fn outer_tag(format: TextFormat) -> Option<SemanticTag> {
    if format.contains(TextFormat::CODE) {
        Some(SemanticTag::Code)
    } else if format.contains(TextFormat::HIGHLIGHT) {
        Some(SemanticTag::Mark)
    } else if format.contains(TextFormat::SUBSCRIPT) {
        Some(SemanticTag::Subscript)
    } else if format.contains(TextFormat::SUPERSCRIPT) {
        Some(SemanticTag::Superscript)
    } else {
        None
    }
}

/// Lexical's `getElementInnerTag`: `<strong>` for bold text, `<em>` for italic
/// text, a plain span otherwise.
fn inner_tag(format: TextFormat) -> SemanticTag {
    if format.contains(TextFormat::BOLD) {
        SemanticTag::Strong
    } else if format.contains(TextFormat::ITALIC) {
        SemanticTag::Emphasis
    } else {
        SemanticTag::Span
    }
}

/// The semantic elements one text run sits inside, outermost first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunSemantics {
    /// The elements, outermost first: the wrappers, then Lexical's own.
    pub chain: Vec<SemanticTag>,
    /// The run's formats.
    pub format: TextFormat,
}

impl RunSemantics {
    /// The elements a run in `format` is drawn inside.
    pub fn of(format: TextFormat) -> Self {
        let mut chain = wrappers_of(format);
        chain.extend(outer_tag(format));
        chain.push(inner_tag(format));
        RunSemantics { chain, format }
    }

    /// The tags inside the outermost element, as upstream's tests read them
    /// (`"em>code>strong"` for struck bold italic code inside its deletion).
    pub fn tags_inside(&self, outer: SemanticTag) -> String {
        let Some(at) = self.chain.iter().position(|t| *t == outer) else {
            return String::new();
        };
        self.chain[at + 1..]
            .iter()
            .map(|t| t.tag())
            .collect::<Vec<_>>()
            .join(">")
    }

    /// The role of the run's node: its outermost element with a role, a plain
    /// text run otherwise.
    pub fn role(&self) -> Role {
        self.chain
            .iter()
            .find_map(|tag| tag.role())
            .unwrap_or(Role::TextRun)
    }

    /// The run's AccessKit node: its role, its text and the inner elements as
    /// text attributes.
    pub fn accesskit_node(&self, text: &str) -> accesskit::Node {
        self.node_with_role(self.role(), text)
    }

    /// The run's text as a plain text run node carrying its attributes, for a
    /// run whose semantic element is its parent.
    pub fn text_node(&self, text: &str) -> accesskit::Node {
        self.node_with_role(Role::TextRun, text)
    }

    fn node_with_role(&self, role: Role, text: &str) -> accesskit::Node {
        let mut node = accesskit::Node::new(role);
        node.set_value(text.to_string());
        if self.format.contains(TextFormat::ITALIC) {
            node.set_italic();
        }
        if self.format.contains(TextFormat::BOLD) {
            node.set_font_weight(600.);
        }
        if self.format.contains(TextFormat::STRIKETHROUGH) {
            node.set_strikethrough(solid_decoration());
        }
        if self.format.contains(TextFormat::UNDERLINE) {
            node.set_underline(solid_decoration());
        }
        let position = if self.chain.contains(&SemanticTag::Subscript) {
            Some("subscript")
        } else if self.chain.contains(&SemanticTag::Superscript) {
            Some("superscript")
        } else {
            None
        };
        if let Some(position) = position {
            node.set_description(position.to_string());
        }
        node
    }
}

fn solid_decoration() -> accesskit::TextDecoration {
    accesskit::TextDecoration {
        style: accesskit::TextDecorationStyle::Solid,
        color: accesskit::Color {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 255,
        },
    }
}

#[cfg(test)]
mod tests;
