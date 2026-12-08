//! Headless snapshot tests of the LAM ASM-like example: every screen opens with no window
//! on the platform's renderer, its accessibility tree names what LAM ASM's screen shows,
//! the flows work through real input (clicks, keys, holds), and where this machine's
//! renderer starts each screen is drawn to `target/headless/lam-asm/<scene>.png` (CI
//! uploads `target/headless`).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use gpui::{px, size};
use rustryx::headless::Headless;
use rustryx::primitives::route::{self, Route};
use rustryx_lam_asm_example::{LamAsm, SCENES, assets, device_test, init, scene_route};

/// Headless apps take turns: each makes its own GPU device and text system.
static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The app at `scene`, 1400 by 900, settled: the desktop app, with no DOM elements over the
/// window.
fn open(scene: &str) -> Headless {
    open_on(scene, false)
}

/// The app at `scene`, as the web shows it (`web`: credential fields as real inputs and the
/// bot check hosted over the canvas) or as the desktop app does.
fn open_on(scene: &str, web: bool) -> Headless {
    open_with(scene, web, |_| {})
}

/// The app at `scene` on the web or not, after `setup` (a start switch) once it is set up.
fn open_with(scene: &str, web: bool, setup: impl FnOnce(&mut gpui::App)) -> Headless {
    let route = scene_route(scene).unwrap_or_else(|| panic!("no scene {scene}"));
    let mut h = Headless::new(assets());
    h.update(|cx| {
        init(cx);
        rustryx::primitives::set_dom_overlays_supported(Some(web), cx);
        setup(cx);
        route::navigate(route, cx);
    });
    h.open(size(px(1400.), px(900.)), 1.0, |_, cx| LamAsm::view(cx))
        .expect("the window opens");
    h.advance(0.5, 30.);
    h.settle(10);
    h
}

fn route_of(h: &mut Headless) -> String {
    h.update(|cx| route::route(cx).href())
}

/// Whether the tree or the painted text names `text`.
fn shows(h: &mut Headless, text: &str) -> bool {
    h.tree().find(text).is_some() || h.elements().find(text).is_some()
}

/// Whether a name in the tree, or a painted text, contains `part`.
fn mentions(h: &mut Headless, part: &str) -> bool {
    h.tree()
        .nodes
        .iter()
        .any(|node| node.name.as_deref().is_some_and(|name| name.contains(part)))
        || h.elements().elements.iter().any(|element| {
            element
                .text
                .as_deref()
                .is_some_and(|text| text.contains(part))
        })
}

/// The center of the text field named `name` (not its label).
fn input_at(h: &mut Headless, name: &str) -> (f32, f32) {
    let tree = h.tree();
    let node = tree
        .nodes
        .iter()
        .find(|n| n.name.as_deref() == Some(name) && n.role.contains("Input"))
        .unwrap_or_else(|| panic!("no field {name}"));
    let c = node.bounds.center();
    (f32::from(c.x), f32::from(c.y))
}

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/headless/lam-asm")
}

/// Draws the frame where the renderer starts: saved for review, and checked to be a drawn
/// dark app (not empty, not one flat color).
fn snapshot(h: &mut Headless, name: &str) {
    if !h.can_draw() {
        eprintln!("no renderer on this machine: {name} has no picture");
        return;
    }
    let image = h.snapshot().expect("a picture");
    assert_eq!(image.dimensions(), (1400, 900), "{name}");
    let dir = out_dir();
    std::fs::create_dir_all(&dir).ok();
    image.save(dir.join(format!("{name}.png"))).expect("saved");
    let pixels: Vec<[u8; 4]> = image.pixels().map(|p| p.0).collect();
    let first = pixels[0];
    let varied = pixels.iter().filter(|p| **p != first).count();
    assert!(
        varied > pixels.len() / 50,
        "{name} drew something: {varied} varied pixels"
    );
    let dark = pixels
        .iter()
        .filter(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) < 200)
        .count();
    assert!(dark > pixels.len() / 3, "{name} is the dark theme");
}

#[test]
fn every_scene_opens_and_draws() {
    let _turn = turn();
    for (scene, _) in SCENES {
        let mut h = open(scene);
        assert!(shows(&mut h, "LAM ASM"), "{scene}: the sidebar's brand");
        snapshot(&mut h, scene);
    }
}

