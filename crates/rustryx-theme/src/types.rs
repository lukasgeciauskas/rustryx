//! Value types of the token surface and of theme override rules.
//!
//! Every type here can be built in a `const`, so generated themes are static
//! data, and can also be built at run time, so an app can define its own
//! theme.

use std::borrow::Cow;
use std::fmt;
use std::time::Duration;

pub use gpui::{
    AbsoluteLength, Background, BoxShadow, Edges, FontWeight, Hsla, Pixels, Point, hsla, px, rems,
};
pub use rustryx_primitives::system::ContrastPreference;

/// A `cubic-bezier(x1, y1, x2, y2)` easing curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBezier(pub f32, pub f32, pub f32, pub f32);

impl CubicBezier {
    /// The eased progress at linear progress `t` in `0..=1`.
    pub fn ease(&self, t: f32) -> f32 {
        let CubicBezier(x1, y1, x2, y2) = *self;
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let bezier = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        // Solve x(s) = t by bisection; x is monotonic for valid curves.
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        let mut s = t;
        for _ in 0..32 {
            let x = bezier(x1, x2, s);
            if (x - t).abs() < 1e-5 {
                break;
            }
            if x < t {
                low = s;
            } else {
                high = s;
            }
            s = (low + high) / 2.0;
        }
        bezier(y1, y2, s)
    }
}

/// A CSS font-family stack, first choice first.
#[derive(Clone, Debug, PartialEq)]
pub struct FontStack(pub Cow<'static, [Cow<'static, str>]>);

impl FontStack {
    /// Generic CSS families, which name no font file.
    const GENERIC: &'static [&'static str] = &[
        "-apple-system",
        "BlinkMacSystemFont",
        "system-ui",
        "ui-sans-serif",
        "ui-serif",
        "ui-monospace",
        "ui-rounded",
        "sans-serif",
        "serif",
        "monospace",
        "cursive",
        "fantasy",
    ];

    /// Every named family in order, without the generic CSS families.
    pub fn named(&self) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .map(|f| f.as_ref())
            .filter(|f| !Self::is_generic(f))
    }

    /// Whether `family` is a generic CSS family, which names no font file.
    pub fn is_generic(family: &str) -> bool {
        Self::GENERIC.contains(&family)
    }

    /// True when the stack asks for a monospace face.
    pub fn is_monospace(&self) -> bool {
        self.0
            .iter()
            .any(|f| matches!(f.as_ref(), "monospace" | "ui-monospace"))
    }
}

/// A `box-shadow`: zero or more layers, drawn in order.
#[derive(Clone, Debug)]
pub struct Shadow(pub Cow<'static, [BoxShadow]>);

impl Shadow {
    /// The layers as GPUI shadows.
    pub fn layers(&self) -> Vec<BoxShadow> {
        self.0.to_vec()
    }
}

/// A CSS keyword value, such as a border style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keyword(pub Cow<'static, str>);

/// How tightly an app lays out its controls, rows and cards: a setting the app offers (LAM
/// ASM's Settings → Display), applied over a theme by [`crate::Theme::with_density`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    /// The theme as it is.
    #[default]
    Comfortable,
    /// Controls 4 px lower (`--size-element-*`), and the spacing steps 4 and 6 one step
    /// smaller (16 px to 12, 24 px to 16 in the default scale), in both modes: tables and
    /// lists fit about a quarter more rows.
    Compact,
}

/// One type style: the size, weight, line height and letter spacing that draw together.
#[derive(Clone, Copy, Debug)]
pub struct TextStyleTokens {
    /// The font size.
    pub size: AbsoluteLength,
    /// The font weight.
    pub weight: FontWeight,
    /// Line height as a multiple of the font size.
    pub leading: f32,
    /// Letter spacing in em, CSS's `letter-spacing` (0 is normal; negative tightens).
    /// Rustryx's own token, `--text-<style>-tracking` (upstream has none): every theme
    /// leaves it at 0, and an app sets it with `Theme::with_token_values`.
    pub tracking: f32,
}

