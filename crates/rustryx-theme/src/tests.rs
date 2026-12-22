//! Graduated customization: app rules, token values and subtree token scopes.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AvailableSpace, Hsla, IntoElement, RenderOnce, TestAppContext, Window, div, point,
    prelude::*, px, size,
};

use crate::*;

fn red() -> Hsla {
    gpui::rgba(0xff0000ff).into()
}

/// `Tokens::set` finds a name in the sorted `Tokens::NAMES` (since 2026-12-08, in place of one
/// `match` on every name), and `Tokens::get` too (since 2026-12-10): every token is reached,
/// each takes only its own kind, and a name that is no token is refused and reads as nothing.
#[test]
fn every_token_is_set_by_its_name_and_only_with_its_kind() {
    assert!(
        Tokens::NAMES.windows(2).all(|pair| pair[0] < pair[1]),
        "NAMES is sorted, which the binary search needs"
    );
    let mut tokens = Theme::default().dark.clone();
    let reference = Theme::default().light.clone();
    for name in Tokens::NAMES {
        let value = reference.get(name).expect("every name reads");
        tokens.set(name, value.clone()).expect("every name sets");
        assert_eq!(
            format!("{:?}", tokens.get(name)),
            format!("{:?}", Some(&value)),
            "{name} took its value"
        );
        let other = if matches!(value, TokenValue::Color(_)) {
            TokenValue::Length(gpui::AbsoluteLength::Pixels(px(1.)))
        } else {
            TokenValue::Color(red())
        };
        let got = other.kind();
        assert_eq!(
            tokens.set(name, other),
            Err(TokenError::WrongKind {
                token: name.to_string(),
                expected: value.kind(),
                got,
            }),
            "{name} takes only its kind"
        );
    }
    for name in [
        "",
        "--color-accent-",
        "--zzz",
        "color-accent",
        "--Color-accent",
    ] {
        assert_eq!(
            tokens.set(name, TokenValue::Color(red())),
            Err(TokenError::Unknown(name.to_string()))
        );
        assert!(tokens.get(name).is_none(), "{name:?} reads as nothing");
    }
}

#[test]
fn app_rules_apply_after_theme_rules() {
    let rule = ComponentRule {
        target: Cow::Borrowed("button"),
        when: Cow::Borrowed(&[(Cow::Borrowed("variant"), Cow::Borrowed("primary"))]),
        state: None,
        light: Cow::Owned(vec![Declaration::Style(StyleProp::Background(red()))]),
        dark: Cow::Owned(vec![]),
    };
    let theme = Arc::new(Theme::default().with_rules([rule]));
    let resolved = ResolvedTheme::new(theme, Appearance::Light, 1280.0, Pointer::Fine);
    let mut style = gpui::StyleRefinement::default();
    resolved.refine(&mut style, "button", &[("variant", "primary")], None);
    assert_eq!(style.background, Some(gpui::Fill::from(red())));

    let mut other = gpui::StyleRefinement::default();
    resolved.refine(&mut other, "button", &[("variant", "secondary")], None);
    assert_eq!(other.background, None);
}

#[test]
fn token_values_set_one_or_both_modes() {
    let theme = Theme::default()
        .with_token_values(
            Some(Appearance::Dark),
            [("--color-accent", TokenValue::Color(red()))],
        )
        .unwrap();
    assert_eq!(theme.dark.color.accent, red());
    assert_ne!(theme.light.color.accent, red());
    assert!(
        Theme::default()
            .with_token_values(None, [("--color-nope", TokenValue::Color(red()))])
            .is_err()
    );
}

