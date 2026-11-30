//! Reading the settings from the platform, and hearing when they change.
//!
//! Each platform has `read`, which reports the settings (`None` where it cannot, so
//! the last reading stays), and `watch`, which arranges for [`super::wake`] to run
//! when the platform says a setting changed.

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_family = "wasm")]
mod web;
#[cfg(windows)]
mod win;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(super) use self::linux::{read, read_text_scale, watch};
#[cfg(target_os = "macos")]
pub(super) use self::mac::{read, watch};
#[cfg(target_family = "wasm")]
pub(super) use self::web::{read, watch};
#[cfg(windows)]
pub(super) use self::win::{read, watch};

/// The system's text scale where this layer reads one (Linux). Windows' is the theme's
/// (`UISettings::TextScaleFactor`); macOS has no text size setting apps can read (Apple:
/// "macOS doesn't support Dynamic Type"; its Accessibility > Display > Text size applies to
/// Apple's apps, with no API); a browser exposes none to script.
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub(super) fn read_text_scale() -> Option<f64> {
    None
}

/// Whether a reading runs commands (Linux), so it happens on the background executor.
pub(super) const READ_BLOCKS: bool = cfg!(any(target_os = "linux", target_os = "freebsd"));

#[cfg(not(any(
    windows,
    target_os = "macos",
    target_os = "linux",
    target_os = "freebsd",
    target_family = "wasm"
)))]
mod other {
    use super::super::SystemSettings;

    /// No reading on this platform.
    pub(in crate::system) fn read() -> Option<SystemSettings> {
        None
    }

    /// Nothing to hear on this platform.
    pub(in crate::system) fn watch() {}
}

#[cfg(not(any(
    windows,
    target_os = "macos",
    target_os = "linux",
    target_os = "freebsd",
    target_family = "wasm"
)))]
pub(super) use self::other::{read, watch};
