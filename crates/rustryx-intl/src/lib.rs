//! What upstream Astryx reads from the browser's `Intl`, with one API on every target.
//! Natively the answers come from jiff (and, as more moves here, ICU4X); in a browser from
//! the page's own `Intl`, so a web build links none of that data and gives the answers
//! upstream gives in the same browser.
//!
//! - [`Zone`]: time zones. The system's zone, a zone by its IANA name, the UTC offset at an
//!   instant, and a wall-clock time read back to an instant as `Date` reads it.

#![deny(missing_docs)]

mod zone;

pub use zone::Zone;

#[cfg(test)]
mod tests;
