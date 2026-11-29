//! `--keys` and `--pointer`: screencast-style keycaps for the keys a run presses and the text
//! it types, and a ripple at each press, drawn over the app in every frame.
//!
//! After rune's keycaps (`crates/rune/src/input/keycaps.rs` in
//! <https://github.com/anomalyco/rune>, MIT): typing within a second joins one cap, a repeated
//! chord counts (`↓ ×3`), modifiers show as `⌃⌥⇧⌘` and named keys as glyphs; caps spring in, stay
//! 1.5 s after their last key and fade out, three at most, in one fixed screencast style.
//!
//! The overlay is one more layer of the run's window: the app's root view sits inside a
//! harness root ([`HarnessRoot`]) that lays the app out exactly as the window's root and then
//! draws this layer as a deferred draw above the app, its menus and popovers included (only
//! GPUI's tooltip draws later). The layer is inert and has no element ids, roles, debug selectors or hitboxes, so
//! it is never in `--tree` and input passes through it to the app. It reads the time from the
//! run's virtual clock ([`crate::Headless::time`]), so a run's frames repeat exactly.

use std::str::FromStr;

use anyhow::bail;
use gpui::{
    AnyElement, AnyView, App, Bounds, BoxShadow, Context, Element, ElementId, Entity, FontWeight,
    GlobalElementId, Hsla, InspectorElementId, InteractiveElement as _, IntoElement, Keystroke,
    LayoutId, Modifiers, ParentElement as _, Pixels, Point, Render, SharedString, Size,
    Styled as _, Window, div, hsla, point, px, rgba,
};
use image::RgbaImage;
use rustryx_theme::fonts::{FALLBACK_SANS, SYSTEM_UI_FONT, available_families};

/// Typing within this many seconds of the last key joins its cap (rune's).
const BURST: f64 = 1.0;
/// A cap stays this long after its last key, then fades out (rune's).
const HOLD: f64 = 1.5;
/// How long a leaving cap takes to fade out and give up its slot.
const FADE: f64 = 0.3;
/// Caps on screen at once; older ones leave early (rune's).
const SHOWN: usize = 3;
/// Typed characters a cap shows before eliding the oldest (rune's).
const TYPED: usize = 24;
/// The period of the spring that brings a cap in, seconds.
const SPRING_RESPONSE: f64 = 0.35;
/// The damping ratio of that spring: it overshoots by about 4 %.
const SPRING_DAMPING: f64 = 0.72;
/// How long an arriving cap takes to become opaque.
const APPEAR: f64 = 0.15;
/// The scale a cap springs in from (rune's).
const ENTER_SCALE: f32 = 0.85;
/// A ripple's radius at rest, logical pixels (rune's).
const RIPPLE_RADIUS: f32 = 14.0;
/// The share of its rest radius a ripple starts from (rune's).
const RIPPLE_START: f32 = 0.4;
/// How much larger than at rest a ripple ends (rune's).
const RIPPLE_END: f32 = 2.2;
/// A ripple grows to its rest radius over this long (rune's hold) ...
const RIPPLE_GROW: f64 = 0.12;
/// ... then expands and fades out, gone this long after the press.
const RIPPLE_LIFE: f64 = 0.5;
/// The caps' distance from the window's edges, logical pixels (rune's).
const MARGIN: f32 = 24.0;
/// The space between caps (rune's).
const GAP: f32 = 8.0;
/// A cap's height: a 1 px border, 6 px of padding, a 24 px line, 6 px and 1 px.
const CAP_HEIGHT: f32 = 38.0;
/// The width of the frame `KeysTheme::Auto` reads where a cap goes, logical pixels.
const SAMPLE_WIDTH: f32 = 200.0;
/// The relative luminance above which a background is light (CIE L* 50).
const LIGHT_BACKGROUND: f32 = 0.184;

/// Where `--keys` draws its caps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Corner {
    /// The bottom-left corner (the default).
    #[default]
    BottomLeft,
    /// The middle of the bottom edge.
    Bottom,
    /// The bottom-right corner.
    BottomRight,
    /// The top-left corner.
    TopLeft,
    /// The middle of the top edge.
    Top,
    /// The top-right corner.
    TopRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Align {
    Start,
    Center,
    End,
}

impl Corner {
    /// Every corner with its command-line name.
    pub const ALL: [(&'static str, Corner); 6] = [
        ("bottom-left", Corner::BottomLeft),
        ("bottom", Corner::Bottom),
        ("bottom-right", Corner::BottomRight),
        ("top-left", Corner::TopLeft),
        ("top", Corner::Top),
        ("top-right", Corner::TopRight),
    ];

    /// Its command-line name, `bottom-left`.
    pub fn name(self) -> &'static str {
        Corner::ALL
            .iter()
            .find(|(_, corner)| *corner == self)
            .map_or("bottom-left", |(name, _)| name)
    }

    fn is_top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::Top | Corner::TopRight)
    }

    fn align(self) -> Align {
        match self {
            Corner::BottomLeft | Corner::TopLeft => Align::Start,
            Corner::Bottom | Corner::Top => Align::Center,
            Corner::BottomRight | Corner::TopRight => Align::End,
        }
    }
}

impl FromStr for Corner {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<Corner> {
        let name = name.trim().to_ascii_lowercase();
        match Corner::ALL.iter().find(|(n, _)| *n == name) {
            Some((_, corner)) => Ok(*corner),
            None => {
                let names: Vec<_> = Corner::ALL.iter().map(|(n, _)| *n).collect();
                bail!("--keys takes {}, not {name:?}", names.join(", "))
            }
        }
    }
}

