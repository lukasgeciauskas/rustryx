//! App alerts (a Rustryx extension; Astryx has none, M25): one call tells the person that
//! something happened, as a desktop notification where the platform has them and the person
//! allows them (fork patch R48), and otherwise, or when the app asks, as a Toast in the focused
//! window.
//!
//! ```no_run
//! use rustryx_primitives::notify::{Alert, notify};
//! # fn alert(cx: &mut gpui::App) {
//! let alert = Alert::new(
//!     "FTMO-01 stopped reporting",
//!     "Check that its MetaTrader terminal is open and LAM ASM is on a chart there.",
//! )
//! .action("open", "Open LAM ASM");
//! notify(alert, cx, |response, _cx| match response.as_deref() {
//!     // A click on the notification's body (a desktop notification only).
//!     None => {}
//!     // Its button, or the Toast's.
//!     Some("open") => {}
//!     Some(_) => {}
//! });
//! # }
//! ```
//!
//! - **Where it shows.** [`Delivery::Auto`] (the default) asks the platform whether the app
//!   may show notifications ([`App::request_notification_permission`]: Windows reads the app's
//!   toast setting, Linux looks for a notification server, macOS asks the person once) and
//!   shows a desktop notification when it may, a Toast when it may not or can't. In a browser
//!   Auto never asks, as browsers allow the question only in a click: it shows a page
//!   notification once the person has granted them ([`request_permission`], from a click: a
//!   Settings switch, say), a Toast before. [`Delivery::InApp`] always shows a Toast;
//!   [`Delivery::System`] only a desktop notification, asking for permission (in a browser,
//!   call it from a click).
//! - **The response.** `on_response` is called at most once: `None` for a click on a desktop
//!   notification's body, `Some(id)` for an action's button. A desktop notification shows the
//!   actions as its buttons (a browser page's notification has none, only its body reports);
//!   a Toast shows them at its end. A dismissed alert, or one that timed out, never responds.
//! - **The Toast** comes from the in-app presenter: `rustryx::init` installs Rustryx's Toast
//!   (`rustryx_components::overlay::init_alert_toasts`), and the window must render a
//!   `ToastViewport`. It shows in the active window, else in the app's first window; with no
//!   window (an app hidden in the tray) it goes nowhere ([`Delivered::Nowhere`]).
//! - **Windows** shows an unpackaged app's notifications only once the app has an identity
//!   ([`App::set_app_identity`], early); `rustryx docs desktop` covers that and the activator
//!   that brings clicks back after the app quit.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyWindowHandle, App, Global, NotificationPermission, SharedString, SystemNotificationAction,
    Task, Window,
};

/// Where an alert may show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    /// A desktop notification when the platform has them and the app may show them; otherwise
    /// a Toast. The default.
    #[default]
    Auto,
    /// A Toast in the focused window, never a desktop notification.
    InApp,
    /// A desktop notification only: nothing when the platform has none or they are off.
    System,
}

/// A button on an alert: on the desktop notification, or at the end of the Toast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertAction {
    /// What `on_response` hears when the button is pressed.
    pub id: SharedString,
    /// The button's text.
    pub label: SharedString,
}

/// What [`notify`] shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    /// The headline.
    pub title: SharedString,
    /// The sentence under it.
    pub body: SharedString,
    /// Its buttons, in order.
    pub actions: Vec<AlertAction>,
    /// Whether it needs the person: its Toast is an error toast, announced assertively and
    /// kept until dismissed; an ordinary one leaves after 5 seconds.
    pub urgent: bool,
    /// Where it may show.
    pub delivery: Delivery,
}

impl Alert {
    /// An alert with this title and body, no buttons, shown where [`Delivery::Auto`] decides.
    pub fn new(title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Alert {
            title: title.into(),
            body: body.into(),
            actions: Vec::new(),
            urgent: false,
            delivery: Delivery::Auto,
        }
    }

