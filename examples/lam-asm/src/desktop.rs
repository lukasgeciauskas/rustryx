//! LAM ASM's desktop side, natively (a module the browser build leaves out): the tray icon and
//! the alerts of LAM ASM's Windows app (`connector/cmd/lamasm-desktop`: `tray.go`,
//! `alerts.go`), on Rustryx and the GPUI fork's tray (R47) and notifications (R48).
//!
//! - **The icon**: LAM ASM's logo (the accent ring with its L) with a status dot in a token
//!   colour, drawn by [`rustryx::icons::tray`]: green while running (`t.color.success`), amber
//!   when something needs a look (`t.color.warning`), red on a problem (`t.color.error`). Its
//!   tooltip says which.
//! - **The menu**: Open LAM ASM, Open dashboard, Notifications (a check item) and Quit; this
//!   example has no connector, so a Simulate submenu stands in for it ([`report`]).
//! - **Hide to tray**: a click on the icon opens the window; closing the window leaves the app
//!   running in the tray (GPUI's `QuitMode::Default` keeps an app with a tray icon), and the
//!   window opens again on the same app, where it was.
//! - **Alerts**: a problem raises an alert through [`rustryx::primitives::notify`] (a desktop
//!   notification, or a Toast where there are none) whose click opens the window; the
//!   recovery raises another. The Notifications item turns them off.
//! - **Windows**: the app's identity (`set_app_identity`), without which Windows shows no
//!   toast, and the notification activator ([`register_activation`]), which brings a click
//!   on a toast in the notification center, or after the app quit, back to the app.
//! - **One instance**: `main` claims the app ([`instance_id`],
//!   [`rustryx::primitives::single_instance`]) before anything starts, so a second start (the
//!   Start menu, a shortcut) hands its command line over and ends; [`second_launch`] brings
//!   the window forward, or opens it again from the tray, as `main.go`'s
//!   `SingleInstanceLock` and `secondInstance` do.
//!
//! `rustryx docs desktop` explains each part; `tests/desktop.rs` checks them on GPUI's test
//! platform, which records the tray and the notifications instead of showing them.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Entity, Global, Hsla, Render, SharedString, TrayEvent, TrayIcon, TrayIconImage,
    TrayMenuItem, WindowBounds, WindowOptions, px, size,
};
use rustryx::icons::tray::{StatusBadge, TrayPicture};
use rustryx::primitives::notify::{Alert, AlertHandle, notify};
use rustryx::primitives::route::{self, Route};
use rustryx::primitives::single_instance::Launch;
use rustryx::theme::{Appearance, Tokens};

use crate::LamAsm;

/// The app's identity: Windows' AppUserModelID, which its toasts and taskbar button carry. Its
/// own, not LAM ASM's (`LAM ASM`, `install.AppName`), so the example never takes over the
/// real app's registration.
pub const APP_ID: &str = "Rustryx.LamAsmExample";

/// The app's name on its notifications.
pub const APP_NAME: &str = "LAM ASM (Rustryx example)";

/// Where Open dashboard goes. LAM ASM opens it signed in, through a one-time handoff code in
/// the fragment (`/handoff#<code>`, DESKTOP_APP.md); the example has no account.
pub const DASHBOARD_URL: &str = "https://asm.lamitsolutions.com/";

/// The window's size when it opens.
const WINDOW_SIZE: (f32, f32) = (1400.0, 900.0);

/// The status dot's diameter, a share of the picture: LAM ASM's dot is 11 pixels of 32.
pub const BADGE_DIAMETER: f32 = 0.36;

/// LAM ASM's logo as `tray.go` draws it: an accent ring round a dark disc, with an L.
pub const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="13.25" fill="#111417" stroke="#00a0d0" stroke-width="3.5"/><path d="M11 9h3v10h6v3h-9z" fill="#e6e9ec"/></svg>"##;

/// The ids of the tray menu's items.
pub mod menu {
    /// Open LAM ASM: shows the window.
    pub const OPEN: &str = "open";
    /// Open dashboard: the hosted app in the browser.
    pub const DASHBOARD: &str = "dashboard";
    /// Notifications: the check item that turns alerts on and off.
    pub const NOTIFICATIONS: &str = "notifications";
    /// Simulate: the example's stand-in for the connector's state.
    pub const SIMULATE_RUNNING: &str = "simulate-running";
    /// Simulate: something needs a look.
    pub const SIMULATE_ATTENTION: &str = "simulate-attention";
    /// Simulate: a problem.
    pub const SIMULATE_PROBLEM: &str = "simulate-problem";
    /// Quit: ends the app and removes the icon.
    pub const QUIT: &str = "quit";
}

