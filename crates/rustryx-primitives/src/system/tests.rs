//! The settings' readers, overrides and simulated system readings, and the parsers of
//! what the platforms answer.

use gpui::{Context, Hsla, IntoElement, Render, TestAppContext, Window, div, rgb};

use super::parse::{
    css_color, gsettings_bool, gsettings_double, gsettings_string, ini_bool, ini_value,
    is_high_contrast_theme, portal_double, portal_uint,
};
use super::*;

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

#[gpui::test]
fn nothing_is_preferred_before_any_reading(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        assert!(!prefers_reduced_motion(cx));
        assert_eq!(prefers_contrast(cx), ContrastPreference::NoPreference);
        assert!(forced_colors(cx).is_none());
        assert_eq!(settings(cx), SystemSettings::default());
        assert!(!cx.reduce_motion());
    });
}

#[gpui::test]
fn the_readers_follow_a_simulated_system(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        simulate_system(SystemSettings::forced(SystemColors::night_sky(), true), cx);
        assert!(prefers_reduced_motion(cx));
        // Night sky's white on black contrasts 21:1.
        assert_eq!(prefers_contrast(cx), ContrastPreference::More);
        assert_eq!(forced_colors(cx).map(|c| c.canvas), Some(hex(0x000000)));
        assert_eq!(
            forced_colors(cx).map(|c| c.button_text),
            Some(hex(0xFFEE32))
        );
        assert_eq!(system_settings(cx), settings(cx));
    });
}

#[gpui::test]
fn gpui_reduce_motion_follows_the_answer(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        simulate_system(
            SystemSettings {
                reduced_motion: true,
                ..SystemSettings::default()
            },
            cx,
        );
        assert!(cx.reduce_motion());
        set_reduced_motion(false, cx);
        assert!(!cx.reduce_motion(), "the app's override wins");
        follow_system_reduced_motion(cx);
        assert!(cx.reduce_motion(), "the system's answer holds again");
        simulate_system(SystemSettings::default(), cx);
        assert!(!cx.reduce_motion());
    });
}

#[gpui::test]
fn overrides_win_until_the_app_follows_the_system_again(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        simulate_system(
            SystemSettings {
                reduced_motion: false,
                contrast: ContrastPreference::More,
                forced_colors: None,
                reduced_transparency: true,
            },
            cx,
        );
        set_reduced_motion(true, cx);
        set_contrast(ContrastPreference::Less, cx);
        set_forced_colors(Some(SystemColors::desert()), cx);
        set_reduced_transparency(false, cx);
        assert!(prefers_reduced_motion(cx));
        assert!(!prefers_reduced_transparency(cx));
        assert_eq!(prefers_contrast(cx), ContrastPreference::Less);
        assert_eq!(forced_colors(cx).map(|c| c.canvas), Some(hex(0xFFFAEF)));
        assert_eq!(
            overrides(cx),
            SystemOverrides {
                reduced_motion: Some(true),
                contrast: Some(ContrastPreference::Less),
                forced_colors: Some(Some(SystemColors::desert())),
                reduced_transparency: Some(false),
            }
        );
        follow_system_reduced_motion(cx);
        follow_system_reduced_transparency(cx);
        assert!(prefers_reduced_transparency(cx));
        follow_system_contrast(cx);
        follow_system_forced_colors(cx);
        assert_eq!(settings(cx), system_settings(cx));
        assert_eq!(overrides(cx), SystemOverrides::default());
    });
}

#[gpui::test]
fn forcing_forced_colors_off_hides_the_systems_palette(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        simulate_system(SystemSettings::forced(SystemColors::aquatic(), false), cx);
        assert!(forced_colors(cx).is_some());
        set_forced_colors(None, cx);
        assert!(forced_colors(cx).is_none());
        // The system's contrast preference still holds.
        assert_eq!(prefers_contrast(cx), ContrastPreference::More);
    });
}

#[gpui::test]
fn a_forced_palette_implies_its_contrast_unless_the_app_sets_one(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        let mut murky = SystemColors::night_sky();
        // #808080 on #505050 is 2.0:1.
        murky.canvas = hex(0x505050);
        murky.canvas_text = hex(0x808080);
        set_forced_colors(Some(murky), cx);
        assert_eq!(prefers_contrast(cx), ContrastPreference::Less);
        set_contrast(ContrastPreference::NoPreference, cx);
        assert_eq!(prefers_contrast(cx), ContrastPreference::NoPreference);
    });
}

/// Counts its renders.
struct Counter(usize);

impl Render for Counter {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0 += 1;
        div()
    }
}

#[gpui::test]
fn a_changed_answer_redraws_every_window_and_an_unchanged_one_does_not(cx: &mut TestAppContext) {
    cx.update(init);
    let (view, cx) = cx.add_window_view(|_, _| Counter(0));
    cx.run_until_parked();
    let renders = |cx: &mut gpui::VisualTestContext| view.read_with(cx, |c, _| c.0);
    let before = renders(cx);
    cx.update(|_, cx| set_contrast(ContrastPreference::More, cx));
    cx.run_until_parked();
    let after_change = renders(cx);
    assert!(after_change > before, "a new answer redraws");
    cx.update(|_, cx| set_contrast(ContrastPreference::More, cx));
    cx.run_until_parked();
    assert_eq!(renders(cx), after_change, "the same answer does not");
}

