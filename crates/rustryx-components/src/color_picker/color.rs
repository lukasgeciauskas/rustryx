//! The color model behind [`ColorPicker`](super::ColorPicker): 8-bit sRGB for the value
//! and the hex text, HSV for the saturation/brightness area and the hue slider.

use gpui::{Hsla, Rgba};

/// A color as 8-bit sRGB channels: what a hex field reads and writes (`#22d3ee`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RgbColor {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
}

impl RgbColor {
    /// A color from its channels.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        RgbColor { r, g, b }
    }

    /// A color from `0xRRGGBB`.
    pub const fn from_u32(rgb: u32) -> Self {
        RgbColor {
            r: (rgb >> 16) as u8,
            g: (rgb >> 8) as u8,
            b: rgb as u8,
        }
    }

    /// Reads `#rrggbb` or `#rgb`, with or without the `#`, in either case, ignoring
    /// surrounding space. `None` for anything else.
    pub fn parse_hex(text: &str) -> Option<Self> {
        let digits = text.trim();
        let digits = digits.strip_prefix('#').unwrap_or(digits);
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let nibble = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        let bytes = digits.as_bytes();
        match bytes.len() {
            6 => {
                let pair = |i: usize| Some(nibble(bytes[i])? * 16 + nibble(bytes[i + 1])?);
                Some(RgbColor::new(pair(0)?, pair(2)?, pair(4)?))
            }
            3 => {
                let double = |i: usize| nibble(bytes[i]).map(|d| d * 17);
                Some(RgbColor::new(double(0)?, double(1)?, double(2)?))
            }
            _ => None,
        }
    }

    /// The color as lowercase `#rrggbb`.
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// The color as GPUI's `Rgba`, opaque.
    pub fn to_rgba(self) -> Rgba {
        Rgba {
            r: f32::from(self.r) / 255.,
            g: f32::from(self.g) / 255.,
            b: f32::from(self.b) / 255.,
            a: 1.,
        }
    }

    /// The color as GPUI's `Hsla`, opaque.
    pub fn to_hsla(self) -> Hsla {
        self.to_rgba().into()
    }

    /// The color from GPUI's `Hsla`, its alpha dropped, each channel rounded.
    pub fn from_hsla(color: Hsla) -> Self {
        let rgba = color.to_rgb();
        let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        RgbColor::new(channel(rgba.r), channel(rgba.g), channel(rgba.b))
    }

    /// WCAG's relative luminance, 0 (black) to 1 (white).
    pub fn luminance(self) -> f32 {
        let linear = |c: u8| {
            let c = f32::from(c) / 255.;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// Whether dark text reads better on this color than white text (WCAG contrast).
    pub fn prefers_dark_text(self) -> bool {
        let l = self.luminance();
        // Contrast with black: (l + 0.05) / 0.05; with white: 1.05 / (l + 0.05).
        (l + 0.05) / 0.05 >= 1.05 / (l + 0.05)
    }
}

impl std::fmt::Display for RgbColor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl std::str::FromStr for RgbColor {
    type Err = ParseColorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        RgbColor::parse_hex(s).ok_or(ParseColorError)
    }
}

impl From<RgbColor> for Hsla {
    fn from(color: RgbColor) -> Self {
        color.to_hsla()
    }
}

/// Text that is not a `#rrggbb` or `#rgb` color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseColorError;

impl std::fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not a #rrggbb or #rgb color")
    }
}

impl std::error::Error for ParseColorError {}

/// A color as hue (degrees, 0 to 360), saturation and brightness (value), each 0 to 1:
/// the picker's two-dimensional area is saturation across and brightness up, the slider
/// the hue.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsv {
    /// Hue, degrees in `[0, 360)`.
    pub h: f32,
    /// Saturation, 0 to 1.
    pub s: f32,
    /// Brightness (value), 0 to 1.
    pub v: f32,
}

impl Hsv {
    /// A color from its hue (wrapped into `[0, 360)`), saturation and brightness
    /// (clamped to 0 to 1).
    pub fn new(h: f32, s: f32, v: f32) -> Self {
        Hsv {
            h: h.rem_euclid(360.),
            s: s.clamp(0., 1.),
            v: v.clamp(0., 1.),
        }
    }

    /// The nearest 8-bit sRGB color.
    pub fn to_rgb(self) -> RgbColor {
        let (r, g, b) = self.to_unit_rgb();
        let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        RgbColor::new(channel(r), channel(g), channel(b))
    }

