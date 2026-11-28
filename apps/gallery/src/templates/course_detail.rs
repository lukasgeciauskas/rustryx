//! Upstream template `course-detail` ("Course Detail"): a course page: the title, rating,
//! poster and facts, then about, a collapsible syllabus, the instructor, reviews with
//! per-aspect scores, and common questions, beside an enroll rail (price, enroll and
//! preview buttons, a self-paced pace slider with its finish date, or a cohort choice).

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, px,
};
use rustryx::components::button::{Button, ButtonVariant, SelectionMode};
use rustryx::components::choice::{RadioList, RadioListItem};
use rustryx::components::collapsible::{Collapsible, CollapsibleGroup};
use rustryx::components::containers::{Card, Section};
use rustryx::components::feedback::ProgressBar;
use rustryx::components::icon::IconSize;
use rustryx::components::layout::{
    AspectRatio, Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeight,
    SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::link::Link;
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::slider::{Slider, SliderMark, SliderValue};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::i18n::{LogicalStyled, use_direction};
use rustryx::prelude::ElementSize;

use super::TemplateImage;
use super::icons::{icon, outline, solid24};

const TITLE: &str = "Applied AI: Build with Language Models";
const LEVEL: &str = "Intermediate";
const LANGUAGE: &str = "English";
const RATING: f64 = 4.8;
const RATING_COUNT: u32 = 1284;
const LEARNER_COUNT: &str = "12,840";
const LESSON_COUNT: u32 = 13;
const RUNTIME: &str = "4h 07m";
const PRICE: f64 = 89.;
const COMPARE_AT: f64 = 129.;
const ABOUT: &str = "Most courses show you what a model can do. This one makes you build the three features every product team is asked for \u{2014} retrieval that answers the right question, output you can hand to other code, and an evaluation harness that catches regressions before your users do. Every module ends in something that runs; the reviewed project is a working extraction pipeline you can adapt.";
const SKILLS: [&str; 5] = [
    "Retrieval-augmented generation",
    "Structured output",
    "Evaluation harnesses",
    "Prompt design",
    "Vector search",
];

/// A module: id, title, meta and its lessons (title and duration).
type Module = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

/// Upstream `MODULES`.
const MODULES: [Module; 4] = [
    (
        "foundations",
        "Foundations and tooling",
        "3 lessons \u{b7} 48 min",
        &[
            ("What a language model can and cannot promise", "12 min"),
            ("The working setup: SDK, keys, and a scratchpad", "18 min"),
            ("Tokens, temperature, and the cost dial", "18 min"),
        ],
    ),
    (
        "retrieval",
        "Retrieval that answers the question",
        "4 lessons \u{b7} 76 min",
        &[
            ("Chunking strategies that survive real documents", "21 min"),
            ("Vector search from first principles", "19 min"),
            ("Rerankers and the relevance ceiling", "18 min"),
            ("When the model should say it found nothing", "18 min"),
        ],
    ),
    (
        "output",
        "Structured output you can hand to code",
        "3 lessons \u{b7} 64 min",
        &[
            ("Schemas as contracts, not suggestions", "22 min"),
            ("Validation, repair, and retry loops", "21 min"),
            ("Streaming partial results into a UI", "21 min"),
        ],
    ),
    (
        "evaluation",
        "The evaluation harness",
        "3 lessons \u{b7} 59 min",
        &[
            ("Golden sets and where they come from", "20 min"),
            ("Scoring retrieval and generation apart", "19 min"),
            ("Regression gates in continuous integration", "20 min"),
        ],
    ),
];

/// Upstream `INCLUDES`.
const INCLUDES: [&str; 4] = [
    "Lifetime access to 13 lessons and all future revisions",
    "The reviewed project: a working extraction pipeline",
    "A graded certificate of completion",
    "Offline downloads for every lesson",
];

const INSTRUCTOR_NAME: &str = "Gabriela Fern\u{e1}ndez";
const INSTRUCTOR_ROLE: &str = "Applied AI engineer, formerly search infrastructure";
const INSTRUCTOR_PORTRAIT: &str = "DATA-Gabriela-Fernandez.png";
const INSTRUCTOR_LEARNERS: &str = "12,840";
const INSTRUCTOR_COURSES: &str = "4";
const INSTRUCTOR_RATING: &str = "4.9";
const INSTRUCTOR_BIO: &str = "Gabriela spent nine years building retrieval systems at scale before language models landed on her desk. She has shipped the exact pipeline this course teaches \u{2014} twice, in production, with the scars to prove which parts matter.";

/// Upstream `ASPECTS`: label and score.
const ASPECTS: [(&str, f64); 6] = [
    ("Content depth", 4.9),
    ("Practical exercises", 4.8),
    ("Instructor clarity", 4.9),
    ("Pacing", 4.6),
    ("Materials and project", 4.7),
    ("Community support", 4.5),
];

/// A review: name, avatar, date, rating, body and helpful votes.
type Review = (
    &'static str,
    &'static str,
    &'static str,
    f64,
    &'static str,
    u32,
);

/// Upstream `REVIEWS`.
const REVIEWS: [Review; 4] = [
    (
        "Drew Young",
        "DATA-Drew-Young.png",
        "Reviewed 2 weeks ago",
        5.,
        "The evaluation module alone is worth the price. I walked in with a half-working RAG demo and walked out with a harness that caught two regressions in our first sprint after launch.",
        41,
    ),
    (
        "Jihoo Song",
        "DATA-Jihoo-Song.png",
        "Reviewed a month ago",
        5.,
        "Gabriela explains rerankers better than the papers do. The chunking lesson changed how our team splits documentation, and the project review was concrete, not rubber-stamp.",
        28,
    ),
    (
        "Ana Thomas",
        "DATA-Ana-Thomas.png",
        "Reviewed 2 months ago",
        4.,
        "Dense but fair. I wanted more on fine-tuning and got none \u{2014} the course is honest about scoping to what ships. The structured-output lessons replaced three fragile regex pipelines of mine.",
        19,
    ),
    (
        "Pablo Morales",
        "DATA-Pablo-Morales.png",
        "Reviewed 3 months ago",
        5.,
        "I have taken four applied-AI courses this year and finished one. This is the one. Every module ends in something that runs, exactly as promised, and the finish-date picker kept me honest about pacing.",
        33,
    ),
];

/// Upstream `FAQS`: question and answer.
const FAQS: [(&str, &str); 4] = [
    (
        "Do I need production access to a language model?",
        "No. Every exercise runs on a free-tier API key, and the project review accepts either the free tier or a local model. The course states where results differ between them.",
    ),
    (
        "How long do I have access?",
        "Access is lifetime, including every future revision of the lessons. When the tooling shifts \u{2014} and it will \u{2014} the affected lessons are re-recorded rather than patched with errata.",
    ),
    (
        "What if the course is not right for me?",
        "Every purchase carries a 30-day money-back guarantee, no questions and no forms beyond one click. Certificates already issued are yours to keep.",
    ),
    (
        "Is there a certificate?",
        "Yes \u{2014} a graded certificate issued when the reviewed project passes. It lists the pipeline you built, not just attendance.",
    ),
];

/// Upstream `COHORTS`: id, date and detail.
const COHORTS: [(&str, &str, &str); 2] = [
    (
        "march",
        "Cohort of March 10",
        "Live reviews \u{b7} 14 seats left",
    ),
    (
        "april",
        "Cohort of April 7",
        "Live reviews \u{b7} 6 seats left",
    ),
];

const TOTAL_HOURS: f64 = 42.;
const PACE_MIN: f64 = 2.;
const PACE_MAX: f64 = 12.;

/// Upstream `fmt`: `$${n.toFixed(0)}`.
fn fmt(n: f64) -> String {
    format!("${n:.0}")
}

/// `Number.prototype.toLocaleString('en-US')` for a whole number: thousands separators.
fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Upstream `finishFrom`: the weeks at a pace, and the finish date counted from the fixed
/// cohort start, 2026-03-02, as `toLocaleDateString('en-US', {month: 'short', day:
/// 'numeric'})` writes it.
fn finish_from(pace: f64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let weeks = (TOTAL_HOURS / pace).ceil().max(1.) as u32;
    let (mut month, mut day) = (2usize, 2 + weeks * 7);
    while day > DAYS[month % 12] {
        day -= DAYS[month % 12];
        month += 1;
    }
    format!(
        "{weeks} {} \u{b7} finish around {} {day}",
        if weeks == 1 { "week" } else { "weeks" },
        MONTHS[month % 12]
    )
}

/// Upstream `StarRating`.
fn star_rating(rating: f64, count: Option<u32>) -> Stack {
    let filled = rating.round().clamp(0., 5.) as usize;
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .children((0..filled).map(|_| icon(solid24::STAR).size(IconSize::Sm)))
        .children((filled..5).map(|_| icon(outline::STAR).size(IconSize::Sm)))
        .child(match count {
            None => VisuallyHidden::new()
                .child(format!("Rated {rating} out of 5"))
                .into_any_element(),
            Some(count) => Text::new(format!("{rating} ({})", grouped(count)))
                .text_type(TextType::Body)
                .color(TextColor::Secondary)
                .into_any_element(),
        })
}

/// Upstream `SectionHeader`.
fn section_header(title: &'static str, action: Option<AnyElement>) -> Stack {
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .h_align(StackAlign::Between)
        .wrap(StackWrap::Wrap)
        .child(Heading::new(HeadingLevel::H2, title))
        .children(action)
}

fn fact(glyph: &'static str, text: impl Into<SharedString>) -> Stack {
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .child(icon(glyph).size(IconSize::Sm))
        .child(
            Text::new(text)
                .text_type(TextType::Body)
                .color(TextColor::Secondary),
        )
}

fn demo(
    body: impl Into<SharedString>,
    id: impl Into<SharedString>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    let (body, id) = (body.into(), id.into());
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        show_toast(
            ToastOptions::new(body.clone()).unique_id(id.clone()),
            window,
            cx,
        );
    }
}

