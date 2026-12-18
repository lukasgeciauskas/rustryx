//! ColorPicker tests: the color model, the keys of the area, the hue slider and the swatch
//! grid, and the picker end to end (the hex field, the swatches, the popover, controlled and
//! uncontrolled).

use std::cell::{Cell, RefCell};

use gpui::{
    AnyElement, Context, Modifiers, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, point,
};

use super::*;

#[test]
fn hex_reads_six_and_three_digits_in_either_case() {
    assert_eq!(
        RgbColor::parse_hex("#22d3ee"),
        Some(RgbColor::new(0x22, 0xd3, 0xee))
    );
    assert_eq!(
        RgbColor::parse_hex(" 22D3EE "),
        Some(RgbColor::new(0x22, 0xd3, 0xee))
    );
    assert_eq!(
        RgbColor::parse_hex("#0f8"),
        Some(RgbColor::new(0x00, 0xff, 0x88))
    );
    for bad in ["", "#", "#12345", "#1234567", "#ggg", "red", "#12 456"] {
        assert_eq!(RgbColor::parse_hex(bad), None, "{bad:?}");
    }
    assert_eq!(RgbColor::from_u32(0x8b5cf6).to_hex(), "#8b5cf6");
    assert_eq!(
        "#8B5CF6".parse::<RgbColor>(),
        Ok(RgbColor::from_u32(0x8b5cf6))
    );
    assert!("nope".parse::<RgbColor>().is_err());
}

#[test]
fn hsv_round_trips_every_hex_it_reaches() {
    let keep = Hsv::default();
    for rgb in [
        0x000000, 0xffffff, 0x22d3ee, 0x8b5cf6, 0xf43f5e, 0x808080, 0x0a0b0c, 0xff0000,
    ] {
        let color = RgbColor::from_u32(rgb);
        assert_eq!(Hsv::from_rgb(color, keep).to_rgb(), color, "{color}");
    }
    let red = Hsv::from_rgb(RgbColor::from_u32(0xff0000), keep);
    assert_eq!((red.h, red.s, red.v), (0., 1., 1.));
    let blue = Hsv::from_rgb(RgbColor::from_u32(0x0000ff), keep);
    assert_eq!(blue.h, 240.);
    assert_eq!(
        Hsv::new(120., 1., 1.).to_rgb(),
        RgbColor::from_u32(0x00ff00)
    );
    assert_eq!(
        Hsv::new(-30., 2., 0.5).h,
        330.,
        "hue wraps, the rest clamps"
    );
}

#[test]
fn greys_and_black_keep_the_hue_and_saturation_they_came_from() {
    let from = Hsv::new(210., 0.6, 0.8);
    let grey = Hsv::from_rgb(RgbColor::from_u32(0x808080), from);
    assert_eq!(grey.h, 210., "a grey has no hue of its own");
    assert_eq!(grey.s, 0.);
    let black = Hsv::from_rgb(RgbColor::from_u32(0x000000), from);
    assert_eq!((black.h, black.s, black.v), (210., 0.6, 0.));
}

#[test]
fn text_on_a_color_follows_its_contrast() {
    assert!(RgbColor::from_u32(0xffffff).prefers_dark_text());
    assert!(RgbColor::from_u32(0x22d3ee).prefers_dark_text());
    assert!(!RgbColor::from_u32(0x000000).prefers_dark_text());
    assert!(!RgbColor::from_u32(0x6b21a8).prefers_dark_text());
}

#[test]
fn the_hue_slider_keys_step_page_and_jump() {
    assert_eq!(hue_key(200., "right", false), Some(201.));
    assert_eq!(hue_key(200., "up", true), Some(210.));
    assert_eq!(hue_key(200., "down", false), Some(199.));
    assert_eq!(hue_key(355., "right", true), Some(359.), "stops at the end");
    assert_eq!(hue_key(5., "pagedown", false), Some(0.));
    assert_eq!(hue_key(200., "home", false), Some(0.));
    assert_eq!(hue_key(200., "end", false), Some(359.));
    assert_eq!(hue_key(200., "a", false), None);
}

#[test]
fn the_area_keys_move_saturation_across_and_brightness_up() {
    assert_eq!(area_key(0.5, 0.5, "right", false), Some((0.51, 0.5)));
    assert_eq!(area_key(0.5, 0.5, "left", true), Some((0.4, 0.5)));
    assert_eq!(area_key(0.5, 0.5, "up", false), Some((0.5, 0.51)));
    assert_eq!(area_key(0.5, 0.95, "pageup", false), Some((0.5, 1.)));
    assert_eq!(area_key(0.5, 0.02, "down", true), Some((0.5, 0.)));
    assert_eq!(area_key(0.5, 0.5, "home", false), Some((0., 0.5)));
    assert_eq!(area_key(0.5, 0.5, "end", false), Some((1., 0.5)));
    assert_eq!(area_key(0.5, 0.5, "enter", false), None);
}

