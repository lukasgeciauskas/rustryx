//! Timestamp. Upstream: `Timestamp/`.

use std::time::Duration;

// `web_time`, not `std::time`: the standard clock panics in the browser (wasm32).
use web_time::{SystemTime, UNIX_EPOCH};

use gpui::{
    App, ElementId, IntoElement, RenderOnce, Role, SharedString, StyleRefinement, Styled, Window,
    div, prelude::*,
};
use rustryx_i18n::datetime::parse_iso;
use rustryx_i18n::{InstantFormat, TimeZoneChoice, current as i18n};

use crate::text::{Text, TextColor, TextSize, TextType, TextWeight};

/// Upstream `value`: unix seconds or an ISO 8601 string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimestampValue {
    /// Seconds since the Unix epoch.
    Unix(i64),
    /// An ISO 8601 string: a date, or a date and time.
    Iso(SharedString),
}

impl TimestampValue {
    fn unix_seconds(&self) -> Option<i64> {
        match self {
            // Upstream reads a number of 1e12 or more as milliseconds.
            TimestampValue::Unix(n) if *n >= 1_000_000_000_000 => Some(n.div_euclid(1000)),
            TimestampValue::Unix(seconds) => Some(*seconds),
            TimestampValue::Iso(text) => parse_iso(text).or_else(|| {
                parse_js_date(text, &|at| {
                    rustryx_i18n::datetime::instant_in_zone(at, &TimeZoneChoice::Local)
                })
                .map(|ms| ms.div_euclid(1000))
            }),
        }
    }
}

/// Converts a wall-clock time in the local zone to unix seconds.
pub(crate) type LocalInstant<'a> = &'a dyn Fn(rustryx_i18n::date::PlainDateTime) -> i64;

/// Days from 1970-01-01 to a proleptic Gregorian date; a day past the month's end
/// carries into the next month, as `Date`'s `MakeDay` does.
fn epoch_days(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + i64::from(day) - 1
}

/// The milliseconds `new Date(text).getTime()` gives in V8, or `None` for an invalid
/// date: the ECMAScript date-time string format first (a date alone is UTC, a date
/// and time without an offset local), then the common forms V8's lenient parser
/// reads (slashed and month-name dates, a space before the time, AM and PM, `GMT`,
/// `UTC` and numeric offsets), local unless a zone is given. `local` converts a local
/// wall-clock time to unix seconds.
pub(crate) fn parse_js_date(text: &str, local: LocalInstant<'_>) -> Option<i64> {
    iso_js_date(text, local).or_else(|| legacy_js_date(text, local))
}

/// Digits at the start of `s`, exactly `n` of them.
fn fixed_digits(s: &str, n: usize) -> Option<(u32, &str)> {
    let digits = s.get(..n)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, &s[n..]))
}

/// A numeric offset (`+05:30`, `-0530`, `+05` where `colon` allows), in minutes.
fn js_offset(s: &str, short_ok: bool) -> Option<(i64, &str)> {
    let sign = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let (h, rest) = fixed_digits(&s[1..], 2)?;
    let rest = rest.strip_prefix(':').unwrap_or(rest);
    let (m, rest) = match fixed_digits(rest, 2) {
        Some(found) => found,
        None if short_ok => (0, rest),
        None => return None,
    };
    if h > 23 || m > 59 {
        return None;
    }
    Some((sign * (i64::from(h) * 60 + i64::from(m)), rest))
}