#[test]
fn the_sidebar_lists_the_apps_and_routes_to_them() {
    let _turn = turn();
    let mut h = open("home");
    for app in [
        "Home",
        "MT5 Account Stats",
        "Accounts",
        "Scheduler",
        "AI Review",
        "System Console",
        "Settings",
        "Economic Calendar",
    ] {
        assert!(h.tree().find(app).is_some(), "the sidebar lists {app}");
    }
    h.click("MT5 Account Stats").unwrap();
    h.settle(5);
    assert_eq!(route_of(&mut h), "/mt-stats");
    h.click("System Console").unwrap();
    h.settle(5);
    assert_eq!(route_of(&mut h), "/console");
    // Alt+Left goes back, as the browser's Back does on the web.
    h.keys("alt-left");
    h.settle(5);
    assert_eq!(route_of(&mut h), "/mt-stats");
}

#[test]
fn the_fleet_sorts_and_opens_an_account() {
    let _turn = turn();
    let mut h = open("stats");
    assert!(shows(&mut h, "Daily P/L"), "the P/L tiles");
    assert!(shows(&mut h, "Vantage-Live"), "the accounts table");
    h.click("IC-Live").unwrap();
    h.settle(5);
    assert_eq!(route_of(&mut h), "/mt-stats/IC-Live");
    assert!(shows(&mut h, "Balance and equity"), "the account's chart");
    snapshot(&mut h, "flow-live-account");
}

#[test]
fn an_account_has_its_charts_trades_and_profit_calendar() {
    let _turn = turn();
    let mut h = open("account");
    assert!(shows(&mut h, "Balance and equity"));
    assert!(shows(&mut h, "Daily P/L, last 30 days"));
    h.click("Trades").unwrap();
    h.settle(5);
    assert_eq!(route_of(&mut h), "/mt-stats/FTMO-01/trades");
    assert!(shows(&mut h, "EURUSD · H1"), "the candlestick chart");
    h.click("Profit calendar").unwrap();
    h.settle(5);
    assert!(
        h.tree().find("Profit calendar, November 2026").is_some(),
        "the month heatmap"
    );
    assert!(h.tree().nodes.iter().any(|n| {
        n.name
            .as_deref()
            .is_some_and(|name| name.starts_with("November 3: "))
    }));
}

#[test]
fn the_palette_and_the_shortcuts_move_around() {
    let _turn = turn();
    let mut h = open("home");
    h.keys("/");
    h.advance(0.5, 30.);
    h.settle(5);
    h.type_text("schedul");
    h.advance(0.5, 30.);
    h.settle(5);
    // Nothing is highlighted at first (the palette's FR7): Down picks the first result.
    h.keys("down");
    h.settle(5);
    h.keys("enter");
    h.advance(0.5, 30.);
    h.settle(5);
    assert_eq!(
        route_of(&mut h),
        "/scheduler",
        "the palette went to the Scheduler"
    );
    h.keys("g s");
    h.settle(5);
    assert_eq!(
        route_of(&mut h),
        "/mt-stats",
        "g then s opens Account Stats"
    );
    h.keys("?");
    h.settle(5);
    assert!(
        h.tree().find("Keyboard shortcuts").is_some(),
        "? lists the shortcuts"
    );
    snapshot(&mut h, "flow-shortcuts");
}

#[test]
fn the_scheduler_edits_a_draft_behind_a_save_bar() {
    let _turn = turn();
    let mut h = open("scheduler");
    assert!(shows(&mut h, "This week"), "the week grid");
    assert!(!shows(&mut h, "1 unsaved change"));
    h.click("window-0-day-sat").unwrap();
    h.settle(5);
    assert!(shows(&mut h, "1 unsaved change"), "a day chip made a draft");
    h.click("Save").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(
        h.tree().find("Yes, save schedule").is_some(),
        "saving asks first (T2)"
    );
    h.click("Yes, save schedule").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(!shows(&mut h, "1 unsaved change"), "saved");
}

#[test]
fn the_console_filters_and_clears_with_undo() {
    let _turn = turn();
    let mut h = open("console");
    assert!(shows(&mut h, "42 lines · newest at the bottom"));
    h.click("Errors only").unwrap();
    h.settle(5);
    assert!(
        !shows(&mut h, "42 lines · newest at the bottom"),
        "errors only"
    );
    h.click("Errors only").unwrap();
    h.click("Clear the view").unwrap();
    h.settle(5);
    assert!(shows(&mut h, "0 lines · newest at the bottom"));
    h.click("Undo").unwrap();
    h.settle(5);
    assert!(
        shows(&mut h, "42 lines · newest at the bottom"),
        "Undo restored the view"
    );
}

