//! Upstream template `form-wizard-vertical` ("Vertical Wizard"): an audiobook publishing flow in
//! five steps (author profile, book details with a cover upload, distribution, payouts
//! and agreements, and a review), with the steps in a vertical Stepper rail beside the
//! form and a guidance panel whose tips follow the focused field. As the viewport
//! narrows the guidance drops first, then the rail turns into a horizontal stepper in
//! the header. Validation shows per step once a step was attempted, and the rail marks
//! steps with problems.

use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, Context, ElementId, FocusHandle, IntoElement, ParentElement, Render, Role,
    SharedString, StyleRefinement, Styled, Window, canvas, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{
    CheckboxInput, CheckboxList, CheckboxListItem, LabelPosition, LabelSpacing, RadioList,
    RadioListItem, Switch,
};
use rustryx::components::containers::Card;
use rustryx::components::date_input::DateInput;
use rustryx::components::feedback::{Banner, BannerStatus, ProgressBar, ProgressVariant};
use rustryx::components::field::{
    Field, FieldStatus, FieldStatusVariant, FormDirection, FormLayout, InputStatus, Optionality,
    StatusType,
};
use rustryx::components::icon::IconSize;
use rustryx::components::input::{
    FileInput, FileInputMode, NumberInput, PickedFile, TextArea, TextInput,
};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    AspectFit, AspectRatio, Center, CenterAxis, Divider, Layout, LayoutContent, LayoutFooter,
    LayoutHeader, LayoutHeight, LayoutPanel, Orientation, SpacingStep, Stack, StackAlign,
    StackItem, StackItemSize, StackWrap,
};
use rustryx::components::list::{List, ListItem, ListStyle};
use rustryx::components::metadata::{MetadataColumns, MetadataList, MetadataListItem};
use rustryx::components::multi_selector::{MultiSelector, TriggerDisplay};
use rustryx::components::segmented::{SegmentLayout, SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::Selector;
use rustryx::components::status::{StatusDot, StatusDotVariant};
use rustryx::components::stepper::{Step, StepIndicator, StepStatus, Stepper};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::i18n::date::PlainDate;
use rustryx::prelude::ElementSize;
use rustryx::theme::authoring::js::{js_number_to_string, js_trim};

use super::icons::{icon, outline};
use super::kit::{selector_options, to_fixed, toast};
use super::{TemplateImage, viewport_width};

/// Upstream `STEPS`: label, description and the step's help.
const STEPS: [(&str, &str, [&str; 3]); 5] = [
    (
        "Author profile",
        "Create the profile readers see on your books.",
        [
            "Shared across every book you publish.",
            "Edits here reach titles already on sale.",
            "Readers see this before they see the book.",
        ],
    ),
    (
        "Book details",
        "Add the metadata that helps readers discover the book.",
        [
            "Everything here feeds search and the store page.",
            "The cover and title are judged first.",
            "All of it stays editable after publishing.",
        ],
    ),
    (
        "Distribution",
        "Choose where, when, and at what price the book goes on sale.",
        [
            "Territory and price take effect at release.",
            "Moving a date earlier needs a fresh review.",
            "Pre-orders open once the book clears review.",
        ],
    ),
    (
        "Payouts and agreements",
        "Link a payout account and accept the publishing terms.",
        [
            "Royalties accrue from the release date.",
            "They pay out only once an account is linked.",
            "Linking late delays the money, never loses it.",
        ],
    ),
    (
        "Finalize and submit",
        "Confirm the audio is ready and send the book for review.",
        [
            "Nothing is final until you submit.",
            "Metadata stays editable during review.",
            "Replacing the audio restarts the queue.",
        ],
    ),
];

/// Upstream `FIELD_HELP`: the help for the field that holds focus.
const FIELD_HELP: [(&str, [&str; 2]); 14] = [
    (
        "authorName",
        [
            "Shown on the book page and in search results.",
            "Use the name readers already know you by.",
        ],
    ),
    (
        "penName",
        [
            "Replaces your display name everywhere readers look.",
            "Your legal name stays on the payout account.",
        ],
    ),
    (
        "bio",
        [
            "The first sentence shows in search before readers expand it.",
            "Lead with what you write, not where you studied.",
        ],
    ),
    (
        "title",
        [
            "Matched against reader searches exactly as typed.",
            "Leave series and volume out — they have their own fields.",
        ],
    ),
    (
        "subtitle",
        [
            "Optional, and set in smaller type beneath the title.",
            "Good for a hook, poor for a second title.",
        ],
    ),
    (
        "edition",
        [
            "Only needed if an earlier edition is already in the store.",
            "Editions are listed together rather than competing.",
        ],
    ),
    (
        "language",
        [
            "The language of the audio, not of this form.",
            "Decides which regional stores list the book.",
        ],
    ),
    (
        "series",
        [
            "Books sharing a name are grouped and recommended in order.",
            "The name has to match earlier books exactly.",
        ],
    ),
    (
        "blurb",
        [
            "Readers see the first two lines before a \"more\" link.",
            "The hook has to land early.",
        ],
    ),
    (
        "seriesNumber",
        [
            "Sets the reading order within the series.",
            "Readers of an earlier book are offered the next number.",
        ],
    ),
    (
        "releaseDate",
        [
            "Review takes up to five business days, so leave room.",
            "Pre-orders open as soon as the book clears review.",
        ],
    ),
    (
        "price",
        [
            "Set before local tax and store adjustments.",
            "Some territories will show a slightly different number.",
        ],
    ),
    (
        "stripe",
        [
            "Payouts run monthly, about 60 days after the month of sale.",
            "You can link the account after submitting.",
        ],
    ),
    (
        "confirm",
        [
            "Confirming locks the audio for review.",
            "Metadata stays editable; new audio restarts the queue.",
        ],
    ),
];

/// Upstream `LANGUAGES`.
const LANGUAGES: [(&str, &str); 6] = [
    ("en", "English"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese"),
    ("ja", "Japanese"),
];

/// Upstream `CATEGORIES`.
const CATEGORIES: [(&str, &str); 8] = [
    ("mystery", "Mystery & Thriller"),
    ("literary", "Literary Fiction"),
    ("scifi", "Science Fiction"),
    ("romance", "Romance"),
    ("history", "History"),
    ("biography", "Biography & Memoir"),
    ("business", "Business"),
    ("selfhelp", "Self-help"),
];

/// Upstream `TERRITORIES`.
const TERRITORIES: [(&str, &str); 6] = [
    ("us", "United States"),
    ("ca", "Canada"),
    ("uk", "United Kingdom"),
    ("eu", "European Union"),
    ("au", "Australia & New Zealand"),
    ("jp", "Japan"),
];

/// Upstream `CURRENCIES`.
const CURRENCIES: [(&str, &str); 3] = [
    ("usd", "USD — US Dollar"),
    ("eur", "EUR — Euro"),
    ("gbp", "GBP — British Pound"),
];

/// Upstream `AGREEMENTS`: value, label and description.
const AGREEMENTS: [(&str, &str, &str); 3] = [
    (
        "distribution",
        "Distribution Agreement",
        "Grants non-exclusive rights to distribute in the territories you selected.",
    ),
    (
        "content",
        "Content Policy",
        "Confirms the recording is yours to publish and meets the content guidelines.",
    ),
    (
        "tax",
        "Tax certification (W-9 / W-8BEN)",
        "Required before the first payout can be released.",
    ),
];

/// Upstream `CHAPTERS`: title and duration.
const CHAPTERS: [(&str, &str); 6] = [
    ("Prologue — The Last Train", "11:04"),
    ("1. What Margot Knew", "38:22"),
    ("2. The Second Letter", "41:15"),
    ("3. Aldergate", "35:48"),
    ("4. A Very Ordinary Tuesday", "44:03"),
    ("Epilogue", "09:37"),
];

/// Upstream `COVER_SRC` (under `/template-assets/`).
const COVER_SRC: &str = "illustrative-vertical-1.png";
/// Upstream `TOTAL_RUNTIME`.
const TOTAL_RUNTIME: &str = "3 h 20 m";
/// Upstream `MIN_DESCRIPTION`.
const MIN_DESCRIPTION: usize = 120;
/// Upstream `MAX_CATEGORIES`.
const MAX_CATEGORIES: usize = 3;
/// Upstream `COVER_WIDTH`: the thumbnail sets the cover row's height.
const COVER_WIDTH: f32 = 140.;
/// Upstream `COVER_HEIGHT`, the 2:3 portrait.
const COVER_HEIGHT: f32 = COVER_WIDTH * 1.5;
/// Upstream `CONTROL_ROW`: one row of small buttons.
const CONTROL_ROW: f32 = 28.;
/// Upstream `COLUMN_GAP`: the cover column's gap.
const COLUMN_GAP: f32 = 12.;
/// Upstream `MEASURE`: the form's and the footer buttons' shared width.
const MEASURE: f32 = 640.;
/// Upstream `PANEL_WIDTH`: the rail's and the guidance panel's width.
const PANEL_WIDTH: f32 = 300.;
/// Upstream `LAYOUT_INSET`: the Layout's padding 4.
const LAYOUT_INSET: f32 = 16.;

/// Upstream `usd`.
fn usd(n: f64) -> String {
    format!("${}", to_fixed(n, 2))
}

/// A string's length as JavaScript counts it (UTF-16 code units), after `trim()`.
fn js_len(s: &str) -> usize {
    js_trim(s).encode_utf16().count()
}

/// One step's problems, in the order its fields appear: (field key, message).
type Errors = Vec<(&'static str, String)>;

/// The wizard's state.
pub struct VerticalWizard {
    step: usize,
    attempted: BTreeSet<usize>,
    author_name: SharedString,
    pen_name: SharedString,
    bio: SharedString,
    author_site: SharedString,
    title: SharedString,
    subtitle: SharedString,
    edition: SharedString,
    series: SharedString,
    series_number: Option<f64>,
    has_cover: bool,
    cover_file: Vec<PickedFile>,
    blurb: SharedString,
    language: SharedString,
    categories: Vec<SharedString>,
    scope: SharedString,
    territories: Vec<SharedString>,
    release_date: Option<PlainDate>,
    price: Option<f64>,
    sales_model: SharedString,
    is_explicit: bool,
    allows_lending: bool,
    is_stripe_linked: bool,
    currency: SharedString,
    accepted: Vec<SharedString>,
    is_confirmed: bool,
    /// Upstream `helpKey`: the field the side panel explains, and the focus it had
    /// when it took focus; the panel falls back to the step's summary once focus moves
    /// anywhere else.
    help: Option<(&'static str, Option<FocusHandle>)>,
}

/// Upstream `fieldRefs`: the fields a blocked Continue can send focus to (the
/// selectors, cover, Stripe button and checkboxes take no focus request). Whether it did.
fn focus_field(key: &str, window: &mut Window, cx: &mut App) -> bool {
    match key {
        "authorName" => TextInput::focus("form-wizard-vertical-author-name", window, cx),
        "penName" => TextInput::focus("form-wizard-vertical-pen-name", window, cx),
        "bio" => TextArea::focus("form-wizard-vertical-bio", window, cx),
        "title" => TextInput::focus("form-wizard-vertical-title", window, cx),
        "subtitle" => TextInput::focus("form-wizard-vertical-subtitle", window, cx),
        "edition" => TextInput::focus("form-wizard-vertical-edition", window, cx),
        "series" => TextInput::focus("form-wizard-vertical-series", window, cx),
        "blurb" => TextArea::focus("form-wizard-vertical-blurb", window, cx),
        "seriesNumber" => NumberInput::focus("form-wizard-vertical-series-number", window, cx),
        "price" => NumberInput::focus("form-wizard-vertical-price", window, cx),
        _ => return false,
    }
    true
}

impl VerticalWizard {
    fn new() -> Self {
        VerticalWizard {
            step: 1,
            attempted: BTreeSet::from([0]),
            author_name: "Imogen Hale".into(),
            pen_name: SharedString::default(),
            bio: "Imogen Hale writes quiet thrillers about people who notice too much. She lives in Bristol with a badly behaved lurcher.".into(),
            author_site: "imogenhale.co.uk".into(),
            title: "Words She Never Said".into(),
            subtitle: SharedString::default(),
            edition: SharedString::default(),
            series: "The Aldergate Files".into(),
            series_number: Some(2.),
            has_cover: true,
            cover_file: Vec::new(),
            blurb: "When a retired stenographer starts receiving transcripts of conversations she never had, the only person who believes her is the detective who put her husband away.".into(),
            language: "en".into(),
            categories: vec!["mystery".into(), "literary".into()],
            scope: "worldwide".into(),
            territories: vec!["us".into(), "uk".into(), "eu".into()],
            release_date: PlainDate::from_iso("2026-10-06"),
            price: Some(18.99),
            sales_model: "both".into(),
            is_explicit: false,
            allows_lending: true,
            is_stripe_linked: false,
            currency: "usd".into(),
            accepted: Vec::new(),
            is_confirmed: false,
            help: None,
        }
    }

    /// Upstream `errorsByStep`: every step's problems, from the field values.
    fn errors_by_step(&self) -> [Errors; 5] {
        let mut profile = Errors::new();
        if js_trim(&self.author_name).is_empty() {
            profile.push(("authorName", "Enter the name readers should see.".into()));
        }
        if js_len(&self.bio) < 40 {
            profile.push((
                "bio",
                "Write at least a sentence or two \u{2014} 40 characters minimum.".into(),
            ));
        }
        let mut details = Errors::new();
        if js_trim(&self.title).is_empty() {
            details.push((
                "title",
                "Enter the title as it should appear in the store.".into(),
            ));
        }
        if !self.has_cover && self.cover_file.is_empty() {
            details.push((
                "cover",
                "A book cannot go on sale without cover art.".into(),
            ));
        }
        let blurb = js_len(&self.blurb);
        if blurb < MIN_DESCRIPTION {
            details.push((
                "blurb",
                format!(
                    "Descriptions need at least {MIN_DESCRIPTION} characters. {} to go.",
                    MIN_DESCRIPTION - blurb
                ),
            ));
        }
        if self.categories.is_empty() {
            details.push(("categories", "Pick at least one category.".into()));
        } else if self.categories.len() > MAX_CATEGORIES {
            details.push((
                "categories",
                format!("Pick at most {MAX_CATEGORIES} categories."),
            ));
        }
        if !js_trim(&self.series).is_empty() && self.series_number.unwrap_or(0.) < 1. {
            details.push((
                "seriesNumber",
                "Books in a series are numbered from 1.".into(),
            ));
        }
        let mut distribution = Errors::new();
        if self.scope == "selected" && self.territories.is_empty() {
            distribution.push(("territories", "Choose at least one territory.".into()));
        }
        if self.release_date.is_none() {
            distribution.push(("releaseDate", "Pick a release date.".into()));
        }
        let price = self.price.unwrap_or(0.);
        if !(0.99..=99.).contains(&price) {
            distribution.push((
                "price",
                "List price must be between $0.99 and $99.00.".into(),
            ));
        }
        let mut payouts = Errors::new();
        if !self.is_stripe_linked {
            payouts.push(("stripe", "Link a Stripe account to receive payouts.".into()));
        }
        let missing: Vec<&str> = AGREEMENTS
            .iter()
            .filter(|(value, _, _)| !self.accepted.iter().any(|a| a == value))
            .map(|(_, label, _)| *label)
            .collect();
        if !missing.is_empty() {
            payouts.push((
                "agreements",
                format!("Accept the {} to continue.", missing.join(", ")),
            ));
        }
        let mut finalize = Errors::new();
        if !self.is_confirmed {
            finalize.push((
                "confirm",
                "Confirm the audio is final before submitting.".into(),
            ));
        }
        [profile, details, distribution, payouts, finalize]
    }

    /// Upstream `shownErrors`: a step's problems once it was attempted.
    fn shown(&self, errors: &[Errors; 5], index: usize) -> Errors {
        if self.attempted.contains(&index) {
            errors[index].clone()
        } else {
            Errors::new()
        }
    }

    /// Upstream `goNext`: a blocked Continue sends focus to the step's first field in
    /// error that takes focus, which shows it and makes its message its description.
    fn go_next(&mut self, window: &mut Window, cx: &mut App) {
        self.attempted.insert(self.step);
        let errors = self.errors_by_step();
        if errors[self.step]
            .iter()
            .any(|(key, _)| focus_field(key, window, cx))
        {
            return;
        }
        if !errors[self.step].is_empty() {
            return;
        }
        if self.step == STEPS.len() - 1 {
            // An earlier step can still have problems after a jump through the stepper.
            if let Some(first) = errors.iter().position(|e| !e.is_empty()) {
                self.attempted.insert(first);
                self.step = first;
                return;
            }
            // Demo only: replace this toast with the call that performs the action.
            toast(
                "Demo: your audiobook would be submitted for review here",
                "submit-review",
                window,
                cx,
            );
            return;
        }
        self.step += 1;
    }

    /// Upstream `goTo`.
    fn go_to(&mut self, index: usize) {
        if index > self.step {
            self.attempted.insert(self.step);
        }
        self.step = index;
    }

    /// Upstream `stepNodes`.
    fn steps(&self, errors: &[Errors; 5], descriptions: bool) -> Vec<Step> {
        STEPS
            .iter()
            .enumerate()
            .map(|(i, (label, description, _))| {
                let has_error = !self.shown(errors, i).is_empty();
                let mut step = Step::new(*label);
                if descriptions {
                    step = step.description(*description);
                }
                if has_error {
                    // `status` only tints, so the icon keeps the problem from being marked
                    // by color alone.
                    step.status(StepStatus::Error)
                        .indicator(StepIndicator::Custom(
                            icon(outline::WARNING).size(IconSize::Sm).into_any_element(),
                        ))
                } else {
                    step.indicator(StepIndicator::Number)
                }
            })
            .collect()
    }

    fn stepper(&self, errors: &[Errors; 5], vertical: bool, cx: &mut Context<Self>) -> Stepper {
        let this = cx.entity();
        Stepper::new(
            if vertical {
                "form-wizard-vertical-rail"
            } else {
                "form-wizard-vertical-header-stepper"
            },
            self.step,
        )
        .orientation(if vertical {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        })
        .on_step_click(move |index, _, cx| {
            this.update(cx, |s, cx| {
                s.go_to(index);
                cx.notify();
            })
        })
        .label("Publishing progress")
        .steps(self.steps(errors, vertical))
    }

    /// The help panel's tips: the focused field's, else the step's.
    fn tips(&self) -> Vec<&'static str> {
        self.help
            .as_ref()
            .and_then(|(key, _)| FIELD_HELP.iter().find(|(k, _)| k == key))
            .map_or_else(|| STEPS[self.step].2.to_vec(), |(_, tips)| tips.to_vec())
    }
}

/// An error status for a field, when its key has one.
fn status_of(errors: &Errors, key: &str) -> Option<InputStatus> {
    errors
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, message)| InputStatus::error(message.clone()))
}

impl Render for VerticalWizard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        // Three tiers: the guidance goes first, then the rail turns into the header's
        // stepper.
        let width = viewport_width(cx);
        let has_guidance = width >= 1320.;
        let has_rail = width >= 1000.;
        let is_narrow = !has_rail;
        let errors = self.errors_by_step();
        let current = self.shown(&errors, self.step);
        let is_last = self.step == STEPS.len() - 1;
        let direction = if is_narrow {
            FormDirection::Vertical
        } else {
            FormDirection::Horizontal
        };

        let text = |f: fn(&mut VerticalWizard, SharedString)| {
            let this = this.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        // Upstream `onFormFocus`: a field with help of its own puts it in the panel.
        let focus = |key: &'static str| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let focused = window.focused(cx);
                this.update(cx, |s, cx| {
                    s.help = Some((key, focused));
                    cx.notify();
                })
            }
        };
        // Upstream `onFormBlur` and a focus landing on a field with no help: once focus
        // leaves the field that set the help, the panel shows the step's summary again.
        let help_probe = {
            let this = this.clone();
            let held = self.help.as_ref().map(|(_, focus)| focus.clone());
            canvas(
                move |_, window, cx| {
                    if let Some(held) = &held
                        && window.focused(cx) != *held
                    {
                        this.update(cx, |s, _| s.help = None);
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        };

        let intro = Stack::vertical()
            .gap(SpacingStep::S1)
            .child(Heading::new(HeadingLevel::H1, STEPS[self.step].0))
            .child(
                Text::new(STEPS[self.step].1)
                    .text_type(TextType::Body)
                    .color(TextColor::Secondary),
            )
            .child(
                Text::new("Fields marked required must be filled before you can continue.")
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            );

        let body: AnyElement = match self.step {
            0 => FormLayout::new("form-wizard-vertical-profile")
                .optionality(Optionality::Optional)
                .child({
                    let mut el = TextInput::new(
                        "form-wizard-vertical-author-name",
                        "Display name",
                        self.author_name.clone(),
                    )
                    .required(true)
                    .on_change(text(|s, v| s.author_name = v))
                    .on_focus(focus("authorName"))
                    .description("The name shown on the book page and in search results.");
                    if let Some(st) = status_of(&current, "authorName") {
                        el = el.status(st);
                    }
                    el
                })
                .child(
                    TextInput::new(
                        "form-wizard-vertical-pen-name",
                        "Pen name",
                        self.pen_name.clone(),
                    )
                    .on_change(text(|s, v| s.pen_name = v))
                    .on_focus(focus("penName"))
                    .placeholder("Used instead of your display name on this book"),
                )
                .child({
                    let mut el =
                        TextArea::new("form-wizard-vertical-bio", "Author bio", self.bio.clone())
                            .required(true)
                            .rows(4)
                            .max_length(600)
                            .on_change(text(|s, v| s.bio = v))
                            .on_focus(focus("bio"))
                            .description(
                                "Shown on your author page. Two or three sentences is plenty.",
                            );
                    if let Some(st) = status_of(&current, "bio") {
                        el = el.status(st);
                    }
                    el
                })
                .child(
                    TextInput::new(
                        "form-wizard-vertical-site",
                        "Website",
                        self.author_site.clone(),
                    )
                    .on_change(text(|s, v| s.author_site = v))
                    .placeholder("example.com"),
                )
                .into_any_element(),
            1 => self.book_details(&current, direction, cx),
            2 => self.distribution(&current, direction, cx),
            3 => {
                let stripe = self.is_stripe_linked;
                FormLayout::new("form-wizard-vertical-payouts")
                    .optionality(Optionality::Optional)
                    // The one Card in the flow: a linked account is an object with its
                    // own action, not a field on this form.
                    .child(
                        Card::new().padding(SpacingStep::S4).child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .wrap(StackWrap::Wrap)
                                .child(
                                    StackItem::new().size(StackItemSize::Fill).child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S1)
                                            .child(
                                                Stack::horizontal()
                                                    .gap(SpacingStep::S2)
                                                    .v_align(StackAlign::Center)
                                                    .child(
                                                        Text::new("Stripe account")
                                                            .text_type(TextType::Label),
                                                    )
                                                    .child(StatusDot::new(
                                                        "form-wizard-vertical-stripe-status",
                                                        if stripe {
                                                            StatusDotVariant::Success
                                                        } else {
                                                            StatusDotVariant::Warning
                                                        },
                                                        if stripe { "Linked" } else { "Not linked" },
                                                    )),
                                            )
                                            .child(
                                                Text::new(if stripe {
                                                    "Payouts go to Imogen Hale \u{b7} **** 4417, on the 15th of each month."
                                                } else {
                                                    "Royalties are held until an account is linked. Linking takes about two minutes."
                                                })
                                                .text_type(TextType::Supporting)
                                                .color(TextColor::Secondary),
                                            ),
                                    ),
                                )
                                .child({
                                    let this = this.clone();
                                    Button::new(
                                        "form-wizard-vertical-stripe",
                                        if stripe { "Manage" } else { "Connect Stripe" },
                                    )
                                    .variant(if stripe {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Primary
                                    })
                                    .on_click(move |_, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.is_stripe_linked = !s.is_stripe_linked;
                                            cx.notify();
                                        })
                                    })
                                }),
                        ),
                    )
                    .children(current.iter().find(|(k, _)| *k == "stripe").map(|(_, m)| {
                        FieldStatus::new(
                            "form-wizard-vertical-stripe-error",
                            StatusType::Error,
                            m.clone(),
                        )
                        .variant(FieldStatusVariant::Detached)
                    }))
                    .child({
                        let set = text(|s, v| s.currency = v);
                        Selector::new(
                            "form-wizard-vertical-currency",
                            "Payout currency",
                            selector_options(&CURRENCIES),
                        )
                        .value(Some(self.currency.clone()))
                        .on_change(move |v, window, cx| {
                            if let Some(v) = v {
                                set(v, window, cx)
                            }
                        })
                        .description("Conversion happens at the rate on the payout date.")
                    })
                    .child(Divider::new())
                    .child({
                        let this = this.clone();
                        let mut list = CheckboxList::new("form-wizard-vertical-agreements", "Agreements")
                            .description("All three are required before a book can be submitted.")
                            .value(self.accepted.clone())
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.accepted = v;
                                    cx.notify();
                                })
                            })
                            .items(AGREEMENTS.iter().map(|(value, label, description)| {
                                CheckboxListItem::new(*label)
                                    .value(*value)
                                    .description(*description)
                            }));
                        if let Some(st) = status_of(&current, "agreements") {
                            list = list.status(st);
                        }
                        list
                    })
                    .into_any_element()
            }
            _ => self.review(&current, cx),
        };

        let header = LayoutHeader::new().has_divider(true).child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::horizontal()
                        .wrap(StackWrap::Wrap)
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        // The flow, not the book: the title is a field on step 2.
                        .child(
                            StackItem::new()
                                .size(StackItemSize::Fill)
                                .child(Text::new("Publish audiobook").text_type(TextType::Label)),
                        )
                        .child(
                            Button::new("form-wizard-vertical-cancel", "Cancel")
                                .variant(ButtonVariant::Ghost)
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast(
                                        "Demo: leaving the audiobook flow would return you to the app here",
                                        "cancel-audiobook",
                                        window,
                                        cx,
                                    )
                                }),
                        )
                        .child(
                            Button::new("form-wizard-vertical-save", "Save & exit")
                                .variant(ButtonVariant::Secondary)
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that saves the draft.
                                    toast("Demo: the draft would be saved here", "save-exit", window, cx)
                                }),
                        ),
                )
                .when(!has_rail, |el| el.child(self.stepper(&errors, false, cx))),
        );
        let tips = self.tips();
        let help_panel = Stack::vertical()
            .gap(SpacingStep::S3)
            // Sized down to a label, but level 2 in the outline: the panel sits beside
            // the step, not under it.
            .child(
                Heading::new(HeadingLevel::H5, "Helpful tips")
                    .accessibility_level(HeadingLevel::H2),
            )
            .child(
                List::new("form-wizard-vertical-tips")
                    .list_style(ListStyle::Disc)
                    .density(ItemDensity::Compact)
                    .children(tips.into_iter().map(|tip| {
                        ListItem::new_element(
                            ElementId::Name(format!("form-wizard-vertical-tip-{tip}").into()),
                            Text::new(tip)
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary),
                        )
                    })),
            );
        let footer = LayoutFooter::new().has_divider(true).child(
            Center::new()
                .axis(CenterAxis::Horizontal)
                // With the rail up and the guidance down, the content column sits right of
                // centre, and the footer leans the same way to stay under it.
                .when(has_rail && !has_guidance, |el| {
                    el.ml(px(PANEL_WIDTH - LAYOUT_INSET))
                })
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .w_full()
                        .max_w(px(MEASURE))
                        .child({
                            let this = this.clone();
                            Button::new("form-wizard-vertical-back", "Back")
                                .variant(ButtonVariant::Secondary)
                                .disabled(self.step == 0)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.step = s.step.saturating_sub(1);
                                        cx.notify();
                                    })
                                })
                        })
                        .child(StackItem::new().size(StackItemSize::Fill))
                        .child({
                            let this = this.clone();
                            Button::new(
                                "form-wizard-vertical-next",
                                if is_last {
                                    "Submit for review"
                                } else {
                                    "Continue"
                                },
                            )
                            .variant(ButtonVariant::Primary)
                            .on_click(move |_, window, cx| {
                                this.update(cx, |s, cx| {
                                    s.go_next(window, cx);
                                    cx.notify();
                                })
                            })
                        }),
                ),
        );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .padding(SpacingStep::S4)
            .header(header)
            .content(
                LayoutContent::new("form-wizard-vertical-content")
                    .role(Role::Main)
                    .child(
                        Center::new().axis(CenterAxis::Horizontal).child(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .w_full()
                                .max_w(px(MEASURE))
                                .relative()
                                .child(help_probe)
                                .child(intro)
                                .child(body),
                        ),
                    ),
            )
            .footer(footer);
        if has_rail {
            layout = layout.start(
                LayoutPanel::new("form-wizard-vertical-rail-panel")
                    .width(px(PANEL_WIDTH))
                    .child(self.stepper(&errors, true, cx)),
            );
        }
        if has_guidance {
            layout = layout.end(
                LayoutPanel::new("form-wizard-vertical-guidance")
                    .width(px(PANEL_WIDTH))
                    .role(Role::Complementary)
                    .label("Field guidance")
                    .child(help_panel),
            );
        }
        layout
    }
}