/// The ECMAScript date-time string format (ECMA-262 21.4.1.32).
fn iso_js_date(text: &str, local: LocalInstant<'_>) -> Option<i64> {
    let (year, rest) = match text.as_bytes().first()? {
        sign @ (b'+' | b'-') => {
            let (y, rest) = fixed_digits(&text[1..], 6)?;
            if *sign == b'-' && y == 0 {
                return None;
            }
            (
                if *sign == b'-' {
                    -i64::from(y)
                } else {
                    i64::from(y)
                },
                rest,
            )
        }
        _ => {
            let (y, rest) = fixed_digits(text, 4)?;
            (i64::from(y), rest)
        }
    };
    let (month, rest) = match rest.strip_prefix('-') {
        Some(r) => fixed_digits(r, 2)?,
        None => (1, rest),
    };
    let (day, rest) = match rest.strip_prefix('-') {
        Some(r) if !rest.is_empty() => fixed_digits(r, 2)?,
        _ => (1, rest),
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = epoch_days(year, month, day);
    if rest.is_empty() {
        return Some(days * 86_400_000);
    }
    let rest = rest.strip_prefix(['T', 't'])?;
    let (hour, rest) = fixed_digits(rest, 2)?;
    let (minute, rest) = fixed_digits(rest.strip_prefix(':')?, 2)?;
    let (second, rest) = match rest.strip_prefix(':') {
        Some(r) => fixed_digits(r, 2)?,
        None => (0, rest),
    };
    let (millis, rest) = match rest.strip_prefix('.') {
        Some(r) => {
            let digits = r.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                return None;
            }
            let ms: String = r[..digits].chars().chain("00".chars()).take(3).collect();
            (ms.parse::<i64>().ok()?, &r[digits..])
        }
        None => (0, rest),
    };
    if hour > 24
        || minute > 59
        || second > 59
        || (hour == 24 && (minute, second, millis) != (0, 0, 0))
    {
        return None;
    }
    let of_day =
        (i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second)) * 1000 + millis;
    let offset = match rest {
        "" => None,
        "Z" | "z" => Some(0),
        r => {
            let (offset, tail) = js_offset(r, false)?;
            if !tail.is_empty() {
                return None;
            }
            Some(offset)
        }
    };
    match offset {
        Some(minutes) => Some(days * 86_400_000 + of_day - minutes * 60_000),
        None => {
            let civil = civil_at(days, of_day)?;
            Some(local(civil) * 1000 + of_day.rem_euclid(1000))
        }
    }
}

/// The wall-clock time `of_day` milliseconds after the start of epoch day `days`.
fn civil_at(days: i64, of_day: i64) -> Option<rustryx_i18n::date::PlainDateTime> {
    let total = days * 86_400 + of_day.div_euclid(1000);
    let (day, secs) = (total.div_euclid(86_400), total.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = (yoe + era * 400 + i64::from(m <= 2)) as i32;
    Some(rustryx_i18n::date::PlainDateTime::new(
        rustryx_i18n::date::PlainDate::new(y, m, d)?,
        rustryx_i18n::date::PlainTime::new(
            (secs / 3600) as u8,
            (secs / 60 % 60) as u8,
            (secs % 60) as u8,
        )?,
    ))
}

/// The forms V8's lenient parser reads beyond the ECMAScript format: a time of day
/// (`h:mm`, `h:mm:ss`, a fraction, AM or PM), a zone (`Z`, `UTC`, `GMT`, an offset
/// after `GMT` or the time) and a date as [`parse_date_input`] reads it in English
/// (`2026-4-21`, `2026/04/21`, `04/21/2026`, `April 21, 2026`, weekday names);
/// parenthesized comments are skipped.
///
/// [`parse_date_input`]: rustryx_i18n::date::parse_date_input
fn legacy_js_date(text: &str, local: LocalInstant<'_>) -> Option<i64> {
    // Drop parenthesized comments ("(CEST)").
    let mut clean = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => clean.push(c),
            _ => {}
        }
    }
    let mut date_words: Vec<String> = Vec::new();
    let mut time: Option<(i64, i64, i64, i64)> = None;
    let mut offset: Option<i64> = None;
    let mut meridiem: Option<bool> = None;
    let words: Vec<&str> = clean.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i].trim_end_matches(',');
        let lower = w.to_ascii_lowercase();
        // A time of day.
        if time.is_none() && w.contains(':') && w.as_bytes()[0].is_ascii_digit() {
            let (clock, zone) = match w.find(['+', '-', 'Z', 'z']) {
                Some(at) => (&w[..at], Some(&w[at..])),
                None => (w, None),
            };
            let mut parts = clock.split(':');
            let h: i64 = parts.next()?.parse().ok()?;
            let m: i64 = parts.next()?.parse().ok()?;
            let (s, ms) = match parts.next() {
                Some(sec) => match sec.split_once('.') {
                    Some((s, f)) => {
                        let ms: String = f.chars().chain("00".chars()).take(3).collect();
                        (s.parse().ok()?, ms.parse().ok()?)
                    }
                    None => (sec.parse().ok()?, 0),
                },
                None => (0, 0),
            };
            if parts.next().is_some() || h > 24 || m > 59 || s > 59 {
                return None;
            }
            time = Some((h, m, s, ms));
            if let Some(zone) = zone {
                offset = Some(match zone {
                    "Z" | "z" => 0,
                    z => js_offset(z, true).filter(|(_, tail)| tail.is_empty())?.0,
                });
            }
        } else if matches!(lower.as_str(), "am" | "pm") {
            meridiem = Some(lower == "pm");
        } else if matches!(lower.as_str(), "z" | "utc" | "gmt" | "ut") {
            offset = Some(0);
        } else if let Some(zone) = lower
            .strip_prefix("gmt")
            .or_else(|| lower.strip_prefix("utc"))
            .filter(|z| z.starts_with(['+', '-']))
        {
            offset = Some(js_offset(zone, true).filter(|(_, tail)| tail.is_empty())?.0);
        } else if time.is_some() && w.starts_with(['+', '-']) && w.len() > 1 {
            offset = Some(js_offset(w, true).filter(|(_, tail)| tail.is_empty())?.0);
        } else {
            date_words.push(w.to_string());
        }
        i += 1;
    }
    let date_text = date_words.join(" ");
    // V8 takes a day up to 31 in any month and carries the excess into the next.
    let (date, carry) = match rustryx_i18n::date::parse_date_input(&date_text, "en-US") {
        Some(date) => (date, 0),
        None => overflowing_day(&date_text)?,
    };
    let (mut h, m, s, ms) = time.unwrap_or((0, 0, 0, 0));
    if let Some(pm) = meridiem {
        if h > 12 {
            return None;
        }
        h = match (pm, h) {
            (false, 12) => 0,
            (true, 12) => 12,
            (true, h) => h + 12,
            (false, h) => h,
        };
    }
    let days = epoch_days(
        i64::from(date.year),
        u32::from(date.month),
        u32::from(date.day),
    ) + carry;
    let of_day = (h * 3600 + m * 60 + s) * 1000 + ms;
    match offset {
        Some(minutes) => Some(days * 86_400_000 + of_day - minutes * 60_000),
        None => {
            let civil = civil_at(days, of_day)?;
            Some(local(civil) * 1000 + ms)
        }
    }
}

