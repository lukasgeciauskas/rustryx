//! The Table and Power Search components for GPUI, above the core components
//! (`rustryx-components-core`). Apps reach them as `rustryx::components::table` and
//! `rustryx::components::power_search` (`rustryx-components`), where their docs are
//! registered.

#![deny(missing_docs)]

pub mod power_search;
pub mod table;

#[cfg(test)]
mod m15_tests;