#[test]
fn the_swatch_grid_keys_follow_the_grid_pattern() {
    // 10 swatches in rows of 8: 0..=7, then 8 and 9.
    assert_eq!(grid_key("right", false, 0, 10, 8, false), Some(1));
    assert_eq!(
        grid_key("right", false, 7, 10, 8, false),
        Some(7),
        "the row's end"
    );
    assert_eq!(
        grid_key("left", false, 8, 10, 8, false),
        Some(8),
        "the row's start"
    );
    assert_eq!(grid_key("down", false, 1, 10, 8, false), Some(9));
    assert_eq!(
        grid_key("down", false, 3, 10, 8, false),
        Some(3),
        "no cell below"
    );
    assert_eq!(grid_key("up", false, 9, 10, 8, false), Some(1));
    assert_eq!(grid_key("home", false, 9, 10, 8, false), Some(8));
    assert_eq!(grid_key("end", false, 2, 10, 8, false), Some(7));
    assert_eq!(grid_key("home", true, 9, 10, 8, false), Some(0));
    assert_eq!(grid_key("end", true, 0, 10, 8, false), Some(9));
    assert_eq!(grid_key("left", false, 2, 10, 8, true), Some(3), "mirrored");
    assert_eq!(grid_key("tab", false, 2, 10, 8, false), None);
}

struct Host(Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pt(px(40.)).pl(px(40.)).child((self.0)())
    }
}

fn host(
    cx: &mut TestAppContext,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        rustryx_primitives::editing::init(cx);
    });
    let (_, cx) = cx.add_window_view(move |_, _| Host(Rc::new(build)));
    cx.update(|window, _| window.activate_window());
    settle(cx);
    cx
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn press(cx: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    cx.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui::KeyUpEvent { keystroke });
    settle(cx);
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    settle(cx);
}

type Log = Rc<RefCell<Vec<RgbColor>>>;

fn inline_picker(log: Log, value: Rc<Cell<RgbColor>>) -> impl Fn() -> AnyElement + 'static {
    move || {
        let log = log.clone();
        let store = value.clone();
        ColorPicker::new("cp", "Accent color")
            .inline(true)
            .value(value.get())
            .swatches([
                ColorSwatch::new(RgbColor::from_u32(0x22d3ee), "Cyan"),
                ColorSwatch::new(RgbColor::from_u32(0x3b82f6), "Blue"),
                ColorSwatch::new(RgbColor::from_u32(0x8b5cf6), "Violet"),
            ])
            .on_change(move |color, _, _| {
                log.borrow_mut().push(color);
                store.set(color);
            })
            .into_any_element()
    }
}

#[gpui::test]
fn the_area_thumb_moves_with_the_arrows(cx: &mut TestAppContext) {
    let log = Log::default();
    let value = Rc::new(Cell::new(RgbColor::from_u32(0x808080)));
    let cx = host(cx, inline_picker(log.clone(), value.clone()));
    press(cx, "tab");
    press(cx, "right");
    let after = log.borrow().last().copied().expect("a change");
    let hsv = Hsv::from_rgb(after, Hsv::default());
    assert!(
        (hsv.s - 0.01).abs() < 0.01,
        "one percent of saturation: {hsv:?}"
    );
    press(cx, "shift-up");
    let brighter = Hsv::from_rgb(value.get(), Hsv::default());
    assert!(brighter.v > 0.55, "ten percent brighter: {brighter:?}");
}

#[gpui::test]
fn the_hue_slider_keeps_the_hue_through_a_grey(cx: &mut TestAppContext) {
    let log = Log::default();
    let value = Rc::new(Cell::new(RgbColor::from_u32(0xff0000)));
    let cx = host(cx, inline_picker(log.clone(), value.clone()));
    press(cx, "tab");
    press(cx, "tab");
    press(cx, "end");
    assert_eq!(
        Hsv::from_rgb(value.get(), Hsv::default()).h.round(),
        359.,
        "{}",
        value.get()
    );
    press(cx, "home");
    assert_eq!(value.get(), RgbColor::from_u32(0xff0000));
}

