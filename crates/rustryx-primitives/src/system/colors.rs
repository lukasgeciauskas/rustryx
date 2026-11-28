//! The CSS system colors a forced palette draws with, and WCAG's contrast ratio.
//!
//! The Windows mapping and the contrast themes' palettes follow Chromium (BSD-3-Clause,
//! The Chromium Authors): `ui/color/win/css_system_color_mixer_win.cc`,
//! `third_party/blink/renderer/core/layout/layout_theme.cc` and
//! `ui/color/css_system_color_mixer.cc`.

use gpui::{Hsla, Rgba, rgb};

/// One CSS system color (CSS Color 4, "System Colors"), by its keyword.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SystemColor {
    /// `AccentColor`: the background of accented user interface controls.
    AccentColor,
    /// `AccentColorText`: text on `AccentColor`.
    AccentColorText,
    /// `ActiveText`: text of an active link.
    ActiveText,
    /// `ButtonBorder`: the border of a button.
    ButtonBorder,
    /// `ButtonFace`: the face of a button.
    ButtonFace,
    /// `ButtonText`: text on a button.
    ButtonText,
    /// `Canvas`: the background of the page.
    Canvas,
    /// `CanvasText`: text on `Canvas`.
    CanvasText,
    /// `Field`: the background of an input field.
    Field,
    /// `FieldText`: text in an input field.
    FieldText,
    /// `GrayText`: disabled text.
    GrayText,
    /// `Highlight`: the background of selected text and items.
    Highlight,
    /// `HighlightText`: text on `Highlight`.
    HighlightText,
    /// `LinkText`: text of an unvisited link.
    LinkText,
    /// `Mark`: the background of marked text.
    Mark,
    /// `MarkText`: text on `Mark`.
    MarkText,
    /// `SelectedItem`: the background of a selected item, such as a checked checkbox.
    SelectedItem,
    /// `SelectedItemText`: text on `SelectedItem`.
    SelectedItemText,
    /// `VisitedText`: text of a visited link.
    VisitedText,
}

impl SystemColor {
    /// Every system color, in CSS's alphabetical order.
    pub const ALL: [SystemColor; 19] = [
        SystemColor::AccentColor,
        SystemColor::AccentColorText,
        SystemColor::ActiveText,
        SystemColor::ButtonBorder,
        SystemColor::ButtonFace,
        SystemColor::ButtonText,
        SystemColor::Canvas,
        SystemColor::CanvasText,
        SystemColor::Field,
        SystemColor::FieldText,
        SystemColor::GrayText,
        SystemColor::Highlight,
        SystemColor::HighlightText,
        SystemColor::LinkText,
        SystemColor::Mark,
        SystemColor::MarkText,
        SystemColor::SelectedItem,
        SystemColor::SelectedItemText,
        SystemColor::VisitedText,
    ];

    /// The CSS keyword, as upstream's styles write it: `CanvasText`.
    pub fn css_name(self) -> &'static str {
        match self {
            SystemColor::AccentColor => "AccentColor",
            SystemColor::AccentColorText => "AccentColorText",
            SystemColor::ActiveText => "ActiveText",
            SystemColor::ButtonBorder => "ButtonBorder",
            SystemColor::ButtonFace => "ButtonFace",
            SystemColor::ButtonText => "ButtonText",
            SystemColor::Canvas => "Canvas",
            SystemColor::CanvasText => "CanvasText",
            SystemColor::Field => "Field",
            SystemColor::FieldText => "FieldText",
            SystemColor::GrayText => "GrayText",
            SystemColor::Highlight => "Highlight",
            SystemColor::HighlightText => "HighlightText",
            SystemColor::LinkText => "LinkText",
            SystemColor::Mark => "Mark",
            SystemColor::MarkText => "MarkText",
            SystemColor::SelectedItem => "SelectedItem",
            SystemColor::SelectedItemText => "SelectedItemText",
            SystemColor::VisitedText => "VisitedText",
        }
    }

    /// The system color a CSS keyword names, ignoring ASCII case as CSS does.
    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|color| color.css_name().eq_ignore_ascii_case(name.trim()))
    }
}