/// The colors of `--keys`' caps (`--keys-theme`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeysTheme {
    /// Dark caps over a dark frame and light caps over a light one: the frame's luminance
    /// where the caps go, read when the first of them appears in an empty corner; dark where
    /// it can't be read (no renderer, or a transparent frame).
    #[default]
    Auto,
    /// Light caps: a near-white face with dark text.
    Light,
    /// Dark caps: a near-black face with white text.
    Dark,
}

impl FromStr for KeysTheme {
    type Err = anyhow::Error;

    fn from_str(name: &str) -> anyhow::Result<KeysTheme> {
        Ok(match name.trim().to_ascii_lowercase().as_str() {
            "auto" => KeysTheme::Auto,
            "light" => KeysTheme::Light,
            "dark" => KeysTheme::Dark,
            other => bail!("--keys-theme takes auto, light or dark, not {other:?}"),
        })
    }
}

/// What a run draws over the app's frames (`--keys`, `--keys-theme` and `--pointer`): it shows in
/// every picture ([`crate::Headless::snapshot`], `--snap`, `--out`, `--strip`, `--video`) but
/// never in the tree, and takes no input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Overlay {
    /// Keycaps for the keys pressed and the text typed through the harness, in this
    /// corner; `None` draws none.
    pub keys: Option<Corner>,
    /// The caps' colors.
    pub keys_theme: KeysTheme,
    /// A ripple at each press of a pointer button.
    pub pointer: bool,
}

impl Overlay {
    /// Whether it draws nothing.
    pub fn is_empty(&self) -> bool {
        self.keys.is_none() && !self.pointer
    }
}

/// Held modifiers as glyphs in Apple's order, Control, Option (Alt), Shift, Command:
/// `⌃⌥⇧⌘`, the same on every platform, so a run draws the same caps everywhere. `⌘` is GPUI's
/// platform modifier (`cmd`): Command on macOS, the Windows (Super) key elsewhere; `fn` comes
/// first.
pub(crate) fn modifier_glyphs(modifiers: &Modifiers) -> String {
    let mut glyphs = String::new();
    if modifiers.function {
        glyphs.push_str("fn");
    }
    for (held, glyph) in [
        (modifiers.control, '⌃'),
        (modifiers.alt, '⌥'),
        (modifiers.shift, '⇧'),
        (modifiers.platform, '⌘'),
    ] {
        if held {
            glyphs.push(glyph);
        }
    }
    glyphs
}

/// A named key's compact cap text (rune's overlay labels), by its GPUI name.
fn named_key(key: &str) -> Option<&'static str> {
    Some(match key {
        "enter" => "↩",
        "escape" => "⎋",
        "tab" => "⇥",
        "backspace" => "⌫",
        "delete" => "⌦",
        "insert" => "Ins",
        "home" => "↖",
        "end" => "↘",
        "pageup" => "⇞",
        "pagedown" => "⇟",
        "left" => "←",
        "right" => "→",
        "up" => "↑",
        "down" => "↓",
        "space" => "␣",
        "menu" | "contextmenu" => "≣",
        "printscreen" => "PrtSc",
        "scrolllock" => "ScrLk",
        _ => return None,
    })
}

/// Capitalizes one character for a keycap (`k` → `K`), leaving characters whose capital isn't
/// one character that lowercases back (`ß`, Turkish `ı`) as they are (rune's).
fn cap_char(c: char) -> char {
    let mut upper = c.to_uppercase();
    let (Some(u), None) = (upper.next(), upper.next()) else {
        return c;
    };
    let mut lower = u.to_lowercase();
    if (lower.next(), lower.next()) == (Some(c), None) {
        u
    } else {
        c
    }
}

/// Title-cases a key's name for its cap (`k` → `K`, `f5` → `F5`, `capslock` → `Capslock`).
fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    format!("{}{}", cap_char(first), chars.as_str().to_lowercase())
}

/// A keystroke's cap text, and whether it is plain typing (no `⌃`, `⌥`, `⌘` or `fn`): typing joins
/// the cap before it, a chord counts its repeats.
pub(crate) fn keystroke_cap(keystroke: &Keystroke) -> (String, bool) {
    let modifiers = &keystroke.modifiers;
    let key = keystroke.key.as_str();
    if keystroke.is_modifier_key() {
        // A modifier pressed on its own: its glyph, with whatever else is held.
        let mut held = *modifiers;
        match key {
            "shift" => held.shift = true,
            "control" => held.control = true,
            "alt" => held.alt = true,
            "platform" => held.platform = true,
            "function" => held.function = true,
            _ => {}
        }
        return (modifier_glyphs(&held), false);
    }
    let chord = modifiers.control || modifiers.alt || modifiers.platform || modifiers.function;
    if !chord {
        if key == "space" {
            return (" ".into(), true);
        }
        let mut chars = key.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if let Some(typed) = keystroke
                .key_char
                .as_ref()
                .filter(|typed| !typed.is_empty())
            {
                return (typed.clone(), true);
            }
            if !modifiers.shift {
                return (key.into(), true);
            }
            if cap_char(c) != c {
                // Shift and a letter types its capital.
                return (cap_char(c).to_string(), true);
            }
            // Shift and a digit or a symbol types what the layout says: show the keys.
        }
    }
    let name = named_key(key).map_or_else(|| title_case(key), str::to_string);
    (format!("{}{name}", modifier_glyphs(modifiers)), false)
}

