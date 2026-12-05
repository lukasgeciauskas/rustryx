//! What upstream Astryx reads from the browser's `Intl`, with one API on every target.
//! Natively the answers come from jiff and ICU4X's CLDR data; in a browser from the page's
//! own `Intl`, so a web build links none of that data and gives the answers upstream gives
//! in the same browser.
//!
//! - [`Zone`]: time zones. The system's zone, a zone by its IANA name, the UTC offset at an
//!   instant, and a wall-clock time read back to an instant as `Date` reads it.
//! - Dates in 16 calendars ([`format_date_to_parts`], [`format_date_range`],
//!   [`weekday_names`]): `Intl.DateTimeFormat`'s `formatToParts` and `formatRange` for the
//!   fields a [`DateStyle`] names.
//! - Times of day ([`format_time_to_parts`], [`format_hour`]), instants in a zone
//!   ([`format_instant`]) and zone names ([`format_zone_name`]).
//! - Relative times ([`format_relative_time`], `Intl.RelativeTimeFormat`) and display
//!   names ([`calendar_display_name`], [`week_field_name`], `Intl.DisplayNames`).
//! - Numbers, percentages, compact numbers and durations ([`NumberFormat`],
//!   `Intl.NumberFormat`), plural categories ([`PluralRules`]) and lists
//!   ([`ListFormat`], `Intl.ListFormat`).
//!
//! The two halves can differ where the data does: a browser's ICU has its own CLDR
//! version, and V8's `format` and `formatToParts` write a plain space where CLDR puts a
//! narrow no-break space before a day period ("2:51 PM"), which ICU4X keeps
//! ("2:51\u{202f}PM"); `formatRange` keeps it in both.

#![deny(missing_docs)]

mod format;
pub mod normalize;
mod number;
mod zone;

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod web;

pub use format::{
    DatePart, DateStyle, HourCycle, InstantStyle, IsoDate, PartKind, RelativeUnit, Width,
    ZoneNameStyle, calendar_display_name, format_date_range, format_date_to_parts, format_hour,
    format_instant, format_relative_time, format_time_to_parts, format_zone_name, week_field_name,
    weekday_names,
};
pub use number::{
    DurationUnit, FractionDigits, ListFormat, ListStyle, ListType, NumberFormat, NumberOptions,
    NumberStyle, PluralCategory, PluralRules, UnitDisplay,
};
pub use zone::Zone;

#[cfg(test)]
mod tests;
