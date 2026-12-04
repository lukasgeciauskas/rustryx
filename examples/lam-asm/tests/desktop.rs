//! The LAM ASM-like example's desktop side (`src/desktop.rs`) on GPUI's test platform, which
//! records the tray icon, the notifications, opened URLs and quit requests instead of showing
//! them: nothing reaches this machine's notification area or notification center.

#![cfg(not(target_family = "wasm"))]

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, NotificationPermission, Render,
    SharedString, SystemNotificationResponse, TestAppContext, TrayEvent, TrayIcon, TrayMenuItem,
    Window, div,
};
use rustryx::primitives::notify::Delivered;
use rustryx::theme::Appearance;
use rustryx_lam_asm_example::desktop::{
    self, APP_ID, APP_NAME, DASHBOARD_URL, TrayState, badge, menu,
};

/// A stand-in for the app's view: what matters here is which view a window shows.
struct Home;

impl Render for Home {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The app as `main` starts it, minus the registry (`desktop::start` registers the activator
/// on Windows; tests never do): Rustryx, then the desktop side, then its window.
fn start(cx: &mut TestAppContext) -> Rc<RefCell<Vec<Entity<Home>>>> {
    let built: Rc<RefCell<Vec<Entity<Home>>>> = Rc::default();
    cx.update(|cx| {
        rustryx_lam_asm_example::init(cx);
        let built = built.clone();
        desktop::install_with(cx, move |cx| {
            let view = cx.new(|_| Home);
            built.borrow_mut().push(view.clone());
            view
        });
        desktop::show_window(cx);
    });
    cx.run_until_parked();
    built
}

fn icon(cx: &TestAppContext) -> TrayIcon {
    cx.tray_icon().expect("the tray shows the icon")
}

fn choose(cx: &mut TestAppContext, id: &str) {
    cx.simulate_tray_event(TrayEvent::MenuItem(SharedString::from(id.to_string())));
    cx.run_until_parked();
}

/// The menu's actions as (id, label, checked).
fn actions(items: &[TrayMenuItem]) -> Vec<(String, String, Option<bool>)> {
    items
        .iter()
        .flat_map(|item| match item {
            TrayMenuItem::Action {
                id, label, checked, ..
            } => vec![(id.to_string(), label.to_string(), *checked)],
            TrayMenuItem::Submenu { items, .. } => actions(items),
            TrayMenuItem::Separator => Vec::new(),
        })
        .collect()
}

fn checked(cx: &TestAppContext, id: &str) -> Option<bool> {
    actions(&icon(cx).menu)
        .into_iter()
        .find(|(each, _, _)| each == id)
        .and_then(|(_, _, checked)| checked)
}

/// Saves the tray's picture for review, next to the headless snapshots.
fn save(cx: &TestAppContext, name: &str) {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/headless/lam-asm");
    std::fs::create_dir_all(&dir).ok();
    std::fs::write(
        dir.join(format!("tray-{name}.png")),
        icon(cx).image.to_png().unwrap(),
    )
    .ok();
}

/// The colour at the centre of the icon's status dot, and the token colour it should be.
fn dot(cx: &mut TestAppContext, state: TrayState) -> ([u8; 4], [u8; 4]) {
    let image = icon(cx).image;
    let expected = cx.update(|cx| {
        let (theme, _) = rustryx::theme::active(cx);
        let tokens = theme.tokens(Appearance::Dark);
        let geometry = badge(state, tokens).geometry(image.width());
        let gpui::Rgba { r, g, b, .. } = gpui::Rgba::from(state.color(tokens));
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        (geometry, [byte(r), byte(g), byte(b), 255])
    });
    let (x, y) = expected.0.center;
    let offset = ((y as u32 * image.width() + x as u32) * 4) as usize;
    (
        image.rgba()[offset..offset + 4].try_into().unwrap(),
        expected.1,
    )
}

fn windows(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| cx.windows().len())
}

fn close_window(cx: &mut TestAppContext) {
    cx.update(|cx| {
        for window in cx.windows() {
            window
                .update(cx, |_, window, _| window.remove_window())
                .ok();
        }
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_tray_shows_the_green_icon_its_tooltip_and_the_menu(cx: &mut TestAppContext) {
    start(cx);
    assert_eq!(
        cx.app_identity(),
        Some((APP_ID.into(), APP_NAME.into())),
        "Windows needs the identity for its toasts"
    );
    assert!(cx.update(|cx| desktop::tray_shown(cx)));
    let shown = icon(cx);
    let accounts = rustryx_lam_asm_example::data::accounts().len();
    assert_eq!(
        shown.tooltip.as_ref(),
        format!("LAM ASM: {accounts} of {accounts} accounts connected")
    );
    let side = shown.image.width();
    assert_eq!(side, shown.image.height());
    assert_eq!(side, rustryx::icons::tray::platform_tray_size() * 2);
    let labels: Vec<String> = shown
        .menu
        .iter()
        .map(|item| match item {
            TrayMenuItem::Action { label, .. } | TrayMenuItem::Submenu { label, .. } => {
                label.to_string()
            }
            TrayMenuItem::Separator => "-".into(),
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Open LAM ASM",
            "Open dashboard",
            "-",
            "Notifications",
            "Simulate",
            "-",
            "Quit"
        ]
    );
    assert_eq!(checked(cx, menu::NOTIFICATIONS), Some(true));
    assert_eq!(checked(cx, menu::OPEN), None, "a plain item");
    assert_eq!(checked(cx, menu::SIMULATE_RUNNING), Some(true));
    let (got, want) = dot(cx, TrayState::Running);
    assert_eq!(got, want, "a green dot: t.color.success");
    save(cx, "running");
    // The logo's accent ring on its left, away from the dot.
    let ring = &shown.image.rgba()[(((side / 2) * side + side * 3 / 32) * 4) as usize..][..4];
    assert_eq!(ring, [0x00, 0xa0, 0xd0, 0xff]);
}

#[gpui::test]
fn each_state_has_its_colour_and_tooltip_and_only_changes_reach_the_tray(cx: &mut TestAppContext) {
    start(cx);
    let before = cx.tray_icon_history().len();
    choose(cx, menu::SIMULATE_ATTENTION);
    assert_eq!(cx.update(|cx| desktop::state(cx)), TrayState::Attention);
    assert_eq!(icon(cx).tooltip.as_ref(), "LAM ASM: connecting…");
    let (got, want) = dot(cx, TrayState::Attention);
    assert_eq!(got, want, "an amber dot: t.color.warning");
    save(cx, "attention");
    assert_eq!(checked(cx, menu::SIMULATE_ATTENTION), Some(true));
    assert_eq!(checked(cx, menu::SIMULATE_RUNNING), Some(false));

    choose(cx, menu::SIMULATE_PROBLEM);
    assert_eq!(
        icon(cx).tooltip.as_ref(),
        "LAM ASM: the connector is not running"
    );
    let (got, want) = dot(cx, TrayState::Problem);
    assert_eq!(got, want, "a red dot: t.color.error");
    save(cx, "problem");
    let after = cx.tray_icon_history().len();
    assert_eq!(after - before, 2, "two changes reached the platform");
    // The same state again changes nothing.
    choose(cx, menu::SIMULATE_PROBLEM);
    assert_eq!(cx.tray_icon_history().len(), after);
}

#[gpui::test]
fn closing_the_window_hides_to_the_tray_and_a_click_opens_it_again(cx: &mut TestAppContext) {
    let built = start(cx);
    assert_eq!(windows(cx), 1);
    close_window(cx);
    assert_eq!(windows(cx), 0, "the window closed");
    assert_eq!(cx.quit_requests(), 0, "the app runs on in the tray");
    assert!(cx.tray_icon().is_some());

    cx.simulate_tray_event(TrayEvent::Click);
    cx.run_until_parked();
    assert_eq!(windows(cx), 1, "a click opens it again");
    assert_eq!(built.borrow().len(), 1, "on the same app, not a new one");
    let root = cx.update(|cx| {
        cx.windows()[0]
            .downcast::<Home>()
            .and_then(|window| window.root(cx).ok())
            .map(|view| view.entity_id())
    });
    assert_eq!(root, Some(built.borrow()[0].entity_id()));

    // With the window open, a double click or Open LAM ASM brings it forward: still one.
    cx.simulate_tray_event(TrayEvent::DoubleClick);
    choose(cx, menu::OPEN);
    assert_eq!(windows(cx), 1);
    close_window(cx);
    choose(cx, menu::OPEN);
    assert_eq!(windows(cx), 1, "Open LAM ASM opens it");
}

#[gpui::test]
fn open_dashboard_and_quit(cx: &mut TestAppContext) {
    start(cx);
    choose(cx, menu::DASHBOARD);
    assert_eq!(cx.opened_url().as_deref(), Some(DASHBOARD_URL));
    assert_eq!(cx.quit_requests(), 0);
    choose(cx, menu::QUIT);
    assert_eq!(cx.quit_requests(), 1);
}

#[gpui::test]
fn a_problem_raises_a_notification_whose_click_opens_the_window(cx: &mut TestAppContext) {
    start(cx);
    close_window(cx);
    choose(cx, menu::SIMULATE_PROBLEM);
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 1);
    let alert = &shown[0];
    assert_eq!(alert.title.as_ref(), "LAM ASM is not running");
    assert!(alert.body.contains("Restart connector"));
    assert_eq!(alert.actions.len(), 1);
    assert_eq!(alert.actions[0].id.as_ref(), menu::OPEN);
    assert_eq!(alert.actions[0].label.as_ref(), "Open LAM ASM");
    assert_eq!(
        cx.update(|cx| desktop::last_alert(cx))
            .map(|a| a.delivered()),
        Some(Delivered::System(alert.tag.clone()))
    );
    assert_eq!(windows(cx), 0);

    // A click on the notification's body opens the window.
    cx.simulate_system_notification_response(SystemNotificationResponse {
        tag: alert.tag.clone(),
        action_id: None,
    });
    cx.run_until_parked();
    assert_eq!(windows(cx), 1);

    // The recovery takes the problem's notification back and says so.
    choose(cx, menu::SIMULATE_RUNNING);
    assert_eq!(
        cx.dismissed_system_notifications(),
        std::slice::from_ref(&alert.tag)
    );
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[1].title.as_ref(), "LAM ASM is running again");
    // Its button also opens the window, once closed.
    close_window(cx);
    cx.simulate_system_notification_response(SystemNotificationResponse {
        tag: shown[1].tag.clone(),
        action_id: Some(menu::OPEN.into()),
    });
    cx.run_until_parked();
    assert_eq!(windows(cx), 1);
}

#[gpui::test]
fn the_notifications_item_turns_alerts_off_and_on(cx: &mut TestAppContext) {
    start(cx);
    choose(cx, menu::NOTIFICATIONS);
    assert_eq!(checked(cx, menu::NOTIFICATIONS), Some(false));
    assert!(!cx.update(|cx| desktop::notifications_on(cx)));
    choose(cx, menu::SIMULATE_PROBLEM);
    assert!(cx.shown_system_notifications().is_empty(), "silenced");
    assert_eq!(
        icon(cx).tooltip.as_ref(),
        "LAM ASM: the connector is not running"
    );
    choose(cx, menu::NOTIFICATIONS);
    assert_eq!(checked(cx, menu::NOTIFICATIONS), Some(true));
    choose(cx, menu::SIMULATE_RUNNING);
    assert_eq!(cx.shown_system_notifications().len(), 1, "on again");
}

#[gpui::test]
fn without_permission_the_alert_is_a_toast_in_the_window(cx: &mut TestAppContext) {
    cx.set_notification_permission(NotificationPermission::Denied);
    start(cx);
    choose(cx, menu::SIMULATE_PROBLEM);
    assert!(cx.shown_system_notifications().is_empty());
    let delivered = cx
        .update(|cx| desktop::last_alert(cx))
        .map(|a| a.delivered());
    let window = cx.update(|cx| cx.windows()[0]);
    assert_eq!(delivered, Some(Delivered::InApp(window)));
}

#[gpui::test]
fn without_a_tray_the_app_quits_with_its_window(cx: &mut TestAppContext) {
    cx.set_tray_supported(false);
    start(cx);
    assert!(!cx.update(|cx| desktop::tray_shown(cx)));
    assert!(cx.tray_icon().is_none());
    close_window(cx);
    let quits = if cfg!(target_os = "macos") { 0 } else { 1 };
    assert_eq!(cx.quit_requests(), quits, "no tray to hide in");
}

#[gpui::test]
fn the_real_app_view_opens_and_is_kept(cx: &mut TestAppContext) {
    cx.update(|cx: &mut App| {
        rustryx_lam_asm_example::init(cx);
        desktop::install(cx);
        desktop::show_window(cx);
    });
    cx.run_until_parked();
    let first = cx.update(|cx| {
        cx.windows()[0]
            .downcast::<rustryx_lam_asm_example::LamAsm>()
            .and_then(|window| window.root(cx).ok())
            .map(|view| view.entity_id())
    });
    assert!(first.is_some(), "the window shows LAM ASM");
    close_window(cx);
    cx.simulate_tray_event(TrayEvent::Click);
    cx.run_until_parked();
    let again = cx.update(|cx| {
        cx.windows()[0]
            .downcast::<rustryx_lam_asm_example::LamAsm>()
            .and_then(|window| window.root(cx).ok())
            .map(|view| view.entity_id())
    });
    assert_eq!(again, first, "the same app, its route and settings kept");
}

#[gpui::test]
fn a_later_start_opens_the_window_again_on_its_route(cx: &mut TestAppContext) {
    use rustryx::primitives::route::{self, Route};
    use rustryx::primitives::single_instance::Launch;

    cx.update(|cx: &mut App| {
        rustryx_lam_asm_example::init(cx);
        desktop::install(cx);
        desktop::show_window(cx);
    });
    cx.run_until_parked();
    // Hidden in the tray, as after the window's close button.
    close_window(cx);
    assert!(cx.update(|cx| cx.windows().is_empty()));
    cx.update(|cx| {
        desktop::second_launch(
            Launch {
                args: vec!["--route".into(), "/mt-stats".into()],
                cwd: None,
            },
            cx,
        )
    });
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.windows().len()), 1, "the window is back");
    assert_eq!(cx.update(|cx| route::route(cx)), Route::parse("/mt-stats"));
    // Another start with the window open brings it forward: still one window.
    cx.update(|cx| desktop::second_launch(Launch::default(), cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| cx.windows().len()), 1);
}
