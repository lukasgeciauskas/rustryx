//! Adaptation rules with contrast, reduced-motion, pointer and width conditions,
//! replayed against upstream: `golden.json` holds random definitions resolved by
//! upstream's `defineTheme` (or the message it refused one with) and, for each
//! defined theme, the rules upstream's own `conditionMatchesEnvironment` says hold
//! at each width for every pointer, contrast preference (with `custom`) and motion
//! preference. `gen/build.cjs` rewrites it.
//!
//! Each case checks `define_theme`'s refusal or resolved rules (condition, media query
//! and token writes, in order), then the typed theme: which `Adaptation`s apply in each
//! environment, and the `--spacing-4` the resolved theme draws with there.

#![cfg(feature = "json")]

use std::sync::Arc;

use rustryx_theme::authoring::define::{DefineThemeInput, define_theme};
use rustryx_theme::authoring::dynamic_type::TextSizeCategory;
use rustryx_theme::{
    AbsoluteLength, AdaptationEnvironment, Appearance, ContrastPreference, Pointer, ResolvedTheme,
};
use serde_json::Value;

const POINTERS: [Pointer; 2] = [Pointer::Coarse, Pointer::Fine];
const CONTRASTS: [ContrastPreference; 4] = [
    ContrastPreference::More,
    ContrastPreference::Less,
    ContrastPreference::NoPreference,
    ContrastPreference::Custom,
];
const MOTIONS: [bool; 2] = [true, false];

fn golden() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/adaptation_conditions/golden.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).expect("golden.json")).unwrap()
}

/// A condition field as upstream writes it, or `None`.
fn field<'a>(when: &'a Value, key: &str) -> Option<&'a str> {
    when.get(key).and_then(Value::as_str)
}

/// A `NNpx` length.
fn pixels(value: &str) -> Option<f32> {
    value.strip_suffix("px")?.parse().ok()
}

#[test]
fn contrast_and_motion_rules_resolve_and_match_as_upstream() {
    let golden = golden();
    let cases = golden["cases"].as_array().unwrap();
    let (mut refused, mut defined, mut rules_checked, mut environments) = (0, 0, 0, 0);
    for case in cases {
        let input = &case["input"];
        let name = input["name"].as_str().unwrap();
        let result =
            DefineThemeInput::from_json(input).and_then(|definition| define_theme(&definition));
        if let Some(expected) = case["error"].as_str() {
            let error = result.expect_err(name);
            assert_eq!(error.0, expected, "{name}");
            refused += 1;
            continue;
        }
        let theme = result.unwrap_or_else(|error| panic!("{name}: {}", error.0));
        defined += 1;
        let upstream = case["rules"].as_array().unwrap();
        let rules = theme.adaptation_rules.clone().unwrap_or_default();
        assert_eq!(rules.len(), upstream.len(), "{name}: rule count");
        for (index, (rule, expected)) in rules.iter().zip(upstream).enumerate() {
            let when = &expected["when"];
            assert_eq!(
                rule.query,
                expected["query"].as_str().unwrap(),
                "{name}[{index}]"
            );
            assert_eq!(
                rule.when.contrast.as_deref(),
                field(when, "contrast"),
                "{name}[{index}]"
            );
            assert_eq!(
                rule.when.motion.as_deref(),
                field(when, "motion"),
                "{name}[{index}]"
            );
            assert_eq!(
                rule.when.pointer.as_deref(),
                field(when, "pointer"),
                "{name}[{index}]"
            );
            let tokens: Vec<(&str, &str)> = rule
                .tokens
                .iter()
                .map(|(token, value)| (token, value.as_str()))
                .collect();
            let expected_tokens: Vec<(&str, &str)> = expected["tokens"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(token, value)| (token.as_str(), value.as_str().unwrap()))
                .collect();
            assert_eq!(tokens, expected_tokens, "{name}[{index}] tokens");
            rules_checked += 1;
        }

        let typed = Arc::new(theme.to_theme());
        assert_eq!(typed.adaptations.len(), rules.len(), "{name}: typed count");
        for environment in case["environments"].as_array().unwrap() {
            let width = environment[0].as_f64().unwrap() as f32;
            let masks = environment[1].as_array().unwrap();
            let mut at = 0;
            for pointer in POINTERS {
                for contrast in CONTRASTS {
                    for reduced_motion in MOTIONS {
                        let expected = masks[at].as_u64().unwrap();
                        at += 1;
                        let environment = AdaptationEnvironment {
                            width,
                            pointer,
                            contrast,
                            reduced_motion,
                        };
                        let mut mask = 0u64;
                        for (index, adaptation) in typed.adaptations.iter().enumerate() {
                            if adaptation.applies(&environment) {
                                mask |= 1 << index;
                            }
                        }
                        assert_eq!(mask, expected, "{name} in {environment:?}");
                        // The resolved theme draws the last holding rule's spacing.
                        let spacing = upstream
                            .iter()
                            .enumerate()
                            .filter(|(index, _)| expected & (1 << index) != 0)
                            .filter_map(|(_, rule)| rule["tokens"]["--spacing-4"].as_str())
                            .next_back()
                            .and_then(pixels)
                            .unwrap_or(16.0);
                        let resolved = ResolvedTheme::in_environment(
                            typed.clone(),
                            Appearance::Light,
                            environment,
                            TextSizeCategory::L,
                        );
                        let AbsoluteLength::Pixels(drawn) = resolved.tokens().spacing.s4 else {
                            panic!("{name}: --spacing-4 is not in px");
                        };
                        assert_eq!(f32::from(drawn), spacing, "{name} in {environment:?}");
                        environments += 1;
                    }
                }
            }
        }
    }
    // The golden file's spread, so a regenerated one that lost its variety fails.
    assert!(
        refused >= 20 && defined >= 300,
        "{refused} refused, {defined} defined"
    );
    assert!(rules_checked >= 800, "{rules_checked} rules");
    assert!(environments >= 50_000, "{environments} environments");
}