/// The tray's three states (`tray.go`'s `trayOK`, `trayWarn` and `trayDown`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayState {
    /// Connected, every account reporting: green.
    #[default]
    Running,
    /// Something needs a look (connecting, an account not reporting, the licence): amber.
    Attention,
    /// Not connected: the connector isn't running, or the PC isn't linked: red.
    Problem,
}

impl TrayState {
    /// The status dot's colour: the theme's success, warning or error (danger) token.
    pub fn color(self, tokens: &Tokens) -> Hsla {
        match self {
            TrayState::Running => tokens.color.success,
            TrayState::Attention => tokens.color.warning,
            TrayState::Problem => tokens.color.error,
        }
    }

    /// The tooltip, as `alerts.go` words it.
    pub fn tooltip(self) -> SharedString {
        match self {
            TrayState::Running => {
                let accounts = crate::data::accounts().len();
                format!("LAM ASM: {accounts} of {accounts} accounts connected").into()
            }
            TrayState::Attention => "LAM ASM: connecting…".into(),
            TrayState::Problem => "LAM ASM: the connector is not running".into(),
        }
    }

    /// The menu item that simulates it.
    fn simulated_by(self) -> &'static str {
        match self {
            TrayState::Running => menu::SIMULATE_RUNNING,
            TrayState::Attention => menu::SIMULATE_ATTENTION,
            TrayState::Problem => menu::SIMULATE_PROBLEM,
        }
    }
}

/// Opens the app's window on the kept view and brings the app forward once it is open (window
/// creation is asynchronous: GPUI's `open_window` returns a task).
type OpenWindow = Rc<dyn Fn(&mut App)>;

struct Desktop {
    state: TrayState,
    notifications: bool,
    /// Whether the tray shows the icon (false where the platform has no tray).
    tray: bool,
    open_window: OpenWindow,
    last_alert: Option<AlertHandle>,
}

impl Global for Desktop {}

/// Sets up the desktop side as the app starts, before its window opens: on Windows the
/// notification activator ([`register_activation`]), then [`install`]. Only `main` calls
/// it: it writes to this user's registry, which no test may do.
pub fn start(cx: &mut App) {
    #[cfg(target_os = "windows")]
    if let Err(error) = register_activation() {
        eprintln!("lam-asm-example: no notification activator: {error:#}");
    }
    install(cx);
}

/// The tray icon, its menu and the alerts, for the LAM ASM view ([`install_with`]).
pub fn install(cx: &mut App) {
    install_with(cx, LamAsm::view);
}

/// The tray icon, its menu and the alerts, for an app whose window shows the view `build`
/// makes. The app keeps that view while its window is closed (hidden in the tray), and a
/// window opened again shows it; a window already open on such a view is adopted.
pub fn install_with<V: Render>(cx: &mut App, build: impl Fn(&mut App) -> Entity<V> + 'static) {
    // Windows shows an unpackaged app's toasts only once it has an identity (call it before
    // the window opens, so its taskbar button carries it too); Linux names its notifications
    // with it; elsewhere it costs nothing.
    cx.set_app_identity(APP_ID, APP_NAME);

    let kept: Rc<RefCell<Option<Entity<V>>>> = Rc::default();
    let adopted = cx
        .windows()
        .into_iter()
        .find_map(|window| window.downcast::<V>())
        .and_then(|window| window.root(cx).ok());
    *kept.borrow_mut() = adopted;
    {
        // However its window opens, the app's first view is the one kept.
        let kept = kept.clone();
        cx.observe_new::<V>(move |_, _, cx| {
            if kept.borrow().is_none() {
                *kept.borrow_mut() = Some(cx.entity());
            }
        })
        .detach();
    }
    let open_window: OpenWindow = Rc::new(move |cx: &mut App| {
        let existing = kept.borrow().clone();
        let view = match existing {
            Some(view) => view,
            None => {
                let view = build(cx);
                *kept.borrow_mut() = Some(view.clone());
                view
            }
        };
        let bounds = Bounds::centered(None, size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |_, _| view,
        );
        cx.spawn(async move |cx| match opening.await {
            Ok(_) => cx.update(|cx| cx.activate(true)),
            Err(error) => eprintln!("failed to open the window: {error}"),
        })
        .detach();
    });

    cx.set_global(Desktop {
        state: TrayState::Running,
        notifications: true,
        tray: false,
        open_window,
        last_alert: None,
    });
    refresh_tray(cx);
    cx.on_tray_event(on_tray_event);
}