/// A date whose day (29 to 31) is past its month's end, read as the 28th and the days
/// to carry past it.
fn overflowing_day(text: &str) -> Option<(rustryx_i18n::date::PlainDate, i64)> {
    let bytes = text.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        if !bytes[start].is_ascii_digit() {
            start += 1;
            continue;
        }
        let end = start
            + bytes[start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        if let Ok(day @ 29..=31) = text[start..end].parse::<i64>() {
            let candidate = format!("{}28{}", &text[..start], &text[end..]);
            if let Some(date) = rustryx_i18n::date::parse_date_input(&candidate, "en-US")
                .filter(|date| date.day == 28)
            {
                return Some((date, day - 28));
            }
        }
        start = end;
    }
    None
}

impl From<i64> for TimestampValue {
    fn from(seconds: i64) -> Self {
        TimestampValue::Unix(seconds)
    }
}

impl From<&'static str> for TimestampValue {
    fn from(iso: &'static str) -> Self {
        TimestampValue::Iso(iso.into())
    }
}

/// Upstream `format`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimestampFormat {
    /// "2 hours ago", "yesterday", "now".
    Relative,
    /// "2h ago".
    RelativeShort,
    /// Relative when recent, `DateTime` once older than the threshold.
    #[default]
    Auto,
    /// "Mar 21, 2025".
    Date,
    /// "March 21, 2025".
    DateLong,
    /// "Fri, Mar 21, 2025".
    DateWeekday,
    /// "Mar 21, 2025, 9:51 PM".
    DateTime,
    /// "9:51 PM".
    Time,
}

impl TimestampFormat {
    fn as_str(self) -> &'static str {
        match self {
            TimestampFormat::Relative => "relative",
            TimestampFormat::RelativeShort => "relative_short",
            TimestampFormat::Auto => "auto",
            TimestampFormat::Date => "date",
            TimestampFormat::DateLong => "date_long",
            TimestampFormat::DateWeekday => "date_weekday",
            TimestampFormat::DateTime => "date_time",
            TimestampFormat::Time => "time",
        }
    }
}

fn now_seconds() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => 0,
    }
}

/// How long until a relative time's text changes: each second under a
/// minute, then at each minute, hour or day boundary.
pub fn until_relative_change(ago: i64) -> Duration {
    let ago = ago.unsigned_abs();
    let step = if ago < 60 {
        1
    } else if ago < 3600 {
        60
    } else if ago < 86_400 {
        3600
    } else {
        86_400
    };
    Duration::from_secs(step - ago % step)
}

#[derive(Default)]
struct LiveState {
    scheduled: bool,
}

/// A formatted instant, upstream `Timestamp`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Timestamp {
    id: ElementId,
    value: TimestampValue,
    format: TimestampFormat,
    timezone: TimeZoneChoice,
    auto_threshold: i64,
    has_tooltip: bool,
    tooltip_entries: Vec<super::hover::TimestampEntry>,
    timezone_shown: bool,
    live: bool,
    text_type: TextType,
    size: Option<TextSize>,
    color: TextColor,
    weight: Option<TextWeight>,
    style: StyleRefinement,
}

