//! LAM ASM's safety tiers (DESIGN.md section 7, `components/ConfirmAction.tsx`), and the
//! Accounts app's danger zone that uses each:
//!
//! - **T1**, reversible: applies at once, with an Undo toast for 6 s (unlink an EA id).
//! - **T2**, trade-affecting: one dialog that asks "Are you sure you want to …?", names the
//!   account with its LIVE or Demo tag, says what happens, and confirms with "Yes, " and the
//!   verb (turn Algo off). Escape and Cancel close it; a press outside does nothing.
//! - **T3**, can't be undone: the T2 dialog with its Yes button held for 1.5 s (close all
//!   trades).
//! - **A typed confirmation**: the hosted server's step-up, the account password typed again
//!   before a T3 action runs (delete the account).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, MouseButton, ParentElement, RenderOnce, Role,
    SharedString, Styled, Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::Switch;
use rustryx::components::containers::Card;
use rustryx::components::field::InputStatus;
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutFooter, LayoutHeader, LayoutHeight, SpacingStep, Stack,
    StackAlign,
};
use rustryx::components::overlay::{
    Dialog, DialogHeader, DialogPurpose, ToastHandle, ToastOptions, ToastType, show_toast,
};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextType};
use rustryx::primitives::{control_focus, is_focus_visible};
use rustryx::theme::current;
use web_time::Instant;

use crate::{Handle, LamAsm, page_header};

type Action = Rc<dyn Fn(&mut Window, &mut App)>;

/// How a confirmation is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    /// One press of "Yes, …".
    Confirm,
    /// "Yes, …" held for 1.5 s.
    Hold,
}

/// A T2 or T3 action waiting for its answer (ConfirmAction's `ConfirmSpec`).
#[derive(Clone)]
pub(crate) struct Confirm {
    pub tier: Tier,
    /// "turn Algo off for IC-Live": the dialog asks "Are you sure you want to …?"
    pub title: SharedString,
    /// What happens, in plain words.
    pub what: SharedString,
    /// The account, and whether it is LIVE.
    pub account: (SharedString, bool),
    /// Side effects.
    pub effects: Vec<SharedString>,
    /// The verb on the button: "Turn Algo off".
    pub verb: SharedString,
    /// The server wants the password typed again first (the hosted step-up).
    pub password: bool,
    pub run: Action,
}

/// The danger zone's state.
#[derive(Default)]
pub(crate) struct State {
    pub open: Option<Confirm>,
    pub password: SharedString,
    pub password_error: Option<SharedString>,
    /// EA ids linked to the current account (T1 unlinks them).
    pub ea_ids: Option<Vec<u32>>,
    /// Accounts whose trades were all closed (T3).
    pub closed: Vec<SharedString>,
    /// Deleted accounts (T3 with the password).
    pub deleted: Vec<SharedString>,
}

/// The account password the step-up accepts in this example.
const PASSWORD: &str = "lam-asm";

/// Asks for `confirm`.
pub(crate) fn ask(handle: &Handle, confirm: Confirm, cx: &mut App) {
    handle.update(cx, move |this, _| {
        this.safety.password = SharedString::default();
        this.safety.password_error = None;
        this.safety.open = Some(confirm);
    });
}