/// Upstream `CourseHead`.
fn course_head(radius: gpui::AbsoluteLength) -> Stack {
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S2)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(Badge::new("Bestseller").variant(BadgeVariant::Warning))
                        .child(Badge::new(LEVEL)),
                )
                .child(Heading::new(HeadingLevel::H1, TITLE).max_lines(3))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(star_rating(RATING, Some(RATING_COUNT)))
                        .child(
                            Text::new(format!("\u{b7} {LEARNER_COUNT} learners"))
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary),
                        ),
                ),
        )
        .child(
            AspectRatio::new(16. / 9.).child(
                TemplateImage::new(
                    "light-working-horizontal-1.png",
                    "Course preview: a laptop showing the extraction pipeline built in the project",
                )
                .rounded(radius),
            ),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S5)
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .child(fact(outline::CLOCK, RUNTIME))
                .child(fact(outline::BOOK, format!("{LESSON_COUNT} lessons")))
                .child(fact(outline::GLOBE, LANGUAGE))
                .child(fact(outline::BOLT, "Self-paced or cohort")),
        )
}

/// Upstream `AboutSection`.
fn about_section() -> Section {
    Section::new().padding(SpacingStep::S6).child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header("About this course", None))
            .child(Text::new(ABOUT).text_type(TextType::Body))
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(Text::new("Skills you practice").text_type(TextType::Label))
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .wrap(StackWrap::Wrap)
                            .children(SKILLS.iter().map(|s| Badge::new(*s))),
                    ),
            ),
    )
}