/// What a burst of typing shows: newlines and tabs as their glyphs, spaces alone as `␣`, and
/// only the last [`TYPED`] characters of a long burst.
fn typed_label(text: &str) -> String {
    let shown: Vec<char> = text
        .chars()
        .map(|c| match c {
            '\n' | '\r' => '↩',
            '\t' => '⇥',
            c => c,
        })
        .collect();
    if shown.iter().all(|c| *c == ' ') {
        return "␣".repeat(shown.len().min(TYPED));
    }
    if shown.len() <= TYPED {
        return shown.into_iter().collect();
    }
    let tail: String = shown[shown.len() - (TYPED - 1)..].iter().collect();
    format!("…{tail}")
}

/// The step response of a damped spring from 0 to 1 at `t` seconds: it overshoots a little and
/// settles in about [`SPRING_RESPONSE`].
fn spring(t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    let omega = std::f64::consts::TAU / SPRING_RESPONSE;
    let decay = SPRING_DAMPING * omega;
    let damped = omega * (1.0 - SPRING_DAMPING * SPRING_DAMPING).sqrt();
    1.0 - (-decay * t).exp() * ((damped * t).cos() + decay / damped * (damped * t).sin())
}

fn smoothstep(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn ease_out(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// One keycap: a burst of typing, or a chord with its repeat count.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cap {
    id: u64,
    text: String,
    typing: bool,
    count: u32,
    /// When it appeared.
    start: f64,
    /// When its last key came.
    last: f64,
    /// When newer caps pushed it out, if they did.
    pushed_out: Option<f64>,
}

/// How a cap draws at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CapLook {
    /// Its scale around its center.
    pub(crate) scale: f32,
    /// Its opacity.
    pub(crate) opacity: f32,
    /// The share of its slot it keeps in the stack: 1, shrinking to 0 as it leaves, so the
    /// caps after it slide instead of jumping.
    pub(crate) slot: f32,
}

impl Cap {
    /// What it shows: the typed text, or the chord and its count (`↓ ×3`).
    pub(crate) fn label(&self) -> String {
        if self.typing {
            typed_label(&self.text)
        } else if self.count > 1 {
            format!("{} ×{}", self.text, self.count)
        } else {
            self.text.clone()
        }
    }

    /// When it starts to leave: [`HOLD`] after its last key, or when newer caps push it out.
    pub(crate) fn leaves_at(&self) -> f64 {
        (self.last + HOLD).min(self.pushed_out.unwrap_or(f64::INFINITY))
    }

    /// How it draws at `t`, or `None` before it appears and once it has left.
    pub(crate) fn look(&self, t: f64) -> Option<CapLook> {
        let age = t - self.start;
        let leaving = t - self.leaves_at();
        if age < 0.0 || leaving >= FADE {
            return None;
        }
        let leave = if leaving > 0.0 {
            smoothstep(leaving / FADE) as f32
        } else {
            0.0
        };
        Some(CapLook {
            scale: ENTER_SCALE + (1.0 - ENTER_SCALE) * spring(age) as f32,
            opacity: smoothstep(age / APPEAR) as f32 * (1.0 - leave),
            slot: 1.0 - leave,
        })
    }
}

/// Groups keys into caps as they come.
#[derive(Clone, Debug, Default)]
pub(crate) struct Keycaps {
    caps: Vec<Cap>,
    next: u64,
}

impl Keycaps {
    /// A key at `t`: `label` from [`keystroke_cap`], or typed text with `typing`.
    pub(crate) fn push(&mut self, t: f64, label: String, typing: bool) {
        self.forget(t);
        if let Some(last) = self.caps.last_mut()
            && t - last.last <= BURST
            && t < last.leaves_at()
            && last.typing == typing
            && (typing || last.text == label)
        {
            if typing {
                last.text.push_str(&label);
            } else {
                last.count += 1;
            }
            last.last = t;
            return;
        }
        self.caps.push(Cap {
            id: self.next,
            text: label,
            typing,
            count: 1,
            start: t,
            last: t,
            pushed_out: None,
        });
        self.next += 1;
        // At most SHOWN caps stay; the oldest of the rest leave now.
        let held: Vec<usize> = (0..self.caps.len())
            .filter(|&i| t < self.caps[i].leaves_at())
            .collect();
        for &i in &held[..held.len().saturating_sub(SHOWN)] {
            self.caps[i].pushed_out = Some(t);
        }
    }

    /// Forgets the caps that have left by `t`.
    pub(crate) fn forget(&mut self, t: f64) {
        self.caps.retain(|cap| t - cap.leaves_at() < FADE);
    }

    /// The caps held at `t` (shown and not leaving), oldest first.
    pub(crate) fn held(&self, t: f64) -> Vec<&Cap> {
        self.caps
            .iter()
            .filter(|cap| cap.start <= t && t < cap.leaves_at())
            .collect()
    }

    /// The caps drawn at `t`, leaving ones included, with how they look, oldest first.
    pub(crate) fn drawn(&self, t: f64) -> Vec<(&Cap, CapLook)> {
        self.caps
            .iter()
            .filter_map(|cap| cap.look(t).map(|look| (cap, look)))
            .collect()
    }
}