#[test]
fn customize_picks_colors_and_saves_them() {
    let _turn = turn();
    let mut h = open("customize");
    h.click("Accent color, #00a0d0").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(
        h.tree().find("Saturation and brightness").is_some(),
        "the picker's area"
    );
    assert!(h.tree().find("Hue").is_some(), "the hue slider");
    snapshot(&mut h, "flow-color-picker");
    // The area's thumb has focus; Down darkens the color, and the draft follows.
    h.keys("shift-down");
    h.settle(5);
    h.keys("escape");
    h.settle(5);
    assert!(shows(&mut h, "1 unsaved change"));
    h.click("Save").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(shows(&mut h, "Settings saved."), "{:?}", route_of(&mut h));
}

#[test]
fn the_safety_tiers_undo_confirm_hold_and_type() {
    let _turn = turn();
    let mut h = open("accounts");
    // T1: at once, with Undo.
    h.click("Unlink EA id 4471").unwrap();
    h.settle(5);
    assert!(h.tree().find("Unlink EA id 4471").is_none());
    h.click("Undo").unwrap();
    h.settle(5);
    assert!(
        h.tree().find("Unlink EA id 4471").is_some(),
        "Undo put it back"
    );
    // T2: a dialog naming the account.
    h.click("Algo Trading").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(h.tree().find("Yes, turn algo off").is_some());
    snapshot(&mut h, "flow-confirm");
    h.click("Yes, turn algo off").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(shows(&mut h, "Algo Trading is off on FTMO-01."));
    // T3: held for 1.5 s; letting go early does nothing.
    h.click("Close all trades").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    h.mouse_down("Hold to close all trades", gpui::MouseButton::Left, 1)
        .unwrap();
    h.advance(0.6, 30.);
    h.mouse_up("Hold to close all trades", gpui::MouseButton::Left, 1)
        .unwrap();
    h.settle(5);
    assert!(
        !shows(&mut h, "Every trade on this account was closed."),
        "an early release does nothing"
    );
    h.mouse_down("Hold to close all trades", gpui::MouseButton::Left, 1)
        .unwrap();
    h.advance(1.7, 30.);
    h.mouse_up("Hold to close all trades", gpui::MouseButton::Left, 1)
        .unwrap_or(());
    h.settle(5);
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(
        shows(&mut h, "Every trade on this account was closed."),
        "the hold confirmed"
    );
    // A typed confirmation: the password, then the hold.
    h.click("Delete account").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    let field = input_at(&mut h, "Account password");
    h.click(field).unwrap();
    h.type_text("wrong");
    h.mouse_down("Hold to delete account", gpui::MouseButton::Left, 1)
        .unwrap();
    h.advance(1.7, 30.);
    h.mouse_up("Hold to delete account", gpui::MouseButton::Left, 1)
        .unwrap();
    h.settle(5);
    assert!(shows(
        &mut h,
        "That isn't the account's password. Nothing was done."
    ));
    // The error under the field grew the dialog, which stays centered: find the field again.
    let field = input_at(&mut h, "Account password");
    h.click(field).unwrap();
    h.keys("secondary-a");
    h.type_text("lam-asm");
    h.settle(5);
    assert!(
        !shows(
            &mut h,
            "That isn't the account's password. Nothing was done."
        ),
        "typing cleared the error"
    );
    // The hold's success closes the dialog: release where it was.
    let hold = h.locate("Hold to delete account").unwrap();
    h.mouse_down(hold, gpui::MouseButton::Left, 1).unwrap();
    h.advance(1.7, 30.);
    h.mouse_up(hold, gpui::MouseButton::Left, 1).unwrap();
    h.settle(5);
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(shows(&mut h, "This account was deleted."));
}

#[test]
fn ai_review_renders_markdown_and_offers_its_export() {
    let _turn = turn();
    let mut h = open("review");
    assert!(shows(&mut h, "What worked"), "the Markdown's headings");
    assert!(
        shows(&mut h, "Pause XAUUSD from 13:15 to 14:00"),
        "its table"
    );
    assert!(h.tree().find("Export Markdown").is_some());
    // Natively the export asks where through the save dialog, which a headless run leaves
    // unanswered; the button only has to start it.
    h.click("Export Markdown").unwrap();
    h.settle(5);
    let route = route_of(&mut h);
    assert_eq!(route, Route::new("ai-review").href());
}