/// Upstream `SyllabusSection`.
fn syllabus_section() -> Section {
    let group = MODULES.iter().fold(
        CollapsibleGroup::new("course-detail-syllabus", SelectionMode::Multiple)
            .default_value([MODULES[0].0]),
        |group, (id, title, meta, lessons)| {
            group.item(
                Collapsible::new(
                    ElementId::Name(format!("course-detail-module-{id}").into()),
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(
                            Text::new(*title)
                                .text_type(TextType::Large)
                                .weight(TextWeight::Bold),
                        )
                        .child(
                            Text::new(*meta)
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                )
                .value(*id)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .children(lessons.iter().map(|(lesson, duration)| {
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .h_align(StackAlign::Between)
                                .child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S2)
                                        .v_align(StackAlign::Center)
                                        .child(icon(outline::PLAY).size(IconSize::Sm))
                                        .child(Text::new(*lesson).text_type(TextType::Body)),
                                )
                                .child(
                                    Text::new(*duration)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                )
                        })),
                ),
            )
        },
    );
    Section::new().padding(SpacingStep::S6).child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header(
                "Syllabus",
                Some(
                    Text::new(format!(
                        "{} modules \u{b7} {LESSON_COUNT} lessons",
                        MODULES.len()
                    ))
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary)
                    .into_any_element(),
                ),
            ))
            .child(group),
    )
}

