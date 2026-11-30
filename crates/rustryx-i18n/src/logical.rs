//! Logical (start/end) styles, the counterpart of CSS's `padding-inline-start`,
//! `inset-inline-end`, `text-align: start` and RTL flex rows. GPUI styles are
//! physical (left/right), so each method takes the [`Direction`] in effect,
//! read with [`crate::use_direction`] during render.

use gpui::{
    AbsoluteLength, DefiniteLength, FlexDirection, JustifyContent, Length, Styled, TextAlign,
    TextDirection,
};

use crate::Direction;

/// Start/end styles that mirror in right-to-left layouts.
pub trait LogicalStyled: Styled + Sized {
    /// Padding at the start side, CSS `padding-inline-start`.
    #[must_use]
    fn padding_start(mut self, dir: Direction, length: impl Into<DefiniteLength>) -> Self {
        let edges = &mut self.style().padding;
        let side = if dir.is_rtl() {
            &mut edges.right
        } else {
            &mut edges.left
        };
        *side = Some(length.into());
        self
    }

    /// Padding at the end side, CSS `padding-inline-end`.
    #[must_use]
    fn padding_end(mut self, dir: Direction, length: impl Into<DefiniteLength>) -> Self {
        let edges = &mut self.style().padding;
        let side = if dir.is_rtl() {
            &mut edges.left
        } else {
            &mut edges.right
        };
        *side = Some(length.into());
        self
    }

    /// Margin at the start side, CSS `margin-inline-start`.
    #[must_use]
    fn margin_start(mut self, dir: Direction, length: impl Into<Length>) -> Self {
        let edges = &mut self.style().margin;
        let side = if dir.is_rtl() {
            &mut edges.right
        } else {
            &mut edges.left
        };
        *side = Some(length.into());
        self
    }

    /// Margin at the end side, CSS `margin-inline-end`.
    #[must_use]
    fn margin_end(mut self, dir: Direction, length: impl Into<Length>) -> Self {
        let edges = &mut self.style().margin;
        let side = if dir.is_rtl() {
            &mut edges.left
        } else {
            &mut edges.right
        };
        *side = Some(length.into());
        self
    }

    /// Offset from the start side, CSS `inset-inline-start`.
    #[must_use]
    fn inset_start(mut self, dir: Direction, length: impl Into<Length>) -> Self {
        let edges = &mut self.style().inset;
        let side = if dir.is_rtl() {
            &mut edges.right
        } else {
            &mut edges.left
        };
        *side = Some(length.into());
        self
    }

    /// Offset from the end side, CSS `inset-inline-end`.
    #[must_use]
    fn inset_end(mut self, dir: Direction, length: impl Into<Length>) -> Self {
        let edges = &mut self.style().inset;
        let side = if dir.is_rtl() {
            &mut edges.left
        } else {
            &mut edges.right
        };
        *side = Some(length.into());
        self
    }

    /// Border width at the start side, CSS `border-inline-start-width`.
    #[must_use]
    fn border_start(mut self, dir: Direction, width: impl Into<AbsoluteLength>) -> Self {
        let edges = &mut self.style().border_widths;
        let side = if dir.is_rtl() {
            &mut edges.right
        } else {
            &mut edges.left
        };
        *side = Some(width.into());
        self
    }

    /// Border width at the end side, CSS `border-inline-end-width`.
    #[must_use]
    fn border_end(mut self, dir: Direction, width: impl Into<AbsoluteLength>) -> Self {
        let edges = &mut self.style().border_widths;
        let side = if dir.is_rtl() {
            &mut edges.left
        } else {
            &mut edges.right
        };
        *side = Some(width.into());
        self
    }

    /// Radius of both start corners, CSS `border-start-start-radius` and
    /// `border-end-start-radius`.
    #[must_use]
    fn rounded_start(mut self, dir: Direction, radius: impl Into<AbsoluteLength>) -> Self {
        let radius = radius.into();
        let corners = &mut self.style().corner_radii;
        if dir.is_rtl() {
            corners.top_right = Some(radius);
            corners.bottom_right = Some(radius);
        } else {
            corners.top_left = Some(radius);
            corners.bottom_left = Some(radius);
        }
        self
    }

    /// Radius of both end corners.
    #[must_use]
    fn rounded_end(mut self, dir: Direction, radius: impl Into<AbsoluteLength>) -> Self {
        let radius = radius.into();
        let corners = &mut self.style().corner_radii;
        if dir.is_rtl() {
            corners.top_left = Some(radius);
            corners.bottom_left = Some(radius);
        } else {
            corners.top_right = Some(radius);
            corners.bottom_right = Some(radius);
        }
        self
    }

    /// Text aligned to the start, CSS `text-align: start`.
    #[must_use]
    fn text_start(self, dir: Direction) -> Self {
        self.text_align(if dir.is_rtl() {
            TextAlign::Right
        } else {
            TextAlign::Left
        })
    }

    /// Text aligned to the end, CSS `text-align: end`.
    #[must_use]
    fn text_end(self, dir: Direction) -> Self {
        self.text_align(if dir.is_rtl() {
            TextAlign::Left
        } else {
            TextAlign::Right
        })
    }

    /// A row that runs in the reading direction, as CSS `flex-direction: row`
    /// does: start-aligned items sit at the right in RTL.
    #[must_use]
    fn flex_row_logical(mut self, dir: Direction) -> Self {
        self.style().flex_direction = Some(if dir.is_rtl() {
            FlexDirection::RowReverse
        } else {
            FlexDirection::Row
        });
        self.flex()
    }

    /// Packs a row's items at its start, CSS `justify-content: flex-start`: the right edge
    /// of a row that [`Self::flex_row_logical`] reverses right to left. GPUI's
    /// `justify_start` is the physical left, whatever the row's order.
    #[must_use]
    fn justify_row_start(mut self) -> Self {
        self.style().justify_content = Some(JustifyContent::FlexStart);
        self
    }

    /// Packs a row's items at its end, CSS `justify-content: flex-end`: the left edge of a
    /// row that [`Self::flex_row_logical`] reverses right to left. GPUI's `justify_end` is
    /// the physical right, whatever the row's order.
    #[must_use]
    fn justify_row_end(mut self) -> Self {
        self.style().justify_content = Some(JustifyContent::FlexEnd);
        self
    }

    /// The element's inline direction, CSS `direction`: right to left, a block's or a
    /// column's children start on the right (GPUI fork patch R27) and a scroller's bar runs
    /// on the left (R25), inherited by everything inside. Left to right it sets nothing, so
    /// an element keeps the direction it inherits.
    #[must_use]
    fn with_direction(self, dir: Direction) -> Self {
        if dir.is_rtl() {
            self.text_direction(TextDirection::Rtl)
        } else {
            self
        }
    }

    /// Aligns the element to the start of its parent column's inline axis, CSS
    /// `align-self: start`, whatever direction the parent lays out in: right to left an
    /// auto margin on its left puts it at the right edge.
    #[must_use]
    fn self_start_logical(mut self, dir: Direction) -> Self {
        if dir.is_rtl() {
            self.style().margin.left = Some(Length::Auto);
            self
        } else {
            self.self_start()
        }
    }

    /// Mirrors horizontally in RTL, for directional icons (arrows, chevrons),
    /// as upstream's `:is([dir="rtl"] *) { transform: scaleX(-1) }`.
    #[must_use]
    fn mirror_in_rtl(self, dir: Direction) -> Self {
        if dir.is_rtl() {
            self.scale_xy(-1., 1.)
        } else {
            self
        }
    }
}

impl<T: Styled> LogicalStyled for T {}
