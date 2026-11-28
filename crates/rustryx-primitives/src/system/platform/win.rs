//! Windows: "Animation effects" (`SPI_GETCLIENTAREAANIMATION`), a contrast theme
//! (`SPI_GETHIGHCONTRAST`) and its palette (`GetSysColor`), as Chromium reads them
//! (`ui/native_theme/os_settings_provider_win.cc`, `ui/gfx/animation/animation_win.cc`;
//! BSD-3-Clause, The Chromium Authors). A hidden top-level window hears the broadcasts
//! that say a setting changed (`WM_SETTINGCHANGE`, `WM_SYSCOLORCHANGE`,
//! `WM_THEMECHANGED`); a message-only window would not receive them.

use std::ffi::c_void;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_BTNTEXT, COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassW, SPI_GETCLIENTAREAANIMATION,
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};
use windows::core::{BOOL, w};

use super::super::{NativePalette, SystemColors, SystemSettings};

/// The settings now.
pub(in crate::system) fn read() -> Option<SystemSettings> {
    let reduced_motion = !client_area_animation();
    let mut settings = if high_contrast_on() {
        SystemSettings::forced(SystemColors::from_native(&native_palette()), reduced_motion)
    } else {
        SystemSettings {
            reduced_motion,
            ..SystemSettings::default()
        }
    };
    settings.reduced_transparency = !transparency_effects();
    Some(settings)
}

/// Whether "Transparency effects" is on (`EnableTransparency`, as Chromium's
/// `OsSettingsProviderWin` reads it); on when the value is missing.
fn transparency_effects() -> bool {
    let mut value: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: RRF_RT_REG_DWORD writes at most one DWORD into `value`, whose size `size`
    // gives; the key and value names are static wide strings.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast::<c_void>()),
            Some(&raw mut size),
        )
    };
    read.is_err() || value != 0
}

/// Whether "Animation effects" is on; on when the system cannot say.
fn client_area_animation() -> bool {
    let mut on = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL through pvParam, which points
    // at a live BOOL.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

/// Whether a contrast theme is on (`HCF_HIGHCONTRASTON`).
fn high_contrast_on() -> bool {
    let mut contrast = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: SPI_GETHIGHCONTRAST fills the HIGHCONTRASTW pvParam points at, whose
    // cbSize is set; uiParam is its size.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&raw mut contrast).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && contrast.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// The contrast theme's native colors.
fn native_palette() -> NativePalette {
    let color = |index: SYS_COLOR_INDEX| {
        // SAFETY: GetSysColor reads a system color by index and has no preconditions.
        NativePalette::colorref(unsafe { GetSysColor(index) })
    };
    NativePalette {
        window: color(COLOR_WINDOW),
        window_text: color(COLOR_WINDOWTEXT),
        hotlight: color(COLOR_HOTLIGHT),
        gray_text: color(COLOR_GRAYTEXT),
        highlight: color(COLOR_HIGHLIGHT),
        highlight_text: color(COLOR_HIGHLIGHTTEXT),
        button_face: color(COLOR_BTNFACE),
        button_text: color(COLOR_BTNTEXT),
    }
}

/// Creates the hidden window that hears setting changes. It is never shown, takes no
/// activation and stays out of the taskbar.
pub(in crate::system) fn watch() {
    let class = w!("RustryxSystemSettings");
    // SAFETY: the class and window are created on the thread that runs GPUI's message
    // loop, which dispatches the window's messages; the window procedure only schedules
    // work on the app's executor and forwards everything to DefWindowProcW.
    unsafe {
        let instance = GetModuleHandleW(None)
            .map(|module| HINSTANCE(module.0))
            .unwrap_or_default();
        let class_info = WNDCLASSW {
            lpfnWndProc: Some(window_procedure),
            hInstance: instance,
            lpszClassName: class,
            ..WNDCLASSW::default()
        };
        if RegisterClassW(&class_info) == 0 {
            return;
        }
        let _ = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        );
    }
}

/// The hidden window's procedure: a setting broadcast schedules a reading.
unsafe extern "system" fn window_procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if matches!(
        message,
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED
    ) {
        super::super::wake();
    }
    // SAFETY: forwards the message to the default procedure with its own arguments.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}
