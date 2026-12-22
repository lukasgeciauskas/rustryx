//! Materials a theme can give a component: a metal edge ([`Metal`]), smoked glass
//! ([`Glass`]) and a field on a line ([`line_field`]).
//!
//! None of the published themes uses them, and a theme without these rules draws as it
//! always has. An app adds them to its theme with [`crate::Theme::with_rules`]:
//!
//! ```
//! use rustryx_theme::material::{FIELDS, FLOATING, Glass, line_field};
//! use gpui::{rgb, white};
//!
//! let theme = rustryx_theme::Theme::default()
//!     .with_rules(Glass::obsidian().rules(FLOATING))
//!     .with_rules(line_field(FIELDS, rgb(0x0a0a0a).into(), rgb(0x666666).into(), white()));
//! # let _ = theme;
//! ```
//!
//! or draws them on an element of its own with [`crate::ThemeStyled::metal`] and
//! [`crate::ThemeStyled::glass`].

use std::borrow::Cow;

use gpui::{
    AbsoluteLength, Background, BoxShadow, Edges, Fill, Hsla, Pixels, hsla, linear_color_stop,
    linear_gradient_stops, point, px,
};

use crate::types::{ComponentRule, Declaration, Shadow, StyleProp, TokenValue};

/// Light on a metal edge: one color at up to five strengths along a line, the way a brushed
/// edge catches light unevenly. A gradient border or fill, never a texture.
///
/// ```
/// use gpui::{Styled as _, div, px};
/// use rustryx_theme::ThemeStyled as _;
/// use rustryx_theme::material::Metal;
///
/// // A 2 px metal border, and a 1 px metal rule.
/// let card = div().metal(Metal::VERTICAL, px(2.));
/// let rule = div().h(px(1.)).w_full().bg(Metal::RULE);
/// # let _ = (card, rule);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metal {
    /// The gradient line's angle in degrees, as CSS measures it (180 runs downward).
    pub angle: f32,
    /// The light's color.
    pub color: Hsla,
    /// Each stop's opacity, and its place along the line from 0 to 1.
    pub stops: [(f32, f32); 5],
}

const WHITE: Hsla = hsla(0., 0., 1., 1.);

impl Metal {
    /// The edge of an upright part: a shell's side, a card.
    pub const VERTICAL: Metal = Metal::white(
        180.,
        [
            (0.14, 0.),
            (0.28, 0.16),
            (0.17, 0.36),
            (0.12, 0.64),
            (0.15, 1.),
        ],
    );
    /// [`Metal::VERTICAL`] catching the light lower down, for a neighbor that should not
    /// look stamped from the same sheet.
    pub const VERTICAL_LOW: Metal = Metal::white(
        180.,
        [
            (0.12, 0.),
            (0.12, 0.38),
            (0.22, 0.64),
            (0.13, 0.86),
            (0.11, 1.),
        ],
    );
    /// The edge of a lying part: a top bar's bottom, a bottom bar's top.
    pub const HORIZONTAL: Metal = Metal::white(
        90.,
        [
            (0.13, 0.),
            (0.26, 0.22),
            (0.16, 0.46),
            (0.12, 0.75),
            (0.11, 1.),
        ],
    );
    /// A rule between sections, brighter where the heading starts.
    pub const RULE: Metal = Metal::white(
        90.,
        [(0.20, 0.), (0.13, 0.3), (0.10, 1.), (0.10, 1.), (0.10, 1.)],
    );
    /// The frame of a floating surface, lit from its top left corner.
    pub const FRAME: Metal = Metal::white(
        140.,
        [
            (0.32, 0.),
            (0.17, 0.22),
            (0.13, 0.55),
            (0.18, 1.),
            (0.18, 1.),
        ],
    );

    /// White light at these opacities and places; repeat the last stop to give fewer.
    #[must_use]
    pub const fn white(angle: f32, stops: [(f32, f32); 5]) -> Self {
        Metal {
            angle,
            color: WHITE,
            stops,
        }
    }

    /// The same metal in another light: a status color, or black on a light theme.
    #[must_use]
    pub const fn lit(mut self, color: Hsla) -> Self {
        self.color = color;
        self
    }

    /// The same metal with every opacity times `amount`, at most opaque.
    #[must_use]
    pub fn strength(mut self, amount: f32) -> Self {
        for (opacity, _) in &mut self.stops {
            *opacity = (*opacity * amount).clamp(0., 1.);
        }
        self
    }

    /// The gradient, to fill or border with.
    #[must_use]
    pub fn background(self) -> Background {
        linear_gradient_stops(
            self.angle,
            self.stops
                .map(|(opacity, place)| linear_color_stop(self.color.opacity(opacity), place)),
        )
    }

    /// A border of this metal, `width` wide on every side.
    #[must_use]
    pub fn border(self, width: Pixels) -> [Declaration; 2] {
        [
            Declaration::Style(StyleProp::BorderWidth(width.into())),
            Declaration::Style(StyleProp::BorderGradient(self.background())),
        ]
    }
}

impl From<Metal> for Background {
    fn from(metal: Metal) -> Self {
        metal.background()
    }
}

impl From<Metal> for Fill {
    fn from(metal: Metal) -> Self {
        metal.background().into()
    }
}