#[test]
fn the_desktop_sign_in_offers_the_device_flow() {
    let _turn = turn();
    let mut h = open("sign-in");
    assert!(shows(&mut h, "Your trading control center."));
    assert!(
        h.tree().find("Bot check").is_none(),
        "no bot check on the desktop"
    );
    assert!(
        h.tree().find("Sign in with the browser instead").is_some(),
        "the device flow's way in"
    );
    h.click("Sign in with the browser instead").unwrap();
    h.settle(5);
    assert!(shows(&mut h, "KX7P-M2QD"), "the code to approve");
    snapshot(&mut h, "flow-device-sign-in");
    h.click("Use email and password instead").unwrap();
    h.settle(5);
    assert!(h.tree().find("Password").is_some());
}

#[test]
fn signing_in_takes_the_accounts_password() {
    let _turn = turn();
    let mut h = open("sign-in");
    // The label focuses its field, as a browser's label does.
    h.click("Email").unwrap();
    h.type_text("ada@example.com");
    h.click("Password").unwrap();
    h.type_text("wrong");
    h.keys("enter");
    h.settle(5);
    assert!(shows(
        &mut h,
        "That email and password don't match. Try again."
    ));
    assert_eq!(route_of(&mut h), "/sign-in");
    h.click("Password").unwrap();
    h.keys("secondary-a");
    h.type_text("lam-asm");
    h.click("sign-in-submit").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert_eq!(route_of(&mut h), "/", "signed in: the app's home");
    assert!(shows(&mut h, "Signed in as ada@example.com."));
    // The palette signs out.
    h.keys("/");
    h.advance(0.5, 30.);
    h.settle(5);
    h.type_text("sign out");
    h.advance(0.5, 30.);
    h.settle(5);
    h.keys("down");
    h.keys("enter");
    h.advance(0.5, 30.);
    h.settle(5);
    assert_eq!(route_of(&mut h), "/sign-in");
}

#[test]
fn the_web_sign_in_has_a_bot_check_and_needs_its_token() {
    let _turn = turn();
    let mut h = open_on("sign-in", true);
    assert!(h.tree().find("Bot check").is_some(), "Turnstile's host");
    assert!(
        h.tree().find("Sign in with the browser instead").is_none(),
        "no device flow on the web"
    );
    h.click("Email").unwrap();
    h.type_text("ada@example.com");
    h.click("Password").unwrap();
    h.type_text("lam-asm");
    h.click("sign-in-submit").unwrap();
    h.settle(5);
    assert_eq!(
        route_of(&mut h),
        "/sign-in",
        "no token from the bot check (nothing loads here): the button stays disabled"
    );
    snapshot(&mut h, "flow-web-sign-in");
}

/// A VAPID public key as `node tools/push-test.mjs keys` prints one.
const VAPID_KEY: &str =
    "BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U";
const PUSH_TEST: &str = "Send test pushes to this browser";

#[test]
fn the_push_test_is_offered_on_the_web_when_the_address_gives_a_key() {
    let _turn = turn();
    let offer = |key: &'static str| {
        move |cx: &mut gpui::App| assert!(device_test::offer_push_test(key, cx))
    };
    let mut h = open_on("display", true);
    assert!(shows(&mut h, "Notifications"));
    assert!(!shows(&mut h, PUSH_TEST), "no key, no test");
    let mut h = open_with("display", false, offer(VAPID_KEY));
    assert!(!shows(&mut h, PUSH_TEST), "the desktop app has none");

    let mut h = open_with("display", true, offer(VAPID_KEY));
    assert!(shows(&mut h, "Web Push test"));
    assert!(shows(&mut h, PUSH_TEST));
    assert!(!shows(&mut h, "Stop test pushes"), "nothing to stop yet");
    // GPUI's test platform has no Push API: the page says so in a sentence, and nothing
    // is subscribed.
    h.click("push-test-subscribe").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    assert!(mentions(&mut h, "can't receive push notifications here"));
    assert!(!shows(&mut h, "Subscription"));
    snapshot(&mut h, "flow-push-test");

    // A key that is no P-256 key says so before anything is asked.
    let mut h = open_with("display", true, offer("not-a-vapid-key"));
    assert!(mentions(
        &mut h,
        "VAPID public key in the address isn't valid"
    ));
}