/// Shows the app's window: brings an open one to the front, or opens it again on the kept
/// view.
pub fn show_window(cx: &mut App) {
    if let Some(window) = cx.windows().into_iter().next() {
        window
            .update(cx, |_, window, _| window.activate_window())
            .ok();
        cx.activate(true);
        return;
    }
    let open_window = cx.try_global::<Desktop>().map(|d| d.open_window.clone());
    if let Some(open_window) = open_window {
        open_window(cx);
    }
}

/// The name the app claims to run once per user
/// ([`rustryx::primitives::single_instance::claim`]): its identity. An off-screen run
/// (`LAM_ASM_HEADLESS=1`, for measurements and tests) claims a name of its own, so it neither
/// hands over to the app the person has open nor takes its starts.
pub fn instance_id(offscreen: bool) -> String {
    if offscreen {
        format!("{APP_ID}.Offscreen")
    } else {
        APP_ID.to_string()
    }
}

/// A later start of the running app, handed over by
/// [`rustryx::primitives::single_instance`]: `--route <path>` opens that page, and the window
/// comes forward, or opens again where the app hid in the tray. A start for a notification's
/// click (`--gpui-notification-activated`) is the same: the click itself reaches the app's
/// own activator.
pub fn second_launch(launch: Launch, cx: &mut App) {
    if let Some(path) = launch.value_of("--route") {
        route::navigate(Route::parse(path), cx);
    }
    show_window(cx);
}

/// Tells the desktop side the connector's state: the icon and its tooltip follow, and, with
/// Notifications on, a problem raises an alert whose click opens the window (as do its
/// recovery's). LAM ASM calls it from its status checks; the example from the Simulate menu.
pub fn report(state: TrayState, cx: &mut App) {
    let Some(desktop) = cx.try_global::<Desktop>() else {
        return;
    };
    let previous = desktop.state;
    if previous == state {
        return;
    }
    cx.global_mut::<Desktop>().state = state;
    refresh_tray(cx);
    let alert = match (previous, state) {
        (_, TrayState::Problem) => Some(
            Alert::new(
                "LAM ASM is not running",
                "Your accounts on this PC are not reporting. Open LAM ASM and press Restart \
                 connector.",
            )
            .action(menu::OPEN, "Open LAM ASM")
            .urgent(true),
        ),
        (TrayState::Problem, _) => Some(Alert::new(
            "LAM ASM is running again",
            "Your accounts on this PC are reconnecting.",
        )),
        _ => None,
    };
    let Some(alert) = alert else {
        return;
    };
    // The previous alert is out of date now.
    if let Some(previous) = cx.global_mut::<Desktop>().last_alert.take() {
        previous.dismiss(cx);
    }
    if !cx.global::<Desktop>().notifications {
        return;
    }
    let handle = notify(alert, cx, |_, cx| show_window(cx));
    cx.global_mut::<Desktop>().last_alert = Some(handle);
}

/// The state the tray shows.
pub fn state(cx: &App) -> TrayState {
    cx.try_global::<Desktop>()
        .map_or(TrayState::default(), |d| d.state)
}

/// Whether alerts are on (the Notifications item).
pub fn notifications_on(cx: &App) -> bool {
    cx.try_global::<Desktop>().is_some_and(|d| d.notifications)
}

/// Whether the tray shows the icon (not where the platform has no tray).
pub fn tray_shown(cx: &App) -> bool {
    cx.try_global::<Desktop>().is_some_and(|d| d.tray)
}

/// The last alert raised, if any: where it went, and its handle.
pub fn last_alert(cx: &App) -> Option<AlertHandle> {
    cx.try_global::<Desktop>()
        .and_then(|d| d.last_alert.clone())
}

/// The status dot for `state` in `tokens`' colours.
pub fn badge(state: TrayState, tokens: &Tokens) -> StatusBadge {
    StatusBadge::new(state.color(tokens)).diameter(BADGE_DIAMETER)
}