/// A theme's rules baked from a token (upstream's `var(--color-background-purple)`, a
/// colour by the time it is generated) follow an app's value for that token, in the
/// appearance it is set for (LAM ASM's LIVE pill, 2026-12-11).
#[test]
fn token_values_reach_the_rules_baked_from_them() {
    let old = Theme::default().dark.color.background_purple;
    let old_text = Theme::default().dark.color.text_purple;
    let rule = |light: Hsla, dark: Hsla, text: Hsla| ComponentRule {
        target: Cow::Borrowed("badge"),
        when: Cow::Owned(vec![(Cow::Borrowed("variant"), Cow::Borrowed("purple"))]),
        state: None,
        light: Cow::Owned(vec![Declaration::Style(StyleProp::Background(light))]),
        dark: Cow::Owned(vec![
            Declaration::Style(StyleProp::Background(dark)),
            Declaration::Style(StyleProp::TextColor(text)),
            Declaration::Style(StyleProp::BorderColor(gpui::rgba(0x00ff00ff).into())),
        ]),
    };
    let light_old = Theme::default().light.color.background_purple;
    let theme = Theme::default()
        .with_rules([rule(light_old, old, old_text)])
        .with_token_values(
            Some(Appearance::Dark),
            [
                ("--color-background-purple", TokenValue::Color(red())),
                (
                    "--color-text-purple",
                    TokenValue::Color(gpui::rgba(0x0000ffff).into()),
                ),
            ],
        )
        .unwrap();
    let theme = Arc::new(theme);
    let style = |appearance: Appearance| {
        let mut style = gpui::StyleRefinement::default();
        ResolvedTheme::new(theme.clone(), appearance, 1280.0, Pointer::Fine).refine(
            &mut style,
            "badge",
            &[("variant", "purple")],
            None,
        );
        style
    };
    let dark = style(Appearance::Dark);
    assert_eq!(
        dark.background,
        Some(gpui::Fill::from(red())),
        "the app's purple"
    );
    assert_eq!(
        dark.text.color,
        Some(gpui::rgba(0x0000ffff).into()),
        "the app's purple text"
    );
    assert_eq!(
        dark.border_color,
        Some(gpui::rgba(0x00ff00ff).into()),
        "a colour no token gave stays"
    );
    assert_eq!(
        style(Appearance::Light).background,
        Some(gpui::Fill::from(light_old)),
        "light mode keeps its own"
    );
}

#[derive(IntoElement)]
struct AccentProbe(Rc<RefCell<Vec<Hsla>>>);

impl RenderOnce for AccentProbe {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0
            .borrow_mut()
            .push(current(window, cx).tokens().color.accent);
        div().size(px(4.))
    }
}

#[gpui::test]
fn with_tokens_scopes_a_subtree(cx: &mut TestAppContext) {
    cx.update(init);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let cx = cx.add_empty_window();
    cx.draw(
        point(px(0.), px(0.)),
        size(
            AvailableSpace::Definite(px(100.)),
            AvailableSpace::Definite(px(100.)),
        ),
        move |window, cx| {
            div()
                .child(AccentProbe(s.clone()))
                .child(with_tokens(
                    [("--color-accent", TokenValue::Color(red()))],
                    AccentProbe(s.clone()),
                    window,
                    cx,
                ))
                .child(AccentProbe(s))
        },
    );
    let seen = seen.borrow();
    assert_eq!(seen.len(), 3);
    assert_ne!(seen[0], red());
    assert_eq!(seen[1], red());
    assert_eq!(seen[2], seen[0]);
}

// ---------------------------------------------------------------------------
// Adaptations on contrast and reduced motion
// ---------------------------------------------------------------------------

fn blue() -> Hsla {
    gpui::rgba(0x0000ffff).into()
}

fn green() -> Hsla {
    gpui::rgba(0x00ff00ff).into()
}

/// An adaptation writing the accent under a condition.
fn accent_rule(
    contrast: Option<ContrastCondition>,
    motion: Option<MotionCondition>,
    pointer: Option<Pointer>,
    accent: Hsla,
) -> Adaptation {
    let tokens: Cow<'static, [(Cow<'static, str>, TokenValue)]> = Cow::Owned(vec![(
        Cow::Borrowed("--color-accent"),
        TokenValue::Color(accent),
    )]);
    Adaptation {
        pointer,
        width_below: None,
        width_at_least: None,
        contrast,
        motion,
        light: tokens.clone(),
        dark: tokens,
    }
}

/// Core's theme with: more contrast paints the accent red, reduced motion blue (later,
/// so it wins where both hold), less contrast under a finger green.
fn conditioned_theme() -> Arc<Theme> {
    Arc::new(Theme {
        adaptations: Cow::Owned(vec![
            accent_rule(Some(ContrastCondition::More), None, None, red()),
            accent_rule(None, Some(MotionCondition::Reduce), None, blue()),
            accent_rule(
                Some(ContrastCondition::Less),
                None,
                Some(Pointer::Coarse),
                green(),
            ),
        ]),
        ..Theme::default()
    })
}

fn accent_in(environment: AdaptationEnvironment) -> Hsla {
    ResolvedTheme::in_environment(
        conditioned_theme(),
        Appearance::Light,
        environment,
        crate::authoring::dynamic_type::TextSizeCategory::L,
    )
    .tokens()
    .color
    .accent
}

