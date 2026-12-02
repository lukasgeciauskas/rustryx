//! Time zones: jiff's natively, the browser's `Intl.DateTimeFormat` on the web.

use jiff::Timestamp;
use jiff::civil::DateTime;

/// A time zone: the system's, or one from the IANA database.
///
/// Natively it is jiff's (the system's zone, and the IANA database bundled into the binary).
/// In a browser it is a name the page's `Intl` knows, and offsets come from
/// `Intl.DateTimeFormat`: the zone the user's browser is in, with the browser's own rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    inner: imp::Zone,
}

impl Zone {
    /// UTC.
    pub fn utc() -> Self {
        Zone {
            inner: imp::Zone::utc(),
        }
    }

    /// The system's zone (in a browser, the one `Intl.DateTimeFormat().resolvedOptions()`
    /// names); UTC when there is none.
    pub fn system() -> Self {
        Zone {
            inner: imp::Zone::system(),
        }
    }

    /// The IANA zone named `name` (`"America/New_York"`, `"UTC"`), if there is one.
    pub fn get(name: &str) -> Option<Self> {
        imp::Zone::get(name).map(|inner| Zone { inner })
    }

    /// Its IANA name, when it has one.
    pub fn iana_name(&self) -> Option<&str> {
        self.inner.iana_name()
    }

    /// Its offset from UTC at an instant, in seconds east of Greenwich.
    pub fn offset_seconds(&self, at: Timestamp) -> i32 {
        self.inner.offset_seconds(at)
    }

    /// The wall-clock date and time at an instant.
    pub fn to_datetime(&self, at: Timestamp) -> DateTime {
        let offset = jiff::tz::Offset::from_seconds(self.offset_seconds(at))
            .unwrap_or(jiff::tz::Offset::UTC);
        offset.to_datetime(at)
    }

    /// The instant a wall-clock time names, read as `Date` and `Temporal`'s `"compatible"`
    /// read it: a time a transition repeats is its earlier occurrence, and one a transition
    /// skips is read in the offset before it (so it moves forward by the gap). `None` past
    /// the range of instants.
    pub fn to_timestamp(&self, at: DateTime) -> Option<Timestamp> {
        self.inner.to_timestamp(at)
    }
}

impl Default for Zone {
    fn default() -> Self {
        Zone::utc()
    }
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use jiff::Timestamp;
    use jiff::civil::DateTime;
    use jiff::tz::TimeZone;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct Zone(TimeZone);

    impl Zone {
        pub fn utc() -> Self {
            Zone(TimeZone::UTC)
        }

        pub fn system() -> Self {
            Zone(TimeZone::system())
        }

        pub fn get(name: &str) -> Option<Self> {
            TimeZone::get(name).ok().map(Zone)
        }

        pub fn iana_name(&self) -> Option<&str> {
            self.0.iana_name()
        }

        pub fn offset_seconds(&self, at: Timestamp) -> i32 {
            self.0.to_offset(at).seconds()
        }

        pub fn to_timestamp(&self, at: DateTime) -> Option<Timestamp> {
            self.0.to_ambiguous_timestamp(at).compatible().ok()
        }
    }
}

