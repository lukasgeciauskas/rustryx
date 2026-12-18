//! Rustryx components for GPUI. See `rustryx docs porting` for how each one
//! is ported, and `rustryx parity` for what is done.
//!
//! Every component is at `rustryx_components::<module>` (`rustryx::components::<module>`),
//! whichever crate builds it: `rustryx-components-core` the bulk, `rustryx-table` the
//! Table and Power Search, `rustryx-chat` Chat and Markdown. They are separate crates
//! so that an edit rebuilds only its own crate and the ones above it; this one puts them
//! back together and holds the registry of every component's doc ([`doc::REGISTRY`]).

#![deny(missing_docs)]

pub use rustryx_components_core::*;

pub use rustryx_chat::{chat, markdown};
pub use rustryx_table::{power_search, table};

pub mod doc;

pub use doc::{ComponentDoc, PropMapping, RustApi};