#[test]
fn adaptations_read_the_contrast_and_motion_preferences() {
    let base = AdaptationEnvironment::new(1280.0, Pointer::Fine);
    let plain = accent_in(base);
    assert_eq!(plain, Theme::default().light.color.accent);
    let more = AdaptationEnvironment {
        contrast: ContrastPreference::More,
        ..base
    };
    assert_eq!(accent_in(more), red());
    let reduced = AdaptationEnvironment {
        reduced_motion: true,
        ..base
    };
    assert_eq!(accent_in(reduced), blue());
    // Both hold: the later rule wins.
    assert_eq!(
        accent_in(AdaptationEnvironment {
            reduced_motion: true,
            ..more
        }),
        blue()
    );
    let less = AdaptationEnvironment {
        contrast: ContrastPreference::Less,
        ..base
    };
    assert_eq!(accent_in(less), plain, "less contrast needs a finger too");
    assert_eq!(
        accent_in(AdaptationEnvironment {
            pointer: Pointer::Coarse,
            ..less
        }),
        green()
    );
    // A custom preference (a forced palette that is neither high nor low) matches no
    // contrast condition, as the browser's (prefers-contrast: ..) values do not.
    assert_eq!(
        accent_in(AdaptationEnvironment {
            contrast: ContrastPreference::Custom,
            ..base
        }),
        plain
    );
}

#[test]
fn conditions_match_as_the_media_features_do() {
    use ContrastCondition as C;
    use ContrastPreference as P;
    let table = [
        (C::More, P::More, true),
        (C::More, P::Less, false),
        (C::More, P::NoPreference, false),
        (C::More, P::Custom, false),
        (C::Less, P::Less, true),
        (C::Less, P::Custom, false),
        (C::NoPreference, P::NoPreference, true),
        (C::NoPreference, P::More, false),
        (C::NoPreference, P::Custom, false),
    ];
    for (condition, preference, matches) in table {
        assert_eq!(
            condition.matches(preference),
            matches,
            "{condition:?} under {preference:?}"
        );
    }
    assert!(MotionCondition::Reduce.matches(true));
    assert!(!MotionCondition::Reduce.matches(false));
    assert!(MotionCondition::NoPreference.matches(false));
    assert!(!MotionCondition::NoPreference.matches(true));
    assert_eq!(ContrastCondition::from_css_name("more"), Some(C::More));
    assert_eq!(ContrastCondition::from_css_name("custom"), None);
    assert_eq!(
        MotionCondition::from_css_name("no-preference"),
        Some(MotionCondition::NoPreference)
    );
}

#[test]
fn a_reduced_motion_rule_sets_the_tempo_where_it_holds() {
    let mut theme = Theme::default();
    let tempo: Cow<'static, [(Cow<'static, str>, TokenValue)]> = Cow::Owned(vec![(
        Cow::Borrowed("--_astryx-motion-tempo"),
        TokenValue::Number(1.25),
    )]);
    theme.adaptations = Cow::Owned(vec![Adaptation {
        pointer: None,
        width_below: None,
        width_at_least: None,
        contrast: None,
        motion: Some(MotionCondition::Reduce),
        light: tempo.clone(),
        dark: tempo,
    }]);
    let theme = Arc::new(theme);
    let at = |reduced_motion: bool| {
        ResolvedTheme::in_environment(
            theme.clone(),
            Appearance::Dark,
            AdaptationEnvironment {
                reduced_motion,
                ..AdaptationEnvironment::new(800.0, Pointer::Fine)
            },
            crate::authoring::dynamic_type::TextSizeCategory::L,
        )
        .motion_tempo()
    };
    assert_eq!(
        at(false),
        rustryx_primitives::motion::theme_tempo(Some(1.0))
    );
    assert_eq!(
        at(true),
        rustryx_primitives::motion::theme_tempo(Some(1.25))
    );
}

#[gpui::test]
fn current_follows_the_readers_preferences(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        rustryx_primitives::system::init(cx);
        set_mode(ThemeMode::Light, cx);
        set_theme(conditioned_theme(), cx);
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let cx = cx.add_empty_window();
    let draw = |cx: &mut gpui::VisualTestContext, seen: &Rc<RefCell<Vec<Hsla>>>| {
        let s = seen.clone();
        cx.draw(
            point(px(0.), px(0.)),
            size(
                AvailableSpace::Definite(px(100.)),
                AvailableSpace::Definite(px(100.)),
            ),
            move |_, _| div().child(AccentProbe(s)),
        );
        *seen.borrow().last().unwrap()
    };
    let plain = draw(cx, &seen);
    assert_ne!(plain, red());
    cx.update(|_, cx| rustryx_primitives::system::set_contrast(ContrastPreference::More, cx));
    assert_eq!(draw(cx, &seen), red());
    // A simulated system reading under the override changes nothing.
    cx.update(|_, cx| {
        rustryx_primitives::system::simulate_system(
            rustryx_primitives::system::SystemSettings::default(),
            cx,
        )
    });
    assert_eq!(draw(cx, &seen), red());
    cx.update(|_, cx| rustryx_primitives::system::follow_system_contrast(cx));
    assert_eq!(draw(cx, &seen), plain);
    // The system's Reduce Motion, read (here simulated) with no override.
    cx.update(|_, cx| {
        rustryx_primitives::system::simulate_system(
            rustryx_primitives::system::SystemSettings {
                reduced_motion: true,
                ..Default::default()
            },
            cx,
        )
    });
    assert_eq!(draw(cx, &seen), blue());
    assert!(cx.update(|window, cx| environment(window, cx).reduced_motion));
}

