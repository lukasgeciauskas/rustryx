//! Upstream template `form-two-column` ("Form Two Column"): a marketing contact form: a
//! headline, blurb and picture beside the form card (details, inquiry tokens, budget
//! selector, project details, submit with required-field errors), above a strip of
//! three contact addresses.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Card, Section, SectionVariant};
use rustryx::components::field::InputStatus;
use rustryx::components::input::{TextArea, TextInput};
use rustryx::components::layout::{
    AspectRatio, Center, Divider, Grid, GridAlign, GridColumns, GridRepeat, SpacingStep, Stack,
    StackAlign, StackWrap,
};
use rustryx::components::link::Link;
use rustryx::components::selector::Selector;
use rustryx::components::text::{Text, TextColor, TextElement, TextSize, TextType};
use rustryx::components::token::{Token, TokenColor};

use super::TemplateImage;

const INQUIRY_REASONS: [&str; 7] = [
    "New business",
    "General inquiry",
    "Press & media",
    "Partnerships",
    "Product feedback",
    "Technical support",
    "Other",
];

const BUDGET_OPTIONS: [&str; 6] = [
    "Under $10k",
    "$10k \u{2013} $50k",
    "$50k \u{2013} $100k",
    "$100k \u{2013} $500k",
    "$500k+",
    "Not sure yet",
];

const CONTACT_COLUMNS: [(&str, &str); 3] = [
    ("General inquiries", "hello@company.com"),
    ("New business", "newbiz@company.com"),
    ("Press & partnerships", "press@company.com"),
];

/// The form's state, upstream's `useState` fields.
#[derive(Default)]
pub struct FormTwoColumn {
    full_name: SharedString,
    email: SharedString,
    company: SharedString,
    job_title: SharedString,
    phone: SharedString,
    inquiry_reason: SharedString,
    budget: SharedString,
    details: SharedString,
    submitted: bool,
}

type Setter = fn(&mut FormTwoColumn, SharedString);