/// Each cap's distance from the window's edge in `corner` (its top in a top corner, its bottom
/// in a bottom one), given each cap's slot, oldest first: the oldest cap is the top one, so in
/// a bottom corner the newest sits on the margin and pushes the others up.
pub(crate) fn stack_offsets(corner: Corner, slots: &[f32]) -> Vec<f32> {
    let step = CAP_HEIGHT + GAP;
    let mut offsets = vec![0.0; slots.len()];
    let mut edge = MARGIN;
    let order: Vec<usize> = if corner.is_top() {
        (0..slots.len()).collect()
    } else {
        (0..slots.len()).rev().collect()
    };
    for i in order {
        offsets[i] = edge;
        edge += step * slots[i];
    }
    offsets
}

/// A press's ripple.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ripple {
    id: u64,
    at: Point<Pixels>,
    start: f64,
}

/// How a ripple draws at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RippleLook {
    /// Its radius, logical pixels.
    pub(crate) radius: f32,
    /// Its opacity.
    pub(crate) opacity: f32,
}

/// How a ripple draws `age` seconds after its press: it grows to its rest radius, then expands
/// and fades out, gone after [`RIPPLE_LIFE`].
pub(crate) fn ripple_look(age: f64) -> Option<RippleLook> {
    if !(0.0..RIPPLE_LIFE).contains(&age) {
        return None;
    }
    if age < RIPPLE_GROW {
        let grown = ease_out(age / RIPPLE_GROW) as f32;
        return Some(RippleLook {
            radius: RIPPLE_RADIUS * (RIPPLE_START + (1.0 - RIPPLE_START) * grown),
            opacity: 1.0,
        });
    }
    let x = (age - RIPPLE_GROW) / (RIPPLE_LIFE - RIPPLE_GROW);
    Some(RippleLook {
        radius: RIPPLE_RADIUS * (1.0 + (RIPPLE_END - 1.0) * ease_out(x) as f32),
        opacity: 1.0 - smoothstep(x) as f32,
    })
}