/// The palette forced colors draw with: every CSS system color.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemColors {
    /// `AccentColor`. Windows names no accent for a contrast theme; it is `Highlight`.
    pub accent_color: Hsla,
    /// `AccentColorText`; `HighlightText` under a Windows contrast theme.
    pub accent_color_text: Hsla,
    /// `ActiveText`.
    pub active_text: Hsla,
    /// `ButtonBorder`.
    pub button_border: Hsla,
    /// `ButtonFace`.
    pub button_face: Hsla,
    /// `ButtonText`.
    pub button_text: Hsla,
    /// `Canvas`.
    pub canvas: Hsla,
    /// `CanvasText`.
    pub canvas_text: Hsla,
    /// `Field`.
    pub field: Hsla,
    /// `FieldText`.
    pub field_text: Hsla,
    /// `GrayText`.
    pub gray_text: Hsla,
    /// `Highlight`.
    pub highlight: Hsla,
    /// `HighlightText`.
    pub highlight_text: Hsla,
    /// `LinkText`.
    pub link_text: Hsla,
    /// `Mark`.
    pub mark: Hsla,
    /// `MarkText`.
    pub mark_text: Hsla,
    /// `SelectedItem`.
    pub selected_item: Hsla,
    /// `SelectedItemText`.
    pub selected_item_text: Hsla,
    /// `VisitedText`.
    pub visited_text: Hsla,
}

impl SystemColors {
    /// The color a keyword names.
    pub fn get(&self, color: SystemColor) -> Hsla {
        *self.slot(color)
    }

    /// Sets the color a keyword names.
    pub fn set(&mut self, color: SystemColor, value: Hsla) {
        *self.slot_mut(color) = value;
    }

    fn slot(&self, color: SystemColor) -> &Hsla {
        match color {
            SystemColor::AccentColor => &self.accent_color,
            SystemColor::AccentColorText => &self.accent_color_text,
            SystemColor::ActiveText => &self.active_text,
            SystemColor::ButtonBorder => &self.button_border,
            SystemColor::ButtonFace => &self.button_face,
            SystemColor::ButtonText => &self.button_text,
            SystemColor::Canvas => &self.canvas,
            SystemColor::CanvasText => &self.canvas_text,
            SystemColor::Field => &self.field,
            SystemColor::FieldText => &self.field_text,
            SystemColor::GrayText => &self.gray_text,
            SystemColor::Highlight => &self.highlight,
            SystemColor::HighlightText => &self.highlight_text,
            SystemColor::LinkText => &self.link_text,
            SystemColor::Mark => &self.mark,
            SystemColor::MarkText => &self.mark_text,
            SystemColor::SelectedItem => &self.selected_item,
            SystemColor::SelectedItemText => &self.selected_item_text,
            SystemColor::VisitedText => &self.visited_text,
        }
    }

    fn slot_mut(&mut self, color: SystemColor) -> &mut Hsla {
        match color {
            SystemColor::AccentColor => &mut self.accent_color,
            SystemColor::AccentColorText => &mut self.accent_color_text,
            SystemColor::ActiveText => &mut self.active_text,
            SystemColor::ButtonBorder => &mut self.button_border,
            SystemColor::ButtonFace => &mut self.button_face,
            SystemColor::ButtonText => &mut self.button_text,
            SystemColor::Canvas => &mut self.canvas,
            SystemColor::CanvasText => &mut self.canvas_text,
            SystemColor::Field => &mut self.field,
            SystemColor::FieldText => &mut self.field_text,
            SystemColor::GrayText => &mut self.gray_text,
            SystemColor::Highlight => &mut self.highlight,
            SystemColor::HighlightText => &mut self.highlight_text,
            SystemColor::LinkText => &mut self.link_text,
            SystemColor::Mark => &mut self.mark,
            SystemColor::MarkText => &mut self.mark_text,
            SystemColor::SelectedItem => &mut self.selected_item,
            SystemColor::SelectedItemText => &mut self.selected_item_text,
            SystemColor::VisitedText => &mut self.visited_text,
        }
    }

    /// A background as forced colors draw it: `Canvas` with the alpha of the color the
    /// author wrote, as the browser forces `background-color` (a transparent or faint
    /// tint stays as see-through as it was).
    pub fn forced_background(&self, authored: Hsla) -> Hsla {
        Hsla {
            a: self.canvas.a * authored.a,
            ..self.canvas
        }
    }

    /// The palette a Windows contrast theme draws with, from its native colors
    /// ([`NativePalette`]).
    pub fn from_native(native: &NativePalette) -> Self {
        SystemColors {
            accent_color: native.highlight,
            accent_color_text: native.highlight_text,
            active_text: native.hotlight,
            button_border: native.button_text,
            button_face: native.button_face,
            button_text: native.button_text,
            canvas: native.window,
            canvas_text: native.window_text,
            field: native.window,
            field_text: native.window_text,
            gray_text: native.gray_text,
            highlight: native.highlight,
            highlight_text: native.highlight_text,
            link_text: native.hotlight,
            mark: rgb(0xFFFF00).into(),
            mark_text: rgb(0x000000).into(),
            selected_item: native.highlight,
            selected_item_text: native.highlight_text,
            visited_text: native.hotlight,
        }
    }

