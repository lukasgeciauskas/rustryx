//! Upstream template `login-sso` ("Login SSO"): a sign-in card over a full-page photo
//! that routes by the email's domain: a known domain goes to its single-sign-on provider
//! (a confirmation step), any other to a password step with a failed-login state.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Card, Section, SectionVariant};
use rustryx::components::field::InputStatus;
use rustryx::components::icon::IconColor;
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::layout::{Center, CenterAxis, Divider, SpacingStep, Stack, StackAlign};
use rustryx::components::link::Link;
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::text::{Text, TextColor, TextElement, TextSize, TextType};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::{TemplateImage, after};

/// Upstream `SSO_PROVIDERS`: domain, provider name and abbreviation.
const SSO_PROVIDERS: [(&str, &str, &str); 5] = [
    ("google.com", "Google Workspace", "G"),
    ("microsoft.com", "Microsoft Entra ID", "M"),
    ("okta.com", "Okta", "O"),
    ("meta.com", "Meta SSO", "M"),
    ("apple.com", "Apple Business", "A"),
];

/// Upstream `getProvider`: the provider of the email's domain.
fn provider(email: &str) -> Option<&'static str> {
    let domain = email.split('@').nth(1)?.to_lowercase();
    SSO_PROVIDERS
        .iter()
        .find(|(d, _, _)| *d == domain)
        .map(|(_, name, _)| *name)
}

/// Upstream `isValidEmail`: `/^[^\s@]+@[^\s@]+\.[^\s@]+$/`.
fn is_valid_email(email: &str) -> bool {
    if email.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = email.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty()
        && domain
            .char_indices()
            .any(|(i, c)| c == '.' && i > 0 && i + 1 < domain.len())
}

/// Upstream `Step`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Email,
    SsoConfirm,
    PasswordFallback,
}

/// The flow's state.
pub struct LoginSso {
    step: Step,
    email: SharedString,
    password: SharedString,
    login_failed: bool,
    loading: bool,
}

impl LoginSso {
    /// Upstream `handleContinue`.
    fn proceed(&mut self, cx: &mut Context<Self>) {
        if !is_valid_email(&self.email) {
            return;
        }
        self.step = if provider(&self.email).is_some() {
            Step::SsoConfirm
        } else {
            Step::PasswordFallback
        };
        cx.notify();
    }

    /// Upstream `handleBack`.
    fn back(&mut self, cx: &mut Context<Self>) {
        self.step = Step::Email;
        self.login_failed = false;
        self.loading = false;
        cx.notify();
    }

