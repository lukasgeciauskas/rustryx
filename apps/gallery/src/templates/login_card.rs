//! Upstream template `login-card` ("Login Card"): a sign-in card with hidden-label email
//! and password fields, a failed-login state (an error on the password and a "Forgot
//! password?" link), Apple and Google sign-in buttons that show demo toasts, a sign-up
//! link and the terms line.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Image, ImageFormat, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, img, prelude::*, px, svg,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::field::InputStatus;
use rustryx::components::icon::IconSize;
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::layout::{Center, CenterAxis, Divider, SpacingStep, Stack, StackAlign};
use rustryx::components::link::Link;
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::text::{
    Heading, HeadingLevel, Justify, Text, TextColor, TextSize, TextType, TextWeight,
};
use rustryx::prelude::ElementSize;

use super::after;
use super::icons::{icon, outline};

// Brand sign-in marks, drawn inline by the template (no Heroicons equivalent).
const APPLE_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M17.05 20.28c-.98.95-2.05.88-3.08.4-1.09-.5-2.08-.48-3.24 0-1.44.62-2.2.44-3.06-.4C2.79 15.25 3.51 7.59 9.05 7.31c1.35.07 2.29.74 3.08.8 1.18-.24 2.31-.93 3.57-.84 1.51.12 2.65.72 3.4 1.8-3.12 1.87-2.38 5.98.48 7.13-.57 1.5-1.31 2.99-2.54 4.09zM12.03 7.25c-.15-2.23 1.66-4.07 3.74-4.25.29 2.58-2.34 4.5-3.74 4.25z"/></svg>"#;
const GOOGLE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92a5.06 5.06 0 01-2.2 3.32v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.1z" fill="#4285F4"/><path d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z" fill="#34A853"/><path d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z" fill="#FBBC05"/><path d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z" fill="#EA4335"/></svg>"##;

/// Upstream `AppleIcon`: a 16 px mark in the button's text color.
pub fn apple_icon(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let (_, fg) = ButtonVariant::Secondary.colors(theme.tokens());
    svg()
        .data(APPLE_SVG.as_bytes())
        .size(px(16.))
        .flex_none()
        .text_color(fg)
        .into_any_element()
}

/// Upstream `GoogleIcon`: the four-color 16 px mark.
pub fn google_icon() -> AnyElement {
    img(Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        GOOGLE_SVG.as_bytes().to_vec(),
    )))
    .size(px(16.))
    .flex_none()
    .into_any_element()
}

/// The form's state: upstream's `email`, `password`, `loginFailed` and `isLoading`.
#[derive(Default)]
pub struct LoginCard {
    email: SharedString,
    password: SharedString,
    login_failed: bool,
    loading: bool,
}

impl LoginCard {
    /// Upstream `handleLogin`: the demo always fails after two seconds.
    fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.email.is_empty() || self.password.is_empty() {
            self.login_failed = true;
            cx.notify();
            return;
        }
        self.loading = true;
        self.login_failed = false;
        cx.notify();
        let this = cx.entity();
        after(2000, window, cx, move |_, cx| {
            this.update(cx, |s, cx| {
                s.loading = false;
                s.login_failed = true;
                cx.notify();
            })
        });
    }
}

