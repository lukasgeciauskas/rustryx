//! Upstream template `contact-form` ("Contact Form"): a lead-capture form: a header, three
//! "why us" cards, contact fields, campaign-goal tokens, launch and budget selectors, a
//! referral radio list, a message, a decision-maker checkbox and a submit that marks the
//! required fields.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{CheckboxInput, RadioList, RadioListItem};
use rustryx::components::containers::{Card, Section, SectionVariant};
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::InputStatus;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::{TextArea, TextInput};
use rustryx::components::layout::{
    Center, CenterAxis, Divider, Grid, GridColumns, GridRepeat, SpacingStep, Stack, StackAlign,
    StackWrap,
};
use rustryx::components::link::Link;
use rustryx::components::selector::Selector;
use rustryx::components::text::{Text, TextColor, TextElement, TextType, TextWeight};
use rustryx::components::token::{Token, TokenColor};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};

const CAMPAIGN_GOALS: [&str; 10] = [
    "Brand Awareness",
    "Product Sampling",
    "Product Launch",
    "Event Promotion",
    "Retail / In-Store",
    "Trade Show",
    "Influencer Activation",
    "Community Building",
    "Seasonal Campaign",
    "Other",
];

const LAUNCH_OPTIONS: [&str; 5] = [
    "Within 30 days",
    "1\u{2013}3 months",
    "3\u{2013}6 months",
    "6\u{2013}12 months",
    "12+ months",
];

const BUDGET_OPTIONS: [&str; 5] = [
    "Under $5K/mo",
    "$5K\u{2013}$15K/mo",
    "$15K\u{2013}$50K/mo",
    "$50K\u{2013}$100K/mo",
    "$100K+/mo",
];

/// Upstream `WHY_US`: icon, title and description.
const WHY_US: [(&str, &str, &str); 3] = [
    (
        outline::ROCKET,
        "We move fast for you",
        "We cut through the noise and get straight to the work.",
    ),
    (
        outline::ADJUSTMENTS,
        "We build around you",
        "We tailor everything to what you're trying to achieve.",
    ),
    (
        outline::RAISE_HAND,
        "We show up for you",
        "A dedicated team that knows your brand and wants to win.",
    ),
];

/// The form's state, upstream's `useState` fields.
#[derive(Default)]
pub struct ContactForm {
    full_name: SharedString,
    email: SharedString,
    company: SharedString,
    phone: SharedString,
    goals: Vec<&'static str>,
    timeline: SharedString,
    budget: SharedString,
    message: SharedString,
    hear_about_us: SharedString,
    decider: bool,
    submitted: bool,
}

type Setter = fn(&mut ContactForm, SharedString);