#[gpui::test]
fn the_test_platform_is_never_read(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        refresh(cx);
        assert_eq!(system_settings(cx), SystemSettings::default());
        assert!(!cx.global::<SystemState>().reads_system);
    });
}

#[test]
fn contrast_follows_chromiums_thresholds() {
    let palette = |canvas: u32, text: u32| {
        let mut colors = SystemColors::night_sky();
        colors.canvas = hex(canvas);
        colors.canvas_text = hex(text);
        ContrastPreference::of_forced_palette(&colors)
    };
    assert_eq!(palette(0x000000, 0xFFFFFF), ContrastPreference::More);
    assert_eq!(palette(0xFFFFFF, 0x000000), ContrastPreference::More);
    // #767676 on white is 4.54:1: neither more nor less.
    assert_eq!(palette(0xFFFFFF, 0x767676), ContrastPreference::Custom);
    // #595959 on white is 7.0:1.
    assert_eq!(palette(0xFFFFFF, 0x595959), ContrastPreference::More);
    assert_eq!(palette(0xFFFFFF, 0xAAAAAA), ContrastPreference::Less);
    for colors in [
        SystemColors::night_sky(),
        SystemColors::desert(),
        SystemColors::aquatic(),
        SystemColors::dusk(),
    ] {
        assert_eq!(
            ContrastPreference::of_forced_palette(&colors),
            ContrastPreference::More
        );
    }
}

#[test]
fn contrast_ratio_is_wcags() {
    let ratio = contrast_ratio(hex(0x000000), hex(0xFFFFFF));
    assert!((ratio - 21.0).abs() < 1e-3, "{ratio}");
    assert!((contrast_ratio(hex(0x777777), hex(0x777777)) - 1.0).abs() < 1e-6);
    let grey = contrast_ratio(hex(0xFFFFFF), hex(0x767676));
    assert!((grey - 4.54).abs() < 0.01, "{grey}");
    assert_eq!(
        contrast_ratio(hex(0x123456), hex(0xFEDCBA)),
        contrast_ratio(hex(0xFEDCBA), hex(0x123456))
    );
}

#[test]
fn a_native_palette_maps_to_the_css_system_colors_as_chromium_maps_it() {
    let colors = SystemColors::night_sky();
    assert_eq!(colors.canvas, colors.field);
    assert_eq!(colors.canvas_text, colors.field_text);
    assert_eq!(colors.link_text, hex(0x8080FF));
    assert_eq!(colors.visited_text, colors.link_text);
    assert_eq!(colors.active_text, colors.link_text);
    assert_eq!(colors.button_border, colors.button_text);
    assert_eq!(colors.button_face, hex(0x000000));
    assert_eq!(colors.gray_text, hex(0xA6A6A6));
    assert_eq!(colors.highlight, hex(0xD5B4FD));
    assert_eq!(colors.highlight_text, hex(0x2B2B2B));
    assert_eq!(colors.selected_item, colors.highlight);
    assert_eq!(colors.mark, hex(0xFFFF00));
    assert_eq!(colors.mark_text, hex(0x000000));
    // GetSysColor's COLORREF is 0x00BBGGRR.
    assert_eq!(NativePalette::colorref(0x00FF8040), hex(0x4080FF));
}

#[test]
fn system_colors_by_keyword() {
    for color in SystemColor::ALL {
        assert_eq!(SystemColor::from_css_name(color.css_name()), Some(color));
    }
    assert_eq!(
        SystemColor::from_css_name("canvastext"),
        Some(SystemColor::CanvasText)
    );
    assert_eq!(SystemColor::from_css_name("Window"), None);
    let mut colors = SystemColors::desert();
    colors.set(SystemColor::GrayText, hex(0x123456));
    assert_eq!(colors.get(SystemColor::GrayText), hex(0x123456));
    assert_eq!(colors.gray_text, hex(0x123456));
    for preference in ContrastPreference::ALL {
        assert_eq!(
            ContrastPreference::from_css_name(preference.css_name()),
            Some(preference)
        );
    }
}

#[test]
fn a_forced_background_keeps_its_alpha_on_canvas() {
    let colors = SystemColors::night_sky();
    let tint = Hsla {
        a: 0.06,
        ..hex(0x0064E0)
    };
    let forced = colors.forced_background(tint);
    assert_eq!((forced.h, forced.s, forced.l), (0.0, 0.0, 0.0));
    assert!((forced.a - 0.06).abs() < 1e-6);
}