impl Render for LoginCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let email = {
            let this = this.clone();
            move |value: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.email = value;
                    cx.notify();
                })
            }
        };
        let password = {
            let this = this.clone();
            move |value: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.password = value;
                    s.login_failed = false;
                    cx.notify();
                })
            }
        };
        let demo = |id: &'static str, body: &'static str| {
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                // Demo only: replace this toast with the call that starts the sign-in.
                show_toast(ToastOptions::new(body).unique_id(id), window, cx);
            }
        };
        let card = Card::new().padding(SpacingStep::S8).w_full().child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .h_align(StackAlign::Stretch)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .h_align(StackAlign::Center)
                        .child(
                            Heading::new(HeadingLevel::H2, "Welcome back")
                                .accessibility_level(HeadingLevel::H1),
                        )
                        .child(
                            Text::new("Sign in to your account")
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary)
                                .size(TextSize::Sm),
                        ),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(
                            TextInput::new("login-card-email", "Email", self.email.clone())
                                .label_hidden(true)
                                .input_type(InputType::Email)
                                .placeholder("name@company.com")
                                .on_change(email)
                                .size(ElementSize::Lg),
                        )
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S1)
                                .child(
                                    TextInput::new(
                                        "login-card-password",
                                        "Password",
                                        self.password.clone(),
                                    )
                                    .label_hidden(true)
                                    .placeholder("Enter your password")
                                    .input_type(InputType::Password)
                                    .on_change(password)
                                    .size(ElementSize::Lg)
                                    .when(
                                        self.login_failed,
                                        |input| {
                                            input.status(InputStatus::error(
                                                "Incorrect password. Try again.",
                                            ))
                                        },
                                    ),
                                )
                                .when(self.login_failed, |el| {
                                    el.child(
                                        Stack::vertical().h_align(StackAlign::End).child(
                                            Link::new("login-card-forgot", "Forgot password?")
                                                .href("#")
                                                .size(TextSize::Sm)
                                                .color(TextColor::Secondary)
                                                .text_type(TextType::Supporting),
                                        ),
                                    )
                                }),
                        ),
                )
                .child(
                    Button::new("login-card-submit", "Login")
                        .variant(ButtonVariant::Primary)
                        .size(ElementSize::Lg)
                        .loading(self.loading)
                        .on_click(cx.listener(|this, _, window, cx| this.login(window, cx))),
                )
                .child(Divider::new().label("Or continue with"))
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S3)
                        .h_align(StackAlign::Stretch)
                        .child(
                            Button::new("login-card-apple", "Login with Apple")
                                .variant(ButtonVariant::Secondary)
                                .icon(apple_icon(window, cx))
                                .size(ElementSize::Lg)
                                .on_click(demo(
                                    "sign-in-apple",
                                    "Demo: Apple sign-in would start here",
                                )),
                        )
                        .child(
                            Button::new("login-card-google", "Login with Google")
                                .variant(ButtonVariant::Secondary)
                                .icon(google_icon())
                                .size(ElementSize::Lg)
                                .on_click(demo(
                                    "sign-in-google",
                                    "Demo: Google sign-in would start here",
                                )),
                        ),
                )
                .child(
                    Stack::vertical().h_align(StackAlign::Center).child(
                        Text::new("Don\u{2019}t have an account? ")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                            .child(
                                Link::new("login-card-sign-up", "Sign up")
                                    .href("#")
                                    .text_type(TextType::Supporting),
                            ),
                    ),
                ),
        );
        // The standalone auth page paints its own body background (no host shell).
        div()
            .id("login-card-main")
            .role(Role::Main)
            .min_h_full()
            .bg(t.color.background_body)
            .child(
                Center::new()
                    .axis(CenterAxis::Both)
                    .padding(SpacingStep::S6)
                    .min_h_full()
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .h_align(StackAlign::Center)
                            .w_full()
                            .max_w(px(400.))
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S2)
                                    .h_align(StackAlign::Center)
                                    .child(icon(outline::PACKAGE).size(IconSize::Lg))
                                    .child(
                                        Text::new("Product Inc.")
                                            .text_type(TextType::Body)
                                            .weight(TextWeight::Bold)
                                            .size(TextSize::Lg),
                                    ),
                            )
                            .child(card)
                            .child(
                                Stack::vertical()
                                    .h_align(StackAlign::Center)
                                    .w_full()
                                    .child(
                                        Text::new("By clicking continue, you agree to our ")
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary)
                                            .justify(Justify::Center)
                                            .child(
                                                Link::new("login-card-terms", "Terms of Service")
                                                    .href("#")
                                                    .text_type(TextType::Supporting),
                                            )
                                            .child(" and ")
                                            .child(
                                                Link::new("login-card-privacy", "Privacy Policy")
                                                    .href("#")
                                                    .text_type(TextType::Supporting),
                                            )
                                            .child("."),
                                    ),
                            ),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-login-card", cx, |_, _| LoginCard::default())
        .into_any_element()
}