#[cfg(target_family = "wasm")]
mod imp {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    use jiff::Timestamp;
    use jiff::civil::DateTime;
    use js_sys::{Array, Object, Reflect};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = Intl, js_name = DateTimeFormat)]
        #[derive(Clone)]
        type Formatter;

        #[wasm_bindgen(catch, constructor, js_namespace = Intl, js_class = "DateTimeFormat")]
        fn new(locales: &JsValue, options: &Object) -> Result<Formatter, JsValue>;

        #[wasm_bindgen(method)]
        fn format(this: &Formatter, date: &js_sys::Date) -> String;

        #[wasm_bindgen(method, js_name = resolvedOptions)]
        fn resolved_options(this: &Formatter) -> Object;
    }

    /// A zone's formatter: en-US, a 24-hour clock and the era, so every field is a number
    /// in a fixed order (upstream's `getTimeZoneParts` asks for the same).
    fn formatter(zone: &str) -> Option<Formatter> {
        thread_local! {
            static FORMATTERS: RefCell<HashMap<String, Option<Formatter>>> =
                RefCell::new(HashMap::new());
        }
        FORMATTERS.with(|cache| {
            if let Some(found) = cache.borrow().get(zone) {
                return found.clone();
            }
            let options = Object::new();
            let set = |key: &str, value: &str| {
                let _ = Reflect::set(&options, &key.into(), &value.into());
            };
            set("timeZone", zone);
            set("hourCycle", "h23");
            for field in ["year", "month", "day", "hour", "minute", "second"] {
                set(field, "numeric");
            }
            set("era", "short");
            let locales: JsValue = Array::of1(&"en-US".into()).into();
            let made = Formatter::new(&locales, &options).ok();
            cache.borrow_mut().insert(zone.to_string(), made.clone());
            made
        })
    }

    /// The zone a formatter resolved, as `Intl` names it.
    fn resolved_zone(formatter: &Formatter) -> Option<String> {
        Reflect::get(&formatter.resolved_options(), &"timeZone".into())
            .ok()?
            .as_string()
    }

    /// The milliseconds a `Date` can hold.
    const DATE_LIMIT_MS: i64 = 8_640_000_000_000_000;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct Zone {
        /// The name `Intl` resolved; `None` is UTC with no lookup at all.
        name: Option<Arc<str>>,
    }

    impl Zone {
        pub fn utc() -> Self {
            Zone { name: None }
        }

        pub fn system() -> Self {
            thread_local! {
                static SYSTEM: Option<Arc<str>> = {
                    let formatter = Formatter::new(&JsValue::UNDEFINED, &Object::new()).ok();
                    formatter.as_ref().and_then(resolved_zone).map(Arc::from)
                };
            }
            match SYSTEM.with(Clone::clone) {
                Some(name) if formatter(&name).is_some() => Zone { name: Some(name) },
                _ => Zone::utc(),
            }
        }

        pub fn get(name: &str) -> Option<Self> {
            let resolved = resolved_zone(&formatter(name)?)?;
            Some(Zone {
                name: Some(Arc::from(resolved)),
            })
        }

        pub fn iana_name(&self) -> Option<&str> {
            Some(self.name.as_deref().unwrap_or("UTC"))
        }

        /// The wall clock `Intl` writes for an instant, as seconds since the epoch in UTC.
        fn wall_seconds(&self, name: &str, at_ms: i64) -> Option<i64> {
            let ms = at_ms.clamp(-DATE_LIMIT_MS, DATE_LIMIT_MS);
            let text = formatter(name)?.format(&js_sys::Date::new(&(ms as f64).into()));
            // "12/3/2026 AD, 14:05:09": month, day, year, era, hour, minute, second.
            let numbers: Vec<i64> = text
                .split(|c: char| !c.is_ascii_digit())
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect();
            let [month, day, year, hour, minute, second] = numbers[..] else {
                return None;
            };
            let year = if text.contains("BC") { 1 - year } else { year };
            let wall = DateTime::new(
                i16::try_from(year).ok()?,
                i8::try_from(month).ok()?,
                i8::try_from(day).ok()?,
                i8::try_from(hour).ok()?,
                i8::try_from(minute).ok()?,
                i8::try_from(second).ok()?,
                0,
            )
            .ok()?;
            Some(jiff::tz::Offset::UTC.to_timestamp(wall).ok()?.as_second())
        }

        pub fn offset_seconds(&self, at: Timestamp) -> i32 {
            let Some(name) = self.name.as_deref() else {
                return 0;
            };
            let ms = at.as_millisecond();
            let seconds = ms.div_euclid(1000);
            self.wall_seconds(name, seconds * 1000)
                .and_then(|wall| i32::try_from(wall - seconds).ok())
                .unwrap_or(0)
        }

        pub fn to_timestamp(&self, at: DateTime) -> Option<Timestamp> {
            // The wall clock read as if it were UTC.
            let local_seconds = jiff::tz::Offset::UTC.to_timestamp(at).ok()?.as_second();
            let offset_at = |seconds: i64| {
                Timestamp::from_second(seconds)
                    .map(|t| i64::from(self.offset_seconds(t)))
                    .unwrap_or(0)
            };
            // Upstream's reading: the offsets a day either side bound every transition.
            let before = offset_at(local_seconds - 86_400);
            let after = offset_at(local_seconds + 86_400);
            let fits = |offset: i64| offset_at(local_seconds - offset) == offset;
            let seconds = match (fits(before), fits(after)) {
                // A time a transition repeats: its earlier occurrence.
                (true, true) => (local_seconds - before).min(local_seconds - after),
                (true, false) => local_seconds - before,
                (false, true) => local_seconds - after,
                // A time a transition skips: read in the offset before it.
                (false, false) => local_seconds - before,
            };
            let nanos = i64::from(at.subsec_nanosecond());
            Timestamp::new(seconds, nanos as i32).ok()
        }
    }
}