impl Render for ContactForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let submitted = self.submitted;
        let required = |value: &SharedString| {
            (submitted && value.trim().is_empty()).then(|| InputStatus::error("Required"))
        };
        let field = |id: &'static str,
                     label: &'static str,
                     placeholder: &'static str,
                     value: &SharedString,
                     f: Setter| {
            let mut input = TextInput::new(id, label, value.clone())
                .placeholder(placeholder)
                .on_change(set(f));
            if let Some(status) = required(value) {
                input = input.status(status);
            }
            input
        };
        let select = |id: &'static str,
                      label: &'static str,
                      placeholder: &'static str,
                      options: &'static [&'static str],
                      value: &SharedString,
                      f: Setter| {
            let set = set(f);
            let mut selector = Selector::new(id, label, options.iter().copied())
                .placeholder(placeholder)
                .value((!value.is_empty()).then(|| value.clone()))
                .on_change(move |v, window, cx| set(v.unwrap_or_default(), window, cx));
            if submitted && value.is_empty() {
                selector = selector.status(InputStatus::error("Required"));
            }
            selector
        };
        let two = || {
            Grid::new(GridColumns::Responsive {
                min_width: px(260.),
                max: None,
                repeat: GridRepeat::Fill,
            })
            .gap(SpacingStep::S4)
        };
        let goals = CAMPAIGN_GOALS.iter().enumerate().map(|(i, goal)| {
            let this = this.clone();
            Token::new(("contact-form-goal", i), *goal)
                .color(if self.goals.contains(goal) {
                    TokenColor::Blue
                } else {
                    TokenColor::Default
                })
                .on_click(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        // Upstream `toggleGoal`.
                        if s.goals.contains(goal) {
                            s.goals.retain(|g| g != goal);
                        } else {
                            s.goals.push(goal);
                        }
                        cx.notify();
                    })
                })
        });
        let why_us = Grid::new(GridColumns::Responsive {
            min_width: px(200.),
            max: None,
            repeat: GridRepeat::Fill,
        })
        .gap(SpacingStep::S4)
        .children(WHY_US.iter().map(|(glyph, title, description)| {
            Card::new().child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(icon(glyph).size(IconSize::Lg).color(IconColor::Accent))
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(
                                Text::new(*title)
                                    .text_type(TextType::Body)
                                    .weight(TextWeight::Bold),
                            )
                            .child(
                                Text::new(*description)
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    ),
            )
        }));
        let project = Stack::vertical()
            .gap(SpacingStep::S5)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(
                        Text::new("What are you going for?")
                            .text_type(TextType::Label)
                            .color(TextColor::Secondary),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .wrap(StackWrap::Wrap)
                            .children(goals),
                    )
                    .when(submitted && self.goals.is_empty(), |el| {
                        el.child(Banner::new(
                            "contact-form-goals-error",
                            BannerStatus::Error,
                            "Pick at least one",
                        ))
                    }),
            )
            .child(select(
                "contact-form-timeline",
                "When are you thinking?",
                "When are you thinking of launching?",
                &LAUNCH_OPTIONS,
                &self.timeline,
                |s, v| s.timeline = v,
            ))
            .child(select(
                "contact-form-budget",
                "Ballpark budget?",
                "What's your rough monthly budget?",
                &BUDGET_OPTIONS,
                &self.budget,
                |s, v| s.budget = v,
            ))
            .child(
                RadioList::new(
                    "contact-form-hear",
                    "How did you hear about us?",
                    self.hear_about_us.clone(),
                )
                .on_change(set(|s, v| s.hear_about_us = v))
                .item(RadioListItem::new("social", "Social media"))
                .item(RadioListItem::new("word-of-mouth", "Word of mouth"))
                .item(RadioListItem::new("search", "Search engine"))
                .item(RadioListItem::new("event", "Event or conference"))
                .item(RadioListItem::new("other", "Other")),
            )
            .child(
                TextArea::new(
                    "contact-form-message",
                    "Anything else?",
                    self.message.clone(),
                )
                .placeholder("Tell us whatever else is on your mind...")
                .on_change(set(|s, v| s.message = v)),
            )
            .child({
                let this = this.clone();
                CheckboxInput::new(
                    "contact-form-decider",
                    "I'm a budget decision-maker",
                    self.decider,
                )
                .on_change(move |v, _, cx| {
                    this.update(cx, |s, cx| {
                        s.decider = v;
                        cx.notify();
                    })
                })
            });
        div().id("contact-form-main").role(Role::Main).w_full().child(
            Center::new().axis(CenterAxis::Horizontal).child(
                Stack::vertical().h_align(StackAlign::Center).w_full().child(
                    Section::new()
                        .width(relative(1.))
                        .max_width(px(800.))
                        .padding(SpacingStep::S6)
                        .padding_block(SpacingStep::S10)
                        .variant(SectionVariant::Section)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S2)
                                        .h_align(StackAlign::Center)
                                        .child(
                                            Text::new("Let's work together")
                                                .element(TextElement::H1)
                                                .text_type(TextType::Display1)
                                                .weight(TextWeight::Bold),
                                        )
                                        .child(
                                            Text::new(
                                                "Tell us a bit about what you're working on \u{2014} we'd love to help.",
                                            )
                                            .text_type(TextType::Body)
                                            .color(TextColor::Secondary),
                                        ),
                                )
                                .child(Stack::vertical().gap(SpacingStep::S5).child(why_us))
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S5)
                                        .child(
                                            two()
                                                .child(field("contact-form-name", "Full Name", "Full Name", &self.full_name, |s, v| s.full_name = v))
                                                .child(field("contact-form-email", "Email", "you@company.com", &self.email, |s, v| s.email = v)),
                                        )
                                        .child(
                                            two()
                                                .child(field("contact-form-company", "Company", "Company", &self.company, |s, v| s.company = v))
                                                .child(field("contact-form-phone", "Phone", "Phone number", &self.phone, |s, v| s.phone = v)),
                                        ),
                                )
                                .child(Divider::new())
                                .child(project)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S3)
                                        .child(
                                            Button::new("contact-form-submit", "Submit")
                                                .variant(ButtonVariant::Primary)
                                                .size(ElementSize::Lg)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.submitted = true;
                                                    cx.notify();
                                                })),
                                        )
                                        .child(
                                            Stack::horizontal()
                                                .gap(SpacingStep::S1)
                                                .h_align(StackAlign::Center)
                                                .child(
                                                    Text::new("By submitting you agree to our ")
                                                        .text_type(TextType::Supporting)
                                                        .color(TextColor::Secondary)
                                                        .child(
                                                            Link::new("contact-form-privacy", "Privacy Policy")
                                                                .href("#")
                                                                .text_type(TextType::Supporting),
                                                        )
                                                        .child("."),
                                                ),
                                        ),
                                ),
                        ),
                ),
            ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-contact-form", cx, |_, _| ContactForm::default())
        .into_any_element()
}
