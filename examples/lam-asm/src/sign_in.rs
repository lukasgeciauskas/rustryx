//! The sign-in screen (LAM ASM's `shell/AccountPages.tsx`, DESIGN.md section 9): one centred
//! card with the brand, what it is, the one thing to do and the way out.
//!
//! - **On the web** it is email and password as real credential fields (fork patch R45), so
//!   the browser and password managers fill them, offer to save them and generate a new
//!   password on sign-up, then Cloudflare Turnstile's bot check (R46; Cloudflare's test key,
//!   which always passes, in this example, unless `?turnstile=<site key>` gives a real one:
//!   `device_test`).
//! - **In the desktop app** it is email and password with no bot check (LAM ASM's D74: the
//!   PC's key proves the device), and "Sign in with the browser instead" shows the device
//!   flow's code to approve on the web (`/device/start`).
//!
//! The example's account password is `lam-asm`.

use gpui::{
    AnyElement, App, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::dom_host::{Turnstile, TurnstileSize};
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::InputStatus;
use rustryx::components::icon::{Icon, IconColor};
use rustryx::components::input::{CredentialPurpose, InputType, TextInput};
use rustryx::components::layout::{SpacingStep, Stack, StackAlign};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextType};
use rustryx::primitives::route::{self, Route};
use rustryx::theme::{ThemeStyled as _, current};

use crate::{Handle, LamAsm, icons};

/// The fewest characters a new password takes (the hosted server's `min_password`).
const MIN_PASSWORD: usize = 10;
/// The example account's password.
const PASSWORD: &str = "lam-asm";
/// The credential form the fields share, so a password manager fills and saves them together.
const FORM: &str = "lam-sign-in";
/// The device flow's code in this example (the server's `user_code`: no look-alike letters).
const DEVICE_CODE: &str = "KX7P-M2QD";

/// Which page of the signed-out flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    SignIn,
    SignUp,
    Forgot,
    /// The desktop app's "Sign in with the browser instead".
    Device,
}

/// The signed-out pages' state.
#[derive(Default)]
pub(crate) struct State {
    pub mode: Mode,
    pub email: SharedString,
    pub password: SharedString,
    /// The bot check's token: good for one attempt.
    pub token: Option<SharedString>,
    /// Bumped after each attempt, for a fresh bot check.
    pub reset_key: u64,
    pub error: Option<SharedString>,
    /// "Check your email", after a sign-up or a reset link.
    pub sent: Option<SharedString>,
}

impl State {
    fn go(&mut self, mode: Mode) {
        self.mode = mode;
        self.error = None;
        self.sent = None;
        self.password = SharedString::default();
        self.token = None;
        self.reset_key += 1;
    }
}

/// Sends the form: in this example the account's password is `lam-asm` and any email works.
fn submit(handle: &Handle, window: &mut Window, cx: &mut App) {
    let Some((mode, email, password)) = handle.read(cx, |this| {
        let s = &this.sign_in;
        (s.mode, s.email.clone(), s.password.clone())
    }) else {
        return;
    };
    match mode {
        Mode::SignIn if password.as_ref() == PASSWORD => {
            handle.update(cx, |this, _| {
                this.sign_in.password = SharedString::default();
                this.sign_in.error = None;
            });
            // The form leaves the page: password managers take that as a sign-in sent.
            route::navigate(Route::default(), cx);
            show_toast(
                ToastOptions::new(format!("Signed in as {email}.")),
                window,
                cx,
            );
        }
        Mode::SignIn => handle.update(cx, |this, _| {
            let s = &mut this.sign_in;
            s.error = Some("That email and password don't match. Try again.".into());
            // A bot-check token is good for one attempt.
            s.token = None;
            s.reset_key += 1;
        }),
        Mode::SignUp | Mode::Forgot => handle.update(cx, |this, _| {
            let s = &mut this.sign_in;
            s.sent = Some(if mode == Mode::SignUp {
                "We sent you a link to confirm your email.".into()
            } else {
                "We sent you a link to choose a new password.".into()
            });
        }),
        Mode::Device => {}
    }
}

/// One centred card (DESIGN.md section 9).
fn shell(
    title: &str,
    lede: Option<SharedString>,
    body: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    div()
        .id("sign-in-page")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(t.spacing.s4)
        .py(t.spacing.s8)
        .bg(t.color.background_body)
        .child(
            div().w_full().max_w(px(384.)).child(
                Card::new().child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(
                                    Icon::new(icons::source(icons::BOLT)).color(IconColor::Accent),
                                )
                                .child(Text::new("LAM ASM").text_type(TextType::Label)),
                        )
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S1)
                                .child(Heading::new(HeadingLevel::H1, title.to_string()))
                                .children(
                                    lede.map(|lede| {
                                        Text::new(lede).text_type(TextType::Supporting)
                                    }),
                                ),
                        )
                        .child(body),
                ),
            ),
        )
        .into_any_element()
}

/// A text button, for the ways out.
fn link(id: &'static str, label: &'static str, handle: &Handle, mode: Mode) -> Button {
    let handle = handle.clone();
    Button::new(id, label)
        .variant(ButtonVariant::Ghost)
        .on_click(move |_, _, cx| handle.update(cx, |this, _| this.sign_in.go(mode)))
}