fn srgb_to_linear(channel: u8) -> f64 {
    let c = channel as f64 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// The mean relative luminance of the frame where the first cap of `corner` goes (`window` in
/// logical pixels, `scale` device pixels per logical pixel), or `None` where the frame is mostly
/// transparent.
pub(crate) fn corner_luminance(
    image: &RgbaImage,
    corner: Corner,
    window: Size<Pixels>,
    scale: f32,
) -> Option<f32> {
    let (w, h) = (f32::from(window.width), f32::from(window.height));
    let width = SAMPLE_WIDTH.min(w - 2.0 * MARGIN).max(1.0);
    let x = match corner.align() {
        Align::Start => MARGIN,
        Align::Center => (w - width) / 2.0,
        Align::End => w - MARGIN - width,
    };
    let y = if corner.is_top() {
        MARGIN
    } else {
        h - MARGIN - CAP_HEIGHT
    };
    let device = |v: f32, limit: u32| ((v * scale).round().max(0.0) as u32).min(limit);
    let (left, right) = (device(x, image.width()), device(x + width, image.width()));
    let (top, bottom) = (
        device(y, image.height()),
        device(y + CAP_HEIGHT, image.height()),
    );
    let (mut luminance, mut alpha, mut count) = (0.0, 0.0, 0usize);
    for py in top..bottom {
        for px in left..right {
            let [r, g, b, a] = image.get_pixel(px, py).0;
            let a = a as f64 / 255.0;
            luminance += a
                * (0.2126 * srgb_to_linear(r)
                    + 0.7152 * srgb_to_linear(g)
                    + 0.0722 * srgb_to_linear(b));
            alpha += a;
            count += 1;
        }
    }
    (count > 0 && alpha / count as f64 >= 0.5).then(|| (luminance / alpha) as f32)
}

/// Whether caps in `theme` are dark, over a frame of this luminance where they go.
pub(crate) fn caps_are_dark(theme: KeysTheme, luminance: Option<f32>) -> bool {
    match theme {
        KeysTheme::Dark => true,
        KeysTheme::Light => false,
        KeysTheme::Auto => luminance.is_none_or(|luminance| luminance < LIGHT_BACKGROUND),
    }
}

/// The caps' fixed screencast colors, rune's: independent of the app's theme by design.
struct CapColors {
    fill: Hsla,
    border: Hsla,
    ink: Hsla,
    shadow: Hsla,
}

impl CapColors {
    fn new(dark: bool) -> Self {
        // Rune's oklch greys in sRGB: a face of L 0.22 (#1b1b1b) or 0.99 (#fcfcfc) at 96 %,
        // a hairline of white at 16 % or black at 12 %, white or L 0.2 (#161616) text, and a
        // black shadow at 40 % or 18 %.
        if dark {
            CapColors {
                fill: rgba(0x1b1b1bf5).into(),
                border: hsla(0., 0., 1., 0.16),
                ink: hsla(0., 0., 1., 1.),
                shadow: hsla(0., 0., 0., 0.4),
            }
        } else {
            CapColors {
                fill: rgba(0xfcfcfcf5).into(),
                border: hsla(0., 0., 0., 0.12),
                ink: rgba(0x161616ff).into(),
                shadow: hsla(0., 0., 0., 0.18),
            }
        }
    }
}

/// The overlay's state, drawn over the app: its caps and ripples, at the virtual clock's time.
pub(crate) struct OverlayLayer {
    options: Overlay,
    keycaps: Keycaps,
    ripples: Vec<Ripple>,
    /// The virtual clock's time the layer draws, seconds.
    now: f64,
    /// Whether the caps are dark, as [`caps_are_dark`] decided when the first of them came.
    dark: bool,
    /// The caps' font family, once resolved.
    family: Option<SharedString>,
    next_ripple: u64,
    /// What the layer drew last, rounded finer than a pixel can show: while it stays the
    /// same (caps at rest, nothing moving) the layer asks for no frames.
    picture: Vec<(u64, i32, i32, i32)>,
}

impl OverlayLayer {
    pub(crate) fn new(options: Overlay) -> Self {
        OverlayLayer {
            options,
            keycaps: Keycaps::default(),
            ripples: Vec::new(),
            now: 0.0,
            dark: caps_are_dark(options.keys_theme, None),
            family: None,
            next_ripple: 0,
            picture: Vec::new(),
        }
    }

    pub(crate) fn set_options(&mut self, options: Overlay) {
        if options.keys_theme != self.options.keys_theme && options.keys_theme != KeysTheme::Auto {
            self.dark = caps_are_dark(options.keys_theme, None);
        }
        self.options = options;
    }

    /// A key at `t` (see [`Keycaps::push`]).
    pub(crate) fn push_key(&mut self, t: f64, label: String, typing: bool) {
        self.keycaps.push(t, label, typing);
    }

    /// A press at `at`, at `t`.
    pub(crate) fn press(&mut self, t: f64, at: Point<Pixels>) {
        self.ripples.push(Ripple {
            id: self.next_ripple,
            at,
            start: t,
        });
        self.next_ripple += 1;
    }

    pub(crate) fn set_dark(&mut self, dark: bool) {
        self.dark = dark;
    }

    /// Whether any cap is drawn at `t`, leaving ones included.
    pub(crate) fn caps_drawn(&self, t: f64) -> bool {
        self.options.keys.is_some() && !self.keycaps.drawn(t).is_empty()
    }

    /// The caps held at `t`, oldest first.
    pub(crate) fn labels(&self, t: f64) -> Vec<String> {
        self.keycaps.held(t).iter().map(|cap| cap.label()).collect()
    }

    /// What the layer draws at `t`, each cap's and ripple's look rounded finer than a
    /// pixel shows (a thousandth of scale and slot, a 255th of opacity, a hundredth of a
    /// pixel of radius).
    fn picture(&self, t: f64) -> Vec<(u64, i32, i32, i32)> {
        let round = |value: f32, steps: f32| (value * steps).round() as i32;
        let mut picture = Vec::new();
        if self.options.keys.is_some() {
            for (cap, look) in self.keycaps.drawn(t) {
                picture.push((
                    cap.id,
                    round(look.scale, 1000.),
                    round(look.opacity, 255.),
                    round(look.slot, 1000.),
                ));
            }
        }
        if self.options.pointer {
            for ripple in &self.ripples {
                if let Some(look) = ripple_look(t - ripple.start) {
                    picture.push((
                        u64::MAX - ripple.id,
                        round(look.radius, 100.),
                        round(look.opacity, 255.),
                        0,
                    ));
                }
            }
        }
        picture
    }

    /// Moves the layer to `t`; whether what it draws changed, so it has to draw again.
    pub(crate) fn advance(&mut self, t: f64) -> bool {
        if t == self.now {
            return false;
        }
        self.now = t;
        self.keycaps.forget(t);
        self.ripples.retain(|ripple| t - ripple.start < RIPPLE_LIFE);
        let picture = self.picture(t);
        let changed = picture != self.picture;
        self.picture = picture;
        changed
    }

    /// Figtree, the sans-serif face Rustryx bundles, where the app registered it (every app
    /// that calls `rustryx::init` does); otherwise GPUI's system UI font, which every text system
    /// has. Never a family the text system lacks: GPUI panics on those.
    fn family(&mut self, cx: &App) -> SharedString {
        self.family
            .get_or_insert_with(|| {
                if available_families(cx).contains(&FALLBACK_SANS.to_lowercase()) {
                    FALLBACK_SANS.into()
                } else {
                    SYSTEM_UI_FONT.into()
                }
            })
            .clone()
    }
}

impl Render for OverlayLayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let now = self.now;
        // Inert, with no ids, roles or listeners: never in the tree, never the pointer's
        // target. Its colors are kept in forced colors, as a screen recording would show them.
        let mut layer = div()
            .inert(true)
            .forced_color_adjust_none()
            .relative()
            .w(viewport.width)
            .h(viewport.height);
        if let Some(corner) = self.options.keys {
            let family = self.family(cx);
            let colors = CapColors::new(self.dark);
            let drawn = self.keycaps.drawn(now);
            let slots: Vec<f32> = drawn.iter().map(|(_, look)| look.slot).collect();
            let offsets = stack_offsets(corner, &slots);
            for ((cap, look), offset) in drawn.into_iter().zip(offsets) {
                layer = layer.child(cap_row(corner, offset, cap.label(), look, &colors, &family));
            }
        }
        if self.options.pointer {
            for ripple in &self.ripples {
                if let Some(look) = ripple_look(now - ripple.start) {
                    layer = layer.child(ripple_ring(ripple.at, look));
                }
            }
        }
        layer
    }
}

/// One cap, in a row across the window placed `offset` from the edge of `corner`.
fn cap_row(
    corner: Corner,
    offset: f32,
    label: String,
    look: CapLook,
    colors: &CapColors,
    family: &SharedString,
) -> impl IntoElement {
    let cap = div()
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(9.))
        .border_1()
        .border_color(colors.border)
        .bg(colors.fill)
        .shadow(vec![BoxShadow {
            color: colors.shadow,
            offset: point(px(0.), px(4.)),
            blur_radius: px(14.),
            spread_radius: px(0.),
            inset: false,
        }])
        .font_family(family.clone())
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(18.))
        .line_height(px(24.))
        .text_color(colors.ink)
        .whitespace_nowrap()
        .opacity(look.opacity)
        .scale(look.scale)
        .child(label);
    // Physical insets, so the caps stay in the named corner whatever the reading direction.
    let row = div().absolute().left_0().right_0().flex();
    let row = if corner.is_top() {
        row.top(px(offset))
    } else {
        row.bottom(px(offset))
    };
    let row = match corner.align() {
        Align::Start => row.pl(px(MARGIN)),
        Align::Center => row.justify_center(),
        Align::End => row.pr(px(MARGIN)).justify_end(),
    };
    row.child(cap)
}

