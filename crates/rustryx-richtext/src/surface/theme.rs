//! The editor theme, upstream `editorTheme.ts`: what each node of a document looks
//! like, from the theme's tokens, so RichTextEditor and RichTextView draw a
//! document as core Markdown draws it (spec AST-061 FR2-FR4).
//!
//! - Block spacing: one table per density (FR3), read from the spacing tokens;
//!   the first block's leading and the last block's trailing margins are zero,
//!   and the margins that meet collapse into the larger one.
//! - Prose blocks cap at the measure (680px by default, FR4); code and tables
//!   span the width.
//! - Text formats: strong text in the semibold weight, italic, underline and
//!   line-through decorations (both drawn when both apply), the inline code chip
//!   (core Code's font, size, padding, radius and muted background, with the
//!   `code` theme target), and `<mark>`, `<sub>` and `<sup>` as the browser's
//!   default styles draw them, which upstream's theme leaves in place.
//! - Links: the accent color, underlined (`link`).
//! - The case formats (lowercase, uppercase, capitalize) have no class in
//!   upstream's theme and draw nothing.
//!
//! Each part the surface draws itself takes the theme target core Markdown
//! gives it (`markdown-paragraph`, `markdown-heading`, ...), with its `density`,
//! so a theme that styles Markdown's document styles this one alike (FR1);
//! the components the surface reuses (Heading, Code, Blockquote, List, Table,
//! CheckboxList, the code block frame's controls) apply their own targets.

use gpui::{
    AbsoluteLength, DefiniteLength, FontStyle, Hsla, Pixels, Refineable as _, StrikethroughStyle,
    StyleRefinement, Styled as _, TextStyleRefinement, UnderlineStyle, div, px, rgb,
};
use rustryx_theme::{ResolvedTheme, ThemeStyled as _, Tokens};

use super::tree::TextFormat;

/// Upstream Markdown's `density`, which the surface draws in: the space between
/// blocks (FR3's two columns).
pub use rustryx_components::markdown::MarkdownDensity as Density;

/// Upstream `PROSE_MEASURE`: the content width prose caps at (FR4).
pub const PROSE_MEASURE: Pixels = px(680.);

/// A block's place in FR3's spacing table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpacingKind {
    /// Headings 1 to 3.
    MajorHeading,
    /// Headings 4 to 6.
    MinorHeading,
    /// Paragraphs, lists and atomic blocks (a Markdown plugin block is spaced as
    /// a paragraph, upstream `markdownExtensionBlock`).
    Text,
    /// Fenced code, quotes and tables.
    Wide,
    /// Thematic breaks.
    Rule,
}

/// FR3: a block's own margins at `density`, (block start, block end).
pub fn block_spacing(
    kind: SpacingKind,
    density: Density,
    t: &Tokens,
    rem: Pixels,
) -> (Pixels, Pixels) {
    let s = &t.spacing;
    let compact = density == Density::Compact;
    let pick = |default: (AbsoluteLength, AbsoluteLength),
                dense: (AbsoluteLength, AbsoluteLength)| {
        if compact { dense } else { default }
    };
    let (start, end) = match kind {
        SpacingKind::MajorHeading => pick((s.s6, s.s3), (s.s4, s.s2)),
        SpacingKind::MinorHeading => pick((s.s4, s.s2), (s.s3, s.s1)),
        SpacingKind::Text => pick((s.s3, s.s3), (s.s1, s.s1)),
        SpacingKind::Wide => pick((s.s4, s.s4), (s.s2, s.s2)),
        SpacingKind::Rule => pick((s.s6, s.s6), (s.s3, s.s3)),
    };
    (start.to_pixels(rem), end.to_pixels(rem))
}

/// A part's theme target, as core Markdown's `themeProps(target, {density, ...})`.
pub fn target(
    style: &mut StyleRefinement,
    theme: &ResolvedTheme,
    density: Density,
    name: &str,
    extra: &[(&str, &str)],
) {
    let mut props = vec![("density", density.as_str())];
    props.extend_from_slice(extra);
    theme.refine(style, name, &props, None);
}

/// The browser's `mark` colors (the CSS system colors `Mark` and `MarkText`),
/// which upstream's theme leaves on Lexical's `<mark>`: no token provides them.
pub fn mark_colors() -> (Hsla, Hsla) {
    (rgb(0xffff00).into(), rgb(0x000000).into())
}

/// The font size `<sub>` and `<sup>` take: CSS `smaller`, the parent's size over 1.2.
pub fn script_font_size(parent: Pixels) -> Pixels {
    parent / 1.2
}

/// How far `<sub>` lowers and `<sup>` raises its baseline: the browser's
/// `vertical-align: sub` (a fifth of the parent's font size and a pixel) and
/// `super` (a third and a pixel). Positive is up.
pub fn script_shift(format: TextFormat, parent: Pixels) -> Pixels {
    if format.contains(TextFormat::SUPERSCRIPT) {
        parent / 3. + px(1.)
    } else if format.contains(TextFormat::SUBSCRIPT) {
        -(parent / 5. + px(1.))
    } else {
        px(0.)
    }
}

