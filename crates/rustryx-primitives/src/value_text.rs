//! A value that changes in place: text sized by its box, not by its string.
//!
//! Text is a measured node of the layout tree, so a new string lays out again everything
//! around it, up to the window: a table whose forty rows each show a changed number lays
//! out forty grids. [`value_text`] is for those numbers. Its box is as wide as its parent
//! allows and one line high whatever it says, so a new value changes what is painted and
//! nothing else (GPUI fork patch R53, `StyledText::in_box`).
//!
//! What it asks of the place it is put in:
//!
//! - **A parent with a width of its own**: a table cell (a column is a share or a fixed
//!   width), a stretched or fixed box. In a parent that takes its width from its content
//!   the box has no width, since the text gives it none.
//! - **Alignment by the text's alignment** (`text_right`, `text_end`, a table column's
//!   `align`), which places the line in its box; aligning the box itself moves nothing,
//!   since it fills its parent.
//! - **One line that fits**: it does not wrap and is not truncated. What is longer than the
//!   box runs past it, or is clipped by a parent that hides its overflow.
//!
//! Headless tools see the box as the text's bounds, not the glyphs' extent.

use gpui::{SharedString, StyledText};

/// `text` as a value that changes in place: see the module's notes for where it fits.
///
/// ```ignore
/// TableColumn::new("equity")
///     .align(TableColumnAlign::End)
///     .fixed_height()
///     .render_cell(|account: &Account, _, _| value_text(money(account.equity)).into_any_element())
/// ```
pub fn value_text(text: impl Into<SharedString>) -> StyledText {
    StyledText::new(text).in_box()
}