/// Upstream `InstructorSection`.
fn instructor_section() -> Section {
    Section::new().padding(SpacingStep::S6).child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header("Your instructor", None))
            .child(
                Card::new().padding(SpacingStep::S5).child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S4)
                                .v_align(StackAlign::Start)
                                .child(
                                    Avatar::new("course-detail-instructor")
                                        .name(INSTRUCTOR_NAME)
                                        .src(format!("template-assets/{INSTRUCTOR_PORTRAIT}"))
                                        .size(AvatarSize::Xl),
                                )
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S1)
                                        .child(
                                            Text::new(INSTRUCTOR_NAME)
                                                .text_type(TextType::Large)
                                                .weight(TextWeight::Bold),
                                        )
                                        .child(
                                            Text::new(INSTRUCTOR_ROLE)
                                                .text_type(TextType::Body)
                                                .color(TextColor::Secondary),
                                        ),
                                ),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S5)
                                .v_align(StackAlign::Center)
                                .child(fact(
                                    outline::USERS,
                                    format!("{INSTRUCTOR_LEARNERS} learners"),
                                ))
                                .child(fact(outline::BOOK, format!("{INSTRUCTOR_COURSES} courses")))
                                .child(fact(
                                    outline::STAR,
                                    format!("{INSTRUCTOR_RATING} instructor rating"),
                                )),
                        )
                        .child(Text::new(INSTRUCTOR_BIO).text_type(TextType::Body))
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .child(
                                    Button::new("course-detail-profile", "View full profile")
                                        .on_click(demo(
                                            "Demo: the instructor profile would open here",
                                            "profile",
                                        )),
                                )
                                .child(
                                    Button::new("course-detail-follow", "Follow")
                                        .variant(ButtonVariant::Ghost)
                                        .on_click(demo(
                                            "Demo: you would follow the instructor here",
                                            "follow",
                                        )),
                                ),
                        ),
                ),
            ),
    )
}

/// Upstream `ReviewCard`.
fn review_card(i: usize, (name, avatar, date, rating, body, helpful): &Review) -> Card {
    Card::new().padding(SpacingStep::S4).child(
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Avatar::new(("course-detail-reviewer", i))
                            .name(*name)
                            .src(format!("template-assets/{avatar}"))
                            .size(AvatarSize::Sm),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(
                                Text::new(*name)
                                    .text_type(TextType::Body)
                                    .weight(TextWeight::Bold),
                            )
                            .child(
                                Text::new(*date)
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    ),
            )
            .child(star_rating(*rating, None))
            .child(Text::new(*body).text_type(TextType::Body))
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Button::new(("course-detail-helpful", i), format!("Helpful ({helpful})"))
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .icon(icon(outline::CHECK).size(IconSize::Xsm))
                            .on_click(demo(
                                "Demo: your vote would be counted here",
                                format!("helpful-{name}"),
                            )),
                    ),
            ),
    )
}