/// Smoked glass: a fill that lets a little of the blurred page through, a metal frame, a
/// light line along the inner top edge and a dark one along the inner bottom.
#[derive(Clone, Debug)]
pub struct Glass {
    /// The glass itself, which wants some transparency for the blur to show.
    pub fill: Hsla,
    /// How far what is behind is blurred.
    pub blur: Pixels,
    /// How much color what is behind keeps (1 is all of it, more is richer).
    pub saturate: f32,
    /// The frame's metal.
    pub frame: Metal,
    /// The frame's width.
    pub frame_width: Pixels,
    /// The lines inside the top and the bottom edge.
    pub bevel: (Hsla, Hsla),
    /// The corners; `None` leaves the component's own.
    pub radius: Option<AbsoluteLength>,
    /// The shadow around it; `None` leaves the component's own.
    pub shadow: Option<Vec<BoxShadow>>,
    /// The text on it. A tooltip and a toast otherwise write in the page's color, their own
    /// surfaces being the inverse of it.
    pub text: Option<Hsla>,
}

impl Glass {
    /// Obsidian's floating surface: nearly black, blurred 18 px, square, in the
    /// [`Metal::FRAME`] and over a deep, soft shadow.
    #[must_use]
    pub fn obsidian() -> Self {
        let black = hsla(0., 0., 0., 1.);
        Glass {
            fill: hsla(0., 0., 9. / 255., 0.94),
            blur: px(18.),
            saturate: 1.4,
            frame: Metal::FRAME,
            frame_width: px(1.),
            bevel: (WHITE.opacity(0.07), black.opacity(0.6)),
            radius: Some(px(0.).into()),
            shadow: Some(vec![BoxShadow {
                color: black.opacity(0.6),
                offset: point(px(0.), px(16.)),
                blur_radius: px(40.),
                spread_radius: px(0.),
                inset: false,
            }]),
            text: Some(hsla(0., 0., 242. / 255., 1.)),
        }
    }

    /// What it declares on a surface.
    #[must_use]
    pub fn declarations(&self) -> Vec<Declaration> {
        let mut all = vec![
            StyleProp::Background(self.fill),
            StyleProp::BackdropBlur(self.blur),
            StyleProp::BackdropSaturate(self.saturate),
        ];
        all.extend(self.radius.map(StyleProp::Radius));
        all.extend(
            self.shadow
                .clone()
                .map(|layers| StyleProp::Shadow(Shadow(Cow::Owned(layers)))),
        );
        all.extend(self.text.map(StyleProp::TextColor));
        all.push(StyleProp::Bevel(self.bevel.0, self.bevel.1));
        all.into_iter()
            .map(Declaration::Style)
            .chain(self.frame.border(self.frame_width))
            .collect()
    }

    /// Rules that make every one of `targets` this glass, in both modes. [`FLOATING`] is
    /// every floating surface of the library.
    #[must_use]
    pub fn rules(&self, targets: &[&'static str]) -> Vec<ComponentRule> {
        rules(targets, &self.declarations())
    }
}

/// The theming targets of the floating surfaces: dialogs (the command palette and alerts
/// among them), popovers (dropdown menus and suggestion lists among them), menus, sheets,
/// toasts, tooltips and the charts' tooltip.
pub const FLOATING: &[&str] = &[
    "dialog",
    "drawer",
    "bottom-sheet",
    "popover",
    "hover-card",
    "context-menu",
    "submenu",
    "selector-popup",
    "multi-selector-popup",
    "complex-selector-popup",
    "top-nav-mega-menu-panel",
    "toast",
    "tooltip",
    "chart-tooltip",
];

/// The theming targets of the text fields and the pickers that look like one.
pub const FIELDS: &[&str] = &[
    "text-input",
    "number-input",
    "text-area",
    "selector",
    "multi-selector",
    "complex-selector",
    "typeahead",
    "tokenizer",
    "date-input",
    "date-range-input",
    "time-input",
];

/// Rules that turn `targets` into fields on a line: a square well of `fill` with no box, a
/// 1 px bottom line in `line`, which thickens under the pointer and turns to `focus` when
/// the field is focused. A field with an error or a warning keeps its status color.
///
/// `line` should reach 3:1 on the page: it is all that says a field is there.
#[must_use]
pub fn line_field(
    targets: &[&'static str],
    fill: Hsla,
    line: Hsla,
    focus: Hsla,
) -> Vec<ComponentRule> {
    let none = AbsoluteLength::Pixels(px(0.));
    rules(
        targets,
        &[
            Declaration::Token("--color-border-emphasized".into(), TokenValue::Color(line)),
            Declaration::Token("--color-accent".into(), TokenValue::Color(focus)),
            Declaration::Style(StyleProp::Background(fill)),
            Declaration::Style(StyleProp::Radius(none)),
            Declaration::Style(StyleProp::BorderWidths(Edges {
                top: none,
                right: none,
                bottom: px(1.).into(),
                left: none,
            })),
        ],
    )
}

/// The same declarations for each target, in both modes.
#[must_use]
pub fn rules(targets: &[&'static str], declarations: &[Declaration]) -> Vec<ComponentRule> {
    targets
        .iter()
        .map(|target| ComponentRule {
            target: Cow::Borrowed(*target),
            when: Cow::Borrowed(&[]),
            state: None,
            light: Cow::Owned(declarations.to_vec()),
            dark: Cow::Owned(declarations.to_vec()),
        })
        .collect()
}
