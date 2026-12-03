//! The CLDR tables from `spec/cldr.json` that ICU4X does not carry:
//!
//! - `crates/rustryx-i18n/src/generated/cldr.rs`: upstream's own weekday header names and
//!   stand-alone month capitals, which the date components read on every target.
//! - `crates/rustryx-intl/src/generated/cldr.rs`: what Node's `Intl` answered at export
//!   time (the calendar and week-field display names of `Intl.DisplayNames`, the date forms
//!   of `formatToParts` and the range forms of `formatRange`), which only the native half
//!   of rustryx-intl reads: a browser build asks the page's `Intl` and compiles none of it.

use std::path::Path;

use super::{HEADER, read_json};
use anyhow::{Context, Result};

/// The two files: rustryx-i18n's tables, then rustryx-intl's.
pub fn render(spec: &Path) -> Result<(String, String)> {
    let data = read_json(&spec.join("cldr.json"))?;
    let source = data["intl"].as_str().unwrap_or("Intl");
    let mut out = format!(
        "{HEADER}// Source: {}.\n\n/// Languages whose stand-alone month names start with a capital.\npub const STANDALONE_MONTH_CAPITALS: &[&str] = &[\n",
        source
    );
    for language in data["standaloneMonthCapitalLanguages"]
        .as_array()
        .context("standaloneMonthCapitalLanguages")?
    {
        out.push_str(&format!(
            "    {:?},\n",
            language.as_str().context("a language")?
        ));
    }
    out.push_str("];\n\n/// Weekday column headers by locale tag, Sunday first, sorted by tag.\npub const WEEKDAY_HEADER_NAMES: &[(&str, [&str; 7])] = &[\n");
    let weekdays = data["weekdayHeaderNames"]
        .as_object()
        .context("weekdayHeaderNames")?;
    let mut tags: Vec<&String> = weekdays.keys().collect();
    tags.sort();
    for tag in tags {
        let names: Vec<String> = weekdays[tag]
            .as_array()
            .context("seven names")?
            .iter()
            .map(|n| format!("{:?}", n.as_str().unwrap_or_default()))
            .collect();
        out.push_str(&format!("    ({tag:?}, [{}]),\n", names.join(", ")));
    }
    out.push_str("];\n");
    let i18n = out;
    let mut out = format!(
        "{HEADER}// Source: {source}.\n\n/// Calendar display names (`Intl.DisplayNames` type `calendar`) by locale tag,\n/// sorted by tag; each list is sorted by calendar identifier.\npub const CALENDAR_NAMES: &[(&str, &[(&str, &str)])] = &[\n"
    );
    let names = data["calendarNames"].as_object().context("calendarNames")?;
    let mut tags: Vec<&String> = names.keys().collect();
    tags.sort();
    for tag in tags {
        out.push_str(&format!("    ({tag:?}, &[\n"));
        let calendars = names[tag].as_object().context("calendars")?;
        let mut ids: Vec<&String> = calendars.keys().collect();
        ids.sort();
        for id in ids {
            out.push_str(&format!(
                "        ({id:?}, {:?}),\n",
                calendars[id].as_str().unwrap_or_default()
            ));
        }
        out.push_str("    ]),\n");
    }
    out.push_str("];\n\n/// The name of the week-of-year field (`Intl.DisplayNames` type\n/// `dateTimeField`) by locale tag, sorted by tag.\npub const WEEK_OF_YEAR: &[(&str, &str)] = &[\n");
    let weeks = data["weekOfYear"].as_object().context("weekOfYear")?;
    let mut tags: Vec<&String> = weeks.keys().collect();
    tags.sort();
    for tag in tags {
        out.push_str(&format!(
            "    ({tag:?}, {:?}),\n",
            weeks[tag].as_str().unwrap_or("week")
        ));
    }
    out.push_str("];\n\n/// Gregorian date range forms for {year, month: short, day} by locale tag, sorted\n/// by tag (`Intl.DateTimeFormat.formatRangeToParts`): one date alone, then the forms\n/// whose greatest difference is the day, the month and the year. A part is a field\n/// kind, the range end it comes from (0 shared, 1 start, 2 end) and its sample text in\n/// Latin digits, or a literal (`\"literal\"`, `\"\"` and its text).\npub const DATE_RANGE_MEDIUM: &[(&str, [&[(&str, &str, &str)]; 4])] = &[\n");
    let ranges = data["dateRanges"].as_object().context("dateRanges")?;
    let mut tags: Vec<&String> = ranges.keys().collect();
    tags.sort();
    for tag in tags {
        let medium = &ranges[tag]["medium"];
        let mut forms = Vec::new();
        for key in ["single", "d", "M", "y"] {
            let parts: Vec<String> = medium[key]
                .as_array()
                .with_context(|| format!("dateRanges.{tag}.medium.{key}"))?
                .iter()
                .map(|part| {
                    let kind = part[0].as_str().unwrap_or_default();
                    let source = match part[1].as_str().unwrap_or_default() {
                        "" => "",
                        "startRange" => "1",
                        "endRange" => "2",
                        _ => "0",
                    };
                    let text = part[2].as_str().unwrap_or_default();
                    format!("({kind:?}, {source:?}, {text:?})")
                })
                .collect();
            forms.push(format!("&[{}]", parts.join(", ")));
        }
        out.push_str(&format!("    ({tag:?}, [{}]),\n", forms.join(", ")));
    }
    out.push_str("];\n\n/// Gregorian single-date forms by locale tag, sorted by tag\n/// (`Intl.DateTimeFormat.formatToParts` for Saturday 9 March 2024, in Latin digits), for\n/// each option bag the port writes dates with, keyed as `DateStyle` names it: `y` the\n/// year, `m` and a width the month, `d` the day, `w` and a width the weekday, `e` and a\n/// width the era (widths `n` numeric, `r` narrow, `s` short, `l` long). A part is a\n/// field kind or `\"literal\"` and its text.\npub const DATE_FORMS: &[(&str, &[(&str, &[(&str, &str)])])] = &[\n");
    let forms = data["dateForms"].as_object().context("dateForms")?;
    let mut tags: Vec<&String> = forms.keys().collect();
    tags.sort();
    for tag in tags {
        let by_key = forms[tag].as_object().context("dateForms locale")?;
        let mut keys: Vec<&String> = by_key.keys().collect();
        keys.sort();
        out.push_str(&format!("    ({tag:?}, &[\n"));
        for key in keys {
            let parts: Vec<String> = by_key[key]
                .as_array()
                .with_context(|| format!("dateForms.{tag}.{key}"))?
                .iter()
                .map(|part| {
                    let kind = part[0].as_str().unwrap_or_default();
                    let text = part[1].as_str().unwrap_or_default();
                    format!("({kind:?}, {text:?})")
                })
                .collect();
            out.push_str(&format!("        ({key:?}, &[{}]),\n", parts.join(", ")));
        }
        out.push_str("    ]),\n");
    }
    out.push_str("];\n");
    Ok((i18n, out))
}