    /// Adds a button that reports `id`.
    #[must_use]
    pub fn action(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.actions.push(AlertAction {
            id: id.into(),
            label: label.into(),
        });
        self
    }

    /// Marks it as needing the person (an error toast that stays).
    #[must_use]
    pub fn urgent(mut self, urgent: bool) -> Self {
        self.urgent = urgent;
        self
    }

    /// Chooses where it may show.
    #[must_use]
    pub fn delivery(mut self, delivery: Delivery) -> Self {
        self.delivery = delivery;
        self
    }
}

/// Where an alert went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivered {
    /// Not yet decided: [`Delivery::Auto`] and [`Delivery::System`] wait for the platform's
    /// answer on permission.
    Pending,
    /// A desktop notification, with this tag (what
    /// [`App::dismiss_system_notification`] takes).
    System(SharedString),
    /// A Toast in this window.
    InApp(AnyWindowHandle),
    /// Nowhere: no permission for [`Delivery::System`], or no window or no in-app presenter
    /// for a Toast.
    Nowhere,
}

type ResponseFn = Box<dyn FnOnce(Option<SharedString>, &mut App)>;

/// Calls the alert's response callback once.
#[derive(Clone)]
struct Responder(Rc<RefCell<Option<ResponseFn>>>);

impl Responder {
    fn new(on_response: impl FnOnce(Option<SharedString>, &mut App) + 'static) -> Self {
        Responder(Rc::new(RefCell::new(Some(Box::new(on_response)))))
    }

    fn respond(&self, action: Option<SharedString>, cx: &mut App) {
        let callback = self.0.borrow_mut().take();
        if let Some(callback) = callback {
            callback(action, cx);
        }
    }

    fn has_responded(&self) -> bool {
        self.0.borrow().is_none()
    }
}

/// Removes a Toast an in-app presenter showed.
pub type InAppDismiss = Box<dyn FnOnce(&mut Window, &mut App)>;

/// An alert as the in-app presenter gets it: what to show, and [`InAppAlert::respond`] for its
/// buttons.
#[derive(Clone)]
pub struct InAppAlert {
    /// The headline.
    pub title: SharedString,
    /// The sentence under it.
    pub body: SharedString,
    /// Its buttons, in order.
    pub actions: Vec<AlertAction>,
    /// Whether it needs the person (an error toast that stays).
    pub urgent: bool,
    responder: Responder,
}

impl InAppAlert {
    /// Reports a press of the button `action` (or `None`, a click on the alert itself) to the
    /// app's `on_response`, the first time only.
    pub fn respond(&self, action: Option<SharedString>, cx: &mut App) {
        self.responder.respond(action, cx);
    }

    /// Whether the alert has already responded.
    pub fn has_responded(&self) -> bool {
        self.responder.has_responded()
    }
}

impl std::fmt::Debug for InAppAlert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InAppAlert")
            .field("title", &self.title)
            .field("body", &self.body)
            .field("actions", &self.actions)
            .field("urgent", &self.urgent)
            .finish_non_exhaustive()
    }
}

type Presenter = Rc<dyn Fn(InAppAlert, &mut Window, &mut App) -> InAppDismiss>;

struct InAppPresenter(Presenter);

impl Global for InAppPresenter {}

/// Sets what shows an alert inside a window: Rustryx's Toast, which `rustryx::init` installs
/// (`rustryx_components::overlay::init_alert_toasts`), or an app's own. It returns what
/// removes it.
pub fn set_in_app_presenter(
    presenter: impl Fn(InAppAlert, &mut Window, &mut App) -> InAppDismiss + 'static,
    cx: &mut App,
) {
    cx.set_global(InAppPresenter(Rc::new(presenter)));
}

/// Whether an in-app presenter is installed.
pub fn has_in_app_presenter(cx: &App) -> bool {
    cx.has_global::<InAppPresenter>()
}

#[derive(Default)]
struct Permission(Option<NotificationPermission>);

impl Global for Permission {}