impl Timestamp {
    /// Upstream `value`.
    pub fn new(id: impl Into<ElementId>, value: impl Into<TimestampValue>) -> Self {
        Timestamp {
            id: id.into(),
            value: value.into(),
            format: TimestampFormat::Auto,
            timezone: TimeZoneChoice::Local,
            auto_threshold: 604_800,
            has_tooltip: true,
            tooltip_entries: Vec::new(),
            timezone_shown: false,
            live: false,
            text_type: TextType::Supporting,
            size: None,
            color: TextColor::Secondary,
            weight: None,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `format`.
        format: TimestampFormat,
        /// Upstream `autoThreshold`: seconds before `auto` switches to a date.
        auto_threshold: i64,
        /// Upstream `hasTooltip`: a copyable hover card with the full time,
        /// on a relative time, or on any format with `tooltip_entries`.
        !has_tooltip,
        /// Upstream `isTimezoneShown`: the zone after `date_time` and `time`.
        !timezone_shown,
        /// Upstream `isLive`: relative text keeps itself current.
        !live,
        /// Upstream `type`.
        text_type: TextType,
        /// Upstream `size`.
        ?size: TextSize,
        /// Upstream `color`.
        color: TextColor,
        /// Upstream `weight`.
        ?weight: TextWeight,
    }

    /// Upstream `tooltipEntries`: the hover card's lines, one per zone and
    /// format.
    pub fn tooltip_entries(
        mut self,
        entries: impl IntoIterator<Item = super::hover::TimestampEntry>,
    ) -> Self {
        self.tooltip_entries = entries.into_iter().collect();
        self
    }

    /// Upstream `timezoneID`: an IANA zone, or `"local"`.
    pub fn timezone_id(mut self, id: impl Into<String>) -> Self {
        let id = id.into();
        self.timezone = if id == "local" {
            TimeZoneChoice::Local
        } else {
            TimeZoneChoice::Iana(id)
        };
        self
    }
}

impl Styled for Timestamp {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Timestamp {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let i18n = i18n(cx);
        let Some(seconds) = self.value.unix_seconds() else {
            return div().into_any_element();
        };
        let now = now_seconds();
        let ago = now - seconds;
        let effective = match self.format {
            TimestampFormat::Auto if ago.abs() < self.auto_threshold => TimestampFormat::Relative,
            TimestampFormat::Auto => TimestampFormat::DateTime,
            other => other,
        };
        let absolute =
            |format| i18n.format_instant(seconds, format, &self.timezone, self.timezone_shown);
        let relative = matches!(
            effective,
            TimestampFormat::Relative | TimestampFormat::RelativeShort
        );
        let text: SharedString = match effective {
            TimestampFormat::Relative => i18n.format_relative(ago, false),
            TimestampFormat::RelativeShort => i18n.format_relative(ago, true),
            TimestampFormat::Date => absolute(InstantFormat::Date),
            TimestampFormat::DateLong => absolute(InstantFormat::DateLong),
            TimestampFormat::DateWeekday => absolute(InstantFormat::DateWeekday),
            TimestampFormat::DateTime => absolute(InstantFormat::DateTime),
            TimestampFormat::Time => absolute(InstantFormat::Time),
            TimestampFormat::Auto => unreachable!("resolved above"),
        }
        .into();
        // A relative time's accessible name adds the full date with the
        // zone spelled out, upstream `@astryx.timestamp.relativeLabel`.
        let name: SharedString = if relative {
            let date =
                i18n.format_instant(seconds, InstantFormat::FullLongZone, &self.timezone, true);
            i18n.format(
                "@astryx.timestamp.relativeLabel",
                &[("relative", text.to_string().into()), ("date", date.into())],
            )
        } else {
            text.clone()
        };

        if relative && self.live {
            let state = window.use_keyed_state(self.id.clone(), cx, |_, _| LiveState::default());
            if !state.read(cx).scheduled {
                state.update(cx, |s, _| s.scheduled = true);
                let wait = until_relative_change(ago);
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor().timer(wait).await;
                        cx.update(|window, cx| {
                            state.update(cx, |s, _| s.scheduled = false);
                            window.refresh();
                        })
                        .ok();
                    })
                    .detach();
            }
        }