#[test]
fn the_turnstile_switch_keeps_the_bot_check() {
    let _turn = turn();
    let mut h = open_with("sign-in", true, |cx| {
        assert!(device_test::use_turnstile_site_key(
            "1x00000000000000000000BB",
            cx
        ))
    });
    assert!(h.tree().find("Bot check").is_some(), "Turnstile's host");
    assert_eq!(
        h.update(|cx| device_test::turnstile_site_key(cx)).as_ref(),
        "1x00000000000000000000BB"
    );
}

#[test]
fn the_hold_button_tells_screen_readers_what_to_do() {
    let _turn = turn();
    let mut h = open("accounts");
    h.click("Close all trades").unwrap();
    h.advance(0.5, 30.);
    h.settle(5);
    let tree = h.tree();
    let hold = tree
        .nodes
        .iter()
        .find(|n| n.name.as_deref() == Some("Hold to close all trades"))
        .expect("the hold button");
    assert!(
        hold.description
            .as_deref()
            .is_some_and(|d| d.starts_with("Press and hold for 1.5 seconds")),
        "{:?}",
        hold.description
    );
}

#[test]
fn a_live_fleet_shows_its_accounts_and_follows_the_feed() {
    use rustryx_lam_asm_example::live::{self, Feed};

    let _turn = turn();
    let mut h = Headless::new(assets());
    h.update(|cx| {
        init(cx);
        rustryx::primitives::set_dom_overlays_supported(Some(false), cx);
        // Forty accounts that report every second, read through the live-data cache.
        live::start(Feed::new(40, None), cx);
        route::navigate(Route::parse("/mt-stats"), cx);
    });
    h.open(size(px(1400.), px(900.)), 1.0, |_, cx| LamAsm::view(cx))
        .expect("the window opens");
    h.advance(0.5, 30.);
    h.settle(10);

    // The table is sorted by balance, largest first, and only the rows in view are built.
    let names: Vec<&'static str> = (1..=40).map(|n| &*format!("ACC-{n:02}").leak()).collect();
    let mut by_balance = live::accounts_at(&names, 1);
    by_balance.sort_by(|a, b| b.balance.total_cmp(&a.balance));
    let (richest, poorest) = (by_balance[0].name, by_balance[39].name);
    // Rows are named by their cells; the account switcher's button names one account too.
    let rows = |h: &mut Headless| {
        let elements = h.elements();
        names
            .iter()
            .filter(|name| elements.with_text(name).count() > 0)
            .count()
    };
    assert!(shows(&mut h, richest), "the first row: {richest}");
    assert!(
        !shows(&mut h, "FTMO-01"),
        "the fixed fleet gave way to the feed"
    );
    let built = rows(&mut h);
    assert!(
        (10..30).contains(&built),
        "the rows in view are built, not all forty: {built}"
    );
    assert!(
        h.elements().with_text(poorest).count() == 0,
        "{poorest} is below the fold"
    );

    // A number that moves is a value in a box (`value_text`): the box is its column's
    // width whatever the number says, so a new one changes no layout.
    let balance = rustryx_lam_asm_example::data::money(by_balance[0].balance, false);
    let boxes: Vec<f32> = h
        .elements()
        .with_text(&balance)
        .filter(|element| element.text.as_deref() == Some(balance.as_str()))
        .map(|element| f32::from(element.bounds.size.width))
        .collect();
    assert!(
        !boxes.is_empty() && boxes.iter().all(|width| *width > 90.),
        "{balance} is drawn in its column's box: {boxes:?}"
    );

    // A second later the backend has answered again and the numbers have moved.
    let before = h.elements().to_json().to_string();
    h.advance(1.2, 30.);
    h.settle(10);
    let after = h.elements().to_json().to_string();
    assert_ne!(before, after, "the page follows the feed");
    snapshot(&mut h, "live-fleet");

    let header_before = h
        .elements()
        .with_text("Daily P/L")
        .filter(|element| element.text.as_deref() == Some("Daily P/L"))
        .map(|element| f32::from(element.bounds.origin.y))
        .fold(f32::MIN, f32::max);
    // The table scrolls inside the page: its last row comes into view.
    h.wheel(richest, 0., 2000.).unwrap();
    h.advance(0.5, 30.);
    h.settle(10);
    assert!(shows(&mut h, poorest), "scrolled to {poorest}");
    // The header stayed where it was: its names are still at the top of the table.
    let header_y = |h: &mut Headless| {
        h.elements()
            .with_text("Daily P/L")
            .filter(|element| element.text.as_deref() == Some("Daily P/L"))
            .map(|element| f32::from(element.bounds.origin.y))
            .fold(f32::MIN, f32::max)
    };
    assert!(
        (header_y(&mut h) - header_before).abs() < 1.,
        "the header is pinned: {} then {}",
        header_before,
        header_y(&mut h)
    );
    assert_eq!(
        h.elements().with_text(richest).count(),
        0,
        "{richest} left the view, and is no longer built"
    );
    snapshot(&mut h, "live-fleet-end");
}