/// Asks the platform whether the app may show desktop notifications, and resolves with the
/// answer, which [`permission`] keeps. macOS and a browser ask the person the first time (a
/// browser only inside a click's handler: call it from a Settings switch or a button);
/// Windows reads the app's toast setting; Linux looks for a notification server.
pub fn request_permission(cx: &mut App) -> Task<NotificationPermission> {
    let answer = cx.request_notification_permission();
    cx.spawn(async move |cx| {
        let permission = answer.await;
        cx.update(|cx| cx.set_global(Permission(Some(permission))));
        permission
    })
}

/// The last answer on permission the platform gave ([`request_permission`], or an alert's
/// own question), if any.
pub fn permission(cx: &App) -> Option<NotificationPermission> {
    cx.try_global::<Permission>().and_then(|answer| answer.0)
}

#[derive(Default)]
struct HandleState {
    delivered: Option<Delivered>,
    dismissed: bool,
    dismiss_in_app: Option<InAppDismiss>,
}

/// An alert [`notify`] showed: where it went, and [`AlertHandle::dismiss`] to take it back.
#[derive(Clone, Default)]
pub struct AlertHandle(Rc<RefCell<HandleState>>);

impl AlertHandle {
    /// Where the alert went (or [`Delivered::Pending`] while the platform answers).
    pub fn delivered(&self) -> Delivered {
        self.0
            .borrow()
            .delivered
            .clone()
            .unwrap_or(Delivered::Pending)
    }

    /// Whether [`AlertHandle::dismiss`] was called.
    pub fn is_dismissed(&self) -> bool {
        self.0.borrow().dismissed
    }

    /// Takes the alert back: removes its desktop notification (where the platform can) or its
    /// Toast; a pending alert never shows. It responds no more.
    pub fn dismiss(&self, cx: &mut App) {
        let (delivered, dismiss) = {
            let mut state = self.0.borrow_mut();
            state.dismissed = true;
            (state.delivered.clone(), state.dismiss_in_app.take())
        };
        match delivered {
            Some(Delivered::System(tag)) => cx.dismiss_system_notification(&tag).detach(),
            Some(Delivered::InApp(window)) => {
                if let Some(dismiss) = dismiss {
                    // Deferred, as the window may be the one updating now.
                    cx.defer(move |cx| {
                        window.update(cx, |_, window, cx| dismiss(window, cx)).ok();
                    });
                }
            }
            _ => {}
        }
    }

    fn set(&self, delivered: Delivered) {
        self.0.borrow_mut().delivered = Some(delivered);
    }
}

impl std::fmt::Debug for AlertHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("AlertHandle")
            .field(&self.delivered())
            .finish()
    }
}

/// Shows an app alert: a desktop notification or a Toast, as `alert.delivery` decides (see
/// the module's documentation). `on_response` is called at most once, with `None` for a
/// click on the notification's body or `Some(id)` for a button.
pub fn notify(
    alert: Alert,
    cx: &mut App,
    on_response: impl FnOnce(Option<SharedString>, &mut App) + 'static,
) -> AlertHandle {
    let handle = AlertHandle::default();
    let responder = Responder::new(on_response);
    match alert.delivery {
        Delivery::InApp => present_in_app(alert, responder, &handle, cx),
        Delivery::Auto if cfg!(target_family = "wasm") => {
            // A browser asks only in a click's handler: Auto never asks there.
            if browser_permission() == Some(NotificationPermission::Granted) {
                show_system(alert, responder, &handle, cx);
            } else {
                present_in_app(alert, responder, &handle, cx);
            }
        }
        Delivery::Auto | Delivery::System => {
            let answer = request_permission(cx);
            let pending = handle.clone();
            cx.spawn(async move |cx| {
                let permission = answer.await;
                cx.update(|cx| {
                    if pending.is_dismissed() {
                        return;
                    }
                    match (permission, alert.delivery) {
                        (NotificationPermission::Granted, _) => {
                            show_system(alert, responder, &pending, cx)
                        }
                        (_, Delivery::Auto) => present_in_app(alert, responder, &pending, cx),
                        _ => pending.set(Delivered::Nowhere),
                    }
                });
            })
            .detach();
        }
    }
    handle
}

