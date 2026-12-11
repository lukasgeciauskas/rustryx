//! Headless behavior primitives for Rustryx on GPUI.
//!
//! These modules own behavior only: context propagation, focus, keyboard,
//! layers and editing. Visual decisions belong to `rustryx-components` and
//! the theme.

#![deny(missing_docs)]

pub mod anchor;
pub mod anchored;
pub mod announce;
pub mod context;
pub mod diagnostics;
pub mod editing;
pub mod focus;
/// Frame times by phase, from GPUI's profiler (the `profiler` feature; native).
#[cfg(all(feature = "profiler", not(target_family = "wasm")))]
pub mod frame_times;
pub mod gestures;
pub mod hotkeys;
pub mod keyboard;
pub mod layer;
pub mod link;
pub mod list_focus;
#[doc(hidden)]
pub mod list_window;
pub mod live;
pub mod media;
pub mod modality;
pub mod motion;
pub mod net;
pub mod notify;
pub mod painted_text;
pub mod platform;
pub mod props;
pub mod route;
pub mod save_file;
pub mod scroll_area;
pub mod selection;
pub mod single_instance;
pub mod size;
pub mod spell;
pub mod storage;
pub mod system;
pub mod tree_focus;
pub mod typeahead;
pub mod value_text;
pub mod web_push;
pub mod web_start;

pub use anchored::{LayerAlign, LayerOptions, LayerPosition, Placement, position_layer};
pub use announce::{
    AnnounceRenderedText, LiveContainer, Politeness, announce, announce_replacing, announcer,
    in_live_container, page_loaded, provide_live_container,
};
pub use context::{
    LayerScoped, Provider, provide, provide_in_layer, use_context, use_layer_context, with_context,
};
pub use diagnostics::dev_warn_once;
pub use focus::{
    FocusNext, FocusPrevious, OutOfTabOrder, RovingScope, control_focus, request_focus,
    take_focus_request,
};
pub use hotkeys::{Hotkey, hotkeys};
pub use layer::{
    AnchoredLayer, EscapeBehavior, Layer, LayerDismissal, LayerDismissalHandle, OpenLayer,
    PositionFn, anchored_layer, has_open_layer, layer, layer_depth, layer_dismissal,
    set_layer_text_reset, topmost_layer,
};
pub use link::{LinkHandler, Navigation, link_provider, set_link_handler, use_link_handler};
pub use list_focus::{ListFocus, ListKeys, ListOrientation};
#[doc(hidden)]
pub use list_window::{
    ListAnchor, ListPitch, ListWindowKey, ScrollHost, WindowedList, WindowedListAxis,
};
pub use modality::{
    InteractionModality, coarse_primary_pointer, interaction_modality, is_focus_visible,
    is_focus_within_visible, prefers_reduced_motion, set_reduced_motion,
};
pub use platform::{
    dom_overlays_supported, is_apple_platform, is_context_click, is_primary_click,
    set_dom_overlays_supported,
};
pub use selection::{SelectionArea, selection_area};
pub use size::{ElementSize, resolve_size};
pub use system::{ContrastPreference, SystemColor, SystemColors, forced_colors, prefers_contrast};
pub use typeahead::Typeahead;
pub use value_text::value_text;

#[cfg(test)]
mod tests;