/// The live-reload reader (`Theme::from_json`) keeps an exported rule's contrast and
/// motion conditions, as the generated themes do.
#[cfg(feature = "json")]
#[test]
fn the_json_reader_keeps_contrast_and_motion_conditions() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/themes/default.json"
    );
    let mut spec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let empty = serde_json::json!({"light": {}, "dark": {}});
    spec["adaptations"] = serde_json::json!([
        {"when": {"contrast": "more", "motion": "reduce"}, "query": "", "tokens": empty},
        {"when": {"contrast": "no-preference", "pointer": "coarse"}, "query": "", "tokens": empty},
        {"when": {"motion": "no-preference"}, "query": "", "tokens": empty},
    ]);
    let theme = Theme::from_json(&spec.to_string(), &Theme::default()).unwrap();
    let conditions: Vec<_> = theme
        .adaptations
        .iter()
        .map(|a| (a.contrast, a.motion, a.pointer))
        .collect();
    assert_eq!(
        conditions,
        [
            (
                Some(ContrastCondition::More),
                Some(MotionCondition::Reduce),
                None
            ),
            (
                Some(ContrastCondition::NoPreference),
                None,
                Some(Pointer::Coarse)
            ),
            (None, Some(MotionCondition::NoPreference), None),
        ]
    );
}

/// A text style's tracking (Rustryx's own `--text-<style>-tracking`, 0.6): every theme leaves
/// it at 0, an app sets it by name, and `text_style` draws it as letter spacing in em.
#[test]
fn a_text_styles_tracking_is_set_by_name_and_drawn_as_letter_spacing() {
    let theme = Theme::default();
    assert_eq!(
        theme.dark.text.body.tracking, 0.0,
        "no theme sets a tracking"
    );
    let theme = theme
        .with_token_values(
            Some(Appearance::Dark),
            [("--text-display-3-tracking", TokenValue::Number(-0.017))],
        )
        .expect("a tracking is a token");
    assert_eq!(theme.dark.text.display_3.tracking, -0.017);
    assert_eq!(
        theme.light.text.display_3.tracking, 0.0,
        "only the mode asked"
    );
    let mut el = div().text_style(&theme.dark.text.display_3);
    assert_eq!(
        el.style().text.letter_spacing,
        Some(gpui::DefiniteLength::Fraction(-0.017)),
        "the style's tracking, in em"
    );
}

/// `Theme::with_density` (0.6): compact lowers every control by 4 px and moves the spacing
/// steps 4 and 6 down a step, in both modes; comfortable leaves the theme as it is.
#[test]
fn a_compact_density_lowers_controls_and_tightens_two_spacing_steps() {
    let theme = Theme::default();
    let compact = theme.clone().with_density(Density::Compact);
    for (before, after) in [(&theme.light, &compact.light), (&theme.dark, &compact.dark)] {
        let lower = |a: gpui::AbsoluteLength, b: gpui::AbsoluteLength| {
            f32::from(a.to_pixels(px(16.)) - b.to_pixels(px(16.)))
        };
        assert_eq!(lower(before.size.element_md, after.size.element_md), 4.0);
        assert_eq!(lower(before.size.element_sm, after.size.element_sm), 4.0);
        assert_eq!(lower(before.size.element_lg, after.size.element_lg), 4.0);
        assert_eq!(
            format!("{:?}", after.spacing.s4),
            format!("{:?}", before.spacing.s3)
        );
        assert_eq!(
            format!("{:?}", after.spacing.s6),
            format!("{:?}", before.spacing.s4)
        );
        assert_eq!(
            format!("{:?}", after.spacing.s8),
            format!("{:?}", before.spacing.s8),
            "the rest stays"
        );
    }
    let same = theme.clone().with_density(Density::Comfortable);
    assert_eq!(
        format!("{:?}", same.dark.size),
        format!("{:?}", theme.dark.size)
    );
}