fn show_system(alert: Alert, responder: Responder, handle: &AlertHandle, cx: &mut App) {
    let actions = alert
        .actions
        .into_iter()
        .map(|action| SystemNotificationAction {
            id: action.id,
            label: action.label,
        });
    let tag = cx.show_notification(alert.title, alert.body, actions, move |action, cx| {
        responder.respond(action, cx)
    });
    handle.set(Delivered::System(tag));
}

fn present_in_app(alert: Alert, responder: Responder, handle: &AlertHandle, cx: &mut App) {
    let handle = handle.clone();
    // Deferred: `notify` may run inside a window's own update (a click's handler), where that
    // window can't be updated again.
    cx.defer(move |cx| {
        if handle.is_dismissed() {
            return;
        }
        let presenter = cx
            .try_global::<InAppPresenter>()
            .map(|presenter| presenter.0.clone());
        let window = cx
            .active_window()
            .or_else(|| cx.windows().into_iter().next());
        let (Some(presenter), Some(window)) = (presenter, window) else {
            handle.set(Delivered::Nowhere);
            return;
        };
        let in_app = InAppAlert {
            title: alert.title,
            body: alert.body,
            actions: alert.actions,
            urgent: alert.urgent,
            responder,
        };
        match window.update(cx, |_, window, cx| presenter(in_app, window, cx)) {
            Ok(dismiss) => {
                let mut state = handle.0.borrow_mut();
                state.delivered = Some(Delivered::InApp(window));
                state.dismiss_in_app = Some(dismiss);
            }
            Err(_) => handle.set(Delivered::Nowhere),
        }
    });
}

/// The page's `Notification.permission`, read without asking: `None` while never asked.
#[cfg(target_family = "wasm")]
fn browser_permission() -> Option<NotificationPermission> {
    use wasm_bindgen::JsValue;
    let notification = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("Notification"))
        .ok()
        .filter(|value| !value.is_undefined())?;
    let answer = js_sys::Reflect::get(&notification, &JsValue::from_str("permission"))
        .ok()?
        .as_string()?;
    match answer.as_str() {
        "granted" => Some(NotificationPermission::Granted),
        "denied" => Some(NotificationPermission::Denied),
        _ => None,
    }
}