#[test]
fn gnome_s_text_scale_parses_from_gsettings_and_the_portal() {
    assert_eq!(gsettings_double("1.25\n"), Some(1.25));
    assert_eq!(gsettings_double("1.0"), Some(1.0));
    assert_eq!(gsettings_double("double 1.5"), Some(1.5));
    assert_eq!(
        gsettings_double("No such key \u{201c}text-scaling-factor\u{201d}"),
        None
    );
    assert_eq!(gsettings_double("nan"), None);
    assert_eq!(portal_double("(<1.25>,)\n"), Some(1.25));
    assert_eq!(portal_double("(<<1.5>>,)"), Some(1.5));
    assert_eq!(portal_double("(<double 2.0>,)"), Some(2.0));
    assert_eq!(portal_double("(<uint32 1>,)"), None);
    assert_eq!(
        portal_double("Error: GDBus.Error:org.freedesktop.portal.Error.NotFound"),
        None
    );
}

#[gpui::test]
fn a_text_scale_reading_tells_its_listeners_when_it_changes(cx: &mut TestAppContext) {
    thread_local! {
        static HEARD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    fn heard(_: &mut App) {
        HEARD.with(|heard| heard.set(heard.get() + 1));
    }
    cx.update(|cx| {
        init(cx);
        // The test platform reads nothing.
        assert_eq!(text_scale_factor(), None);
        on_text_scale_change(heard);
        simulate_text_scale(Some(1.25), cx);
        assert_eq!(text_scale_factor(), Some(1.25));
        simulate_text_scale(Some(1.25), cx);
        assert_eq!(HEARD.with(std::cell::Cell::get), 1);
        // A scale that is not finite and positive is no reading.
        simulate_text_scale(Some(f64::NAN), cx);
        assert_eq!(text_scale_factor(), None);
        simulate_text_scale(Some(0.0), cx);
        assert_eq!(HEARD.with(std::cell::Cell::get), 2);
    });
}

#[test]
fn the_platforms_answers_parse() {
    assert_eq!(gsettings_bool("true\n"), Some(true));
    assert_eq!(gsettings_bool("false"), Some(false));
    assert_eq!(gsettings_bool("No such key"), None);
    assert_eq!(
        gsettings_string("'HighContrast'\n").as_deref(),
        Some("HighContrast")
    );
    assert_eq!(gsettings_string("''"), None);
    assert_eq!(portal_uint("(<uint32 1>,)\n"), Some(1));
    assert_eq!(portal_uint("(<<uint32 0>>,)"), Some(0));
    assert_eq!(portal_uint("Error: no such"), None);
    let gtk = "# comment\n[Settings]\ngtk-theme-name = HighContrast\ngtk-enable-animations=0\n[Other]\ngtk-enable-animations=1\n";
    assert_eq!(
        ini_value(gtk, "Settings", "gtk-enable-animations").as_deref(),
        Some("0")
    );
    assert_eq!(
        ini_value(gtk, "Settings", "gtk-theme-name").as_deref(),
        Some("HighContrast")
    );
    assert_eq!(ini_value(gtk, "Settings", "missing"), None);
    assert_eq!(ini_bool("0"), Some(false));
    assert_eq!(ini_bool("TRUE"), Some(true));
    assert_eq!(ini_bool("maybe"), None);
    assert!(is_high_contrast_theme("HighContrastInverse"));
    assert!(!is_high_contrast_theme("Adwaita"));
    assert_eq!(css_color("rgb(255, 238, 50)"), Some(hex(0xFFEE32)));
    assert_eq!(css_color("rgb(0 0 0)"), Some(hex(0x000000)));
    let translucent = css_color("rgba(255, 255, 255, 0.5)").unwrap();
    assert!((translucent.a - 0.5).abs() < 1e-6);
    let slashed = css_color("rgb(255 255 255 / 25%)").unwrap();
    assert!((slashed.a - 0.25).abs() < 1e-6);
    assert_eq!(css_color("color(srgb 1 1 1)"), None);
}

/// The machine's own settings read (whatever they are), and a contrast theme implies a
/// contrast preference.
#[cfg(windows)]
#[test]
fn windows_reports_its_settings() {
    let settings = super::platform::read().expect("Windows always reads");
    if let Some(colors) = &settings.forced_colors {
        assert_eq!(
            settings.contrast,
            ContrastPreference::of_forced_palette(colors)
        );
    } else {
        assert_eq!(settings.contrast, ContrastPreference::NoPreference);
    }
}

#[gpui::test]
fn the_forced_palette_reaches_gpui(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(cx);
        assert!(cx.forced_colors().is_none());
        set_forced_colors(Some(SystemColors::desert()), cx);
        assert_eq!(
            cx.forced_colors().copied(),
            Some(SystemColors::desert().to_forced_colors())
        );
        assert_eq!(
            cx.forced_colors().map(|p| p.get(SystemColor::Canvas)),
            Some(hex(0xFFFAEF))
        );
        // The system's reading reaches it too once the app follows the system.
        simulate_system(SystemSettings::forced(SystemColors::night_sky(), false), cx);
        follow_system_forced_colors(cx);
        assert_eq!(
            cx.forced_colors().map(|p| p.get(SystemColor::ButtonText)),
            Some(hex(0xFFEE32))
        );
        set_forced_colors(None, cx);
        assert!(cx.forced_colors().is_none());
    });
}