        let mut text_el = Text::new(text).text_type(self.text_type).color(self.color);
        if let Some(size) = self.size {
            text_el = text_el.size(size);
        }
        if let Some(weight) = self.weight {
            text_el = text_el.weight(weight);
        }
        let theme = rustryx_theme::current(window, cx);
        let mut el = div();
        theme.refine(
            el.style(),
            "timestamp",
            &[("format", effective.as_str())],
            None,
        );
        el.style().refine(&self.style);
        let card = self.has_tooltip && (relative || !self.tooltip_entries.is_empty());
        let mut el = el
            .id(self.id.clone())
            .role(Role::Time)
            .aria_label(name)
            .child(text_el);
        if !card {
            return el.into_any_element();
        }
        // The card's trigger takes focus (upstream `tabIndex={0}`).
        let focus = rustryx_primitives::control_focus(&self.id, window, cx);
        el = el.track_focus(&focus).relative();
        if rustryx_primitives::is_focus_visible(&focus, window) {
            el = el.child(crate::focus::focus_ring(
                theme.tokens(),
                gpui::px(0.),
                window.rem_size(),
            ));
        }
        let (id, entries, zone) = (self.id.clone(), self.tooltip_entries, self.timezone);
        let label = i18n.t("@astryx.timestamp.detailsLabel");
        crate::overlay::HoverCard::new(ElementId::Name(format!("{}-card", self.id).into()))
            .label(label)
            .content_fn(move |window, cx| {
                let i18n = rustryx_i18n::current(cx);
                let lines = super::hover::lines(&i18n, seconds, &entries, &zone);
                super::hover::card_content(&id, lines, window, cx)
            })
            // The time names the open card (upstream `labelledTriggerAttributes` with
            // `ROLELESS_TRIGGER`: `aria-controls` alone).
            .child(crate::overlay::NamesPopup(el))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_relative_times_refresh_at_unit_boundaries() {
        assert_eq!(until_relative_change(5), Duration::from_secs(1));
        assert_eq!(until_relative_change(125), Duration::from_secs(55));
        assert_eq!(until_relative_change(3600 + 30), Duration::from_secs(3570));
    }
}

#[cfg(test)]
mod js_date_tests {
    use super::*;

    /// A local zone at UTC, as the golden file was generated (`TZ=UTC`).
    fn utc(at: rustryx_i18n::date::PlainDateTime) -> i64 {
        epoch_days(
            i64::from(at.date.year),
            u32::from(at.date.month),
            u32::from(at.date.day),
        ) * 86_400
            + i64::from(at.time.seconds_of_day())
    }

    // Timestamp's string `value` reads as `new Date(value)` does: the golden file holds
    // V8's `getTime()` for fixed and generated strings
    // (`node fixtures/gen_js_date.js` with `TZ=UTC`).
    #[test]
    fn string_values_parse_as_javascripts_date_does() {
        let golden: Vec<(String, Option<i64>)> =
            serde_json::from_str(include_str!("fixtures/js_date_golden.json")).expect("golden");
        let mut wrong = Vec::new();
        for (text, expected) in &golden {
            let got = parse_js_date(text, &utc);
            if got != *expected {
                wrong.push(format!("{text:?}: {got:?}, V8 {expected:?}"));
            }
        }
        assert!(
            wrong.is_empty(),
            "{} of {}:\n{}",
            wrong.len(),
            golden.len(),
            wrong.join("\n")
        );
    }

    // The templates' date-only values ("2026-04-21") are UTC midnight.
    #[test]
    fn a_date_only_string_is_utc_midnight() {
        assert_eq!(
            TimestampValue::Iso("2026-04-21".into()).unix_seconds(),
            Some(1_776_729_600)
        );
    }
}

#[cfg(test)]
mod a11y_tests {
    use gpui::accesskit::Role;
    use gpui::{IntoElement, TestAppContext};

    use super::*;
    use crate::a11y_support::a11y_tree;
    use crate::segmented::tests::{host, press};

    #[gpui::test]
    fn the_time_names_its_open_card_in_aria_controls(cx: &mut TestAppContext) {
        let cx = host(cx, || {
            Timestamp::new("ts", 1_700_000_000_i64)
                .format(TimestampFormat::Relative)
                .into_any_element()
        });
        let tree = a11y_tree(cx);
        let (_, time) = tree.only(Role::Time);
        assert!(
            time.controls().is_empty(),
            "a closed card is named by nothing"
        );
        press(cx, "tab");
        let tree = a11y_tree(cx);
        let (_, time) = tree.only(Role::Time);
        assert_eq!(
            tree.describe(time.controls())
                .into_iter()
                .map(|(role, _)| role)
                .collect::<Vec<_>>(),
            [Role::Dialog],
            "upstream's labelledTriggerAttributes on the role-less time"
        );
    }
}