/// A press's ripple: mid grey with a white rim and a dark halo, which reads over light and
/// dark apps alike (rune's).
fn ripple_ring(at: Point<Pixels>, look: RippleLook) -> impl IntoElement {
    let radius = px(look.radius);
    div()
        .absolute()
        .left(at.x - radius)
        .top(at.y - radius)
        .size(radius * 2.)
        .rounded_full()
        .bg(rgba(0x6363634d))
        .border_2()
        .border_color(hsla(0., 0., 1., 0.95))
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.55),
            offset: point(px(0.), px(0.)),
            blur_radius: px(6.),
            spread_radius: px(0.),
            inset: false,
        }])
        .opacity(look.opacity)
}

/// The window's root view in a headless run: the app's root view, and the overlay over it.
pub(crate) struct HarnessRoot {
    pub(crate) app: AnyView,
    pub(crate) layer: Entity<OverlayLayer>,
}

impl Render for HarnessRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Harness {
            app: self.app.clone().into_any_element(),
            layer: Some(self.layer.clone().into_any_element()),
        }
    }
}

/// Lays the app out as the window's root (this element's layout is the app's own, so the
/// window stretches it to fill as it would with no harness), then draws the overlay as a
/// deferred draw of the highest priority, above the app's own deferred draws.
struct Harness {
    app: AnyElement,
    layer: Option<AnyElement>,
}

