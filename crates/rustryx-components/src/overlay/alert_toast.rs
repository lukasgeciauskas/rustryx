//! App alerts as Toasts (a Rustryx extension, M25): the in-app presenter of
//! `rustryx_primitives::notify`, which shows an alert that gets no desktop notification (none
//! on the platform, the person turned them off, or the app asked for
//! `Delivery::InApp`) as a Toast in the window: its title over its body, its actions as
//! buttons at its end. An urgent alert is an error toast, which stays until dismissed.
//!
//! `rustryx::init` installs it; a window shows it when it renders a [`ToastViewport`].
//!
//! [`ToastViewport`]: super::ToastViewport

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement, SharedString, Styled,
    Window, div,
};
use rustryx_primitives::ElementSize;
use rustryx_primitives::notify::{InAppAlert, InAppDismiss, set_in_app_presenter};
use rustryx_theme::current;

use super::toast::{ToastHandle, ToastOptions, ToastType, show_toast};
use crate::button::{Button, ButtonVariant};

/// Installs Rustryx's Toast as the in-app presenter of `rustryx_primitives::notify`
/// (`rustryx::init` calls it). A window shows the alerts when it renders a
/// [`ToastViewport`](super::ToastViewport).
pub fn init_alert_toasts(cx: &mut App) {
    set_in_app_presenter(present_alert, cx);
}

/// Shows an app alert as a Toast in `window`: the title (semibold) over the body, a ghost
/// button per action at its end, each answering the alert and dismissing the Toast. Returns
/// what removes it.
pub fn present_alert(alert: InAppAlert, window: &mut Window, cx: &mut App) -> InAppDismiss {
    let shown: Rc<RefCell<Option<ToastHandle>>> = Rc::default();
    let (title, body) = (alert.title.clone(), alert.body.clone());
    let mut options = ToastOptions::element(announcement(&title, &body), move |window, cx| {
        let theme = current(window, cx);
        let t = theme.tokens();
        div()
            .flex()
            .flex_col()
            .gap(t.spacing.s1)
            .child(
                div()
                    .debug_selector(|| "alert-title".into())
                    .font_weight(t.font.weight.semibold)
                    .child(title.clone()),
            )
            .children((!body.is_empty()).then(|| div().child(body.clone())))
            .into_any_element()
    })
    .kind(if alert.urgent {
        ToastType::Error
    } else {
        ToastType::Info
    });
    if !alert.actions.is_empty() {
        let alert = alert.clone();
        let shown = shown.clone();
        options = options.end_content(move |window, cx| {
            let gap = current(window, cx).tokens().spacing.s2;
            div()
                .flex()
                .items_center()
                .gap(gap)
                .children(alert.actions.iter().map(|action| {
                    let (alert, shown, id) = (alert.clone(), shown.clone(), action.id.clone());
                    let selector = format!("alert-action-{id}");
                    div().debug_selector(move || selector).child(
                        Button::new(
                            ElementId::Name(format!("alert-action-{id}").into()),
                            action.label.clone(),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ElementSize::Sm)
                        .on_click(move |_, window, cx| {
                            alert.respond(Some(id.clone()), cx);
                            let toast = shown.borrow().clone();
                            if let Some(toast) = toast {
                                toast.dismiss(window, cx);
                            }
                        }),
                    )
                }))
                .into_any_element()
        });
    }
    let handle = show_toast(options, window, cx);
    *shown.borrow_mut() = Some(handle.clone());
    Box::new(move |window, cx| handle.dismiss(window, cx))
}