impl Render for FormTwoColumn {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let set = |f: Setter| {
            let this = this.clone();
            move |value: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, value);
                    cx.notify();
                })
            }
        };
        let required = |value: &SharedString| {
            (self.submitted && value.trim().is_empty()).then(|| InputStatus::error("Required"))
        };
        let input = |id: &'static str,
                     label: &'static str,
                     placeholder: &'static str,
                     value: &SharedString,
                     f: Setter| {
            TextInput::new(id, label, value.clone())
                .label_hidden(true)
                .placeholder(placeholder)
                .on_change(set(f))
        };
        let tokens = INQUIRY_REASONS.iter().enumerate().map(|(i, reason)| {
            let this = this.clone();
            Token::new(("form-two-column-reason", i), *reason)
                .color(if self.inquiry_reason == *reason {
                    TokenColor::Blue
                } else {
                    TokenColor::Default
                })
                .on_click(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.inquiry_reason = if s.inquiry_reason == *reason {
                            SharedString::default()
                        } else {
                            (*reason).into()
                        };
                        cx.notify();
                    })
                })
        });
        let card = Card::new().padding(SpacingStep::S8).child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(Text::new("Your details").text_type(TextType::Label))
                .child({
                    let mut el = input(
                        "form-two-column-name",
                        "Full name",
                        "Full name*",
                        &self.full_name,
                        |s, v| s.full_name = v,
                    );
                    if let Some(status) = required(&self.full_name) {
                        el = el.status(status);
                    }
                    el
                })
                .child(
                    Grid::new(GridColumns::Responsive {
                        min_width: px(180.),
                        max: None,
                        repeat: GridRepeat::Fill,
                    })
                    .gap(SpacingStep::S3)
                    .child({
                        let mut el = input(
                            "form-two-column-email",
                            "Email",
                            "Email*",
                            &self.email,
                            |s, v| s.email = v,
                        );
                        if let Some(status) = required(&self.email) {
                            el = el.status(status);
                        }
                        el
                    })
                    .child(input(
                        "form-two-column-company",
                        "Company name",
                        "Company name",
                        &self.company,
                        |s, v| s.company = v,
                    )),
                )
                .child(
                    Grid::new(GridColumns::Responsive {
                        min_width: px(180.),
                        max: None,
                        repeat: GridRepeat::Fill,
                    })
                    .gap(SpacingStep::S3)
                    .child(input(
                        "form-two-column-job",
                        "Job title",
                        "Job title",
                        &self.job_title,
                        |s, v| s.job_title = v,
                    ))
                    .child(input(
                        "form-two-column-phone",
                        "Phone number",
                        "Phone number",
                        &self.phone,
                        |s, v| s.phone = v,
                    )),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(
                            Text::new("What are you reaching out about?")
                                .text_type(TextType::Label),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .wrap(StackWrap::Wrap)
                                .children(tokens),
                        ),
                )
                .child({
                    let this = this.clone();
                    Selector::new("form-two-column-budget", "Budget range", BUDGET_OPTIONS)
                        .value((!self.budget.is_empty()).then(|| self.budget.clone()))
                        .on_change(move |value, _, cx| {
                            this.update(cx, |s, cx| {
                                s.budget = value.unwrap_or_default();
                                cx.notify();
                            })
                        })
                        .placeholder("Select a budget range...")
                })
                .child({
                    let mut el = TextArea::new(
                        "form-two-column-details",
                        "Project details",
                        self.details.clone(),
                    )
                    .label_hidden(true)
                    .placeholder("Project details*")
                    .on_change(set(|s, v| s.details = v));
                    if let Some(status) = required(&self.details) {
                        el = el.status(status);
                    }
                    el
                })
                // hAlign="stretch" stands in for a full-width button (#2600).
                .child(
                    Stack::vertical().h_align(StackAlign::Stretch).child(
                        Button::new("form-two-column-submit", "Let's connect")
                            .variant(ButtonVariant::Primary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.submitted = true;
                                cx.notify();
                            })),
                    ),
                ),
        );
        let intro = Stack::vertical()
            .gap(SpacingStep::S6)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Text::new("Let\u{2019}s work together")
                            .text_type(TextType::Display1)
                            .element(TextElement::H1),
                    )
                    .child(
                        Text::new(
                            "Tell us what you\u{2019}re working on and we\u{2019}ll help you figure out the best path forward.",
                        )
                        .text_type(TextType::Body)
                        .color(TextColor::Secondary),
                    ),
            )
            .child(
                AspectRatio::new(4. / 3.)
                    .rounded(t.radius.container)
                    .overflow_hidden()
                    .child(TemplateImage::new(
                        "light-working-vertical-2.png",
                        "Two people working at a desk",
                    ).rounded(t.radius.container)),
            );
        let contacts = Stack::vertical()
            .gap(SpacingStep::S6)
            .child(Divider::new())
            .child(
                Grid::new(GridColumns::Responsive {
                    min_width: px(200.),
                    max: None,
                    repeat: GridRepeat::Fit,
                })
                .gap(SpacingStep::S6)
                .children(
                    CONTACT_COLUMNS
                        .iter()
                        .enumerate()
                        .map(|(i, (label, email))| {
                            Stack::vertical()
                                .gap(SpacingStep::S1)
                                .h_align(StackAlign::Center)
                                .child(
                                    Text::new(*label)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                )
                                .child(
                                    Link::new(("form-two-column-contact", i), *email)
                                        .href(format!("mailto:{email}"))
                                        .text_type(TextType::Body)
                                        .size(TextSize::Sm),
                                )
                        }),
                ),
            );
        div()
            .id("form-two-column-main")
            .role(Role::Main)
            .min_h_full()
            .child(
                Center::new().min_h_full().child(
                    Section::new()
                        .max_width(px(1100.))
                        .width(gpui::relative(1.))
                        .padding(SpacingStep::S10)
                        .variant(SectionVariant::Transparent)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S10)
                                // Two columns; one below about 520 px.
                                .child(
                                    Grid::new(GridColumns::Responsive {
                                        min_width: px(320.),
                                        max: None,
                                        repeat: GridRepeat::Fill,
                                    })
                                    .align(GridAlign::Center)
                                    .gap(SpacingStep::S10)
                                    .child(intro)
                                    .child(card),
                                )
                                .child(contacts),
                        ),
                ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-form-two-column", cx, |_, _| {
            FormTwoColumn::default()
        })
        .into_any_element()
}