/// The tray's picture in `state`: the logo with its status dot, at this platform's tray size
/// at 2x (GPUI scales it to the tray).
pub fn picture(state: TrayState, tokens: &Tokens) -> TrayIconImage {
    TrayPicture::svg(LOGO_SVG.as_bytes())
        .status_badge(badge(state, tokens))
        .tray_image(2.0)
        .expect("the logo draws")
}

/// The tray icon in `state`, with the menu: Open LAM ASM, Open dashboard, Notifications
/// (ticked while on), the Simulate submenu (the state ticked) and Quit.
pub fn tray_icon(state: TrayState, notifications: bool, tokens: &Tokens) -> TrayIcon {
    let simulate = [
        (TrayState::Running, "Running"),
        (TrayState::Attention, "Needs attention"),
        (TrayState::Problem, "Problem"),
    ]
    .map(|(each, label)| TrayMenuItem::action(each.simulated_by(), label).checked(each == state));
    TrayIcon::new(picture(state, tokens))
        .tooltip(state.tooltip())
        .menu([
            TrayMenuItem::action(menu::OPEN, "Open LAM ASM"),
            TrayMenuItem::action(menu::DASHBOARD, "Open dashboard"),
            TrayMenuItem::separator(),
            TrayMenuItem::action(menu::NOTIFICATIONS, "Notifications").checked(notifications),
            TrayMenuItem::submenu("Simulate", simulate),
            TrayMenuItem::separator(),
            TrayMenuItem::action(menu::QUIT, "Quit"),
        ])
}

/// Shows the icon for the current state; GPUI passes on only what changed.
fn refresh_tray(cx: &mut App) {
    let (state, notifications) = {
        let desktop = cx.global::<Desktop>();
        (desktop.state, desktop.notifications)
    };
    // The dark tokens, as LAM ASM is dark (and so is Windows' taskbar by default).
    let (theme, _) = rustryx::theme::active(cx);
    let icon = tray_icon(state, notifications, theme.tokens(Appearance::Dark));
    let shown = match cx.set_tray_icon(icon) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("lam-asm-example: no tray icon: {error:#}");
            false
        }
    };
    cx.global_mut::<Desktop>().tray = shown;
}

fn on_tray_event(event: TrayEvent, cx: &mut App) {
    match event {
        TrayEvent::Click | TrayEvent::DoubleClick => show_window(cx),
        TrayEvent::MenuItem(id) => match id.as_ref() {
            menu::OPEN => show_window(cx),
            menu::DASHBOARD => cx.open_url(DASHBOARD_URL),
            menu::NOTIFICATIONS => {
                let desktop = cx.global_mut::<Desktop>();
                desktop.notifications = !desktop.notifications;
                refresh_tray(cx);
            }
            menu::SIMULATE_RUNNING => report(TrayState::Running, cx),
            menu::SIMULATE_ATTENTION => report(TrayState::Attention, cx),
            menu::SIMULATE_PROBLEM => report(TrayState::Problem, cx),
            menu::QUIT => cx.quit(),
            _ => {}
        },
    }
}

/// Registers the app with Windows' notifications for this user (`HKCU`), as an installer or
/// the app at each start does: its name, an icon for its toasts, and the COM activator that
/// starts it (with `--gpui-notification-activated`) when a toast is clicked after it quit.
/// [`start`] calls it before the app's identity is set, so GPUI registers the activator's
/// class too. LAM ASM's installer would call it once and its uninstaller
/// `unregister_notification_activation`.
#[cfg(target_os = "windows")]
pub fn register_activation() -> anyhow::Result<()> {
    let icon = std::env::var_os("LOCALAPPDATA").and_then(|folder| {
        let folder = std::path::PathBuf::from(folder).join(APP_ID);
        let path = folder.join("alert.png");
        let png = TrayPicture::svg(LOGO_SVG.as_bytes())
            .render(64, 1.0)
            .and_then(|image| image.to_png())
            .ok()?;
        std::fs::create_dir_all(&folder).ok()?;
        std::fs::write(&path, png).ok()?;
        Some(path)
    });
    gpui_platform::register_notification_activation(&gpui_platform::NotificationActivation {
        app_identifier: APP_ID.into(),
        display_name: APP_NAME.into(),
        icon,
        executable: None,
    })
}