impl VerticalWizard {
    /// Step 2, the book's details.
    fn book_details(
        &self,
        current: &Errors,
        direction: FormDirection,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity();
        let text = |f: fn(&mut VerticalWizard, SharedString)| {
            let this = this.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        let focus = |key: &'static str| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let focused = window.focused(cx);
                this.update(cx, |s, cx| {
                    s.help = Some((key, focused));
                    cx.notify();
                })
            }
        };
        let has_cover = self.has_cover;
        let title = js_trim(&self.title);
        // The dropzone fills what the buttons beneath it leave, so the column ends level
        // with the cover.
        let mut dropzone_fill = StyleRefinement::default();
        dropzone_fill.size.height = Some(px(COVER_HEIGHT - CONTROL_ROW - COLUMN_GAP).into());
        let mut cover_input = FileInput::new(
            "form-wizard-vertical-cover-file",
            "Cover image",
            self.cover_file.clone(),
        )
        .label_hidden(true)
        .mode(FileInputMode::Dropzone)
        .accept("image/png,image/jpeg")
        .max_size(5 * 1024 * 1024)
        .placeholder(if has_cover {
            "Drop a new cover, or click to browse"
        } else {
            "Drop a cover here, or click to browse"
        })
        .on_change({
            let this = this.clone();
            move |files, _, cx| {
                this.update(cx, |s, cx| {
                    if !files.is_empty() {
                        s.has_cover = true;
                    }
                    s.cover_file = files;
                    cx.notify();
                })
            }
        });
        if has_cover {
            cover_input = cover_input.control_style(dropzone_fill);
        }
        let mut cover = Field::new("form-wizard-vertical-cover", "Cover image")
            .required(true)
            .description("1200 \u{d7} 1800 px or larger, JPG or PNG, under 5 MB.")
            .status_placement(rustryx::components::field::StatusPlacement::Detached)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S4)
                    .v_align(StackAlign::Start)
                    .wrap(StackWrap::Wrap)
                    .when(has_cover, |el| {
                        el.child(
                            Card::new()
                                .w(px(COVER_WIDTH))
                                .padding(SpacingStep::S0)
                                .child(AspectRatio::new(2. / 3.).fit(AspectFit::Cover).child(
                                    TemplateImage::new(
                                        COVER_SRC,
                                        format!(
                                            "Current cover art for {}",
                                            if title.is_empty() { "this book" } else { title }
                                        ),
                                    ),
                                )),
                        )
                    })
                    .child(
                        StackItem::new()
                            .size(StackItemSize::Fill)
                            .flex_basis(px(0.))
                            .min_w(gpui::min_content())
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S3)
                                    .child(cover_input)
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .wrap(StackWrap::Wrap)
                                            .child(
                                                Button::new(
                                                    "form-wizard-vertical-crop",
                                                    "Crop image",
                                                )
                                                .variant(ButtonVariant::Secondary)
                                                .size(ElementSize::Sm)
                                                .disabled(!has_cover)
                                                .on_click(|_, window, cx| {
                                                    // Demo only: replace this toast with the call that opens the crop tool.
                                                    toast(
                                                        "Demo: the cover crop would open here",
                                                        "crop-cover",
                                                        window,
                                                        cx,
                                                    )
                                                }),
                                            )
                                            .child(
                                                Button::new(
                                                    "form-wizard-vertical-preview",
                                                    "Preview on device",
                                                )
                                                .variant(ButtonVariant::Ghost)
                                                .size(ElementSize::Sm)
                                                .disabled(!has_cover)
                                                .on_click(|_, window, cx| {
                                                    // Demo only: replace this toast with the call that opens the device preview.
                                                    toast(
                                                        "Demo: the device preview would open here",
                                                        "preview-device",
                                                        window,
                                                        cx,
                                                    )
                                                }),
                                            )
                                            .when(has_cover, |el| {
                                                let this = this.clone();
                                                el.child(
                                                    Button::new(
                                                        "form-wizard-vertical-remove-cover",
                                                        "Remove cover",
                                                    )
                                                    .variant(ButtonVariant::Ghost)
                                                    .size(ElementSize::Sm)
                                                    .on_click(move |_, _, cx| {
                                                        this.update(cx, |s, cx| {
                                                            s.has_cover = false;
                                                            s.cover_file.clear();
                                                            cx.notify();
                                                        })
                                                    }),
                                                )
                                            }),
                                    ),
                            ),
                    ),
            );
        if let Some(st) = status_of(current, "cover") {
            cover = cover.status(st);
        }
        let series_named = !js_trim(&self.series).is_empty();
        FormLayout::new("form-wizard-vertical-details")
            .optionality(Optionality::Optional)
            .child({
                let mut el = TextInput::new("form-wizard-vertical-title", "Book title", self.title.clone())
                    .required(true)
                    .on_change(text(|s, v| s.title = v))
.on_focus(focus("title"))
                    .description("Enter the title exactly as it should appear in the store.");
                if let Some(st) = status_of(current, "title") {
                    el = el.status(st);
                }
                el
            })
            .child(cover)
            .child(
                TextInput::new("form-wizard-vertical-subtitle", "Subtitle", self.subtitle.clone())
                    .on_change(text(|s, v| s.subtitle = v))
.on_focus(focus("subtitle"))
                    .description("A short line that complements the title."),
            )
            .child(
                FormLayout::new("form-wizard-vertical-edition-row")
                    .direction(direction)
                    .optionality(Optionality::Optional)
                    .child(
                        TextInput::new("form-wizard-vertical-edition", "Edition", self.edition.clone())
                            .on_change(text(|s, v| s.edition = v))
.on_focus(focus("edition"))
                            .placeholder("Second edition"),
                    )
                    .child({
                        let set = text(|s, v| s.language = v);
                        Selector::new("form-wizard-vertical-language", "Language", selector_options(&LANGUAGES))
                            .value(Some(self.language.clone()))
                            .on_focus(focus("language"))
                            .on_change(move |v, window, cx| {
                                if let Some(v) = v {
                                    set(v, window, cx)
                                }
                            })
                    }),
            )
            .child(
                FormLayout::new("form-wizard-vertical-series-row")
                    .direction(direction)
                    .optionality(Optionality::Optional)
                    .child(
                        TextInput::new("form-wizard-vertical-series", "Series", self.series.clone())
                            .on_change(text(|s, v| s.series = v))
.on_focus(focus("series"))
                            .description("We create the series if it does not exist yet."),
                    )
                    .child({
                        let this = this.clone();
                        let mut el = NumberInput::new(
                            "form-wizard-vertical-series-number",
                            "Number in series",
                            self.series_number,
                        )
                        .min(1.)
                        .max(99.)
                        .integer_only(true)
                        .disabled(!series_named)
                        .description("Where this book falls in the reading order.")
                        .disabled_message("Name a series first.")
                        .on_focus(focus("seriesNumber"))
                        .on_change(move |v, _, cx| {
                            this.update(cx, |s, cx| {
                                s.series_number = v;
                                cx.notify();
                            })
                        });
                        if let Some(st) = status_of(current, "seriesNumber") {
                            el = el.status(st);
                        }
                        el
                    }),
            )
            .child({
                let mut el = TextArea::new("form-wizard-vertical-blurb", "Description", self.blurb.clone())
                    .required(true)
                    .rows(5)
                    .max_length(2000)
                    .on_change(text(|s, v| s.blurb = v))
                    .on_focus(focus("blurb"))
                    .description("The blurb readers see. Lead with the hook, not the genre.");
                if let Some(st) = status_of(current, "blurb") {
                    el = el.status(st);
                }
                el
            })
            .child({
                let this = this.clone();
                let mut el = MultiSelector::new(
                    "form-wizard-vertical-categories",
                    "Categories",
                    selector_options(&CATEGORIES),
                    self.categories.clone(),
                )
                .required(true)
                .search(true)
                .trigger_display(TriggerDisplay::Badges)
                .description(format!(
                    "Choose up to {MAX_CATEGORIES}. The first one decides which charts the book appears in."
                ))
                .on_change(move |v, _, _, cx| {
                    this.update(cx, |s, cx| {
                        s.categories = v;
                        cx.notify();
                    })
                });
                if let Some(st) = status_of(current, "categories") {
                    el = el.status(st);
                }
                el
            })
            .into_any_element()
    }

    /// Step 3, distribution.
    fn distribution(
        &self,
        current: &Errors,
        direction: FormDirection,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity();
        let text = |f: fn(&mut VerticalWizard, SharedString)| {
            let this = this.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        let flag = |f: fn(&mut VerticalWizard, bool)| {
            let this = this.clone();
            move |v: bool, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        let focus = |key: &'static str| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let focused = window.focused(cx);
                this.update(cx, |s, cx| {
                    s.help = Some((key, focused));
                    cx.notify();
                })
            }
        };
        FormLayout::new("form-wizard-vertical-distribution")
            .optionality(Optionality::Optional)
            .child(
                RadioList::new("form-wizard-vertical-scope", "Where the book is sold", self.scope.clone())
                    .on_change(text(|s, v| s.scope = v))
                    .item(RadioListItem::new("worldwide", "Worldwide").description("Available everywhere the store operates."))
                    .item(RadioListItem::new("selected", "Selected territories").description("Useful when print or audio rights are already licensed elsewhere."))
                    .item(RadioListItem::new("exclusive", "Exclusive to this store").description("Higher revenue share, but the book cannot be sold elsewhere for 12 months.")),
            )
            .when(self.scope == "selected", |el| {
                let this = this.clone();
                let mut select = MultiSelector::new(
                    "form-wizard-vertical-territories",
                    "Territories",
                    selector_options(&TERRITORIES),
                    self.territories.clone(),
                )
                .select_all(true)
                .trigger_display(TriggerDisplay::Badges)
                .on_change(move |v, _, _, cx| {
                    this.update(cx, |s, cx| {
                        s.territories = v;
                        cx.notify();
                    })
                });
                if let Some(st) = status_of(current, "territories") {
                    select = select.status(st);
                }
                el.child(select)
            })
            .child(
                FormLayout::new("form-wizard-vertical-sale-row")
                    .direction(direction)
                    .optionality(Optionality::Optional)
                    .child({
                        let this = this.clone();
                        let mut el = DateInput::new("form-wizard-vertical-release", "Release date", self.release_date)
                            .required(true)
                            .min(PlainDate::from_iso("2026-09-01").unwrap_or_else(PlainDate::today))
                            .description("Review takes up to 5 business days.")
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.release_date = v;
                                    cx.notify();
                                })
                            });
                        if let Some(st) = status_of(current, "releaseDate") {
                            el = el.status(st);
                        }
                        el
                    })
                    .child({
                        let this = this.clone();
                        let mut el = NumberInput::new("form-wizard-vertical-price", "List price", self.price)
                            .min(0.99)
                            .max(99.)
                            .step(1.)
                            .format_value(usd)
                            .description("Before local tax and store adjustments.")
                            .on_focus(focus("price"))
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.price = v;
                                    cx.notify();
                                })
                            });
                        if let Some(st) = status_of(current, "price") {
                            el = el.status(st);
                        }
                        el
                    }),
            )
            // SegmentedControl's own label is for assistive tech only; the Field gives it
            // a visible one.
            .child(
                Field::new("form-wizard-vertical-sales-model-field", "Sales model")
                    .description(match self.sales_model.as_ref() {
                        "purchase" => "Readers buy the book outright at your list price.",
                        "subscription" => "Included in the subscription catalog; you earn per minute listened.",
                        _ => "Available to buy and included in the subscription catalog.",
                    })
                    .child(
                        SegmentedControl::new("form-wizard-vertical-sales-model", "Sales model", self.sales_model.clone())
                            .layout(SegmentLayout::Fill)
                            .on_change(text(|s, v| s.sales_model = v))
                            .item(SegmentedControlItem::new("purchase", "Purchase"))
                            .item(SegmentedControlItem::new("subscription", "Subscription"))
                            .item(SegmentedControlItem::new("both", "Both")),
                    ),
            )
            .child(Divider::new())
            .child(
                Switch::new("form-wizard-vertical-explicit", "Contains explicit content", self.is_explicit)
                    .description("Adds an advisory label and excludes the book from all-ages recommendations.")
                    .label_position(LabelPosition::Start)
                    .label_spacing(LabelSpacing::Spread)
                    .on_change(flag(|s, v| s.is_explicit = v)),
            )
            .child(
                Switch::new("form-wizard-vertical-lending", "Allow library lending", self.allows_lending)
                    .description("Libraries can license the audiobook for time-limited loans.")
                    .label_position(LabelPosition::Start)
                    .label_spacing(LabelSpacing::Spread)
                    .on_change(flag(|s, v| s.allows_lending = v)),
            )
            .into_any_element()
    }

    /// Step 5, the review.
    fn review(&self, current: &Errors, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let or_dash = |s: &str| {
            if s.is_empty() {
                "\u{2014}".to_string()
            } else {
                s.to_string()
            }
        };
        let series = js_trim(&self.series);
        let series_number = js_number_to_string(self.series_number.unwrap_or(0.));
        let price = self.price.unwrap_or(0.);
        let currency = CURRENCIES
            .iter()
            .find(|(v, _)| self.currency == *v)
            .map(|(_, label)| {
                label
                    .split(" \u{2014} ")
                    .next()
                    .unwrap_or("")
                    .to_lowercase()
            })
            .unwrap_or_default();
        let categories = if self.categories.is_empty() {
            "\u{2014}".to_string()
        } else {
            CATEGORIES
                .iter()
                .filter(|(v, _)| self.categories.iter().any(|c| c == v))
                .map(|(_, l)| *l)
                .collect::<Vec<_>>()
                .join(", ")
        };
        let item = |label: &'static str, glyph: &'static str, value: String| {
            MetadataListItem::new(label, Text::new(value)).icon(icon(glyph).size(IconSize::Sm))
        };
        let pen = js_trim(&self.pen_name);
        let author = if pen.is_empty() {
            js_trim(&self.author_name)
        } else {
            pen
        };
        Stack::vertical()
            .gap(SpacingStep::S5)
            .child(
                Banner::new("form-wizard-vertical-review-note", BannerStatus::Info, "Review takes up to 5 business days")
                    .icon(icon(outline::REVIEW).size(IconSize::Sm))
                    .description("You can keep editing metadata while the book is in review. Replacing the audio restarts it."),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .h_align(StackAlign::Between)
                            .child(Text::new("Audio processing").text_type(TextType::Label))
                            .child(
                                Text::new(format!("{} chapters \u{b7} {TOTAL_RUNTIME}", CHAPTERS.len()))
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    )
                    .child(
                        ProgressBar::new("form-wizard-vertical-audio", "Audio processing")
                            .label_hidden(true)
                            .value(100.)
                            .variant(ProgressVariant::Success)
                            .value_label(true),
                    )
                    .child(Divider::new())
                    .child(Stack::vertical().gap(SpacingStep::S2).children(CHAPTERS.iter().map(|(title, duration)| {
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .h_align(StackAlign::Between)
                            .child(Text::new(*title).text_type(TextType::Body))
                            .child(Text::new(*duration).text_type(TextType::Supporting).color(TextColor::Secondary))
                    }))),
            )
            .child(Divider::new())
            .child(
                MetadataList::new("form-wizard-vertical-summary")
                    .columns(MetadataColumns::Multi)
                    .child(item("Title", outline::BOOK, or_dash(js_trim(&self.title))))
                    .child(item("Author", outline::USER, or_dash(author)))
                    .child(item(
                        "Series",
                        outline::COLLECTION,
                        if series.is_empty() {
                            "Standalone".to_string()
                        } else {
                            format!("{series}, book {series_number}")
                        },
                    ))
                    .child(item(
                        "Language",
                        outline::LANGUAGE,
                        LANGUAGES
                            .iter()
                            .find(|(v, _)| self.language == *v)
                            .map_or_else(|| self.language.to_string(), |(_, l)| l.to_string()),
                    ))
                    .child(item("Categories", outline::TAG, categories))
                    .child(item(
                        "Availability",
                        outline::GLOBE,
                        match self.scope.as_ref() {
                            "worldwide" => "Worldwide".to_string(),
                            "exclusive" => "Exclusive, 12 months".to_string(),
                            _ => format!("{} territories", self.territories.len()),
                        },
                    ))
                    .child(item(
                        "Release date",
                        outline::CALENDAR,
                        self.release_date.map_or_else(|| "\u{2014}".to_string(), |d| d.to_iso()),
                    ))
                    .child(item("List price", outline::CURRENCY, format!("{} {currency}", usd(price))))
                    .child(item(
                        "Advisory",
                        outline::WARNING,
                        if self.is_explicit { "Explicit content" } else { "None" }.to_string(),
                    ))
                    .child(item(
                        "Library lending",
                        outline::BANK,
                        if self.allows_lending { "Allowed" } else { "Not allowed" }.to_string(),
                    )),
            )
            .child(Divider::new())
            .child({
                let mut el = CheckboxInput::new(
                    "form-wizard-vertical-confirm",
                    "This is the final audio. I understand replacing it restarts review.",
                    self.is_confirmed,
                )
                .on_change(move |v, _, cx| {
                    this.update(cx, |s, cx| {
                        s.is_confirmed = v;
                        cx.notify();
                    })
                });
                if let Some(st) = status_of(current, "confirm") {
                    el = el.status(st);
                }
                el
            })
            .into_any_element()
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-form-wizard-vertical", cx, |_, _| {
            VerticalWizard::new()
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules under Node, from upstream's own defaults: only the payout step and the
    /// final confirmation start with problems.
    #[test]
    fn validation_matches_upstream() {
        let mut w = VerticalWizard::new();
        let errors = w.errors_by_step();
        assert!(errors[0].is_empty() && errors[1].is_empty() && errors[2].is_empty());
        assert_eq!(errors[3][0].1, "Link a Stripe account to receive payouts.");
        assert_eq!(
            errors[3][1].1,
            "Accept the Distribution Agreement, Content Policy, Tax certification (W-9 / W-8BEN) to continue."
        );
        assert_eq!(errors[4][0].0, "confirm");
        w.blurb = "Too short.".into();
        assert_eq!(
            w.errors_by_step()[1][0].1,
            "Descriptions need at least 120 characters. 110 to go."
        );
        assert_eq!(usd(18.99), "$18.99");
        assert_eq!(usd(0.995), "$0.99");
    }
}