/// Upstream `ReviewsSection`.
fn reviews_section() -> Section {
    Section::new().padding(SpacingStep::S6).child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header(
                "Reviews",
                Some(
                    Link::new("course-detail-how-reviews", "How reviews work")
                        .href("#")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary)
                        .into_any_element(),
                ),
            ))
            .child(
                Card::new().padding(SpacingStep::S5).child(
                    Stack::vertical().gap(SpacingStep::S4).child(
                        Stack::horizontal()
                            .gap(SpacingStep::S5)
                            .v_align(StackAlign::Center)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S1)
                                    .child(
                                        Text::new(RATING.to_string()).text_type(TextType::Display3),
                                    )
                                    .child(star_rating(RATING, None))
                                    .child(
                                        Text::new(format!("{} reviews", grouped(RATING_COUNT)))
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary),
                                    ),
                            )
                            .child(StackItem::new().size(StackItemSize::Fill).child(
                                Stack::vertical().gap(SpacingStep::S3).children(
                                    ASPECTS.iter().enumerate().map(|(i, (label, score))| {
                                        Stack::vertical()
                                            .id(("course-detail-aspect", i))
                                            .gap(SpacingStep::S1)
                                            .child(
                                                Stack::horizontal()
                                                    .gap(SpacingStep::S2)
                                                    .v_align(StackAlign::Center)
                                                    .h_align(StackAlign::Between)
                                                    .child(
                                                        Text::new(*label)
                                                            .text_type(TextType::Body)
                                                            .color(TextColor::Secondary),
                                                    )
                                                    .child(
                                                        Text::new(format!("{score:.1}"))
                                                            .text_type(TextType::Body)
                                                            .color(TextColor::Secondary),
                                                    ),
                                            )
                                            .child(
                                                ProgressBar::new(
                                                    ("course-detail-aspect-bar", i),
                                                    *label,
                                                )
                                                .label_hidden(true)
                                                .value(score / 5. * 100.),
                                            )
                                    }),
                                ),
                            )),
                    ),
                ),
            )
            .child(
                Grid::new(GridColumns::Responsive {
                    min_width: px(280.),
                    max: Some(4),
                    repeat: GridRepeat::Fit,
                })
                .gap(SpacingStep::S4)
                .children(REVIEWS.iter().enumerate().map(|(i, r)| review_card(i, r))),
            ),
    )
}

/// Upstream `FaqSection`.
fn faq_section() -> Section {
    let group = FAQS.iter().enumerate().fold(
        CollapsibleGroup::new("course-detail-faq", SelectionMode::Multiple),
        |group, (i, (q, a))| {
            group.item(
                Collapsible::new(
                    ("course-detail-faq-item", i),
                    Text::new(*q)
                        .text_type(TextType::Large)
                        .weight(TextWeight::Bold),
                )
                .value(*q)
                .child(Text::new(*a).text_type(TextType::Body)),
            )
        },
    );
    Section::new().padding(SpacingStep::S6).child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header("Common questions", None))
            .child(group),
    )
}

/// Upstream `EnrollRail`'s state: the start mode, the weekly pace and the cohort.
pub struct CourseDetail {
    mode: SharedString,
    pace: f64,
    cohort: SharedString,
}