impl Element for Harness {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.app.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.app.prepaint(window, cx);
        if let Some(mut layer) = self.layer.take() {
            let viewport = window.viewport_size();
            layer.layout_as_root(viewport.into(), window, cx);
            window.defer_draw(layer, Point::default(), usize::MAX, None);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.app.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{OperatingSystem, size};
    use image::Rgba;

    use super::*;

    fn press(caps: &mut Keycaps, t: f64, keystrokes: &str) {
        for source in keystrokes.split(' ') {
            let keystroke = Keystroke::parse_with_os(source, OperatingSystem::Windows).unwrap();
            let (label, typing) = keystroke_cap(&keystroke);
            caps.push(t, label, typing);
        }
    }

    fn typed(caps: &mut Keycaps, t: f64, text: &str) {
        caps.push(t, text.to_string(), true);
    }

    fn labels(caps: &Keycaps, t: f64) -> Vec<String> {
        caps.held(t).iter().map(|cap| cap.label()).collect()
    }

    fn cap(keystroke: &str) -> (String, bool) {
        keystroke_cap(&Keystroke::parse_with_os(keystroke, OperatingSystem::Windows).unwrap())
    }

    // Rune: "bursts of typing share one cap and chords get their own".
    #[test]
    fn bursts_of_typing_share_one_cap_and_chords_get_their_own() {
        let mut k = Keycaps::default();
        for (i, c) in "Hi there".chars().enumerate() {
            typed(&mut k, 0.1 * i as f64, &c.to_string());
        }
        assert_eq!(labels(&k, 0.8), ["Hi there"]);
        press(&mut k, 0.9, "cmd-k");
        typed(&mut k, 1.0, "x");
        assert_eq!(
            labels(&k, 1.0),
            ["Hi there", "⌘K", "x"],
            "a chord ends the burst"
        );
        // A pause longer than the burst starts a new cap, and the oldest leaves early.
        typed(&mut k, 2.1, "y");
        assert_eq!(labels(&k, 2.1), ["⌘K", "x", "y"], "at most three show");
        assert!(
            labels(&k, 4.1).is_empty(),
            "every cap fades once its hold ends"
        );
        // Typed keys join the same burst as typed text.
        let mut k = Keycaps::default();
        press(&mut k, 0.0, "h i");
        typed(&mut k, 0.2, " there");
        press(&mut k, 0.3, "shift-a");
        assert_eq!(labels(&k, 0.3), ["hi thereA"]);
    }

    // Rune: "repeated chords count and named keys use glyphs".
    #[test]
    fn repeated_chords_count_and_named_keys_use_glyphs() {
        let mut k = Keycaps::default();
        for i in 0..3 {
            press(&mut k, 0.2 * i as f64, "down");
        }
        press(&mut k, 0.6, "shift-tab");
        press(&mut k, 0.7, "ctrl-alt-shift-cmd-space");
        assert_eq!(labels(&k, 0.7), ["↓ ×3", "⇧⇥", "⌃⌥⇧⌘␣"]);
        press(&mut k, 0.8, "escape enter");
        assert_eq!(labels(&k, 0.8), ["⌃⌥⇧⌘␣", "⎋", "↩"]);
        // Keys pressed together in one step count too.
        let mut k = Keycaps::default();
        press(&mut k, 0.0, "down down down");
        assert_eq!(labels(&k, 0.0), ["↓ ×3"]);
        // A different chord, or the same one after a pause, starts a cap of its own.
        press(&mut k, 0.5, "up");
        assert_eq!(labels(&k, 1.4), ["↓ ×3", "↑"]);
        press(&mut k, 1.6, "up");
        assert_eq!(labels(&k, 1.6), ["↑", "↑"]);
    }

    #[test]
    fn modifiers_show_in_apples_order_and_keys_title_case() {
        assert_eq!(cap("shift-cmd-alt-ctrl-x").0, "⌃⌥⇧⌘X");
        assert_eq!(cap("cmd-shift-p").0, "⇧⌘P");
        assert_eq!(cap("ctrl-a"), ("⌃A".into(), false));
        assert_eq!(cap("alt-f12").0, "⌥F12");
        assert_eq!(cap("f5").0, "F5");
        assert_eq!(cap("fn-left").0, "fn←");
        assert_eq!(cap("cmd-backspace").0, "⌘⌫");
        assert_eq!(cap("cmd-delete").0, "⌘⌦");
        assert_eq!(cap("pageup").0, "⇞");
        assert_eq!(cap("home").0, "↖");
        assert_eq!(cap("ctrl-space").0, "⌃␣");
        assert_eq!(cap("capslock").0, "Capslock");
        // A modifier on its own shows its glyph.
        assert_eq!(cap("shift"), ("⇧".into(), false));
        assert_eq!(cap("cmd-shift"), ("⇧⌘".into(), false));
        assert_eq!(
            modifier_glyphs(&Modifiers {
                control: true,
                platform: true,
                ..Modifiers::default()
            }),
            "⌃⌘"
        );
        assert_eq!(
            (title_case("ı"), title_case("ß"), title_case("capslock")),
            ("ı".into(), "ß".into(), "Capslock".into())
        );
    }

    #[test]
    fn plain_keys_are_typing() {
        assert_eq!(cap("a"), ("a".into(), true));
        assert_eq!(
            cap("A"),
            ("A".into(), true),
            "a capital is shift and the letter"
        );
        assert_eq!(cap("shift-a"), ("A".into(), true));
        assert_eq!(cap("space"), (" ".into(), true));
        assert_eq!(cap("shift-1->!"), ("!".into(), true), "what the key typed");
        assert_eq!(
            cap("shift-1"),
            ("⇧1".into(), false),
            "shift and a digit: the keys"
        );
        assert_eq!(
            cap("enter"),
            ("↩".into(), false),
            "named keys aren't typing"
        );
        assert_eq!(cap("alt-a"), ("⌥A".into(), false), "nor are chords");
    }

    // Rune: "long typing elides its start and spaces alone show as glyphs".
    #[test]
    fn long_typing_elides_its_start_and_spaces_alone_show_as_glyphs() {
        let mut k = Keycaps::default();
        for (i, c) in "the quick brown fox jumps over".chars().enumerate() {
            typed(&mut k, 0.05 * i as f64, &c.to_string());
        }
        assert_eq!(labels(&k, 1.5), ["…ck brown fox jumps over"]);
        let mut k = Keycaps::default();
        press(&mut k, 0.0, "space space");
        assert_eq!(labels(&k, 0.0), ["␣␣"]);
        let mut k = Keycaps::default();
        typed(&mut k, 0.0, "a\tb\n");
        assert_eq!(labels(&k, 0.0), ["a⇥b↩"]);
    }

    #[test]
    fn caps_spring_in_hold_and_fade_out() {
        let mut k = Keycaps::default();
        press(&mut k, 1.0, "down");
        let cap = k.caps[0].clone();
        assert_eq!(cap.look(0.9), None, "not before its key");
        let arriving = cap.look(1.0).unwrap();
        assert_eq!(
            (arriving.scale, arriving.opacity, arriving.slot),
            (0.85, 0.0, 1.0)
        );
        // It springs in, overshooting a little, and has settled within half a second.
        let peak = (1..=30)
            .map(|frame| cap.look(1.0 + frame as f64 / 60.0).unwrap().scale)
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak < 1.01, "{peak}");
        let settled = cap.look(1.5).unwrap();
        assert!((settled.scale - 1.0).abs() < 0.002, "{settled:?}");
        assert_eq!((settled.opacity, settled.slot), (1.0, 1.0));
        // It holds 1.5 s after its key, then fades out and gives up its slot.
        assert_eq!(cap.leaves_at(), 2.5);
        let held = cap.look(2.49).unwrap();
        assert_eq!((held.opacity, held.slot), (1.0, 1.0));
        let leaving = cap.look(2.5 + FADE / 2.0).unwrap();
        assert!(
            leaving.opacity > 0.0 && leaving.opacity < 1.0,
            "{leaving:?}"
        );
        assert!((leaving.slot - 0.5).abs() < 1e-6, "{leaving:?}");
        assert_eq!(cap.look(2.5 + FADE + 1e-9), None, "gone once it has faded");
        assert!(k.held(2.5).is_empty() && !k.drawn(2.5).is_empty());
        k.forget(2.5 + FADE + 1e-9);
        assert!(k.caps.is_empty());

        // Each key held a cap longer: a burst stays 1.5 s after its last key.
        let mut k = Keycaps::default();
        typed(&mut k, 0.0, "a");
        typed(&mut k, 0.9, "b");
        assert_eq!(k.caps[0].leaves_at(), 2.4);
        assert_eq!(labels(&k, 2.3), ["ab"]);

        // A fourth cap pushes the oldest out at once; it still fades out.
        let mut k = Keycaps::default();
        for (t, key) in [(0.0, "a"), (0.1, "b"), (0.2, "c"), (0.3, "d")] {
            press(&mut k, t, &format!("ctrl-{key}"));
        }
        assert_eq!(labels(&k, 0.3), ["⌃B", "⌃C", "⌃D"]);
        assert_eq!(k.caps[0].leaves_at(), 0.3);
        assert_eq!(k.drawn(0.3 + FADE / 2.0).len(), 4);
        assert_eq!(k.drawn(0.3 + FADE + 1e-9).len(), 3);
    }

