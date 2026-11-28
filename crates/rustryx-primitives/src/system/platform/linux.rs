//! Linux and the BSDs: what the desktop reports without a D-Bus or GTK crate, read off
//! the main thread. Reduce Motion is GNOME's `enable-animations` turned off (through
//! `gsettings`, else GTK's `gtk-enable-animations` in `settings.ini`, as Firefox and
//! Chromium read GTK's setting), or KDE's animation speed at "instant"
//! (`AnimationDurationFactor=0`). The contrast preference is `more` under the desktop
//! portal's high `contrast` (through `gdbus`), GNOME's `high-contrast` setting, or a
//! high-contrast GTK theme, as Firefox reads them. There is no forced colors mode, and
//! no change notification is heard: a window becoming active reads again.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use super::super::parse::{
    gsettings_bool, gsettings_string, ini_bool, ini_value, is_high_contrast_theme, portal_uint,
};
use super::super::{ContrastPreference, SystemSettings};

/// The settings now.
pub(in crate::system) fn read() -> Option<SystemSettings> {
    let animations = gsettings("org.gnome.desktop.interface", "enable-animations")
        .as_deref()
        .and_then(gsettings_bool)
        .or_else(|| {
            gtk_setting("gtk-enable-animations")
                .as_deref()
                .and_then(ini_bool)
        })
        .or_else(|| {
            let factor = ini_file("kdeglobals")
                .and_then(|kde| ini_value(&kde, "KDE", "AnimationDurationFactor"))?;
            factor.parse::<f32>().ok().map(|factor| factor > 0.0)
        })
        .unwrap_or(true);
    let high_contrast = portal_contrast()
        .map(|contrast| contrast == 1)
        .or_else(|| {
            gsettings("org.gnome.desktop.a11y.interface", "high-contrast")
                .as_deref()
                .and_then(gsettings_bool)
        })
        .or_else(|| {
            gsettings("org.gnome.desktop.interface", "gtk-theme")
                .as_deref()
                .and_then(gsettings_string)
                .map(|theme| is_high_contrast_theme(&theme))
        })
        .or_else(|| gtk_setting("gtk-theme-name").map(|theme| is_high_contrast_theme(&theme)))
        .unwrap_or(false);
    Some(SystemSettings {
        reduced_motion: !animations,
        contrast: if high_contrast {
            ContrastPreference::More
        } else {
            ContrastPreference::NoPreference
        },
        forced_colors: None,
        reduced_transparency: false,
    })
}

/// No change notification is reachable: a window becoming active reads again.
pub(in crate::system) fn watch() {}

/// What a command prints, when it runs and succeeds.
fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A GNOME setting, when `gsettings` knows the schema and key.
fn gsettings(schema: &str, key: &str) -> Option<String> {
    output("gsettings", &["get", schema, key])
}

/// The desktop portal's `org.freedesktop.appearance` `contrast`: 1 for high contrast.
fn portal_contrast() -> Option<u32> {
    let reply = output(
        "gdbus",
        &[
            "call",
            "--session",
            "--timeout",
            "1",
            "--dest",
            "org.freedesktop.portal.Desktop",
            "--object-path",
            "/org/freedesktop/portal/desktop",
            "--method",
            "org.freedesktop.portal.Settings.ReadOne",
            "org.freedesktop.appearance",
            "contrast",
        ],
    )?;
    portal_uint(&reply)
}

/// The user's configuration directory (`$XDG_CONFIG_HOME`, else `~/.config`).
fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
}

/// A file in the configuration directory.
fn ini_file(name: &str) -> Option<String> {
    std::fs::read_to_string(config_dir()?.join(name)).ok()
}

/// A GTK setting from GTK 4's `settings.ini`, else GTK 3's.
fn gtk_setting(key: &str) -> Option<String> {
    ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"]
        .into_iter()
        .find_map(|file| ini_value(&ini_file(file)?, "Settings", key))
}