#[gpui::test]
fn a_press_in_the_area_picks_the_color_under_it(cx: &mut TestAppContext) {
    let log = Log::default();
    let value = Rc::new(Cell::new(RgbColor::from_u32(0xff0000)));
    let cx = host(cx, inline_picker(log.clone(), value.clone()));
    let area = cx.debug_bounds("cp-area").expect("the area");
    // The top-left corner is white, whatever the hue.
    let corner = point(area.left() + px(1.), area.top() + px(1.));
    cx.simulate_mouse_down(corner, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(corner, gpui::MouseButton::Left, Modifiers::none());
    settle(cx);
    let picked = value.get();
    assert!(
        picked.r > 245 && picked.g > 245 && picked.b > 245,
        "{picked}"
    );
}

#[gpui::test]
fn a_swatch_picks_its_color_and_the_arrows_move_between_swatches(cx: &mut TestAppContext) {
    let log = Log::default();
    let value = Rc::new(Cell::new(RgbColor::from_u32(0x22d3ee)));
    let cx = host(cx, inline_picker(log.clone(), value.clone()));
    click(cx, "cp-swatch-2");
    assert_eq!(value.get(), RgbColor::from_u32(0x8b5cf6));
    // Focus is on the third swatch after the press; Left then Enter picks the second.
    press(cx, "left");
    press(cx, "enter");
    assert_eq!(value.get(), RgbColor::from_u32(0x3b82f6));
}

#[gpui::test]
fn the_hex_field_picks_a_valid_color_and_flags_an_invalid_one(cx: &mut TestAppContext) {
    let log = Log::default();
    let value = Rc::new(Cell::new(RgbColor::from_u32(0x22d3ee)));
    let cx = host(cx, inline_picker(log.clone(), value.clone()));
    click(cx, "cp-hex");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("#F97316");
    settle(cx);
    assert_eq!(
        value.get(),
        RgbColor::from_u32(0xf97316),
        "six digits pick at once"
    );
    log.borrow_mut().clear();
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("#zz");
    settle(cx);
    press(cx, "enter");
    assert!(
        log.borrow().is_empty(),
        "invalid text picks nothing, Enter included"
    );
    assert_eq!(value.get(), RgbColor::from_u32(0xf97316));
}

#[gpui::test]
fn an_uncontrolled_picker_keeps_its_own_color(cx: &mut TestAppContext) {
    let log = Log::default();
    let cx = host(cx, {
        let log = log.clone();
        move || {
            let log = log.clone();
            ColorPicker::new("cp", "Accent color")
                .inline(true)
                .default_value(RgbColor::from_u32(0x000000))
                .swatches([ColorSwatch::new(RgbColor::from_u32(0x22c55e), "Green")])
                .on_change(move |color, _, _| log.borrow_mut().push(color))
                .into_any_element()
        }
    });
    click(cx, "cp-swatch-0");
    assert_eq!(*log.borrow(), [RgbColor::from_u32(0x22c55e)]);
    // The next key starts from the picked color, not the default.
    press(cx, "right");
    let last = *log.borrow().last().unwrap();
    assert_eq!(
        last,
        RgbColor::from_u32(0x22c55e),
        "saturation was full already"
    );
}

#[gpui::test]
fn the_trigger_opens_the_panel_in_a_popover(cx: &mut TestAppContext) {
    let value = Rc::new(Cell::new(RgbColor::from_u32(0x22d3ee)));
    let cx = host(cx, {
        let value = value.clone();
        move || {
            let store = value.clone();
            ColorPicker::new("cp", "Accent color")
                .value(value.get())
                .on_change(move |color, _, _| store.set(color))
                .into_any_element()
        }
    });
    assert!(cx.debug_bounds("cp-panel").is_none(), "closed at first");
    click(cx, "cp-trigger");
    assert!(cx.debug_bounds("cp-panel").is_some(), "the press opened it");
    // Focus went to the area's thumb, the panel's first control.
    press(cx, "end");
    assert_eq!(
        Hsv::from_rgb(value.get(), Hsv::default()).s,
        1.,
        "End took saturation to full: {}",
        value.get()
    );
    press(cx, "escape");
    assert!(cx.debug_bounds("cp-panel").is_none(), "Escape closed it");
}

#[gpui::test]
fn a_disabled_picker_changes_nothing(cx: &mut TestAppContext) {
    let log = Log::default();
    let cx = host(cx, {
        let log = log.clone();
        move || {
            let log = log.clone();
            ColorPicker::new("cp", "Accent color")
                .inline(true)
                .disabled(true)
                .swatches([ColorSwatch::new(RgbColor::from_u32(0x22c55e), "Green")])
                .on_change(move |color, _, _| log.borrow_mut().push(color))
                .into_any_element()
        }
    });
    click(cx, "cp-swatch-0");
    press(cx, "tab");
    press(cx, "right");
    assert!(log.borrow().is_empty());
}