impl CourseDetail {
    /// Upstream `EnrollRail`.
    fn enroll_rail(&self, cx: &mut Context<Self>) -> Card {
        let dir = use_direction(cx);
        let this = cx.entity();
        let start =
            if self.mode == "self-paced" {
                let this = this.clone();
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(
                        Slider::new("course-detail-pace", "Weekly pace", self.pace)
                            .on_change(move |value, _, cx| {
                                if let SliderValue::Single(v) = value {
                                    this.update(cx, |s, cx| {
                                        s.pace = v;
                                        cx.notify();
                                    })
                                }
                            })
                            .min(PACE_MIN)
                            .max(PACE_MAX)
                            .marks([SliderMark::new(PACE_MIN), SliderMark::new(PACE_MAX)])
                            .format_value(|v| format!("{v} h/week").into()),
                    )
                    .child(
                        Text::new(format!(
                            "At {} h/week \u{2014} {}",
                            self.pace,
                            finish_from(self.pace)
                        ))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                    )
                    .into_any_element()
            } else {
                let this = this.clone();
                RadioList::new("course-detail-cohort", "Cohort start", self.cohort.clone())
                    .on_change(move |v, _, cx| {
                        this.update(cx, |s, cx| {
                            s.cohort = v;
                            cx.notify();
                        })
                    })
                    .items(COHORTS.iter().map(|(id, date, detail)| {
                        RadioListItem::new(*id, *date).description(*detail)
                    }))
                    .into_any_element()
            };
        Card::new().padding(SpacingStep::S5).child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(Text::new(fmt(PRICE)).text_type(TextType::Display3))
                                .child(
                                    Text::new(fmt(COMPARE_AT))
                                        .text_type(TextType::Body)
                                        .color(TextColor::Secondary)
                                        .strikethrough(true),
                                )
                                .child(Badge::new("Sale").variant(BadgeVariant::Error)),
                        )
                        .child(
                            Text::new("One-time purchase \u{b7} yours to keep")
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(
                            Button::new("course-detail-enroll", "Enroll now")
                                .variant(ButtonVariant::Primary)
                                .size(ElementSize::Lg)
                                .icon(
                                    icon(outline::ARROW_RIGHT)
                                        .size(IconSize::Sm)
                                        .mirror_in_rtl(dir),
                                )
                                .on_click(demo("Demo: enrollment would start here", "enroll")),
                        )
                        .child(
                            Button::new("course-detail-lesson-one", "Start lesson one free")
                                .size(ElementSize::Lg)
                                .icon(icon(outline::PLAY).size(IconSize::Sm))
                                .on_click(demo("Demo: lesson one would play here", "lesson-one")),
                        ),
                )
                .child(
                    Text::new("30-day money-back guarantee")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .child(Divider::new())
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S3)
                        .child(Text::new("Start").text_type(TextType::Label))
                        .child(
                            SegmentedControl::new(
                                "course-detail-mode",
                                "Start mode",
                                self.mode.clone(),
                            )
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.mode = v;
                                    cx.notify();
                                })
                            })
                            .item(SegmentedControlItem::new("self-paced", "Self-paced"))
                            .item(SegmentedControlItem::new("cohort", "Cohort")),
                        )
                        .child(start),
                )
                .child(Divider::new())
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(Text::new("This course includes").text_type(TextType::Label))
                        .children(INCLUDES.iter().map(|item| {
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Start)
                                .child(icon(outline::CHECK).size(IconSize::Sm))
                                .child(
                                    Text::new(*item)
                                        .text_type(TextType::Body)
                                        .color(TextColor::Secondary),
                                )
                        })),
                ),
        )
    }
}

impl Render for CourseDetail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let radius = rustryx::theme::current(window, cx)
            .tokens()
            .radius
            .container;
        // Upstream keeps the enroll rail in view with `position: sticky`, which GPUI lacks.
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1200.))
            .content(
                LayoutContent::new("course-detail-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S6)
                    .child(
                        Grid::new(GridColumns::Responsive {
                            min_width: px(320.),
                            max: Some(2),
                            repeat: GridRepeat::Fit,
                        })
                        .gap(SpacingStep::S6)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .child(course_head(radius))
                                .child(about_section())
                                .child(syllabus_section())
                                .child(instructor_section())
                                .child(reviews_section())
                                .child(faq_section()),
                        )
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .child(self.enroll_rail(cx)),
                        ),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-course-detail", cx, |_, _| CourseDetail {
            mode: "self-paced".into(),
            pace: 7.,
            cohort: COHORTS[0].0.into(),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_dates_match_upstream() {
        // Upstream's `finishFrom` under Node for every pace the slider allows.
        let golden = [
            (2., "21 weeks \u{b7} finish around Jul 27"),
            (3., "14 weeks \u{b7} finish around Jun 8"),
            (4., "11 weeks \u{b7} finish around May 18"),
            (5., "9 weeks \u{b7} finish around May 4"),
            (6., "7 weeks \u{b7} finish around Apr 20"),
            (7., "6 weeks \u{b7} finish around Apr 13"),
            (8., "6 weeks \u{b7} finish around Apr 13"),
            (9., "5 weeks \u{b7} finish around Apr 6"),
            (10., "5 weeks \u{b7} finish around Apr 6"),
            (11., "4 weeks \u{b7} finish around Mar 30"),
            (12., "4 weeks \u{b7} finish around Mar 30"),
        ];
        for (pace, text) in golden {
            assert_eq!(finish_from(pace), text, "pace {pace}");
        }
        assert_eq!(grouped(1284), "1,284");
        assert_eq!(grouped(12), "12");
    }
}