/// The open confirmation's dialog.
pub(crate) fn dialogs(
    app: &LamAsm,
    handle: &Handle,
    _window: &mut Window,
    _cx: &mut Context<LamAsm>,
) -> AnyElement {
    let Some(confirm) = app.safety.open.clone() else {
        return Dialog::new("confirm", false).into_any_element();
    };
    let close = {
        let handle = handle.clone();
        move |_: &mut Window, cx: &mut App| handle.update(cx, |this, _| this.safety.open = None)
    };
    let verb = lower_first(&confirm.verb);
    let run = {
        let handle = handle.clone();
        let confirm = confirm.clone();
        let close = close.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            if confirm.password {
                let typed = handle
                    .read(cx, |this| this.safety.password.clone())
                    .unwrap_or_default();
                if typed.as_ref() != PASSWORD {
                    handle.update(cx, |this, _| {
                        this.safety.password_error =
                            Some("That isn't the account's password. Nothing was done.".into())
                    });
                    return;
                }
            }
            close(window, cx);
            (confirm.run)(window, cx);
        }) as Action
    };
    let (name, live) = confirm.account.clone();
    let mut body = Stack::vertical()
        .gap(SpacingStep::S4)
        .child(Text::new(confirm.what.clone()).text_type(TextType::Body))
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(Text::new("Account").text_type(TextType::Supporting))
                .child(Text::new(name).text_type(TextType::Label))
                .child(if live {
                    Badge::new("LIVE").variant(BadgeVariant::Purple)
                } else {
                    Badge::new("Demo")
                }),
        )
        .children(
            confirm
                .effects
                .iter()
                .map(|e| Text::new(format!("• {e}")).text_type(TextType::Supporting)),
        );
    if confirm.password {
        let typing = handle.clone();
        let mut field = TextInput::new(
            "step-up-password",
            "Account password",
            app.safety.password.clone(),
        )
        .input_type(InputType::Password)
        .description("The server asks for it again before it deletes anything (hint: lam-asm).")
        .on_change(move |text, _, cx| {
            typing.update(cx, |this, _| {
                this.safety.password = text;
                this.safety.password_error = None;
            })
        });
        if let Some(error) = app.safety.password_error.clone() {
            field = field.status(InputStatus::error(error));
        }
        body = body.child(field);
    }
    let cancel = close.clone();
    let yes: AnyElement = match confirm.tier {
        Tier::Confirm => {
            let run = run.clone();
            Button::new("confirm-yes", format!("Yes, {verb}"))
                .variant(ButtonVariant::Destructive)
                .on_click(move |_, window, cx| run(window, cx))
                .into_any_element()
        }
        Tier::Hold => HoldButton::new("confirm-hold", format!("Hold to {verb}"), run.clone())
            .into_any_element(),
    };
    let header_close = close.clone();
    Dialog::new("confirm", true)
        .purpose(DialogPurpose::Form)
        .width(px(480.))
        .on_open_change(move |open, window, cx| {
            if !open {
                close(window, cx)
            }
        })
        .child(
            Layout::new()
                .header(
                    DialogHeader::new(format!("Are you sure you want to {}?", confirm.title))
                        .on_open_change(move |_, window, cx| header_close(window, cx)),
                )
                .content(LayoutContent::new("confirm-body").child(body))
                .footer(
                    LayoutFooter::new().child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                Button::new("confirm-cancel", "Cancel")
                                    .variant(ButtonVariant::Secondary)
                                    .on_click(move |_, window, cx| cancel(window, cx)),
                            )
                            .child(div().flex_1())
                            .child(yes),
                    ),
                ),
        )
        .into_any_element()
}

/// The hold state of a [`HoldButton`].
#[derive(Default)]
struct HoldState {
    started: Option<Instant>,
}

/// A destructive button that acts only after it is held for 1.5 s (T3): pressed by the
/// pointer, or with Space or Enter held. Its fill shows how long is left; letting go early
/// does nothing.
#[derive(IntoElement)]
pub(crate) struct HoldButton {
    id: ElementId,
    label: SharedString,
    hold: Duration,
    on_confirm: Action,
}

impl HoldButton {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on_confirm: Action,
    ) -> Self {
        HoldButton {
            id: id.into(),
            label: label.into(),
            hold: Duration::from_millis(1500),
            on_confirm,
        }
    }
}

impl RenderOnce for HoldButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        let state = window.use_keyed_state(
            ElementId::Name(format!("{}-hold", self.id).into()),
            cx,
            |_, _| HoldState::default(),
        );
        let now = cx.background_executor().now();
        let started = state.read(cx).started;
        let progress = started
            .map(|s| now.saturating_duration_since(s).as_secs_f32() / self.hold.as_secs_f32())
            .unwrap_or(0.)
            .min(1.);
        if started.is_some() {
            if progress >= 1. {
                state.update(cx, |s, _| s.started = None);
                let fire = self.on_confirm.clone();
                window.defer(cx, move |window, cx| fire(window, cx));
            } else {
                window.request_animation_frame();
            }
        }
        let focus = control_focus(&self.id, window, cx);
        let start = {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| {
                let now = cx.background_executor().now();
                state.update(cx, |s, _| {
                    s.started.get_or_insert(now);
                });
                window.refresh();
            }
        };
        let stop = {
            let state = state.clone();
            move |window: &mut Window, cx: &mut App| {
                state.update(cx, |s, _| s.started = None);
                window.refresh();
            }
        };
        let (press, release, release_out) = (start.clone(), stop.clone(), stop.clone());
        let (key_start, key_stop) = (start, stop);
        let label = if started.is_some() {
            SharedString::from("Keep holding…")
        } else {
            self.label.clone()
        };
        let mut el = div()
            .id(self.id.clone())
            .track_focus(&focus)
            .relative()
            .overflow_hidden()
            .h(px(36.))
            .px(t.spacing.s4)
            .flex()
            .items_center()
            .justify_center()
            .rounded(t.radius.element)
            .bg(t.color.error)
            .text_color(t.color.on_error)
            .text_size(t.text.label.size)
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(self.label.clone())
            .aria_description("Press and hold for a second and a half")
            .on_mouse_down(MouseButton::Left, move |_, window, cx| press(window, cx))
            .on_mouse_up(MouseButton::Left, move |_, window, cx| release(window, cx))
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                release_out(window, cx)
            })
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "space" | "enter") {
                    cx.stop_propagation();
                    if !event.is_held {
                        key_start(window, cx);
                    }
                }
            })
            .on_key_up(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "space" | "enter") {
                    key_stop(window, cx);
                }
            })
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(relative(progress))
                    .bg(gpui::black().opacity(0.28)),
            )
            .child(div().relative().child(label));
        if is_focus_visible(&focus, window) {
            el = el.child(rustryx::components::focus::focus_ring(
                t,
                t.radius.element.to_pixels(rem),
                rem,
            ));
        }
        el
    }
}