/// What a screen reader hears: the title, then the body.
fn announcement(title: &SharedString, body: &SharedString) -> SharedString {
    if body.is_empty() {
        return title.clone();
    }
    let ends_a_sentence = title.ends_with(['.', '!', '?', '…', ':']);
    let joint = if ends_a_sentence { " " } else { ". " };
    format!("{title}{joint}{body}").into()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        Context, IntoElement, Modifiers, NotificationPermission, ParentElement, Render,
        SharedString, Styled, TestAppContext, VisualTestContext, Window, div,
    };
    use rustryx_primitives::notify::{Alert, AlertHandle, Delivered, Delivery, notify};

    use super::super::{ToastViewport, toast::queued};
    use super::*;

    struct Page;

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(ToastViewport::new())
        }
    }

    type Responses = Rc<RefCell<Vec<Option<SharedString>>>>;

    fn page(cx: &mut TestAppContext, answer: NotificationPermission) -> &mut VisualTestContext {
        cx.set_notification_permission(answer);
        cx.update(|cx| {
            rustryx_theme::init(cx);
            rustryx_primitives::focus::init(cx);
            init_alert_toasts(cx);
            cx.set_app_identity("dev.rustryx.alert-toast-test", "Rustryx");
        });
        let (_, cx) = cx.add_window_view(|_, _| Page);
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

    fn wait(cx: &mut VisualTestContext, ms: u64) {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        settle(cx);
    }

    fn show(cx: &mut VisualTestContext, alert: Alert) -> (AlertHandle, Responses) {
        let responses: Responses = Rc::default();
        let handle = cx.update(|_, cx| {
            let responses = responses.clone();
            notify(alert, cx, move |response, _| {
                responses.borrow_mut().push(response)
            })
        });
        settle(cx);
        (handle, responses)
    }

    fn toasts(cx: &mut VisualTestContext) -> usize {
        cx.update(|_, cx| queued(cx))
    }

    fn alert() -> Alert {
        Alert::new(
            "FTMO-01 stopped reporting",
            "Check that its MetaTrader terminal is open.",
        )
        .action("open", "Open LAM ASM")
        .action("later", "Later")
    }

    #[gpui::test]
    fn denied_notifications_show_a_toast_whose_button_answers_and_closes_it(
        cx: &mut TestAppContext,
    ) {
        let cx = page(cx, NotificationPermission::Denied);
        let (handle, responses) = show(cx, alert());
        assert!(matches!(handle.delivered(), Delivered::InApp(_)));
        assert!(cx.shown_system_notifications().is_empty());
        assert_eq!(toasts(cx), 1);
        assert!(cx.debug_bounds("alert-title").is_some(), "the title shows");
        assert!(cx.debug_bounds("alert-action-later").is_some());
        let open = cx
            .debug_bounds("alert-action-open")
            .expect("the action's button");
        cx.simulate_click(open.center(), Modifiers::none());
        settle(cx);
        assert_eq!(*responses.borrow(), [Some(SharedString::from("open"))]);
        assert_eq!(toasts(cx), 0, "the button closed the Toast");
    }

    #[gpui::test]
    fn an_ordinary_alert_leaves_after_five_seconds_and_never_answers(cx: &mut TestAppContext) {
        let cx = page(cx, NotificationPermission::Unsupported);
        let (_, responses) = show(cx, alert());
        assert_eq!(toasts(cx), 1);
        wait(cx, 5100);
        assert_eq!(toasts(cx), 0);
        assert!(responses.borrow().is_empty());
    }

    #[gpui::test]
    fn an_urgent_alert_stays_until_its_handle_dismisses_it(cx: &mut TestAppContext) {
        let cx = page(cx, NotificationPermission::Denied);
        let (handle, _) = show(cx, alert().urgent(true));
        wait(cx, 20_000);
        assert_eq!(toasts(cx), 1, "an error toast stays");
        cx.update(|_, cx| handle.dismiss(cx));
        settle(cx);
        assert_eq!(toasts(cx), 0);
    }

    #[gpui::test]
    fn in_app_delivery_shows_a_toast_even_where_notifications_are_allowed(cx: &mut TestAppContext) {
        let cx = page(cx, NotificationPermission::Granted);
        show(cx, alert().delivery(Delivery::InApp));
        assert_eq!(toasts(cx), 1);
        assert!(cx.shown_system_notifications().is_empty());
        // Auto goes to the desktop where it may, with no Toast.
        let (handle, _) = show(cx, alert());
        assert!(matches!(handle.delivered(), Delivered::System(_)));
        assert_eq!(toasts(cx), 1);
        assert_eq!(cx.shown_system_notifications().len(), 1);
    }

    #[test]
    fn the_announcement_reads_the_title_then_the_body() {
        let say = |title: &'static str, body: &'static str| {
            announcement(&title.into(), &body.into()).to_string()
        };
        assert_eq!(say("Saved", "All good."), "Saved. All good.");
        assert_eq!(say("Is it on?", "Check."), "Is it on? Check.");
        assert_eq!(say("Saved", ""), "Saved");
    }
}
