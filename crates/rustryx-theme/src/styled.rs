//! Applying tokens to GPUI elements.

use gpui::{DefiniteLength, Pixels, Styled};

use crate::material::{Glass, Metal};
use crate::theme::apply_style;
use crate::types::{Declaration, FontStack, Shadow, StyleProp, TextStyleTokens};

/// Token-aware styling for any GPUI element.
pub trait ThemeStyled: Styled + Sized {
    /// Draws text with a CSS font stack: its first named family, then the
    /// rest as fallbacks.
    #[must_use]
    fn font_stack(mut self, stack: &FontStack) -> Self {
        apply_style(self.style(), &StyleProp::FontFamily(stack.clone()));
        self
    }

    /// Draws text in a type style: size, weight, line height and letter spacing together.
    #[must_use]
    fn text_style(mut self, style: &TextStyleTokens) -> Self {
        let text = &mut self.style().text;
        text.font_size = Some(style.size);
        text.font_weight = Some(style.weight);
        text.line_height = Some(DefiniteLength::Fraction(style.leading));
        text.letter_spacing = Some(DefiniteLength::Fraction(style.tracking));
        self
    }

    /// Draws a token shadow, every layer in order.
    #[must_use]
    fn shadow_token(mut self, shadow: &Shadow) -> Self {
        self.style().box_shadow = Some(shadow.layers());
        self
    }

    /// Borders every side with metal, `width` wide.
    #[must_use]
    fn metal(self, metal: Metal, width: Pixels) -> Self {
        declared(self, &metal.border(width))
    }

    /// Makes the element a pane of glass: its fill, blur, frame, bevel and shadow.
    #[must_use]
    fn glass(self, glass: &Glass) -> Self {
        declared(self, &glass.declarations())
    }
}

fn declared<T: Styled>(mut element: T, declarations: &[Declaration]) -> T {
    for declaration in declarations {
        if let Declaration::Style(prop) = declaration {
            apply_style(element.style(), prop);
        }
    }
    element
}

impl<T: Styled> ThemeStyled for T {}