/// Any token's value, for reading and writing tokens by name.
#[derive(Clone, Debug)]
pub enum TokenValue {
    /// A color token.
    Color(Hsla),
    /// A length: sizes, spacing, radii, borders.
    Length(AbsoluteLength),
    /// A font weight.
    Weight(FontWeight),
    /// A line height, as a multiple of the font size.
    Leading(f32),
    /// A plain number, such as an opacity.
    Number(f32),
    /// A motion duration.
    Duration(Duration),
    /// A motion easing curve.
    Ease(CubicBezier),
    /// A font family stack.
    Families(FontStack),
    /// A box shadow.
    Shadow(Shadow),
    /// A CSS keyword, such as a border style.
    Keyword(Keyword),
}

impl TokenValue {
    /// The variant's name, as `Tokens::set` reports it.
    pub fn kind(&self) -> &'static str {
        match self {
            TokenValue::Color(_) => "Color",
            TokenValue::Length(_) => "Length",
            TokenValue::Weight(_) => "Weight",
            TokenValue::Leading(_) => "Leading",
            TokenValue::Number(_) => "Number",
            TokenValue::Duration(_) => "Duration",
            TokenValue::Ease(_) => "Ease",
            TokenValue::Families(_) => "Families",
            TokenValue::Shadow(_) => "Shadow",
            TokenValue::Keyword(_) => "Keyword",
        }
    }
}

/// `#RRGGBB` or `#RRGGBBAA` for a color.
pub fn hex(color: Hsla) -> String {
    let c = color.to_rgb();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    if byte(c.a) == 255 {
        format!("#{:02X}{:02X}{:02X}", byte(c.r), byte(c.g), byte(c.b))
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            byte(c.r),
            byte(c.g),
            byte(c.b),
            byte(c.a)
        )
    }
}

fn length(f: &mut fmt::Formatter<'_>, length: &AbsoluteLength) -> fmt::Result {
    match length {
        AbsoluteLength::Pixels(px) => write!(f, "{}px", f32::from(*px)),
        AbsoluteLength::Rems(rems) => write!(f, "{}rem", rems.0),
    }
}

/// CSS-like text: `#0064E0`, `16px`, `1rem`, `125ms`, `cubic-bezier(..)`.
impl fmt::Display for TokenValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenValue::Color(c) => f.write_str(&hex(*c)),
            TokenValue::Length(l) => length(f, l),
            TokenValue::Weight(w) => write!(f, "{}", w.0),
            TokenValue::Leading(v) | TokenValue::Number(v) => write!(f, "{v}"),
            TokenValue::Duration(d) => write!(f, "{}ms", d.as_secs_f64() * 1000.0),
            TokenValue::Ease(CubicBezier(a, b, c, d)) => {
                write!(f, "cubic-bezier({a}, {b}, {c}, {d})")
            }
            TokenValue::Families(stack) => {
                let names: Vec<&str> = stack.0.iter().map(|n| n.as_ref()).collect();
                f.write_str(&names.join(", "))
            }
            TokenValue::Shadow(shadow) => {
                if shadow.0.is_empty() {
                    return f.write_str("none");
                }
                for (i, layer) in shadow.0.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(
                        f,
                        "{}{}px {}px {}px {}px {}",
                        if layer.inset { "inset " } else { "" },
                        f32::from(layer.offset.x),
                        f32::from(layer.offset.y),
                        f32::from(layer.blur_radius),
                        f32::from(layer.spread_radius),
                        hex(layer.color)
                    )?;
                }
                Ok(())
            }
            TokenValue::Keyword(k) => f.write_str(&k.0),
        }
    }
}

/// Why a token could not be set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenError {
    /// No shared token has this name.
    Unknown(String),
    /// The token holds another kind of value.
    WrongKind {
        /// The token's name.
        token: String,
        /// The kind of value it holds.
        expected: &'static str,
        /// The kind of value given.
        got: &'static str,
    },
}

