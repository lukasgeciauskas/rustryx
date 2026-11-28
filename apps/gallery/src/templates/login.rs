//! Upstream template `login` ("Basic Login"): a minimal centered sign-in card on the body
//! ground, two fields and a submit, with an error banner when a field is empty and a
//! two-second loading state on submit.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::feedback::{Banner, BannerContainer, BannerStatus};
use rustryx::components::icon::IconSize;
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::layout::{Center, CenterAxis, SpacingStep, Stack, StackAlign};
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextSize, TextType, TextWeight,
};
use rustryx::prelude::ElementSize;

use super::after;
use super::icons::{icon, outline};

/// The form's state: upstream's `email`, `password`, `isLoading` and `error`.
#[derive(Default)]
pub struct Login {
    email: SharedString,
    password: SharedString,
    loading: bool,
    error: SharedString,
}

impl Login {
    /// Upstream `handleSignIn`.
    fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.error = SharedString::default();
        if self.email.is_empty() || self.password.is_empty() {
            self.error = "Please enter both email and password.".into();
            cx.notify();
            return;
        }
        self.loading = true;
        cx.notify();
        let this = cx.entity();
        after(2000, window, cx, move |_, cx| {
            this.update(cx, |s, cx| {
                s.loading = false;
                cx.notify();
            })
        });
    }
}

impl Render for Login {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let set = |f: fn(&mut Login, SharedString)| {
            let this = this.clone();
            move |value: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, value);
                    cx.notify();
                })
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
                            Heading::new(HeadingLevel::H2, "Sign in")
                                .accessibility_level(HeadingLevel::H1),
                        )
                        .child(
                            Text::new("Enter your credentials to continue")
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary)
                                .size(TextSize::Sm),
                        ),
                )
                .when(!self.error.is_empty(), |el| {
                    el.child(
                        Banner::new("login-error", BannerStatus::Error, self.error.clone())
                            .container(BannerContainer::Card),
                    )
                })
                .child(
                    TextInput::new("login-email", "Email", self.email.clone())
                        .on_change(set(|s, v| s.email = v))
                        .placeholder("you@example.com")
                        .input_type(InputType::Email)
                        .size(ElementSize::Lg),
                )
                .child(
                    TextInput::new("login-password", "Password", self.password.clone())
                        .on_change(set(|s, v| s.password = v))
                        .placeholder("Enter your password")
                        .input_type(InputType::Password)
                        .size(ElementSize::Lg),
                )
                .child(
                    Button::new("login-submit", "Sign in")
                        .variant(ButtonVariant::Primary)
                        .size(ElementSize::Lg)
                        .loading(self.loading)
                        .on_click(cx.listener(|this, _, window, cx| this.sign_in(window, cx))),
                ),
        );
        // The standalone auth page paints its own body background (no host shell).
        div()
            .id("login-main")
            .role(Role::Main)
            .size_full()
            .bg(t.color.background_body)
            .child(
                Center::new()
                    .axis(CenterAxis::Both)
                    .padding(SpacingStep::S6)
                    .size_full()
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
                            .child(card),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-login", cx, |_, _| Login::default())
        .into_any_element()
}