/// A surface as `theme`'s rules leave it, over a component's own border and shadow.
fn surface(theme: &Arc<Theme>, target: &str) -> gpui::StyleRefinement {
    let resolved = ResolvedTheme::new(theme.clone(), Appearance::Dark, 1280.0, Pointer::Fine);
    let mut el = div()
        .border_1()
        .border_color(red())
        .rounded(px(12.))
        .shadow_token(&resolved.tokens().shadow.low);
    resolved.refine(el.style(), target, &[], None);
    el.style().clone()
}

#[test]
fn a_glass_theme_frames_and_blurs_every_floating_surface() {
    use crate::material::{FLOATING, Glass, Metal};
    let theme = Arc::new(Theme::default().with_rules(Glass::obsidian().rules(FLOATING)));
    for target in FLOATING {
        let style = surface(&theme, target);
        assert_eq!(style.backdrop_blur, Some(px(18.)), "{target}");
        assert_eq!(style.backdrop_saturate, Some(1.4), "{target}");
        assert_eq!(
            style.border_gradient.as_deref(),
            Some(&Metal::FRAME.background()),
            "{target}"
        );
        assert_eq!(style.corner_radii.top_left, Some(px(0.).into()), "{target}");
        let shadow = style.box_shadow.expect("a shadow and the bevel");
        let inset = shadow.iter().filter(|layer| layer.inset).count();
        assert_eq!((shadow.len(), inset), (3, 2), "{target}");
    }
    let plain = surface(&Arc::new(Theme::default()), "dialog");
    assert_eq!(plain.border_gradient, None);
    assert_eq!(plain.backdrop_blur, None);
}

#[test]
fn a_bevel_is_drawn_once_however_many_targets_give_it() {
    use crate::material::Glass;
    let mut el = div();
    for declaration in Glass::obsidian().declarations().iter().cycle().take(40) {
        if let Declaration::Style(prop @ (StyleProp::Bevel(..) | StyleProp::BackdropBlur(_))) =
            declaration
        {
            apply_style(el.style(), prop);
        }
    }
    assert_eq!(el.style().box_shadow.as_ref().map(Vec::len), Some(2));
}

#[test]
fn a_border_color_takes_an_earlier_metal_edge_away() {
    use crate::material::Metal;
    let mut el = div().metal(Metal::VERTICAL, px(2.));
    assert!(el.style().border_gradient.is_some());
    assert_eq!(el.style().border_widths.left, Some(px(2.).into()));
    apply_style(el.style(), &StyleProp::BorderColor(red()));
    assert_eq!(el.style().border_gradient, None);
    assert_eq!(el.style().border_color, Some(red()));
}

#[test]
fn metal_keeps_its_places_when_its_strength_changes() {
    use crate::material::Metal;
    let brighter = Metal::HORIZONTAL.strength(2.).lit(red());
    assert_eq!(brighter.color, red());
    for (before, after) in Metal::HORIZONTAL.stops.iter().zip(brighter.stops) {
        assert_eq!(after.1, before.1);
        assert!((after.0 - before.0 * 2.).abs() < 1e-6);
    }
    assert!(Metal::FRAME.strength(9.).stops.iter().all(|s| s.0 <= 1.));
}

#[test]
fn a_field_on_a_line_declares_its_bottom_border_alone() {
    use crate::material::{FIELDS, line_field};
    let rules = line_field(FIELDS, gpui::black(), red(), gpui::white());
    let theme = Arc::new(Theme::default().with_rules(rules));
    let resolved = ResolvedTheme::new(theme, Appearance::Dark, 1280.0, Pointer::Fine);
    for target in FIELDS {
        let mut style = gpui::StyleRefinement::default();
        resolved.refine(&mut style, target, &[], None);
        assert_eq!(style.border_widths.top, Some(px(0.).into()), "{target}");
        assert_eq!(style.border_widths.bottom, Some(px(1.).into()), "{target}");
        assert_eq!(
            resolved.declared_radius(target, &[], px(16.)),
            Some(px(0.)),
            "{target}"
        );
        assert_eq!(
            resolved.declared_background(target, &[]),
            Some(gpui::black()),
            "{target}"
        );
        let part = resolved.for_part(target, &[]).expect("its own tokens");
        assert_eq!(part.tokens().color.accent, gpui::white());
        assert_eq!(part.tokens().color.border_emphasized, red());
    }
}
