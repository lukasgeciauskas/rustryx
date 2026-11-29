//! Syntax theme definitions, upstream `theme/syntax/defineSyntaxTheme.ts`.

use std::borrow::Cow;

/// Upstream `SyntaxTokenValue`: one color, or a `[light, dark]` pair (CSS `light-dark()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyntaxColor {
    /// One CSS color for both appearances.
    Single(Cow<'static, str>),
    /// A light and a dark CSS color.
    LightDark(Cow<'static, str>, Cow<'static, str>),
}

impl SyntaxColor {
    /// The color for an appearance.
    pub fn resolve(&self, dark: bool) -> &str {
        match self {
            SyntaxColor::Single(c) => c,
            SyntaxColor::LightDark(light, d) => {
                if dark {
                    d
                } else {
                    light
                }
            }
        }
    }
}

impl From<&'static str> for SyntaxColor {
    fn from(color: &'static str) -> Self {
        SyntaxColor::Single(Cow::Borrowed(color))
    }
}

/// Upstream `SyntaxThemeTokenInput`: the 14 slots, and the five diff row slots, which a
/// theme may leave to their defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxThemeTokens {
    /// Keywords (`if`, `fn`, `return`).
    pub keyword: SyntaxColor,
    /// String literals.
    pub string: SyntaxColor,
    /// Comments.
    pub comment: SyntaxColor,
    /// Number literals.
    pub number: SyntaxColor,
    /// Function and method names.
    pub function: SyntaxColor,
    /// Type names.
    pub r#type: SyntaxColor,
    /// Variables and parameters.
    pub variable: SyntaxColor,
    /// Operators.
    pub operator: SyntaxColor,
    /// Constants and built-in values (`true`, `null`).
    pub constant: SyntaxColor,
    /// Markup tag names.
    pub tag: SyntaxColor,
    /// Markup attribute names.
    pub attribute: SyntaxColor,
    /// Object properties and keys.
    pub property: SyntaxColor,
    /// Punctuation (brackets, commas, semicolons).
    pub punctuation: SyntaxColor,
    /// The code block's background.
    pub background: SyntaxColor,
    /// An added diff row's background; derived when unset.
    pub added: Option<SyntaxColor>,
    /// A removed diff row's background; derived when unset.
    pub removed: Option<SyntaxColor>,
    /// A diff hunk header row's background; derived when unset.
    pub diff_header: Option<SyntaxColor>,
    /// The `+` marker of an added row; derived when unset.
    pub added_marker: Option<SyntaxColor>,
    /// The `-` marker of a removed row; derived when unset.
    pub removed_marker: Option<SyntaxColor>,
}

/// Upstream `SyntaxThemeDefinition`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxThemeDefinition {
    /// The theme's name.
    pub name: Cow<'static, str>,
    /// Its token colors.
    pub tokens: SyntaxThemeTokens,
}

/// Upstream `defineSyntaxTheme`.
pub fn define_syntax_theme(
    name: impl Into<Cow<'static, str>>,
    tokens: SyntaxThemeTokens,
) -> SyntaxThemeDefinition {
    SyntaxThemeDefinition {
        name: name.into(),
        tokens,
    }
}