/// What a text run's formats change in its text style, outside the code chip:
/// `textBold`, `textItalic`, `textUnderline`, `textStrikethrough` and the
/// `<mark>` colors. Sub and superscript size are applied by the layout, which
/// knows the parent size.
pub fn format_refinement(format: TextFormat, t: &Tokens) -> TextStyleRefinement {
    let mut text = TextStyleRefinement::default();
    if format.contains(TextFormat::BOLD) {
        text.font_weight = Some(t.font.weight.semibold);
    }
    if format.contains(TextFormat::ITALIC) {
        text.font_style = Some(FontStyle::Italic);
    }
    if format.contains(TextFormat::UNDERLINE) {
        text.underline = Some(UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        });
    }
    if format.contains(TextFormat::STRIKETHROUGH) {
        text.strikethrough = Some(StrikethroughStyle {
            thickness: px(1.),
            color: None,
        });
    }
    if format.contains(TextFormat::HIGHLIGHT) && !format.contains(TextFormat::CODE) {
        let (background, color) = mark_colors();
        text.background_color = Some(background);
        text.color = Some(color);
    }
    text
}

/// The `link` class: the accent color and an underline.
pub fn link_refinement(t: &Tokens) -> TextStyleRefinement {
    TextStyleRefinement {
        color: Some(t.color.text_accent),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        }),
        ..TextStyleRefinement::default()
    }
}

/// The inline code chip's look (core `Code`, which core Markdown draws inline code
/// with; upstream `textCode`): its text style over the run's, its inline padding,
/// corner radius and background.
#[derive(Clone, Debug)]
pub struct ChipLook {
    /// Over the run's own style: the code font, the code type size and leading,
    /// the primary text color, and a `code` theme rule's text declarations.
    pub text: TextStyleRefinement,
    /// The inline padding on each side.
    pub padding_x: Pixels,
    /// The block padding above and below (zero by default).
    pub padding_y: Pixels,
    /// The chip's corner radius.
    pub radius: Pixels,
    /// Its fill, if any.
    pub background: Option<Hsla>,
}

/// The chip's look from the theme, with the `code` target's rules applied after
/// Code's own defaults, as Code applies them.
pub fn chip_look(theme: &ResolvedTheme, rem: Pixels) -> ChipLook {
    let t = theme.tokens();
    let mut el = div()
        .font_stack(&t.font.family.code)
        .bg(t.color.background_muted)
        .px(t.spacing.s1)
        .py(t.spacing.s0)
        .rounded(t.radius.inner)
        .text_style(&t.text.code)
        .text_color(t.color.text_primary);
    theme.refine(el.style(), "code", &[("color", "primary")], None);
    let style = el.style().clone();
    let length = |l: Option<DefiniteLength>| {
        l.map_or(px(0.), |l| l.to_pixels(AbsoluteLength::Pixels(px(0.)), rem))
    };
    let radius = style
        .corner_radii
        .top_left
        .map_or(px(0.), |r| r.to_pixels(rem));
    let background = style
        .background
        .as_ref()
        .and_then(|fill| fill.color())
        .and_then(|b| b.as_solid());
    ChipLook {
        text: style.text,
        padding_x: length(style.padding.left),
        padding_y: length(style.padding.top),
        radius,
        background,
    }
}

/// The refinement the surface's document root draws its text in: the body
/// font, type style and primary color (upstream `RichTextView`'s root, FR2).
pub fn document_text(t: &Tokens) -> StyleRefinement {
    let mut el = div()
        .font_stack(&t.font.family.body)
        .text_style(&t.text.body)
        .text_color(t.color.text_primary);
    let mut style = StyleRefinement::default();
    style.refine(el.style());
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_map_to_the_editor_themes_classes() {
        let t = rustryx_themes_neutral_tokens();
        let bold = format_refinement(TextFormat::BOLD, &t);
        assert_eq!(bold.font_weight, Some(t.font.weight.semibold));
        let both = format_refinement(TextFormat::UNDERLINE | TextFormat::STRIKETHROUGH, &t);
        assert!(both.underline.is_some() && both.strikethrough.is_some());
        // The case formats draw nothing.
        let case = format_refinement(TextFormat::UPPERCASE, &t);
        assert_eq!(case, TextStyleRefinement::default());
        let mark = format_refinement(TextFormat::HIGHLIGHT, &t);
        assert_eq!(mark.background_color, Some(mark_colors().0));
        assert_eq!(link_refinement(&t).color, Some(t.color.text_accent));
    }

    #[test]
    fn spacing_follows_fr3_in_both_densities() {
        let t = rustryx_themes_neutral_tokens();
        let rem = px(16.);
        let s = |l: AbsoluteLength| l.to_pixels(rem);
        assert_eq!(
            block_spacing(SpacingKind::MajorHeading, Density::Default, &t, rem),
            (s(t.spacing.s6), s(t.spacing.s3))
        );
        assert_eq!(
            block_spacing(SpacingKind::MinorHeading, Density::Compact, &t, rem),
            (s(t.spacing.s3), s(t.spacing.s1))
        );
        assert_eq!(
            block_spacing(SpacingKind::Wide, Density::Default, &t, rem),
            (s(t.spacing.s4), s(t.spacing.s4))
        );
        assert_eq!(
            block_spacing(SpacingKind::Text, Density::Compact, &t, rem),
            (s(t.spacing.s1), s(t.spacing.s1))
        );
        assert_eq!(
            block_spacing(SpacingKind::Rule, Density::Compact, &t, rem),
            (s(t.spacing.s3), s(t.spacing.s3))
        );
    }

    #[test]
    fn scripts_shrink_and_shift_as_the_browser_draws_them() {
        assert_eq!(script_font_size(px(12.)), px(10.));
        assert_eq!(script_shift(TextFormat::SUPERSCRIPT, px(15.)), px(6.));
        assert_eq!(script_shift(TextFormat::SUBSCRIPT, px(15.)), px(-4.));
        assert_eq!(script_shift(TextFormat::BOLD, px(15.)), px(0.));
    }

    fn rustryx_themes_neutral_tokens() -> Tokens {
        rustryx_theme::generated::default_theme::LIGHT
    }
}
