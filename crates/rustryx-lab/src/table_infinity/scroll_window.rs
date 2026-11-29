//! Logical scroll positions on one fixed-pitch axis (upstream `TableInfinity/scrollWindow.ts`):
//! a position is an item and the distance into it, so input deltas keep their fractions at
//! any index, however far a billion rows reach past what layout can place. The mounted
//! range comes from the shared planner (`rustryx_primitives::list_window`), planned in
//! viewport-local coordinates.

use rustryx_primitives::list_window::{ListWindowOptions, calculate_list_window};

/// One axis's geometry (upstream `ScrollGeometry`): the items, their pitch and the
/// viewport's extent along the axis. A column axis reads its width as the pitch and the
/// viewport's width as its extent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollGeometry {
    /// The items along the axis.
    pub item_count: usize,
    /// Each item's extent (upstream `itemHeight`).
    pub item_height: f64,
    /// The viewport's extent (upstream `viewportHeight`).
    pub viewport_height: f64,
}

/// A logical position (upstream `ScrollPosition`): the item at the viewport's start and
/// how far into it the viewport begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollPosition {
    /// The item at the viewport's start.
    pub index: usize,
    /// The distance into that item, in pixels.
    pub offset: f64,
}

/// The items one axis mounts, `start..end` (upstream `readScrollWindow`'s result).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollRange {
    /// The first mounted item.
    pub start: usize,
    /// One past the last mounted item.
    pub end: usize,
}

/// The start of an axis (upstream `INITIAL_POSITION`).
pub const INITIAL_POSITION: ScrollPosition = ScrollPosition {
    index: 0,
    offset: 0.,
};

/// The last position (upstream `endPosition`): the last item ends at the viewport's end.
/// An axis that fits its viewport ends where it starts.
pub fn end_position(geometry: &ScrollGeometry) -> ScrollPosition {
    let ScrollGeometry {
        item_count,
        item_height,
        viewport_height,
    } = *geometry;
    let full_rows = (viewport_height / item_height).floor() as usize;
    let remainder = viewport_height % item_height;
    if item_count as f64 <= viewport_height / item_height {
        return INITIAL_POSITION;
    }
    if remainder == 0. {
        ScrollPosition {
            index: item_count - full_rows,
            offset: 0.,
        }
    } else {
        ScrollPosition {
            index: item_count - full_rows - 1,
            offset: item_height - remainder,
        }
    }
}

/// A position moved by `delta` pixels (upstream `movePosition`), clamped only at the
/// axis's ends. A non-finite or zero delta keeps the position.
pub fn move_position(
    geometry: &ScrollGeometry,
    position: ScrollPosition,
    delta: f64,
) -> ScrollPosition {
    if !delta.is_finite() || delta == 0. {
        return position;
    }
    let height = geometry.item_height;
    let offset = position.offset + delta;
    let rows = (offset / height).floor();
    let end = end_position(geometry);
    if rows > end.index as f64 - position.index as f64 {
        return end;
    }
    if rows < -(position.index as f64) {
        return INITIAL_POSITION;
    }
    let index = (position.index as f64 + rows) as usize;
    let remainder = (offset - rows * height).max(0.);
    if index == end.index && remainder > end.offset {
        end
    } else {
        ScrollPosition {
            index,
            offset: remainder,
        }
    }
}

/// The position that aligns item `index` with the viewport's start (upstream
/// `jumpToItem`), clamped at the axis's ends.
pub fn jump_to_item(geometry: &ScrollGeometry, index: i64) -> ScrollPosition {
    let end = end_position(geometry);
    if index > end.index as i64 {
        end
    } else {
        ScrollPosition {
            index: index.max(0) as usize,
            offset: 0.,
        }
    }
}

/// The position in items, fraction included (upstream `logicalPosition`): a scrollbar's
/// value.
pub fn logical_position(geometry: &ScrollGeometry, position: ScrollPosition) -> f64 {
    position.index as f64 + position.offset / geometry.item_height
}

/// How far along the axis a position is, from 0 at the start to 1 at the end (upstream
/// `scrollFraction`); 0 on an axis that fits.
pub fn scroll_fraction(geometry: &ScrollGeometry, position: ScrollPosition) -> f64 {
    let last = logical_position(geometry, end_position(geometry));
    if last == 0. {
        0.
    } else {
        logical_position(geometry, position) / last
    }
}

/// The position a fraction of the axis reaches (upstream `positionAtFraction`): a
/// scrollbar's track press or drag.
pub fn position_at_fraction(geometry: &ScrollGeometry, fraction: f64) -> ScrollPosition {
    if fraction <= 0. {
        return INITIAL_POSITION;
    }
    let end = end_position(geometry);
    if fraction >= 1. {
        return end;
    }
    let target = fraction * (end.index as f64 + end.offset / geometry.item_height);
    let index = target.floor();
    ScrollPosition {
        index: index as usize,
        offset: (target - index) * geometry.item_height,
    }
}

/// The items to mount around a position (upstream `readScrollWindow`): the viewport's
/// items and the planner's overscan.
pub fn read_scroll_window(geometry: &ScrollGeometry, position: ScrollPosition) -> ScrollRange {
    let ScrollGeometry {
        item_count,
        item_height,
        viewport_height,
    } = *geometry;
    // Plan in viewport-local coordinates so large indices cannot round away input deltas.
    let origin = position.index.saturating_sub(4);
    let plan = calculate_list_window(&ListWindowOptions {
        row_count: item_count
            .saturating_sub(origin)
            .min((viewport_height / item_height).ceil() as usize + 10),
        row_height: item_height,
        viewport_height,
        scroll_top: (position.index - origin) as f64 * item_height + position.offset,
        start_offset: 0.,
        is_measured: true,
        ..ListWindowOptions::default()
    });
    ScrollRange {
        start: origin + plan.as_ref().map_or(0, |plan| plan.start),
        end: origin + plan.as_ref().map_or(0, |plan| plan.end),
    }
}

/// Whether a mounted range still holds every item the viewport shows at a position
/// (upstream `coversViewport`): the range stays until a visible item would leave it.
pub fn covers_viewport(
    geometry: &ScrollGeometry,
    position: ScrollPosition,
    range: ScrollRange,
) -> bool {
    let ScrollGeometry {
        item_count,
        item_height,
        viewport_height,
    } = *geometry;
    let end = item_count
        .min(position.index + ((position.offset + viewport_height) / item_height).ceil() as usize);
    position.index >= range.start && end <= range.end
}