#[test]
fn a_recorded_backend_drives_the_fleet_with_no_backend() {
    use rustryx::primitives::net::tape::{self, Tape};
    use rustryx_lam_asm_example::data::money;
    use rustryx_lam_asm_example::live::{self, Feed};

    let _turn = turn();
    let recorded = Tape::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/tapes/fleet.json"
    ))
    .expect("the tape");
    let mut h = Headless::new(assets());
    let replay = h.update(|cx| {
        init(cx);
        rustryx::primitives::set_dom_overlays_supported(Some(false), cx);
        // The tape is the network: every request the app makes is answered from it.
        let replay = tape::replay(recorded, cx);
        // The fleet comes from a backend, asked every second. The tape is LAM ASM's Worker
        // (`GET /api/data`, five accounts a load generator's PC reported), recorded on
        // 2026-12-05; it replays against any host.
        // Polled only: this tape holds no live frames (`live.json` does).
        live::start_from_api(
            "https://lam.test",
            None,
            Feed::new(1, Some(1000)).frames(false),
            cx,
        );
        route::navigate(Route::parse("/mt-stats"), cx);
        replay
    });
    h.open(size(px(1400.), px(900.)), 1.0, |_, cx| LamAsm::view(cx))
        .expect("the window opens");
    h.advance(0.3, 30.);
    h.settle(10);

    // The first recorded answer: its five accounts, and none of the built-in ones. LAM ASM
    // sends every number as text; the fleet shows them as money.
    for name in ["Acc-0-0", "Acc-0-1", "Acc-0-2", "Acc-0-3", "Acc-0-4"] {
        assert!(shows(&mut h, name), "{name} came from the tape");
    }
    assert!(!shows(&mut h, "ACC-01"));
    assert!(
        shows(&mut h, &money(19_912.25, false)),
        "the first answer's equity"
    );
    snapshot(&mut h, "fleet-from-a-tape");

    // A second later the app asks again and shows the second answer.
    h.advance(1.2, 30.);
    h.settle(10);
    assert!(
        shows(&mut h, &money(20_179.45, false)),
        "the second answer's equity"
    );
    assert!(!shows(&mut h, &money(19_912.25, false)));
    // Then the third, which keeps answering for as long as the page polls.
    h.advance(1.0, 30.);
    h.settle(10);
    assert!(shows(&mut h, &money(20_200.26, false)));
    h.advance(2.2, 30.);
    h.settle(10);
    assert!(shows(&mut h, &money(20_200.26, false)));

    assert!(replay.misses().is_empty(), "{:?}", replay.misses());
    let requests = replay.requests();
    assert!(requests.len() >= 3, "{requests:?}");
    assert!(
        requests
            .iter()
            .all(|r| r == "GET https://lam.test/api/data"),
        "{requests:?}"
    );
    tape::stop();
}

