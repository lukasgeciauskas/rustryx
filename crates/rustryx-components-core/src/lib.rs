//! Rustryx components for GPUI: the core, every component but the Table, Power Search,
//! Chat and Markdown (`rustryx-table` and `rustryx-chat`, above this crate). Apps name
//! none of these crates: `rustryx-components` (`rustryx::components`) puts them together
//! under one path and holds the registry of every component's doc. See `rustryx docs
//! porting` for how each one is ported, and `rustryx parity` for what is done.

#![deny(missing_docs)]

pub mod animated_layout;
pub mod animator;
pub mod app_shell;
pub mod breadcrumbs;
pub mod button;
pub mod calendar;
pub mod carousel;
pub mod choice;
pub mod code_block;
pub mod collapsible;
pub mod color_picker;
pub mod complex_selector;
pub mod container_reveal;
pub mod containers;
pub mod content;
pub mod date_input;
pub mod date_range_input;
pub mod date_time_input;
pub mod doc;
pub mod dom_host;
pub mod drag_to_snap_points;
pub mod feedback;
pub mod field;
pub mod focus;
pub mod gestures;
pub mod hold_button;
pub mod icon;
pub mod indicator;
pub mod input;
pub mod item;
pub mod keyboard_hint;
pub mod layout;
pub mod link;
pub mod list;
pub mod media;
pub mod metadata;
pub mod mobile_nav;
pub mod motion;
pub mod multi_selector;
pub mod nav;
pub mod outline;
pub mod overflow;
pub mod overlay;
pub mod pagination;
pub mod people;
mod press;
pub mod reorderable;
pub mod resizable;
pub mod scrollable_area;
pub mod search;
pub mod segmented;
pub mod selectable;
pub mod selector;
pub mod side_nav;
pub mod slider;
pub mod status;
pub mod stepper;
pub mod swipe;
pub mod syntax_theme;
pub mod tabs;
pub mod text;
pub mod theming;
pub mod time;
pub mod time_input;
pub mod token;
pub mod tokenizer;
pub mod toolbar;
pub mod top_nav;
pub mod tree_list;
pub mod typeahead;
pub(crate) mod wheel;

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod a11y_support;
#[cfg(test)]
mod m15_tests;

pub use doc::{ComponentDoc, PropMapping, RustApi};

/// GPUI's inline direction for `dir` (fork patch R25), which places a scroller's
/// vertical scrollbar on its left right to left, as browsers do. Public for the crates
/// above the core (the Table's); not part of the API.
#[doc(hidden)]
pub fn gpui_direction(dir: rustryx_i18n::Direction) -> gpui::TextDirection {
    if dir.is_rtl() {
        gpui::TextDirection::Rtl
    } else {
        gpui::TextDirection::Ltr
    }
}