#[cfg(not(target_family = "wasm"))]
fn browser_permission() -> Option<NotificationPermission> {
    None
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gpui::{
        Context, IntoElement, NotificationPermission, Render, SharedString,
        SystemNotificationAction, SystemNotificationResponse, TestAppContext, Window, div,
    };

    use super::*;

    struct Empty;

    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    type Responses = Rc<RefCell<Vec<Option<SharedString>>>>;

    /// The app with its identity (Windows shows nothing without one; the test platform
    /// records nothing).
    fn app(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_app_identity("dev.rustryx.notify-test", "Rustryx"));
    }

    /// An in-app presenter that records what it shows and whether it was dismissed.
    fn fake_presenter(cx: &mut TestAppContext) -> (Rc<RefCell<Vec<InAppAlert>>>, Rc<Cell<u32>>) {
        let shown: Rc<RefCell<Vec<InAppAlert>>> = Rc::default();
        let dismissed = Rc::new(Cell::new(0));
        cx.update(|cx| {
            let (shown, dismissed) = (shown.clone(), dismissed.clone());
            set_in_app_presenter(
                move |alert, _, _| {
                    shown.borrow_mut().push(alert);
                    let dismissed = dismissed.clone();
                    Box::new(move |_, _| dismissed.set(dismissed.get() + 1))
                },
                cx,
            );
        });
        (shown, dismissed)
    }

    fn alert() -> Alert {
        Alert::new(
            "FTMO-01 stopped reporting",
            "Check its MetaTrader terminal.",
        )
        .action("open", "Open LAM ASM")
    }

    fn show(cx: &mut TestAppContext, alert: Alert) -> (AlertHandle, Responses) {
        let responses: Responses = Rc::default();
        let handle = cx.update(|cx| {
            let responses = responses.clone();
            notify(alert, cx, move |response, _| {
                responses.borrow_mut().push(response)
            })
        });
        cx.run_until_parked();
        (handle, responses)
    }

    #[gpui::test]
    fn a_permitted_platform_shows_a_desktop_notification_with_the_actions(cx: &mut TestAppContext) {
        app(cx);
        let (shown, _) = fake_presenter(cx);
        let (handle, responses) = show(cx, alert());
        let notifications = cx.shown_system_notifications();
        assert_eq!(notifications.len(), 1);
        let notification = &notifications[0];
        assert_eq!(notification.title.as_ref(), "FTMO-01 stopped reporting");
        assert_eq!(notification.body.as_ref(), "Check its MetaTrader terminal.");
        assert_eq!(
            notification.actions,
            [SystemNotificationAction {
                id: "open".into(),
                label: "Open LAM ASM".into(),
            }]
        );
        assert_eq!(
            handle.delivered(),
            Delivered::System(notification.tag.clone())
        );
        assert!(shown.borrow().is_empty(), "no Toast");
        assert_eq!(cx.notification_permission_requests(), 1);
        assert_eq!(
            cx.update(|cx| permission(cx)),
            Some(NotificationPermission::Granted)
        );

        // Its button responds once.
        let response = SystemNotificationResponse {
            tag: notification.tag.clone(),
            action_id: Some("open".into()),
        };
        cx.simulate_system_notification_response(response.clone());
        cx.simulate_system_notification_response(response);
        assert_eq!(*responses.borrow(), [Some(SharedString::from("open"))]);
    }

    #[gpui::test]
    fn a_click_on_the_body_responds_with_none_and_dismiss_takes_it_back(cx: &mut TestAppContext) {
        app(cx);
        let (first, responses) = show(cx, alert());
        let Delivered::System(tag) = first.delivered() else {
            panic!("a desktop notification");
        };
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag,
            action_id: None,
        });
        assert_eq!(*responses.borrow(), [None]);

        let (second, responses) = show(cx, alert());
        let Delivered::System(tag) = second.delivered() else {
            panic!("a desktop notification");
        };
        cx.update(|cx| second.dismiss(cx));
        cx.run_until_parked();
        assert_eq!(
            cx.dismissed_system_notifications(),
            std::slice::from_ref(&tag)
        );
        assert!(
            cx.delivered_system_notifications()
                .iter()
                .all(|n| n.tag != tag)
        );
        cx.simulate_system_notification_response(SystemNotificationResponse {
            tag,
            action_id: None,
        });
        assert!(
            responses.borrow().is_empty(),
            "a dismissed alert never responds"
        );
    }

    /// With this answer on permission, the alert shows in the window through the presenter.
    fn falls_back_to_a_toast(cx: &mut TestAppContext, answer: NotificationPermission) {
        app(cx);
        cx.set_notification_permission(answer);
        let (shown, dismissed) = fake_presenter(cx);
        let window = cx.add_window(|_, _| Empty);
        let (handle, responses) = show(cx, alert().urgent(true));
        assert!(cx.shown_system_notifications().is_empty(), "{answer:?}");
        assert_eq!(handle.delivered(), Delivered::InApp(window.into()));
        let in_app = shown.borrow()[0].clone();
        assert_eq!(in_app.title.as_ref(), "FTMO-01 stopped reporting");
        assert_eq!(in_app.actions.len(), 1);
        assert!(in_app.urgent);
        // The Toast's button answers, once.
        cx.update(|cx| {
            in_app.respond(Some("open".into()), cx);
            in_app.respond(None, cx);
        });
        assert_eq!(*responses.borrow(), [Some(SharedString::from("open"))]);
        assert!(in_app.has_responded());
        cx.update(|cx| handle.dismiss(cx));
        assert_eq!(dismissed.get(), 1, "dismiss removes the Toast");
        assert_eq!(
            cx.update(|cx| permission(cx)),
            Some(answer),
            "the answer is kept"
        );
    }

    #[gpui::test]
    fn denied_falls_back_to_a_toast_in_the_window(cx: &mut TestAppContext) {
        falls_back_to_a_toast(cx, NotificationPermission::Denied);
    }

    #[gpui::test]
    fn unsupported_falls_back_to_a_toast_in_the_window(cx: &mut TestAppContext) {
        falls_back_to_a_toast(cx, NotificationPermission::Unsupported);
    }

    #[gpui::test]
    fn in_app_never_asks_the_platform(cx: &mut TestAppContext) {
        app(cx);
        let (shown, _) = fake_presenter(cx);
        cx.add_window(|_, _| Empty);
        let (handle, _) = show(cx, alert().delivery(Delivery::InApp));
        assert!(matches!(handle.delivered(), Delivered::InApp(_)));
        assert_eq!(shown.borrow().len(), 1);
        assert_eq!(cx.notification_permission_requests(), 0);
        assert!(cx.shown_system_notifications().is_empty());
    }

    #[gpui::test]
    fn an_alert_raised_inside_a_windows_own_update_still_shows_there(cx: &mut TestAppContext) {
        app(cx);
        let (shown, _) = fake_presenter(cx);
        let window = cx.add_window(|_, _| Empty);
        let handle = window
            .update(cx, |_, _, cx| {
                notify(alert().delivery(Delivery::InApp), cx, |_, _| {})
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(handle.delivered(), Delivered::InApp(window.into()));
        assert_eq!(shown.borrow().len(), 1);
    }

    #[gpui::test]
    fn system_only_shows_nothing_without_permission(cx: &mut TestAppContext) {
        app(cx);
        cx.set_notification_permission(NotificationPermission::Denied);
        let (shown, _) = fake_presenter(cx);
        cx.add_window(|_, _| Empty);
        let (handle, _) = show(cx, alert().delivery(Delivery::System));
        assert_eq!(handle.delivered(), Delivered::Nowhere);
        assert!(shown.borrow().is_empty());
        assert!(cx.shown_system_notifications().is_empty());
    }

    #[gpui::test]
    fn with_no_window_or_no_presenter_a_toast_goes_nowhere(cx: &mut TestAppContext) {
        app(cx);
        cx.set_notification_permission(NotificationPermission::Denied);
        let (handle, _) = show(cx, alert());
        assert_eq!(handle.delivered(), Delivered::Nowhere, "no presenter");
        let (shown, _) = fake_presenter(cx);
        let (handle, _) = show(cx, alert());
        assert_eq!(handle.delivered(), Delivered::Nowhere, "no window");
        assert!(shown.borrow().is_empty());
        assert!(cx.update(|cx| has_in_app_presenter(cx)));
    }

    #[gpui::test]
    fn a_pending_alert_dismissed_before_the_answer_never_shows(cx: &mut TestAppContext) {
        app(cx);
        let responses: Responses = Rc::default();
        cx.update(|cx| {
            let responses = responses.clone();
            let handle = notify(alert(), cx, move |response, _| {
                responses.borrow_mut().push(response)
            });
            assert_eq!(handle.delivered(), Delivered::Pending);
            handle.dismiss(cx);
        });
        cx.run_until_parked();
        assert!(cx.shown_system_notifications().is_empty());
        assert!(responses.borrow().is_empty());
    }

    #[gpui::test]
    fn request_permission_keeps_the_answer(cx: &mut TestAppContext) {
        assert_eq!(cx.update(|cx| permission(cx)), None);
        cx.set_notification_permission(NotificationPermission::Denied);
        let task = cx.update(request_permission);
        cx.run_until_parked();
        assert_eq!(
            cx.update(|cx| permission(cx)),
            Some(NotificationPermission::Denied)
        );
        drop(task);
        assert_eq!(cx.notification_permission_requests(), 1);
    }
}