impl TokenError {
    /// The error for setting `token`, which holds `expected` values, to `got`.
    pub fn wrong_kind(token: &str, expected: &'static str, got: &TokenValue) -> Self {
        TokenError::WrongKind {
            token: token.to_string(),
            expected,
            got: got.kind(),
        }
    }
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenError::Unknown(name) => write!(f, "no token is named {name}"),
            TokenError::WrongKind {
                token,
                expected,
                got,
            } => write!(f, "{token} holds a {expected}, not a {got}"),
        }
    }
}

impl std::error::Error for TokenError {}

/// Light or dark: the appearance a theme's tokens are resolved in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Appearance {
    /// Light mode.
    #[default]
    Light,
    /// Dark mode.
    Dark,
}

/// The interaction state a component override applies in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleState {
    /// The pointer is over the part (`:hover`).
    Hover,
    /// The part is pressed (`:active`).
    Active,
    /// The part has keyboard focus (`:focus-visible`).
    FocusVisible,
}

/// A style a theme sets on a component part, mirroring the CSS properties
/// Astryx themes write.
#[derive(Clone, Debug)]
pub enum StyleProp {
    /// `background-color`.
    Background(Hsla),
    /// `color`.
    TextColor(Hsla),
    /// `border-color`.
    BorderColor(Hsla),
    /// `border-width`.
    BorderWidth(AbsoluteLength),
    /// `border-width` per edge. A text field whose only border is the bottom one is a
    /// field on a line: its hover and focus show on that line instead of around a box.
    BorderWidths(Edges<AbsoluteLength>),
    /// `border-style`.
    BorderStyle(Keyword),
    /// `border-radius`.
    Radius(AbsoluteLength),
    /// `padding`, per edge.
    Padding(Edges<AbsoluteLength>),
    /// Start and end padding on the inline axis.
    PaddingInline(AbsoluteLength, AbsoluteLength),
    /// Top and bottom padding.
    PaddingBlock(AbsoluteLength, AbsoluteLength),
    /// `font-family`.
    FontFamily(FontStack),
    /// `font-size`.
    FontSize(AbsoluteLength),
    /// `font-weight`.
    FontWeight(FontWeight),
    /// Line height as a multiple of the font size.
    LineHeight(f32),
    /// `height`.
    Height(AbsoluteLength),
    /// `box-shadow`.
    Shadow(Shadow),
    /// A light line inside the top edge and a dark one inside the bottom, over whatever
    /// shadow the part has.
    Bevel(Hsla, Hsla),
    /// `background` with a gradient.
    BackgroundGradient(Background),
    /// A border drawn in a gradient, over the border's whole box (CSS `border-image`, but
    /// following rounded corners). [`StyleProp::BorderColor`] after it takes it away.
    BorderGradient(Background),
    /// `backdrop-filter: blur()`.
    BackdropBlur(Pixels),
    /// `backdrop-filter: saturate()`, 1 leaving the color as it is.
    BackdropSaturate(f32),
    /// A still, soft light around the part, this far out, along this gradient.
    Glow(Pixels, Background),
    /// `opacity`.
    Opacity(f32),
}

/// One declaration of a component override: a style on the part, or a token
/// re-defined for the part and everything inside it.
#[derive(Clone, Debug)]
pub enum Declaration {
    /// A style on the part itself.
    Style(StyleProp),
    /// A token re-defined, by name, for the part and its descendants.
    Token(Cow<'static, str>, TokenValue),
}

/// A theme override for one component part (Astryx `components` entry),
/// selected the way `.astryx-<target>[data-<prop>="<value>"]` selects it.
#[derive(Clone, Debug)]
pub struct ComponentRule {
    /// The theming target, such as `button` or `segmented-control-item`.
    pub target: Cow<'static, str>,
    /// Every `(prop, value)` that must hold; a boolean state is `("selected", "true")`.
    pub when: Cow<'static, [(Cow<'static, str>, Cow<'static, str>)]>,
    /// The interaction state the rule applies in, or every state.
    pub state: Option<RuleState>,
    /// What it declares in light mode.
    pub light: Cow<'static, [Declaration]>,
    /// What it declares in dark mode.
    pub dark: Cow<'static, [Declaration]>,
}

impl ComponentRule {
    /// The declarations for one appearance.
    pub fn declarations(&self, appearance: Appearance) -> &[Declaration] {
        match appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
        }
    }