/// The signed-out pages.
pub(crate) fn page(
    app: &LamAsm,
    window: &mut Window,
    cx: &mut gpui::Context<LamAsm>,
) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let s = &app.sign_in;
    // The bot check shows where the page can host it: the web. The desktop app proves the
    // device instead, and offers the browser's device flow.
    let web = Turnstile::is_supported(window, cx);

    if let Some(sent) = s.sent.clone() {
        let body = Stack::vertical()
            .gap(SpacingStep::S3)
            .child(Text::new(format!(
                "We sent it to {}. It can take a minute. Look in your spam folder if it does not arrive.",
                s.email
            )))
            .child(link("back-to-sign-in", "Back to sign in", &handle, Mode::SignIn))
            .into_any_element();
        return shell("Check your email", Some(sent), body, window, cx);
    }

    if s.mode == Mode::Device {
        let body = Stack::vertical()
            .gap(SpacingStep::S4)
            .child(Text::new(
                "On a device where you're signed in to LAM ASM, open lam-asm.example/pair and enter this code. This app signs in once you approve it.",
            ))
            .child(
                div()
                    .id("device-code")
                    .py(current(window, cx).tokens().spacing.s3)
                    .rounded(current(window, cx).tokens().radius.element)
                    .bg(current(window, cx).tokens().color.background_surface)
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .font_stack(&current(window, cx).tokens().font.family.code)
                            .text_size(px(28.))
                            .child(DEVICE_CODE),
                    ),
            )
            .child(Text::new("Waiting for approval… The code works for 10 minutes.").text_type(TextType::Supporting))
            .child(link("use-password", "Use email and password instead", &handle, Mode::SignIn))
            .into_any_element();
        return shell(
            "Sign in with the browser",
            Some("Approve this PC from your account.".into()),
            body,
            window,
            cx,
        );
    }

    let (title, lede) = match s.mode {
        Mode::SignIn => ("Sign in", "Your trading control center."),
        Mode::SignUp => (
            "Create your account",
            "Watch your MT5 accounts from anywhere. Free to start: 1 PC and 2 accounts. Upgrade when you want the controls and Risk Management.",
        ),
        Mode::Forgot | Mode::Device => (
            "Reset your password",
            "We will email you a link to choose a new one.",
        ),
    };
    let needs_password = s.mode != Mode::Forgot;
    let too_short = s.mode == Mode::SignUp && s.password.chars().count() < MIN_PASSWORD;
    let ready = !s.email.is_empty()
        && (!needs_password || !s.password.is_empty())
        && !too_short
        && (!web || s.token.is_some());

    let email = {
        let handle = handle.clone();
        TextInput::new("sign-in-email", "Email", s.email.clone())
            .input_type(InputType::Email)
            .credential(CredentialPurpose::EmailUsername)
            .credential_form(FORM)
            .required(true)
            .auto_focus(true)
            .on_change(move |text, _, cx| {
                handle.update(cx, |this, _| {
                    this.sign_in.email = text;
                    this.sign_in.error = None;
                })
            })
    };
    let password = needs_password.then(|| {
        let (typing, enter) = (handle.clone(), handle.clone());
        let mut field = TextInput::new("sign-in-password", "Password", s.password.clone())
            .input_type(InputType::Password)
            .credential(if s.mode == Mode::SignUp {
                CredentialPurpose::NewPassword
            } else {
                CredentialPurpose::CurrentPassword
            })
            .credential_form(FORM)
            .required(true)
            .on_change(move |text, _, cx| {
                typing.update(cx, |this, _| {
                    this.sign_in.password = text;
                    this.sign_in.error = None;
                })
            })
            .on_enter(move |window, cx| submit(&enter, window, cx));
        if s.mode == Mode::SignUp {
            field = field.description(format!(
                "At least {MIN_PASSWORD} characters. A few words in a row works well."
            ));
            if too_short && !s.password.is_empty() {
                field = field.status(InputStatus::error(format!(
                    "Use at least {MIN_PASSWORD} characters."
                )));
            }
        } else {
            field = field.description("This example's account password is lam-asm.");
        }
        field
    });
    let site_key = crate::device_test::turnstile_site_key(cx);
    let bot_check = web.then(|| {
        let handle = handle.clone();
        Turnstile::new("sign-in-check", site_key)
            .size(TurnstileSize::Flexible)
            .action(match s.mode {
                Mode::SignUp => "sign-up",
                Mode::Forgot => "reset",
                _ => "sign-in",
            })
            .reset_key(s.reset_key)
            .on_token(move |token, _, cx| handle.update(cx, |this, _| this.sign_in.token = token))
    });
    let send = {
        let handle = handle.clone();
        Button::new(
            "sign-in-submit",
            match s.mode {
                Mode::SignUp => "Create account",
                Mode::Forgot => "Email me a link",
                _ => "Sign in",
            },
        )
        .variant(ButtonVariant::Primary)
        .width(gpui::relative(1.))
        .disabled(!ready)
        .on_click(move |_, window, cx| submit(&handle, window, cx))
    };
    let ways_out = if s.mode == Mode::SignIn {
        Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Center)
            .child(link(
                "create-account",
                "Create an account",
                &handle,
                Mode::SignUp,
            ))
            .child(link(
                "forgot-password",
                "Forgot your password?",
                &handle,
                Mode::Forgot,
            ))
    } else {
        Stack::horizontal().child(link(
            "back-to-sign-in",
            "Back to sign in",
            &handle,
            Mode::SignIn,
        ))
    };
    let body = Stack::vertical()
        .gap(SpacingStep::S4)
        .children(
            s.error
                .clone()
                .map(|error| Banner::new("sign-in-error", BannerStatus::Error, error)),
        )
        .child(email)
        .children(password)
        .children(bot_check)
        .child(send)
        .child(ways_out)
        .children((!web && s.mode == Mode::SignIn).then(|| {
            link(
                "device-flow",
                "Sign in with the browser instead",
                &handle,
                Mode::Device,
            )
        }))
        .into_any_element();
    shell(title, Some(lede.into()), body, window, cx)
}
