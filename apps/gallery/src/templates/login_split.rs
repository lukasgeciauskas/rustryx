//! Upstream template `login-split` ("Login Split"): a two-column sign-in card, the form
//! (with a failed-login state and a signed-in empty state) beside a cover picture; below
//! 512 px of card width (a container query) the columns stack with the picture first.

use gpui::{
    AnyElement, App, ClickEvent, Context, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Card, CardVariant, EmptyState, Section, SectionVariant};
use rustryx::components::field::InputStatus;
use rustryx::components::icon::IconSize;
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::layout::{
    Center, CenterAxis, Divider, Grid, GridAlign, GridColumns, GridRepeat, SpacingStep, Stack,
    StackAlign, StackItem, StackItemSize,
};
use rustryx::components::link::Link;
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::text::{
    HeadingLevel, Text, TextColor, TextElement, TextSize, TextType, TextWeight,
};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::{TemplateImage, after, container_width};

// Grid's minimum is a hard floor: it plus the grid inset and page padding must fit the
// narrowest phone. 320 − 2×24 (page) − 2×16 (stacked inset) = 240.
const COLUMN_MIN_WIDTH: f32 = 240.;

/// The form's state.
#[derive(Default)]
pub struct LoginSplit {
    email: SharedString,
    password: SharedString,
    login_failed: bool,
    loading: bool,
    success: bool,
}

impl LoginSplit {
    /// Upstream `handleLogin`: the demo signs in after two seconds.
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
                s.success = true;
                cx.notify();
            })
        });
    }
}

fn demo(id: &'static str, body: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| {
        // Demo only: replace this toast with the call that starts the sign-in.
        show_toast(ToastOptions::new(body).unique_id(id), window, cx);
    }
}

fn logo(src: &'static str) -> impl IntoElement {
    TemplateImage::new(src, "").size(px(16.)).flex_none()
}

impl Render for LoginSplit {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        // `@container login-split (max-width: 511px)` on the grid.
        let (width, probe) = container_width("login-split-grid", window, cx);
        let stacked = width.is_some_and(|w| w <= 511.);
        let form = Stack::vertical()
            .gap(SpacingStep::S4)
            .h_align(StackAlign::Stretch)
            .w_full()
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        Text::new("Welcome back")
                            .text_type(TextType::Display1)
                            .element(TextElement::H1),
                    )
                    .child(
                        Text::new("Login to your Product Inc. account")
                            .text_type(TextType::Body)
                            .color(TextColor::Secondary)
                            .size(TextSize::Sm),
                    ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child({
                        let this = this.clone();
                        TextInput::new("login-split-email", "Email", self.email.clone())
                            .label_hidden(true)
                            .input_type(InputType::Email)
                            .placeholder("name@company.com")
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.email = v;
                                    cx.notify();
                                })
                            })
                            .size(ElementSize::Lg)
                    })
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child({
                                let this = this.clone();
                                TextInput::new(
                                    "login-split-password",
                                    "Password",
                                    self.password.clone(),
                                )
                                .label_hidden(true)
                                .placeholder("Enter your password")
                                .input_type(InputType::Password)
                                .on_change(move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.password = v;
                                        s.login_failed = false;
                                        cx.notify();
                                    })
                                })
                                .size(ElementSize::Lg)
                                .when(self.login_failed, |el| {
                                    el.status(InputStatus::error("Incorrect password. Try again."))
                                })
                            })
                            .when(self.login_failed, |el| {
                                el.child(
                                    Stack::vertical().h_align(StackAlign::End).child(
                                        Link::new("login-split-forgot", "Forgot your password?")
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
                Button::new("login-split-submit", "Login")
                    .variant(ButtonVariant::Primary)
                    .size(ElementSize::Lg)
                    .loading(self.loading)
                    .on_click(cx.listener(|this, _, window, cx| this.login(window, cx))),
            )
            .child(Divider::new().label("Or continue with"))
            .child(
                Grid::new(2)
                    .gap(SpacingStep::S3)
                    .justify(GridAlign::Stretch)
                    .child(
                        Button::new("login-split-apple", "Apple")
                            .variant(ButtonVariant::Secondary)
                            .icon(logo("AppleLogo.png"))
                            .size(ElementSize::Lg)
                            .on_click(demo(
                                "sign-in-apple",
                                "Demo: Apple sign-in would start here",
                            )),
                    )
                    .child(
                        Button::new("login-split-google", "Google")
                            .variant(ButtonVariant::Secondary)
                            .icon(logo("GoogleLogo.png"))
                            .size(ElementSize::Lg)
                            .on_click(demo(
                                "sign-in-google",
                                "Demo: Google sign-in would start here",
                            )),
                    ),
            );
        let column =
            Section::new()
                .variant(SectionVariant::Transparent)
                .padding(SpacingStep::S0)
                .height(relative(1.))
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .h_full()
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(icon(outline::APPS))
                                .child(
                                    Text::new("Product Inc.")
                                        .text_type(TextType::Body)
                                        .weight(TextWeight::Bold),
                                ),
                        )
                        .child(StackItem::new().size(StackItemSize::Fill).child(
                            Center::new().axis(CenterAxis::Vertical).h_full().child(
                                if self.success {
                                    EmptyState::new("You're signed in")
                                        .heading_level(HeadingLevel::H1)
                                        .description("Redirecting to your dashboard\u{2026}")
                                        .icon(icon(outline::SUCCESS).size(IconSize::Lg))
                                        .into_any_element()
                                } else {
                                    form.into_any_element()
                                },
                            ),
                        ))
                        .when(!self.success, |el| {
                            el.child(
                                Text::new("Don\u{2019}t have an account? ")
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary)
                                    .child(
                                        Link::new("login-split-sign-up", "Sign up")
                                            .href("#")
                                            .text_type(TextType::Supporting),
                                    ),
                            )
                        }),
                );
        // The transparent Card clips the cover to its rounded corners.
        let cover = Card::new()
            .variant(CardVariant::Transparent)
            .padding(SpacingStep::S0)
            .width(relative(1.))
            .height(relative(1.))
            .child(
                TemplateImage::new(
                    "light-working-vertical-1.png",
                    "Two people working at a desk",
                )
                .rounded(t.radius.container),
            );
        let grid = Grid::new(GridColumns::Responsive {
            min_width: px(COLUMN_MIN_WIDTH),
            max: None,
            repeat: GridRepeat::Fit,
        })
        .gap(SpacingStep::S8)
        .align(GridAlign::Stretch)
        .p(if stacked { t.spacing.s4 } else { t.spacing.s8 });
        let grid = if stacked {
            grid.child(cover).child(column)
        } else {
            grid.child(column).child(cover)
        };
        div()
            .id("login-split-main")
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
                            .w_full()
                            .child(
                                div().w_full().max_w(px(1000.)).mx_auto().child(
                                    Card::new()
                                        .padding(SpacingStep::S0)
                                        .w_full()
                                        .child(div().relative().child(probe).child(grid)),
                                ),
                            )
                            .child(
                                Stack::vertical().h_align(StackAlign::Center).child(
                                    Text::new("By clicking continue, you agree to our ")
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary)
                                        .child(
                                            Link::new("login-split-terms", "Terms of Service")
                                                .href("#")
                                                .text_type(TextType::Supporting),
                                        )
                                        .child(" and ")
                                        .child(
                                            Link::new("login-split-privacy", "Privacy Policy")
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
        .use_keyed_state("template-login-split", cx, |_, _| LoginSplit::default())
        .into_any_element()
}