/// LAM ASM's live frames between polls: a tape of the real Worker (2026-12-08, five accounts a
/// load generator's PC reported each second) with two `/api/data` answers and each account's
/// `/ws/view/<account>` socket, its `welcome` and the `live` frames of four seconds. The app
/// opens a socket for each account the first answer lists, and every frame moves its row's
/// equity, where polling alone would show the answer of ten seconds before.
#[test]
fn recorded_live_frames_move_the_fleet_between_polls() {
    use rustryx::primitives::net::tape::{self, Tape};
    use rustryx_lam_asm_example::data::money;
    use rustryx_lam_asm_example::live::{self, Feed};

    let _turn = turn();
    let recorded = Tape::load(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/tapes/live.json"
    ))
    .expect("the tape");
    let mut h = Headless::new(assets());
    let replay = h.update(|cx| {
        init(cx);
        rustryx::primitives::set_dom_overlays_supported(Some(false), cx);
        let replay = tape::replay(recorded, cx);
        // Polled every ten seconds, so only the frames move the fleet in the next four.
        live::start_from_api("https://lam.test", None, Feed::new(1, Some(10_000)), cx);
        route::navigate(Route::parse("/mt-stats"), cx);
        replay
    });
    h.open(size(px(1400.), px(900.)), 1.0, |_, cx| LamAsm::view(cx))
        .expect("the window opens");
    h.advance(0.3, 30.);
    h.settle(10);

    // The first answer said 13,823.18 for Acc-0-1; its socket's welcome said the same, and
    // its first live frame, 117 ms in, 25,852.70.
    for name in ["Acc-0-0", "Acc-0-1", "Acc-0-2", "Acc-0-3", "Acc-0-4"] {
        assert!(shows(&mut h, name), "{name} came from the tape");
    }
    assert!(
        shows(&mut h, &money(25_852.70, false)),
        "the first live frame's equity"
    );
    assert!(!shows(&mut h, &money(13_823.18, false)));
    snapshot(&mut h, "fleet-live-frames");

    // A frame each second, with no poll between them.
    for equity in [17_712.92, 21_047.48, 27_740.48] {
        h.advance(1.0, 30.);
        h.settle(10);
        assert!(
            shows(&mut h, &money(equity, false)),
            "the frame of {equity}"
        );
    }

    assert!(replay.misses().is_empty(), "{:?}", replay.misses());
    let requests = replay.requests();
    assert_eq!(
        requests.iter().filter(|r| r.contains("/api/data")).count(),
        1,
        "one poll in the four seconds: {requests:?}"
    );
    tape::stop();
}