    /// Upstream `handleSignIn`: the demo always fails after two seconds.
    fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.password.is_empty() {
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

impl Render for LoginSso {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let valid = is_valid_email(&self.email);
        let set_email = {
            let this = this.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.email = v;
                    cx.notify();
                })
            }
        };
        let back = |id: &'static str| {
            Button::new(id, "Use a different email")
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Lg)
                .on_click(cx.listener(|this, _, _, cx| this.back(cx)))
        };
        let title = |text: SharedString, ty: TextType| {
            Text::new(text).text_type(ty).element(TextElement::H1)
        };
        let body = Stack::vertical()
            .gap(SpacingStep::S4)
            .h_align(StackAlign::Stretch);
        let body = match (self.step, provider(&self.email)) {
            (Step::Email, _) => body
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .h_align(StackAlign::Center)
                        .child(title("Welcome back".into(), TextType::Display1))
                        .child(
                            Text::new("Enter your details to sign in to your account")
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary)
                                .size(TextSize::Sm),
                        ),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(
                            TextInput::new("login-sso-email", "Work email", self.email.clone())
                                .label_hidden(true)
                                .input_type(InputType::Email)
                                .placeholder("you@company.com")
                                .on_change(set_email)
                                .size(ElementSize::Lg)
                                .on_enter({
                                    let this = this.clone();
                                    move |_, cx| this.update(cx, |s, cx| s.proceed(cx))
                                }),
                        )
                        .child({
                            let this = this.clone();
                            TextInput::new("login-sso-password", "Password", self.password.clone())
                                .label_hidden(true)
                                .input_type(InputType::Password)
                                .placeholder("Password")
                                .on_change(move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.password = v;
                                        cx.notify();
                                    })
                                })
                                .size(ElementSize::Lg)
                        }),
                )
                .child(
                    Link::new("login-sso-trouble", "Having trouble signing in?")
                        .href("#")
                        .size(TextSize::Sm)
                        .color(TextColor::Secondary)
                        .text_type(TextType::Supporting),
                )
                .child(
                    Button::new("login-sso-sign-in", "Sign in")
                        .variant(ButtonVariant::Primary)
                        .size(ElementSize::Lg)
                        .on_click(cx.listener(|this, _, _, cx| this.proceed(cx)))
                        .disabled(!valid),
                )
                .child(Divider::new().label("Or sign in with"))
                .child(
                    Button::new("login-sso-sso", "Continue with SSO")
                        .variant(ButtonVariant::Secondary)
                        .size(ElementSize::Lg)
                        .on_click(cx.listener(|this, _, _, cx| this.proceed(cx)))
                        .disabled(!valid),
                )
                .child(
                    Stack::vertical().h_align(StackAlign::Center).child(
                        Text::new("Don\u{2019}t have an account? ")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                            .child(
                                Link::new("login-sso-request", "Request access")
                                    .href("#")
                                    .text_type(TextType::Supporting),
                            ),
                    ),
                ),
            (Step::SsoConfirm, Some(name)) => body
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .h_align(StackAlign::Center)
                        .child(
                            Avatar::new("login-sso-provider")
                                .name(name)
                                .size(AvatarSize::Px(48.)),
                        )
                        .child(title(
                            format!("Sign in with {name}").into(),
                            TextType::Display3,
                        ))
                        .child(
                            Text::new("You will be redirected back after signing in.")
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary)
                                .size(TextSize::Sm),
                        ),
                )
                .child(
                    Card::new().padding(SpacingStep::S0).child(
                        Section::new()
                            .variant(SectionVariant::Muted)
                            .padding(SpacingStep::S4)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(icon(outline::SHIELD).color(IconColor::Secondary))
                                    .child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S0)
                                            .child(Text::new(name).text_type(TextType::Label))
                                            .child(
                                                Text::new(self.email.clone())
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary),
                                            ),
                                    ),
                            ),
                    ),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S3)
                        .child(
                            Button::new("login-sso-continue", format!("Continue with {name}"))
                                .variant(ButtonVariant::Primary)
                                .size(ElementSize::Lg)
                                .loading(self.loading)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.loading = true;
                                    cx.notify();
                                })),
                        )
                        .child(back("login-sso-back")),
                ),
            (Step::SsoConfirm, None) => body,
            (Step::PasswordFallback, _) => body
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .h_align(StackAlign::Center)
                        .child(title("Welcome back".into(), TextType::Display1))
                        .child(
                            Text::new(self.email.clone())
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary)
                                .size(TextSize::Sm),
                        ),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S1)
                                .child({
                                    let this = this.clone();
                                    TextInput::new(
                                        "login-sso-fallback-password",
                                        "Password",
                                        self.password.clone(),
                                    )
                                    .input_type(InputType::Password)
                                    .size(ElementSize::Lg)
                                    .on_change(move |v, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.password = v;
                                            s.login_failed = false;
                                            cx.notify();
                                        })
                                    })
                                    .when(
                                        self.login_failed,
                                        |el| {
                                            el.status(InputStatus::error(
                                                "Incorrect password. Try again.",
                                            ))
                                        },
                                    )
                                })
                                .when(self.login_failed, |el| {
                                    el.child(
                                        Stack::vertical().h_align(StackAlign::End).child(
                                            Link::new("login-sso-forgot", "Forgot password?")
                                                .href("#")
                                                .size(TextSize::Sm)
                                                .color(TextColor::Secondary)
                                                .text_type(TextType::Supporting),
                                        ),
                                    )
                                }),
                        )
                        .child(
                            Button::new("login-sso-fallback-sign-in", "Sign in")
                                .variant(ButtonVariant::Primary)
                                .size(ElementSize::Lg)
                                .loading(self.loading)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.sign_in(window, cx)),
                                ),
                        )
                        .child(back("login-sso-fallback-back")),
                ),
        };
        // The page paints a full-bleed photo behind the card.
        div()
            .id("login-sso-main")
            .role(Role::Main)
            .relative()
            .min_h_full()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .child(TemplateImage::new("building.png", "")),
            )
            .child(
                Center::new()
                    .axis(CenterAxis::Both)
                    .padding(SpacingStep::S6)
                    .min_h_full()
                    .child(
                        Card::new()
                            .padding(SpacingStep::S8)
                            .width(relative(1.))
                            .max_w(px(400.))
                            .child(body),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-login-sso", cx, |_, _| LoginSso {
            step: Step::Email,
            email: SharedString::default(),
            password: SharedString::default(),
            login_failed: false,
            loading: false,
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails_validate_as_upstream_regex() {
        assert!(is_valid_email("a@b.co"));
        assert!(is_valid_email("first.last@sub.example.com"));
        assert!(!is_valid_email("a@b."));
        assert!(!is_valid_email("a@.b"));
        assert!(!is_valid_email("@b.co"));
        assert!(!is_valid_email("a@@b.co"));
        assert!(!is_valid_email("a b@c.de"));
        assert!(!is_valid_email("ab.co"));
        assert!(is_valid_email("a@b..c"));
        assert_eq!(provider("jo@Google.com"), Some("Google Workspace"));
        assert_eq!(provider("jo@example.com"), None);
    }

    /// 600 strings run through upstream's `isValidEmail` regular expression under Node.
    #[test]
    fn emails_match_upstream_under_node() {
        let cases: &[(&str, bool, bool, bool)] = include!("fixtures/patterns.rs");
        assert_eq!(cases.len(), 600);
        for (text, valid, _, _) in cases {
            assert_eq!(is_valid_email(text), *valid, "{text:?}");
        }
    }
}
