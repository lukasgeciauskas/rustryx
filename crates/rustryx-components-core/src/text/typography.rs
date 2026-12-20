//! The typography vocabulary Text and Heading share, mapped onto tokens the
//! same way `packages/core/src/Text/text.stylex.ts` maps it onto CSS
//! variables.

use gpui::{AbsoluteLength, FontWeight, Hsla};
use rustryx_theme::{TextStyleTokens, Tokens};

/// Upstream `type`: the semantic text type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextType {
    /// Body text. The default.
    #[default]
    Body,
    /// Larger body text.
    Large,
    /// A label: medium weight.
    Label,
    /// Smaller supporting text.
    Supporting,
    /// Monospaced code text.
    Code,
    /// The largest display style.
    Display1,
    /// The middle display style.
    Display2,
    /// The smallest display style.
    Display3,
    /// Size, weight and line height all come from the parent.
    Inherit,
}

impl TextType {
    /// The upstream name of the type, such as `body` or `display-1`.
    pub fn as_str(self) -> &'static str {
        match self {
            TextType::Body => "body",
            TextType::Large => "large",
            TextType::Label => "label",
            TextType::Supporting => "supporting",
            TextType::Code => "code",
            TextType::Display1 => "display-1",
            TextType::Display2 => "display-2",
            TextType::Display3 => "display-3",
            TextType::Inherit => "inherit",
        }
    }

    /// The type style's tokens, or `None` for `Inherit`.
    pub fn tokens(self, t: &Tokens) -> Option<&TextStyleTokens> {
        Some(match self {
            TextType::Body => &t.text.body,
            TextType::Large => &t.text.large,
            TextType::Label => &t.text.label,
            TextType::Supporting => &t.text.supporting,
            TextType::Code => &t.text.code,
            TextType::Display1 => &t.text.display_1,
            TextType::Display2 => &t.text.display_2,
            TextType::Display3 => &t.text.display_3,
            TextType::Inherit => return None,
        })
    }
}

/// Upstream `size`: an explicit font size from the size scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSize {
    /// Upstream `4xs`.
    Xs4,
    /// Upstream `3xs`.
    Xs3,
    /// Upstream `2xs`.
    Xs2,
    /// Upstream `xsm`, the `--font-size-xs` step.
    Xsm,
    /// Upstream `sm`.
    Sm,
    /// Upstream `base`.
    Base,
    /// Upstream `lg`.
    Lg,
    /// Upstream `xl`.
    Xl,
    /// Upstream `2xl`.
    Xl2,
    /// Upstream `3xl`.
    Xl3,
    /// Upstream `4xl`.
    Xl4,
}

impl TextSize {
    /// The upstream name of the size, such as `base` or `2xl`.
    pub fn as_str(self) -> &'static str {
        match self {
            TextSize::Xs4 => "4xs",
            TextSize::Xs3 => "3xs",
            TextSize::Xs2 => "2xs",
            TextSize::Xsm => "xsm",
            TextSize::Sm => "sm",
            TextSize::Base => "base",
            TextSize::Lg => "lg",
            TextSize::Xl => "xl",
            TextSize::Xl2 => "2xl",
            TextSize::Xl3 => "3xl",
            TextSize::Xl4 => "4xl",
        }
    }

    /// The size's `--font-size-*` token.
    pub fn token(self, t: &Tokens) -> AbsoluteLength {
        let s = &t.font.size;
        match self {
            TextSize::Xs4 => s.s4xs,
            TextSize::Xs3 => s.s3xs,
            TextSize::Xs2 => s.s2xs,
            TextSize::Xsm => s.xs,
            TextSize::Sm => s.sm,
            TextSize::Base => s.base,
            TextSize::Lg => s.lg,
            TextSize::Xl => s.xl,
            TextSize::Xl2 => s.s2xl,
            TextSize::Xl3 => s.s3xl,
            TextSize::Xl4 => s.s4xl,
        }
    }
}

/// Upstream `color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextColor {
    /// The primary text color.
    Primary,
    /// The secondary text color.
    Secondary,
    /// The disabled text color.
    Disabled,
    /// Upstream draws placeholder text in the secondary color.
    Placeholder,
    /// The accent color.
    Accent,
    /// The parent's color.
    Inherit,
    /// Rustryx's own (upstream's `color` has none): the error status color
    /// (`--color-text-error`), as for a settings page's danger zone heading.
    Error,
    /// Rustryx's own: the warning status color (`--color-text-warning`).
    Warning,
    /// Rustryx's own: the success status color (`--color-text-success`).
    Success,
}

impl TextColor {
    /// The upstream name of the color, such as `primary`.
    pub fn as_str(self) -> &'static str {
        match self {
            TextColor::Primary => "primary",
            TextColor::Secondary => "secondary",
            TextColor::Disabled => "disabled",
            TextColor::Placeholder => "placeholder",
            TextColor::Accent => "accent",
            TextColor::Inherit => "inherit",
            TextColor::Error => "error",
            TextColor::Warning => "warning",
            TextColor::Success => "success",
        }
    }

    /// The color token, or `None` to inherit.
    pub fn token(self, t: &Tokens) -> Option<Hsla> {
        Some(match self {
            TextColor::Primary => t.color.text_primary,
            TextColor::Secondary | TextColor::Placeholder => t.color.text_secondary,
            TextColor::Disabled => t.color.text_disabled,
            TextColor::Accent => t.color.text_accent,
            TextColor::Error => t.color.text_error,
            TextColor::Warning => t.color.text_warning,
            TextColor::Success => t.color.text_success,
            TextColor::Inherit => return None,
        })
    }
}

/// Upstream `weight`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWeight {
    /// The normal weight token.
    Normal,
    /// The medium weight token.
    Medium,
    /// The semibold weight token.
    Semibold,
    /// The bold weight token.
    Bold,
}

impl TextWeight {
    /// The weight's `--font-weight-*` token.
    pub fn token(self, t: &Tokens) -> FontWeight {
        let w = &t.font.weight;
        match self {
            TextWeight::Normal => w.normal,
            TextWeight::Medium => w.medium,
            TextWeight::Semibold => w.semibold,
            TextWeight::Bold => w.bold,
        }
    }
}

/// Upstream `justify`: logical alignment; start and end follow the reading
/// direction (start is the right edge right to left).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    /// At the inline start. The default.
    #[default]
    Start,
    /// Centered.
    Center,
    /// At the inline end.
    End,
}

/// Upstream `textWrap`. GPUI wraps greedily, so `Balance` and `Pretty` wrap
/// like `Wrap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextWrap {
    /// Wraps at the width. The default.
    #[default]
    Wrap,
    /// Never wraps.
    Nowrap,
    /// Upstream `balance`; wraps like `Wrap` here.
    Balance,
    /// Upstream `pretty`; wraps like `Wrap` here.
    Pretty,
}