    #[test]
    fn the_layer_asks_for_frames_only_while_something_moves() {
        let mut layer = OverlayLayer::new(Overlay {
            keys: Some(Corner::BottomLeft),
            keys_theme: KeysTheme::Dark,
            pointer: true,
        });
        assert!(!layer.advance(0.1), "nothing to draw");
        layer.push_key(0.1, "a".into(), true);
        assert!(layer.advance(0.1 + 1.0 / 60.0), "a cap springs in");
        // At rest between its spring and its fade, the cap draws the same every frame.
        assert!(layer.advance(1.0));
        assert!(!layer.advance(1.0 + 1.0 / 60.0));
        assert!(!layer.advance(1.5));
        assert!(layer.advance(1.65), "it fades out");
        layer.press(1.7, point(px(10.), px(10.)));
        assert!(layer.advance(1.7 + 1.0 / 60.0), "a ripple moves");
        assert!(layer.advance(2.3), "and is gone");
        assert!(!layer.advance(2.4));
        assert!(layer.picture.is_empty());
    }

    #[test]
    fn caps_stack_from_their_corner() {
        let step = CAP_HEIGHT + GAP;
        // In a bottom corner the newest sits on the margin, the older ones above it.
        assert_eq!(
            stack_offsets(Corner::BottomLeft, &[1.0, 1.0, 1.0]),
            [MARGIN + 2.0 * step, MARGIN + step, MARGIN]
        );
        // In a top corner the oldest sits on the margin; as it leaves, the rest slide up.
        assert_eq!(
            stack_offsets(Corner::TopRight, &[0.5, 1.0]),
            [MARGIN, MARGIN + 0.5 * step]
        );
    }

    #[test]
    fn a_ripple_grows_then_expands_and_fades_out() {
        let start = ripple_look(0.0).unwrap();
        assert_eq!(start.opacity, 1.0);
        assert!((start.radius - RIPPLE_RADIUS * RIPPLE_START).abs() < 1e-4);
        let rest = ripple_look(RIPPLE_GROW).unwrap();
        assert!((rest.radius - RIPPLE_RADIUS).abs() < 1e-4 && rest.opacity == 1.0);
        let fading = ripple_look(0.3).unwrap();
        assert!(fading.radius > RIPPLE_RADIUS && fading.radius < RIPPLE_RADIUS * RIPPLE_END);
        assert!(fading.opacity > 0.0 && fading.opacity < 1.0);
        let late = ripple_look(0.49).unwrap();
        assert!(late.opacity < 0.01, "{late:?}");
        assert_eq!(ripple_look(RIPPLE_LIFE), None);
        assert_eq!(ripple_look(-0.01), None);
    }

    #[test]
    fn auto_caps_follow_the_frame_where_they_go() {
        let window = size(px(320.), px(200.));
        let frame = |color: [u8; 4]| RgbaImage::from_pixel(640, 400, Rgba(color));
        let white = corner_luminance(&frame([255, 255, 255, 255]), Corner::TopRight, window, 2.0);
        assert!((white.unwrap() - 1.0).abs() < 1e-4);
        assert!(
            !caps_are_dark(KeysTheme::Auto, white),
            "light caps over a light frame"
        );
        let black = corner_luminance(&frame([0, 0, 0, 255]), Corner::Bottom, window, 2.0);
        assert!(
            caps_are_dark(KeysTheme::Auto, black),
            "dark caps over a dark frame"
        );
        let clear = corner_luminance(&frame([255, 255, 255, 0]), Corner::BottomLeft, window, 2.0);
        assert_eq!(clear, None);
        assert!(
            caps_are_dark(KeysTheme::Auto, clear),
            "dark where the frame is transparent"
        );
        assert!(caps_are_dark(KeysTheme::Dark, white));
        assert!(!caps_are_dark(KeysTheme::Light, black));
        // Only where the caps go: a frame dark at the bottom left and light elsewhere.
        let mut split = frame([255, 255, 255, 255]);
        for y in 200..400 {
            for x in 0..640 {
                split.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        let bottom_left = corner_luminance(&split, Corner::BottomLeft, window, 2.0);
        let top_left = corner_luminance(&split, Corner::TopLeft, window, 2.0);
        assert!(caps_are_dark(KeysTheme::Auto, bottom_left));
        assert!(!caps_are_dark(KeysTheme::Auto, top_left));
    }

    #[test]
    fn corners_and_themes_parse() {
        assert_eq!("top-right".parse::<Corner>().unwrap(), Corner::TopRight);
        assert_eq!("Bottom".parse::<Corner>().unwrap(), Corner::Bottom);
        assert!("middle".parse::<Corner>().is_err());
        for (name, corner) in Corner::ALL {
            assert_eq!(corner.name(), name);
        }
        assert_eq!("auto".parse::<KeysTheme>().unwrap(), KeysTheme::Auto);
        assert_eq!("light".parse::<KeysTheme>().unwrap(), KeysTheme::Light);
        assert_eq!("dark".parse::<KeysTheme>().unwrap(), KeysTheme::Dark);
        assert!("blue".parse::<KeysTheme>().is_err());
    }
}
