//! Reading the text the platforms answer in: GNOME's `gsettings`, the desktop portal
//! through `gdbus`, GTK's and KDE's ini files, and a browser's computed colors. The
//! readers are plain functions so every platform's tests check them.

#![cfg_attr(
    not(any(target_os = "linux", target_os = "freebsd", test)),
    allow(dead_code)
)]

use gpui::{Hsla, Rgba};

/// A boolean as `gsettings get` prints it: `true` or `false`.
pub(crate) fn gsettings_bool(output: &str) -> Option<bool> {
    match output.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// A string as `gsettings get` prints it (`'Adwaita'`), without its quotes.
pub(crate) fn gsettings_string(output: &str) -> Option<String> {
    let text = output.trim();
    let unquoted = text
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .or_else(|| {
            text.strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
        })
        .unwrap_or(text);
    (!unquoted.is_empty()).then(|| unquoted.to_string())
}

/// The unsigned integer a portal setting holds, as `gdbus call` prints a
/// `Settings.ReadOne` (`(<uint32 1>,)`) or `Settings.Read` (`(<<uint32 1>>,)`) reply.
pub(crate) fn portal_uint(output: &str) -> Option<u32> {
    let start = output.find("uint32")? + "uint32".len();
    let digits: String = output[start..]
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// A double as `gsettings get` prints one (`1.25`, `1.0`), also with the `double` type
/// annotation GVariant's text form may carry; `None` unless it is finite.
pub(crate) fn gsettings_double(output: &str) -> Option<f64> {
    let text = output.trim();
    let text = text.strip_prefix("double").map_or(text, str::trim_start);
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// The double a portal setting holds, as `gdbus call` prints a `Settings.ReadOne`
/// (`(<1.25>,)`) or `Settings.Read` (`(<<1.25>>,)`) reply.
pub(crate) fn portal_double(output: &str) -> Option<f64> {
    let inner = output.trim().strip_prefix('(')?.trim_start_matches('<');
    gsettings_double(&inner[..inner.find('>')?])
}

/// The value of `key` in `section` of an ini file (GTK's `settings.ini`, KDE's
/// `kdeglobals`): the last assignment wins, whitespace around it trimmed, comments
/// (`#` or `;`) skipped.
pub(crate) fn ini_value(content: &str, section: &str, key: &str) -> Option<String> {
    let mut current = String::new();
    let mut found = None;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.trim().to_string();
            continue;
        }
        if current != section {
            continue;
        }
        if let Some((name, value)) = line.split_once('=')
            && name.trim() == key
        {
            found = Some(value.trim().to_string());
        }
    }
    found
}

/// A boolean as GTK's ini files write it: `true`, `false`, `1` or `0`.
pub(crate) fn ini_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Whether a GTK theme name is one of GNOME's high-contrast themes (`HighContrast`,
/// `HighContrastInverse`), which Firefox reads as `prefers-contrast: more`.
pub(crate) fn is_high_contrast_theme(name: &str) -> bool {
    name.to_ascii_lowercase().contains("highcontrast")
}

/// A color as a browser's `getComputedStyle` serializes it: `rgb(r, g, b)`,
/// `rgba(r, g, b, a)` or the space-separated `rgb(r g b / a)`, channels as numbers
/// or percentages.
#[cfg_attr(not(any(target_family = "wasm", test)), allow(dead_code))]
pub(crate) fn css_color(text: &str) -> Option<Hsla> {
    let text = text.trim();
    let inner = text
        .strip_prefix("rgba(")
        .or_else(|| text.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let channel = |part: &str| -> Option<f32> {
        match part.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().ok().map(|p| p / 100.0),
            None => part.parse::<f32>().ok().map(|v| v / 255.0),
        }
    };
    let alpha = match parts.get(3) {
        None => 1.0,
        Some(part) => match part.strip_suffix('%') {
            Some(percent) => percent.parse::<f32>().ok()? / 100.0,
            None => part.parse::<f32>().ok()?,
        },
    };
    Some(
        Rgba {
            r: channel(parts[0])?.clamp(0.0, 1.0),
            g: channel(parts[1])?.clamp(0.0, 1.0),
            b: channel(parts[2])?.clamp(0.0, 1.0),
            a: alpha.clamp(0.0, 1.0),
        }
        .into(),
    )
}
