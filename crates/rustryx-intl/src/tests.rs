//! The same tests natively (jiff and its bundled database) and in Node (`Intl`):
//! `cargo test -p rustryx-intl`, and `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=
//! wasm-bindgen-test-runner cargo test -p rustryx-intl --target wasm32-unknown-unknown`.

#[cfg(target_family = "wasm")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use jiff::Timestamp;
use jiff::civil::{DateTime, date};

use crate::Zone;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn zone(name: &str) -> Zone {
    Zone::get(name).unwrap_or_else(|| panic!("{name} is a zone"))
}

#[test]
fn offsets_follow_each_zones_rules() {
    let new_york = zone("America/New_York");
    assert_eq!(
        new_york.offset_seconds(at("2026-01-15T12:00:00Z")),
        -5 * 3600
    );
    assert_eq!(
        new_york.offset_seconds(at("2026-07-01T12:00:00Z")),
        -4 * 3600
    );
    // A quarter-hour zone and a half-hour daylight saving.
    assert_eq!(
        zone("Asia/Kathmandu").offset_seconds(at("2026-07-01T00:00:00Z")),
        5 * 3600 + 45 * 60
    );
    let lord_howe = zone("Australia/Lord_Howe");
    assert_eq!(
        lord_howe.offset_seconds(at("2026-01-15T00:00:00Z")),
        11 * 3600
    );
    assert_eq!(
        lord_howe.offset_seconds(at("2026-07-15T00:00:00Z")),
        10 * 3600 + 30 * 60
    );
    // The moment a transition happens.
    assert_eq!(
        new_york.offset_seconds(at("2026-03-08T06:59:59Z")),
        -5 * 3600
    );
    assert_eq!(
        new_york.offset_seconds(at("2026-03-08T07:00:00Z")),
        -4 * 3600
    );
    assert_eq!(Zone::utc().offset_seconds(at("2026-07-01T00:00:00Z")), 0);
}

#[test]
fn wall_clocks() {
    let vilnius = zone("Europe/Vilnius");
    assert_eq!(
        vilnius.to_datetime(at("2026-12-02T22:30:15Z")),
        date(2026, 12, 3).at(0, 30, 15, 0)
    );
    assert_eq!(
        zone("America/Los_Angeles").to_datetime(at("2026-01-01T03:00:00Z")),
        date(2025, 12, 31).at(19, 0, 0, 0)
    );
}

#[test]
fn wall_clocks_read_back_as_date_reads_them() {
    let new_york = zone("America/New_York");
    let instant = |dt: DateTime| new_york.to_timestamp(dt).unwrap();
    assert_eq!(
        instant(date(2026, 7, 1).at(9, 30, 0, 0)),
        at("2026-07-01T13:30:00Z")
    );
    // 02:30 on the spring-forward day never happens: read in the offset before (EST), so
    // it is 03:30 EDT.
    assert_eq!(
        instant(date(2026, 3, 8).at(2, 30, 0, 0)),
        at("2026-03-08T07:30:00Z")
    );
    // 01:30 on the fall-back day happens twice: the earlier (EDT).
    assert_eq!(
        instant(date(2026, 11, 1).at(1, 30, 0, 0)),
        at("2026-11-01T05:30:00Z")
    );
    // Round trips away from transitions, in a zone east of Greenwich.
    let kathmandu = zone("Asia/Kathmandu");
    let wall = date(2026, 2, 28).at(23, 59, 59, 0);
    assert_eq!(
        kathmandu.to_datetime(kathmandu.to_timestamp(wall).unwrap()),
        wall
    );
}

#[test]
fn names() {
    assert!(Zone::get("Not/AZone").is_none());
    assert_eq!(
        zone("america/new_york").iana_name(),
        Some("America/New_York")
    );
    assert_eq!(
        Zone::utc().iana_name().map(|n| n.to_ascii_uppercase()),
        Some("UTC".into())
    );
    // The system's zone always answers something.
    let system = Zone::system();
    let now = at("2026-07-01T00:00:00Z");
    assert!(system.offset_seconds(now).abs() <= 14 * 3600);
}

/// In Node the system zone is the process's `TZ`, which a browser's user sets by being
/// somewhere: the build that read every "local" time as UTC must not come back.
#[cfg(target_family = "wasm")]
#[test]
fn the_browsers_zone_is_the_users() {
    let tz = js_sys::Reflect::get(&js_sys::global(), &"process".into())
        .and_then(|p| js_sys::Reflect::get(&p, &"env".into()))
        .and_then(|env| js_sys::Reflect::get(&env, &"TZ".into()))
        .ok()
        .and_then(|v| v.as_string());
    let system = Zone::system();
    if let Some(tz) = tz {
        assert_eq!(system.iana_name(), Some(tz.as_str()));
    }
    // The offset agrees with Date's own local clock.
    let ms = 1_782_000_000_000.0;
    let date = js_sys::Date::new(&ms.into());
    assert_eq!(
        system.offset_seconds(Timestamp::from_millisecond(ms as i64).unwrap()),
        -(date.get_timezone_offset() as i32) * 60
    );
}