    /// True when every condition holds for a part with these `(prop, value)`s.
    pub fn matches(&self, target: &str, props: &[(&str, &str)]) -> bool {
        self.target == target
            && self
                .when
                .iter()
                .all(|(prop, value)| props.iter().any(|(p, v)| p == prop && v == value))
    }
}

/// The kind of pointer an adaptation applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// A precise pointer, such as a mouse (`pointer: fine`).
    Fine,
    /// An imprecise pointer, such as a finger (`pointer: coarse`).
    Coarse,
}

/// Upstream `widthBreakpoints`: the theme's named width points, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WidthBreakpoints {
    /// Upstream `sm`.
    pub sm: f32,
    /// Upstream `md`.
    pub md: f32,
    /// Upstream `lg`.
    pub lg: f32,
    /// Upstream `xl`.
    pub xl: f32,
    /// Upstream `2xl`.
    pub xl2: f32,
}

impl WidthBreakpoints {
    /// Upstream `DEFAULT_WIDTH_BREAKPOINTS`.
    pub const DEFAULT: WidthBreakpoints = WidthBreakpoints {
        sm: 640.,
        md: 768.,
        lg: 1024.,
        xl: 1280.,
        xl2: 1536.,
    };

    /// The point named `name` (`sm`, `md`, `lg`, `xl` or `2xl`).
    pub fn get(&self, name: &str) -> Option<f32> {
        match name {
            "sm" => Some(self.sm),
            "md" => Some(self.md),
            "lg" => Some(self.lg),
            "xl" => Some(self.xl),
            "2xl" => Some(self.xl2),
            _ => None,
        }
    }
}

impl Default for WidthBreakpoints {
    fn default() -> Self {
        WidthBreakpoints::DEFAULT
    }
}

/// The contrast preference an adaptation applies under: upstream's `contrast`
/// condition, `(prefers-contrast: ..)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContrastCondition {
    /// `more`.
    More,
    /// `less`.
    Less,
    /// `no-preference`.
    NoPreference,
}

impl ContrastCondition {
    /// Whether a reader with this `preference` matches, as the browser matches
    /// `(prefers-contrast: ..)`: each value only itself, so a `custom` preference (a forced
    /// palette that is neither high nor low) matches none of the three.
    pub fn matches(self, preference: ContrastPreference) -> bool {
        matches!(
            (self, preference),
            (ContrastCondition::More, ContrastPreference::More)
                | (ContrastCondition::Less, ContrastPreference::Less)
                | (
                    ContrastCondition::NoPreference,
                    ContrastPreference::NoPreference
                )
        )
    }

    /// The condition upstream's keyword names: `more`, `less` or `no-preference`.
    pub fn from_css_name(name: &str) -> Option<Self> {
        match name {
            "more" => Some(ContrastCondition::More),
            "less" => Some(ContrastCondition::Less),
            "no-preference" => Some(ContrastCondition::NoPreference),
            _ => None,
        }
    }
}

/// The reduced-motion preference an adaptation applies under: upstream's `motion`
/// condition, `(prefers-reduced-motion: ..)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionCondition {
    /// `reduce`.
    Reduce,
    /// `no-preference`.
    NoPreference,
}

impl MotionCondition {
    /// Whether a reader who prefers `reduced` motion matches.
    pub fn matches(self, reduced: bool) -> bool {
        match self {
            MotionCondition::Reduce => reduced,
            MotionCondition::NoPreference => !reduced,
        }
    }

    /// The condition upstream's keyword names: `reduce` or `no-preference`.
    pub fn from_css_name(name: &str) -> Option<Self> {
        match name {
            "reduce" => Some(MotionCondition::Reduce),
            "no-preference" => Some(MotionCondition::NoPreference),
            _ => None,
        }
    }
}