    /// Windows 11's "Night sky" contrast theme: white text on black, yellow buttons.
    pub fn night_sky() -> Self {
        Self::from_native(&NativePalette::from_hex(NIGHT_SKY))
    }

    /// Windows 11's "Desert" contrast theme: dark text on cream.
    pub fn desert() -> Self {
        Self::from_native(&NativePalette::from_hex(DESERT))
    }

    /// Windows 11's "Aquatic" contrast theme: white text on near black, cyan accents.
    pub fn aquatic() -> Self {
        Self::from_native(&NativePalette::from_hex(AQUATIC))
    }

    /// Windows 11's "Dusk" contrast theme: white text on slate, teal accents.
    pub fn dusk() -> Self {
        Self::from_native(&NativePalette::from_hex(DUSK))
    }
}

/// The eight native colors a Windows contrast theme sets (its `COLOR_*` system colors),
/// from which Chromium takes every CSS system color in forced colors mode:
/// `Canvas` and `Field` from `COLOR_WINDOW`, `CanvasText` and `FieldText` from
/// `COLOR_WINDOWTEXT`, the link colors from `COLOR_HOTLIGHT`, `ButtonBorder` and
/// `ButtonText` from `COLOR_BTNTEXT`, and so on ([`SystemColors::from_native`]).
/// `Mark` and `MarkText` stay Chromium's yellow and black; `SelectedItem` and
/// `AccentColor`, which Windows does not name, take `Highlight`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NativePalette {
    /// `COLOR_WINDOW`.
    pub window: Hsla,
    /// `COLOR_WINDOWTEXT`.
    pub window_text: Hsla,
    /// `COLOR_HOTLIGHT`: hyperlinks.
    pub hotlight: Hsla,
    /// `COLOR_GRAYTEXT`: disabled text.
    pub gray_text: Hsla,
    /// `COLOR_HIGHLIGHT`: selected items.
    pub highlight: Hsla,
    /// `COLOR_HIGHLIGHTTEXT`: text on selected items.
    pub highlight_text: Hsla,
    /// `COLOR_BTNFACE`.
    pub button_face: Hsla,
    /// `COLOR_BTNTEXT`.
    pub button_text: Hsla,
}

/// A palette's eight colors as `0xRRGGBB`, in [`NativePalette`]'s field order.
type HexPalette = [u32; 8];

/// Windows 11's contrast themes, as Chromium writes them
/// (`ui/color/css_system_color_mixer.cc`).
const NIGHT_SKY: HexPalette = [
    0x000000, 0xFFFFFF, 0x8080FF, 0xA6A6A6, 0xD5B4FD, 0x2B2B2B, 0x000000, 0xFFEE32,
];
const DESERT: HexPalette = [
    0xFFFAEF, 0x3D3D3D, 0x0063B3, 0x676767, 0x903909, 0xFFF5E3, 0xFFFAEF, 0x202020,
];
const AQUATIC: HexPalette = [
    0x202020, 0xFFFFFF, 0x75E9FC, 0xA6A6A6, 0x8EE3F0, 0x263B50, 0x202020, 0xFFFFFF,
];
const DUSK: HexPalette = [
    0x2D3236, 0xFFFFFF, 0x70EBDE, 0xA6A6A6, 0xA1BFDE, 0x19222D, 0x2D3236, 0xB6F6F0,
];

impl NativePalette {
    fn from_hex(hex: HexPalette) -> Self {
        let color = |i: usize| -> Hsla { rgb(hex[i]).into() };
        NativePalette {
            window: color(0),
            window_text: color(1),
            hotlight: color(2),
            gray_text: color(3),
            highlight: color(4),
            highlight_text: color(5),
            button_face: color(6),
            button_text: color(7),
        }
    }

    /// The color a Windows `COLORREF` (`0x00BBGGRR`, as `GetSysColor` returns it) names.
    pub fn colorref(value: u32) -> Hsla {
        let channel = |shift: u32| ((value >> shift) & 0xFF) as f32 / 255.0;
        Rgba {
            r: channel(0),
            g: channel(8),
            b: channel(16),
            a: 1.0,
        }
        .into()
    }
}

/// WCAG's contrast ratio of two colors, 1 to 21, as Chromium computes it
/// (`color_utils::GetContrastRatio`): the lighter relative luminance plus 0.05 over the
/// darker's plus 0.05, each channel linearized from sRGB. Alpha is ignored.
pub fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (relative_luminance(a) + 0.05, relative_luminance(b) + 0.05);
    if a > b { a / b } else { b / a }
}

/// The relative luminance of a color's sRGB channels (Chromium's
/// `GetRelativeLuminance4f`).
fn relative_luminance(color: Hsla) -> f32 {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let c = color.to_rgb();
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}