#[test]
fn the_fleets_text_is_selected_by_dragging_and_copied() {
    use gpui::{MouseButton, point};
    use rustryx_lam_asm_example::data::money;
    use rustryx_lam_asm_example::live::{self, Feed};

    let _turn = turn();
    let mut h = Headless::new(assets());
    h.update(|cx| {
        init(cx);
        rustryx::primitives::set_dom_overlays_supported(Some(false), cx);
        // A fleet that stands still: an hour between answers.
        live::start(Feed::new(40, Some(3_600_000)), cx);
        route::navigate(Route::parse("/mt-stats"), cx);
    });
    h.open(size(px(1400.), px(900.)), 1.0, |_, cx| LamAsm::view(cx))
        .expect("the window opens");
    h.advance(0.5, 30.);
    h.settle(10);
    let names: Vec<&'static str> = (1..=40).map(|n| &*format!("ACC-{n:02}").leak()).collect();
    let mut rows = live::accounts_at(&names, 1);
    rows.sort_by(|a, b| b.balance.total_cmp(&a.balance));
    let (first, second) = (rows[0].clone(), rows[1].clone());
    let selected = |h: &mut Headless| {
        h.update_window(|window, _| window.selected_text())
            .expect("the window")
    };
    let clipboard =
        |h: &mut Headless| h.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()));
    let bounds_of = |h: &mut Headless, text: &str| {
        h.elements()
            .with_text(text)
            .find(|element| element.text.as_deref() == Some(text))
            .unwrap_or_else(|| panic!("{text} is drawn"))
            .bounds
    };

    // A double click takes a word and Ctrl+C copies it; a third click takes the whole text.
    let title = bounds_of(&mut h, "MT5 Account Stats");
    h.double_click(title.center()).unwrap();
    h.settle(4);
    assert_eq!(selected(&mut h).as_deref(), Some("Account"));
    h.keys("secondary-c");
    assert_eq!(clipboard(&mut h).as_deref(), Some("Account"));
    h.mouse_down(title.center(), MouseButton::Left, 3).unwrap();
    h.mouse_up(title.center(), MouseButton::Left, 3).unwrap();
    h.settle(4);
    assert_eq!(selected(&mut h).as_deref(), Some("MT5 Account Stats"));
    let balance = money(first.balance, false);

    // A drag from one row's name to the next row's balance: each row one line, a tab
    // between its cells, as a spreadsheet wants them.
    let from = bounds_of(&mut h, first.name);
    let to = bounds_of(&mut h, &money(second.balance, false));
    h.drag(
        point(from.left() + px(1.), from.center().y),
        point(to.right() - px(1.), to.center().y),
        6,
        1. / 60.,
    )
    .unwrap();
    h.settle(4);
    let copied = selected(&mut h).expect("the drag selected text");
    let lines: Vec<&str> = copied.split('\n').collect();
    assert_eq!(lines.len(), 2, "{copied:?}");
    let cells: Vec<&str> = lines[0].split('\t').collect();
    assert_eq!(cells.len(), 7, "{copied:?}");
    assert!(cells[0].starts_with(first.name), "{copied:?}");
    assert_eq!(cells[2], balance, "{copied:?}");
    assert_eq!(cells[3], money(first.equity, false), "{copied:?}");
    let next: Vec<&str> = lines[1].split('\t').collect();
    assert!(next[0].starts_with(second.name), "{copied:?}");
    assert_eq!(
        next.last().copied(),
        Some(money(second.balance, false).as_str())
    );
    // The drag ended on a row and opened none.
    assert_eq!(route_of(&mut h), "/mt-stats");
    snapshot(&mut h, "fleet-selection");
    // A right click on what is selected offers Copy.
    h.right_click(point(from.left() + px(4.), from.center().y))
        .unwrap();
    h.advance(0.4, 30.);
    h.settle(6);
    h.click("Copy").expect("the selection's menu has Copy");
    h.advance(0.4, 30.);
    h.settle(6);
    assert_eq!(clipboard(&mut h).as_deref(), Some(copied.as_str()));
    assert_eq!(selected(&mut h).as_deref(), Some(copied.as_str()));

    // Ctrl+A takes the page's text; a press beside text lets the selection go.
    h.keys("secondary-a");
    h.settle(4);
    let all = selected(&mut h).expect("everything");
    assert!(
        all.contains("MT5 Account Stats") && all.contains(first.name),
        "{all:?}"
    );
    assert!(!all.contains("Export Excel"), "a button's text is left out");
    // A press on a button leaves it (the button could act on it)...
    let export = h.locate("Export Excel").unwrap();
    h.mouse_down(export, MouseButton::Left, 1).unwrap();
    h.mouse_up(export, MouseButton::Left, 1).unwrap();
    h.settle(4);
    assert!(
        selected(&mut h).is_some(),
        "a button's press keeps the selection"
    );
    h.mouse_down(point(px(700.), px(60.)), MouseButton::Left, 1)
        .unwrap();
    h.mouse_up(point(px(700.), px(60.)), MouseButton::Left, 1)
        .unwrap();
    h.settle(4);
    assert_eq!(selected(&mut h), None);

    // A plain click on a row still opens it.
    h.click(first.name).unwrap();
    h.settle(6);
    assert_eq!(route_of(&mut h), format!("/mt-stats/{}", first.name));
}

#[test]
fn the_trade_history_builds_the_rows_in_view_and_keeps_its_header() {
    use rustryx_lam_asm_example::data;

    let _turn = turn();
    let mut h = open("history");
    assert!(
        h.elements().with_text("5,000 closed trades").count() > 0,
        "the summary"
    );
    let trades = data::history(&data::accounts()[0]);
    let (first, last) = (trades[0].id.to_string(), trades[4999].id.to_string());
    assert!(shows(&mut h, &first), "the newest trade");
    // One capture of the frame, searched for each trade's ticket.
    let painted: std::collections::HashSet<String> = h
        .elements()
        .elements
        .iter()
        .filter_map(|element| element.text.clone())
        .collect();
    let built = trades
        .iter()
        .filter(|trade| painted.contains(&trade.id.to_string()))
        .count();
    assert!(
        (10..40).contains(&built),
        "a screenful of five thousand: {built}"
    );

    let header = |h: &mut Headless| {
        h.elements()
            .with_text("Ticket")
            .map(|element| f32::from(element.bounds.origin.y))
            .fold(f32::MIN, f32::max)
    };
    let header_before = header(&mut h);
    // To the end: five thousand rows of 37 px.
    h.wheel(first.as_str(), 0., 200_000.).unwrap();
    h.advance(0.5, 30.);
    h.settle(10);
    assert!(shows(&mut h, &last), "the oldest trade");
    assert!(
        h.elements().with_text(&first).count() == 0,
        "the newest left"
    );
    assert!(
        (header(&mut h) - header_before).abs() < 1.,
        "the header stayed"
    );
    snapshot(&mut h, "history-end");
}