/// What an adaptation's condition reads: the window's width, the primary pointer, and
/// the reader's contrast and reduced-motion preferences
/// ([`rustryx_primitives::system`]). Upstream's media features, `(width ..)`,
/// `(pointer: ..)`, `(prefers-contrast: ..)` and `(prefers-reduced-motion: ..)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdaptationEnvironment {
    /// The viewport width in pixels.
    pub width: f32,
    /// The primary pointer.
    pub pointer: Pointer,
    /// The contrast preference.
    pub contrast: ContrastPreference,
    /// Whether motion should be reduced.
    pub reduced_motion: bool,
}

impl AdaptationEnvironment {
    /// A window `width` wide with `pointer`, no contrast preference and full motion.
    pub fn new(width: f32, pointer: Pointer) -> Self {
        AdaptationEnvironment {
            width,
            pointer,
            contrast: ContrastPreference::NoPreference,
            reduced_motion: false,
        }
    }
}

/// Token overrides that apply while their condition holds: upstream's adaptation
/// rules, each field the condition sets ANDed.
#[derive(Clone, Debug)]
pub struct Adaptation {
    /// The primary pointer it applies under, if it names one.
    pub pointer: Option<Pointer>,
    /// Applies when the window is narrower than this many pixels.
    pub width_below: Option<f32>,
    /// Applies when the window is at least this many pixels wide.
    pub width_at_least: Option<f32>,
    /// The contrast preference it applies under, if it names one.
    pub contrast: Option<ContrastCondition>,
    /// The reduced-motion preference it applies under, if it names one.
    pub motion: Option<MotionCondition>,
    /// The tokens it writes in light mode.
    pub light: Cow<'static, [(Cow<'static, str>, TokenValue)]>,
    /// The tokens it writes in dark mode.
    pub dark: Cow<'static, [(Cow<'static, str>, TokenValue)]>,
}

impl Adaptation {
    /// Whether every condition the adaptation sets holds in `environment`, as upstream's
    /// media query for it matches (`conditionMatchesEnvironment`).
    pub fn applies(&self, environment: &AdaptationEnvironment) -> bool {
        let width = environment.width;
        self.pointer.is_none_or(|p| p == environment.pointer)
            && self.width_below.is_none_or(|w| width < w)
            && self.width_at_least.is_none_or(|w| width >= w)
            && self
                .contrast
                .is_none_or(|c| c.matches(environment.contrast))
            && self
                .motion
                .is_none_or(|m| m.matches(environment.reduced_motion))
    }
}

/// The tempo a theme's motion plays at: what it writes to upstream's private
/// `--_astryx-motion-tempo`, which the animator reads (upstream `themeTempo`), and
/// whether the theme sets `tempo` itself (`ResolvedMotionKnobs::tempo_is_set`).
///
/// A theme whose durations come from a duration scale alone writes a tempo of 1, so
/// its springs keep their own pace (`spec:AST-108` FR5); every shipped theme plays at
/// 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MotionTempo {
    /// The tempo springs and timed motion play at: 1 is Astryx's own, 0.75 the
    /// quickest and 1.5 the slowest.
    pub tempo: f64,
    /// Whether the theme sets `tempo` itself, rather than playing at 1 by default.
    pub is_set: bool,
}

impl MotionTempo {
    /// Tempo 1, not set: a theme that sets no tempo.
    pub const DEFAULT: MotionTempo = MotionTempo {
        tempo: 1.0,
        is_set: false,
    };
}

impl Default for MotionTempo {
    fn default() -> Self {
        MotionTempo::DEFAULT
    }
}

/// Token overrides for content on an inverted surface (`MediaTheme`).
#[derive(Clone, Debug)]
pub struct SurfaceOverride {
    /// The appearance the surface forces.
    pub appearance: Appearance,
    /// The tokens re-defined on the surface, by name.
    pub tokens: Cow<'static, [(Cow<'static, str>, TokenValue)]>,
}