    /// The color as channels 0 to 1.
    pub fn to_unit_rgb(self) -> (f32, f32, f32) {
        let h = self.h.rem_euclid(360.) / 60.;
        let c = self.v * self.s;
        let x = c * (1. - ((h % 2.) - 1.).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.),
            1 => (x, c, 0.),
            2 => (0., c, x),
            3 => (0., x, c),
            4 => (x, 0., c),
            _ => (c, 0., x),
        };
        let m = self.v - c;
        (r + m, g + m, b + m)
    }

    /// The color's hue at full saturation and brightness: the area's base.
    pub fn pure_hue(self) -> RgbColor {
        Hsv::new(self.h, 1., 1.).to_rgb()
    }

    /// `color` as HSV. A grey has no hue and black no saturation either: those keep
    /// `keep`'s, so moving through them never resets the slider or the area.
    pub fn from_rgb(color: RgbColor, keep: Hsv) -> Self {
        let r = f32::from(color.r) / 255.;
        let g = f32::from(color.g) / 255.;
        let b = f32::from(color.b) / 255.;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let v = max;
        let s = if max <= 0. { keep.s } else { delta / max };
        let h = if delta <= f32::EPSILON {
            keep.h
        } else if max == r {
            60. * ((g - b) / delta).rem_euclid(6.)
        } else if max == g {
            60. * ((b - r) / delta + 2.)
        } else {
            60. * ((r - g) / delta + 4.)
        };
        Hsv::new(h, s, v)
    }
}

/// The hue slider's key move: `None` for a key it doesn't take. Arrows step a degree
/// (ten with Shift), Page Up and Down fifteen, Home and End go to 0 and 359.
pub(crate) fn hue_key(hue: f32, key: &str, shift: bool) -> Option<f32> {
    let step = if shift { 10. } else { 1. };
    let hue = hue.round();
    Some(match key {
        "right" | "up" => (hue + step).min(359.),
        "left" | "down" => (hue - step).max(0.),
        "pageup" => (hue + 15.).min(359.),
        "pagedown" => (hue - 15.).max(0.),
        "home" => 0.,
        "end" => 359.,
        _ => return None,
    })
}

/// The saturation/brightness area's key move, in whole percents: `None` for a key it
/// doesn't take. Left and Right move saturation, Up and Down brightness, a percent at a
/// time (ten with Shift); Page Up and Down move brightness ten; Home and End take
/// saturation to its ends.
pub(crate) fn area_key(s: f32, v: f32, key: &str, shift: bool) -> Option<(f32, f32)> {
    let step = if shift { 0.1 } else { 0.01 };
    let s = (s * 100.).round() / 100.;
    let v = (v * 100.).round() / 100.;
    let clamp = |x: f32| ((x * 100.).round() / 100.).clamp(0., 1.);
    Some(match key {
        "right" => (clamp(s + step), v),
        "left" => (clamp(s - step), v),
        "up" => (s, clamp(v + step)),
        "down" => (s, clamp(v - step)),
        "pageup" => (s, clamp(v + 0.1)),
        "pagedown" => (s, clamp(v - 0.1)),
        "home" => (0., v),
        "end" => (1., v),
        _ => return None,
    })
}

/// The swatch grid's arrow keys (WAI-ARIA's grid pattern): Left and Right move a cell
/// (mirrored right to left), Up and Down a row, Home and End to the row's ends and, with
/// Ctrl, to the first and last cell. Focus stays at an edge. `None` for other keys.
pub(crate) fn grid_key(
    key: &str,
    ctrl: bool,
    current: usize,
    count: usize,
    columns: usize,
    rtl: bool,
) -> Option<usize> {
    if count == 0 || columns == 0 {
        return None;
    }
    let current = current.min(count - 1);
    let row_start = current - current % columns;
    let row_end = (row_start + columns - 1).min(count - 1);
    let (forward, back) = if rtl {
        ("left", "right")
    } else {
        ("right", "left")
    };
    Some(match key {
        k if k == forward => (current + 1).min(row_end),
        k if k == back => current.saturating_sub(1).max(row_start),
        "down" => {
            let below = current + columns;
            if below < count { below } else { current }
        }
        "up" => current.checked_sub(columns).unwrap_or(current),
        "home" if ctrl => 0,
        "end" if ctrl => count - 1,
        "home" => row_start,
        "end" => row_end,
        _ => return None,
    })
}
