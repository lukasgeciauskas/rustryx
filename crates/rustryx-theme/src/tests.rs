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