/// A T1 action's toast: what was done, and Undo for 6 s.
pub(crate) fn undo_toast(
    message: impl Into<SharedString>,
    undo: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let shown: Rc<RefCell<Option<ToastHandle>>> = Rc::default();
    let undo = Rc::new(undo);
    let dismiss = shown.clone();
    let handle = show_toast(
        ToastOptions::new(message)
            .auto_hide_duration(Duration::from_secs(6))
            .end_content(move |_, _| {
                let undo = undo.clone();
                let dismiss = dismiss.clone();
                Button::new("toast-undo", "Undo")
                    .variant(ButtonVariant::Ghost)
                    .on_click(move |_, window, cx| {
                        undo(window, cx);
                        if let Some(toast) = dismiss.borrow().as_ref() {
                            toast.dismiss(window, cx);
                        }
                    })
                    .into_any_element()
            }),
        window,
        cx,
    );
    *shown.borrow_mut() = Some(handle);
}

/// Accounts: the current account's controls and its danger zone.
pub(crate) fn page(app: &mut LamAsm, _window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let account = app.account().clone();
    let name: SharedString = account.name.into();
    let ids = app
        .safety
        .ea_ids
        .get_or_insert_with(|| vec![4471, 4472, 5109])
        .clone();
    let closed = app.safety.closed.contains(&name);
    let deleted = app.safety.deleted.contains(&name);
    let algo_on = account.algo_on && !app.scheduler.algo_off.contains(&name);

    let ea_rows = ids.iter().map(|id| {
        let id = *id;
        let handle = handle.clone();
        let account = name.clone();
        Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .child(
                div()
                    .flex_1()
                    .child(Text::new(format!("EA id {id}")).text_type(TextType::Body)),
            )
            .child(
                Button::new(ElementId::Name(format!("unlink-{id}").into()), "Unlink")
                    .variant(ButtonVariant::Ghost)
                    .aria_label(format!("Unlink EA id {id}"))
                    .on_click(move |_, window, cx| {
                        // T1: at once, with Undo.
                        let position = handle
                            .read(cx, |this| {
                                this.safety
                                    .ea_ids
                                    .as_ref()
                                    .and_then(|v| v.iter().position(|x| *x == id))
                            })
                            .flatten()
                            .unwrap_or(0);
                        handle.update(cx, |this, _| {
                            if let Some(ids) = this.safety.ea_ids.as_mut() {
                                ids.retain(|x| *x != id);
                            }
                        });
                        let restore = handle.clone();
                        undo_toast(
                            format!("EA id {id} unlinked from {account}."),
                            move |_, cx| {
                                restore.update(cx, |this, _| {
                                    if let Some(ids) = this.safety.ea_ids.as_mut()
                                        && !ids.contains(&id)
                                    {
                                        ids.insert(position.min(ids.len()), id);
                                    }
                                })
                            },
                            window,
                            cx,
                        );
                    }),
            )
    });

    let algo = {
        let handle = handle.clone();
        let account = name.clone();
        let live = account_live(&account, app);
        Switch::new("accounts-algo", "Algo Trading", algo_on)
            .description("This terminal's own Algo Trading button. Off, no EA on it opens, changes or closes trades.")
            .on_change(move |on, _, cx| {
                let account = account.clone();
                let target = handle.clone();
                let changed = account.clone();
                let run = Rc::new(move |window: &mut Window, cx: &mut App| {
                    let account = changed.clone();
                    target.update(cx, |this, _| {
                        if on {
                            this.scheduler.algo_off.retain(|a| *a != account);
                        } else if !this.scheduler.algo_off.contains(&account) {
                            this.scheduler.algo_off.push(account.clone());
                        }
                    });
                    show_toast(
                        ToastOptions::new(format!(
                            "Algo Trading is {} on {account}.",
                            if on { "on" } else { "off" }
                        )),
                        window,
                        cx,
                    );
                }) as Action;
                let verb = if on { "Turn Algo on" } else { "Turn Algo off" };
                ask(
                    &handle,
                    Confirm {
                        tier: Tier::Confirm,
                        title: format!("{} for {}", lower_first(verb), account_name(&account)).into(),
                        what: if on {
                            format!("The EAs on {account} start opening trades again.").into()
                        } else {
                            format!("3 EAs on {account} stop opening trades. Open trades stay open.").into()
                        },
                        account: (account_name(&account), live),
                        effects: vec!["Stop losses and take profits already on the server still work.".into()],
                        verb: verb.into(),
                        password: false,
                        run,
                    },
                    cx,
                );
            })
    };

    let close_all = {
        let handle = handle.clone();
        let account = name.clone();
        let live = account_live(&account, app);
        Button::new("close-all", "Close all trades")
            .variant(ButtonVariant::Destructive)
            .disabled(closed || deleted)
            .on_click(move |_, _, cx| {
                let target = handle.clone();
                let done = account.clone();
                ask(
                    &handle,
                    Confirm {
                        tier: Tier::Hold,
                        title: format!("close all trades on {account}").into(),
                        what: format!("Every open position on {account} is closed at market and every pending order deleted.").into(),
                        account: (account.clone(), live),
                        effects: vec![
                            "This can't be undone.".into(),
                            "Algo Trading stays as it is; the EAs may open new trades.".into(),
                        ],
                        verb: "Close all trades".into(),
                        password: false,
                        run: Rc::new(move |window, cx| {
                            let done = done.clone();
                            target.update(cx, |this, _| this.safety.closed.push(done.clone()));
                            show_toast(
                                ToastOptions::new(format!("Closed 4 positions and 2 pending orders on {done}."))
                                    .kind(ToastType::Info),
                                window,
                                cx,
                            );
                        }),
                    },
                    cx,
                );
            })
    };

    let delete = {
        let handle = handle.clone();
        let account = name.clone();
        let live = account_live(&account, app);
        Button::new("delete-account", "Delete account")
            .variant(ButtonVariant::Destructive)
            .disabled(deleted)
            .on_click(move |_, _, cx| {
                let target = handle.clone();
                let done = account.clone();
                ask(
                    &handle,
                    Confirm {
                        tier: Tier::Hold,
                        title: format!("delete {account}").into(),
                        what: format!("{account} leaves LAM ASM: its schedule, Risk Management settings and history here are removed. The MT5 account itself is untouched.").into(),
                        account: (account.clone(), live),
                        effects: vec!["This can't be undone.".into()],
                        verb: "Delete account".into(),
                        password: true,
                        run: Rc::new(move |window, cx| {
                            let done = done.clone();
                            target.update(cx, |this, _| this.safety.deleted.push(done.clone()));
                            show_toast(ToastOptions::new(format!("{done} was deleted.")), window, cx);
                        }),
                    },
                    cx,
                );
            })
    };

    let card = Card::new().child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(Heading::new(HeadingLevel::H2, "Trading"))
            .child(algo)
            .child(Divider::new())
            .child(Heading::new(HeadingLevel::H2, "Linked EA ids"))
            .child(Text::new("Unlinking applies at once; Undo puts it back for six seconds.").text_type(TextType::Supporting))
            .children(ea_rows)
            .child(Divider::new())
            .child(Heading::new(HeadingLevel::H2, "Danger zone"))
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .child(div().flex_1().child(Text::new(if closed {
                        "Every trade on this account was closed."
                    } else {
                        "Close every position and pending order. Held for 1.5 s to confirm."
                    }).text_type(TextType::Body)))
                    .child(close_all),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .child(div().flex_1().child(Text::new(if deleted {
                        "This account was deleted."
                    } else {
                        "Remove the account from LAM ASM. Asks for its password, then a hold."
                    }).text_type(TextType::Body)))
                    .child(delete),
            ),
    );
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(gpui::px(24.))
                .pt(gpui::px(16.))
                .child(page_header(
                    format!("Accounts · {name}"),
                    "Every control for one account. Trade-affecting ones ask first.",
                    None,
                )),
        )
        .content(
            LayoutContent::new("accounts")
                .padding(SpacingStep::S6)
                .child(div().max_w(crate::content_width(true)).child(card)),
        )
        .into_any_element()
}

/// "Turn Algo off" as it reads inside a sentence: "turn Algo off".
pub(crate) fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn account_name(name: &SharedString) -> SharedString {
    name.clone()
}

fn account_live(name: &SharedString, app: &LamAsm) -> bool {
    app.accounts
        .iter()
        .any(|a| a.name == name.as_ref() && a.live)
}
