//! Upstream template `form-wizard-dialog` ("Form Wizard Dialog"): a three-step wizard in an
//! inline Dialog that schedules a recurring report: report details, a schedule, and
//! delivery with a summary. Each step validates on Continue, the stepper marks steps with
//! errors, and closing or finishing resets the draft.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{
    CheckboxList, CheckboxListItem, LabelPosition, LabelSpacing, RadioList, RadioListItem, Switch,
};
use rustryx::components::date_input::DateInput;
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::{
    Field, FieldStatus, FieldStatusVariant, FormDirection, FormLayout, InputStatus, Optionality,
    StatusType,
};
use rustryx::components::input::{TextArea, TextInput};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Center, Divider, Layout, LayoutContent, LayoutFooter, LayoutHeader, LayoutHeight, Orientation,
    SpacingStep, Stack, StackAlign, StackItem, StackItemSize, VisuallyHidden,
};
use rustryx::components::metadata::{MetadataColumns, MetadataList, MetadataListItem};
use rustryx::components::multi_selector::{MultiSelector, TriggerDisplay};
use rustryx::components::overlay::{Dialog, DialogHeader, DialogPurpose, ToastOptions, show_toast};
use rustryx::components::segmented::{SegmentLayout, SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::stepper::{Step, StepStatus, Stepper};
use rustryx::components::text::{Text, TextElement};
use rustryx::components::time_input::TimeInput;
use rustryx::i18n::date::{PlainDate, PlainTime};

const STEPS: [&str; 3] = ["Report", "Schedule", "Delivery"];

/// A value and its label.
type Choice = (&'static str, &'static str);

const DATASETS: [Choice; 5] = [
    ("pipeline", "Sales pipeline"),
    ("revenue", "Revenue and bookings"),
    ("churn", "Churn and retention"),
    ("support", "Support tickets"),
    ("usage", "Product usage"),
];

/// Upstream `SECTIONS`: value, label and description.
const SECTIONS: [(&str, &str, &str); 4] = [
    (
        "summary",
        "Executive summary",
        "Headline numbers and week-over-week change.",
    ),
    (
        "charts",
        "Trend charts",
        "Twelve-week series for each headline metric.",
    ),
    (
        "breakdown",
        "Segment breakdown",
        "Split by region, plan, and account size.",
    ),
    (
        "anomalies",
        "Anomaly callouts",
        "Metrics more than two standard deviations off trend.",
    ),
];

const RECIPIENTS: [Choice; 5] = [
    ("exec", "exec-staff@northwind.dev"),
    ("sales", "Sales leadership (9 people)"),
    ("finance", "finance@northwind.dev"),
    ("amara", "Amara Diallo"),
    ("felix", "Felix Tran"),
];

const TIMEZONES: [Choice; 4] = [
    ("pt", "Pacific Time (PT)"),
    ("et", "Eastern Time (ET)"),
    ("gmt", "Greenwich Mean Time (GMT)"),
    ("cet", "Central European Time (CET)"),
];

const WEEKDAYS: [Choice; 5] = [
    ("mon", "Monday"),
    ("tue", "Tuesday"),
    ("wed", "Wednesday"),
    ("thu", "Thursday"),
    ("fri", "Friday"),
];

fn options(choices: &'static [Choice]) -> Vec<SelectorOptionData> {
    choices
        .iter()
        .map(|(value, label)| SelectorOptionData::new(*value).label(*label))
        .collect()
}

/// Upstream `blockedMessage`: the footer summarises rather than quoting a field's message.
fn blocked_message(count: usize) -> String {
    if count == 1 {
        "One problem above needs fixing first.".into()
    } else {
        format!("{count} problems above need fixing first.")
    }
}

/// The wizard's draft.
pub struct FormWizardDialog {
    step: usize,
    attempted: [bool; 3],
    name: SharedString,
    dataset: SharedString,
    sections: Vec<SharedString>,
    note: SharedString,
    cadence: SharedString,
    weekday: SharedString,
    time: Option<PlainTime>,
    timezone: SharedString,
    start_date: Option<PlainDate>,
    recipients: Vec<SharedString>,
    format: SharedString,
    skip_empty: bool,
}

impl Default for FormWizardDialog {
    /// Upstream `resetDraft`'s values.
    fn default() -> Self {
        FormWizardDialog {
            step: 0,
            attempted: [false; 3],
            name: SharedString::default(),
            dataset: "pipeline".into(),
            sections: vec!["summary".into(), "charts".into()],
            note: SharedString::default(),
            cadence: "weekly".into(),
            weekday: "mon".into(),
            time: PlainTime::new(8, 0, 0),
            timezone: "pt".into(),
            start_date: None,
            recipients: vec!["exec".into()],
            format: "pdf".into(),
            skip_empty: true,
        }
    }
}

/// One step's errors, by field.
type Errors = Vec<(&'static str, &'static str)>;

impl FormWizardDialog {
    /// Upstream `errorsByStep`.
    fn errors(&self, step: usize) -> Errors {
        let mut errors = Vec::new();
        match step {
            0 => {
                if self.name.trim().is_empty() {
                    errors.push(("name", "Give the report a name."));
                }
                if self.sections.is_empty() {
                    errors.push(("sections", "Include at least one section."));
                }
            }
            1 => {
                if self.time.is_none() {
                    errors.push(("time", "Pick a send time."));
                }
                if self.start_date.is_none() {
                    errors.push(("startDate", "Pick a start date."));
                }
            }
            _ => {
                if self.recipients.is_empty() {
                    errors.push(("recipients", "Add at least one recipient."));
                }
            }
        }
        errors
    }

    /// Upstream `shownErrors`.
    fn shown(&self, step: usize) -> Errors {
        if self.attempted.get(step).copied().unwrap_or(false) {
            self.errors(step)
        } else {
            Vec::new()
        }
    }

    /// Upstream `cadenceSummary`.
    fn cadence_summary(&self) -> String {
        let time = self
            .time
            .map_or("\u{2014}".to_string(), |t| t.to_iso(false));
        match self.cadence.as_ref() {
            "daily" => format!("Every weekday at {time}"),
            "weekly" => {
                let day = WEEKDAYS
                    .iter()
                    .find(|(v, _)| self.weekday == *v)
                    .map_or(self.weekday.to_string(), |(_, l)| l.to_string());
                format!("{day}s at {time}")
            }
            _ => format!("1st of the month at {time}"),
        }
    }

    /// Upstream `goNext`.
    fn go_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(seen) = self.attempted.get_mut(self.step) {
            *seen = true;
        }
        if !self.errors(self.step).is_empty() {
            cx.notify();
            return;
        }
        if self.step < STEPS.len() - 1 {
            self.step += 1;
            cx.notify();
            return;
        }
        // With no modal to close, the toast carries the news, and the draft resets so the
        // next run starts clean.
        show_toast(
            ToastOptions::new(format!(
                "{} is scheduled \u{b7} {}",
                self.name.trim(),
                self.cadence_summary()
            ))
            .unique_id("report-scheduled"),
            window,
            cx,
        );
        *self = FormWizardDialog::default();
        cx.notify();
    }
}

fn error_of(errors: &Errors, field: &str) -> Option<InputStatus> {
    errors
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, message)| InputStatus::error(*message))
}

impl Render for FormWizardDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let current = self.shown(self.step);
        let last = self.step == STEPS.len() - 1;
        let set_text = |f: fn(&mut FormWizardDialog, SharedString)| {
            let this = this.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        let set_choice = |f: fn(&mut FormWizardDialog, SharedString)| {
            let set = set_text(f);
            move |v: Option<SharedString>, window: &mut Window, cx: &mut App| {
                if let Some(v) = v {
                    set(v, window, cx)
                }
            }
        };
        // A false open-change request resets the draft (Escape or the close button).
        let on_open_change = {
            let this = this.clone();
            move |open: bool, _: &mut Window, cx: &mut App| {
                if !open {
                    this.update(cx, |s, cx| {
                        *s = FormWizardDialog::default();
                        cx.notify();
                    })
                }
            }
        };
        let body = match self.step {
            0 => FormLayout::new("form-wizard-dialog-report")
                .optionality(Optionality::Optional)
                .child({
                    let mut input = TextInput::new("form-wizard-dialog-name", "Report name", self.name.clone())
                        .required(true)
                        .on_change(set_text(|s, v| s.name = v))
                        .placeholder("Weekly pipeline review")
                        .description("Used as the email subject line.");
                    if let Some(status) = error_of(&current, "name") {
                        input = input.status(status);
                    }
                    input
                })
                .child(
                    Selector::new("form-wizard-dialog-dataset", "Dataset", options(&DATASETS))
                        .value(Some(self.dataset.clone()))
                        .on_change(set_choice(|s, v| s.dataset = v)),
                )
                .child({
                    let this = this.clone();
                    let mut list = CheckboxList::new("form-wizard-dialog-sections", "Sections to include")
                        .value(self.sections.clone())
                        .on_change(move |v, _, cx| {
                            this.update(cx, |s, cx| {
                                s.sections = v;
                                cx.notify();
                            })
                        })
                        .density(ItemDensity::Compact)
                        .items(SECTIONS.iter().map(|(value, label, description)| {
                            CheckboxListItem::new(*label).value(*value).description(*description)
                        }));
                    if let Some(status) = error_of(&current, "sections") {
                        list = list.status(status);
                    }
                    list
                })
                .into_any_element(),
            1 => FormLayout::new("form-wizard-dialog-schedule")
                .optionality(Optionality::Optional)
                .child(
                    Field::new("form-wizard-dialog-cadence-field", "How often").child(
                        SegmentedControl::new("form-wizard-dialog-cadence", "How often", self.cadence.clone())
                            .on_change(set_text(|s, v| s.cadence = v))
                            .layout(SegmentLayout::Fill)
                            .item(SegmentedControlItem::new("daily", "Weekdays"))
                            .item(SegmentedControlItem::new("weekly", "Weekly"))
                            .item(SegmentedControlItem::new("monthly", "Monthly")),
                    ),
                )
                .when(self.cadence == "weekly", |el| {
                    el.child(
                        Selector::new("form-wizard-dialog-weekday", "Day of the week", options(&WEEKDAYS))
                            .value(Some(self.weekday.clone()))
                            .on_change(set_choice(|s, v| s.weekday = v)),
                    )
                })
                // Always horizontal: a dialog sets its own width.
                .child(
                    FormLayout::new("form-wizard-dialog-when")
                        .direction(FormDirection::Horizontal)
                        .optionality(Optionality::Optional)
                        .child({
                            let this = this.clone();
                            let mut input = TimeInput::new("form-wizard-dialog-time", "Send at", self.time)
                                .required(true)
                                .on_change(move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.time = v;
                                        cx.notify();
                                    })
                                });
                            if let Some(status) = error_of(&current, "time") {
                                input = input.status(status);
                            }
                            input
                        })
                        .child(
                            Selector::new("form-wizard-dialog-timezone", "Time zone", options(&TIMEZONES))
                                .value(Some(self.timezone.clone()))
                                .on_change(set_choice(|s, v| s.timezone = v)),
                        ),
                )
                .child({
                    let this = this.clone();
                    let mut input = DateInput::new("form-wizard-dialog-start", "First run", self.start_date)
                        .required(true)
                        .on_change(move |v, _, cx| {
                            this.update(cx, |s, cx| {
                                s.start_date = v;
                                cx.notify();
                            })
                        });
                    if let Some(status) = error_of(&current, "startDate") {
                        input = input.status(status);
                    }
                    input
                })
                .child(
                    Banner::new("form-wizard-dialog-cadence-note", BannerStatus::Info, self.cadence_summary())
                        .description("Data is cut at the send time, so a report at 08:00 covers everything up to 08:00."),
                )
                .into_any_element(),
            _ => {
                let zone = TIMEZONES
                    .iter()
                    .find(|(v, _)| self.timezone == *v)
                    .and_then(|(_, label)| {
                        let open = label.find('(')?;
                        let close = label[open..].find(')')? + open;
                        Some(label[open + 1..close].to_string())
                    })
                    .unwrap_or_default();
                let sent_to = match self.recipients.len() {
                    0 => "\u{2014}".to_string(),
                    1 => "1 recipient".to_string(),
                    n => format!("{n} recipients"),
                };
                let report = if self.name.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    self.name.trim().to_string()
                };
                FormLayout::new("form-wizard-dialog-delivery")
                    .optionality(Optionality::Optional)
                    .child({
                        let this = this.clone();
                        let mut select = MultiSelector::new(
                            "form-wizard-dialog-recipients",
                            "Recipients",
                            options(&RECIPIENTS),
                            self.recipients.clone(),
                        )
                        .required(true)
                        .on_change(move |v, _, _, cx| {
                            this.update(cx, |s, cx| {
                                s.recipients = v;
                                cx.notify();
                            })
                        })
                        .search(true)
                        .trigger_display(TriggerDisplay::Badges)
                        .description("Groups resolve at send time, so new members are included automatically.");
                        if let Some(status) = error_of(&current, "recipients") {
                            select = select.status(status);
                        }
                        select
                    })
                    .child(
                        RadioList::new("form-wizard-dialog-format", "Attachment format", self.format.clone())
                            .on_change(set_text(|s, v| s.format = v))
                            .size(rustryx::components::indicator::ChoiceSize::Sm)
                            .item(RadioListItem::new("pdf", "PDF").description("Best for reading. Charts render as images."))
                            .item(RadioListItem::new("csv", "CSV").description("Raw rows, no charts or summary."))
                            .item(RadioListItem::new("both", "Both").description("PDF in the body, CSV attached.")),
                    )
                    .child({
                        let this = this.clone();
                        Switch::new("form-wizard-dialog-skip", "Skip the send when there is no new data", self.skip_empty)
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.skip_empty = v;
                                    cx.notify();
                                })
                            })
                            .label_position(LabelPosition::Start)
                            .label_spacing(LabelSpacing::Spread)
                    })
                    .child(
                        TextArea::new("form-wizard-dialog-note", "Note in the email", self.note.clone())
                            .rows(2)
                            .max_length(200)
                            .on_change(set_text(|s, v| s.note = v))
                            .placeholder("Numbers are provisional until finance closes the month."),
                    )
                    .child(Divider::new())
                    .child(
                        MetadataList::new("form-wizard-dialog-summary")
                            .columns(MetadataColumns::Single)
                            .child(MetadataListItem::new("Report", Text::new(report)))
                            .child(MetadataListItem::new(
                                "Runs",
                                Text::new(format!("{} {zone}", self.cadence_summary())),
                            ))
                            .child(MetadataListItem::new("Sent to", Text::new(sent_to))),
                    )
                    .into_any_element()
            }
        };
        let stepper = Stepper::new("form-wizard-dialog-stepper", self.step)
            .orientation(Orientation::Horizontal)
            .density(ItemDensity::Compact)
            .label("Report setup progress")
            .steps(STEPS.iter().enumerate().map(|(i, label)| {
                let step = Step::new(*label);
                if self.shown(i).is_empty() {
                    step
                } else {
                    step.status(StepStatus::Error)
                }
            }));
        let footer = LayoutFooter::new().child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(
                    Button::new("form-wizard-dialog-back", "Back")
                        .variant(ButtonVariant::Secondary)
                        .disabled(self.step == 0)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.step = this.step.saturating_sub(1);
                            cx.notify();
                        })),
                )
                .child(StackItem::new().size(StackItemSize::Fill))
                .when(!current.is_empty(), |el| {
                    el.child(
                        FieldStatus::new(
                            "form-wizard-dialog-blocked",
                            StatusType::Error,
                            blocked_message(current.len()),
                        )
                        .variant(FieldStatusVariant::Detached),
                    )
                })
                .child(
                    Button::new(
                        "form-wizard-dialog-next",
                        if last { "Schedule report" } else { "Continue" },
                    )
                    .variant(ButtonVariant::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.go_next(window, cx))),
                ),
        );
        // Center stands for the page the dialog's backdrop would cover.
        div()
            .id("form-wizard-dialog-main")
            .role(Role::Main)
            .size_full()
            .child(
                Center::new()
                    .h_full()
                    .child(
                        VisuallyHidden::new()
                            .child(Text::new("Report scheduler").element(TextElement::H1)),
                    )
                    .child(
                        // Inline, as upstream's preview draws it: the same content without the
                        // modal layer, so it sits in the page rather than over the gallery.
                        Dialog::new("form-wizard-dialog", true)
                            .inline(true)
                            .on_open_change(on_open_change.clone())
                            .width(px(620.))
                            .purpose(DialogPurpose::Form)
                            .child(
                                Layout::new()
                                    .height(LayoutHeight::Fill)
                                    .padding(SpacingStep::S4)
                                    .default_has_dividers(true)
                                    .header(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                DialogHeader::new("Schedule a report")
                                                    .on_open_change(on_open_change)
                                                    .divider(false),
                                            )
                                            .child(
                                                LayoutHeader::new()
                                                    .has_divider(false)
                                                    .child(stepper),
                                            ),
                                    )
                                    .content(
                                        LayoutContent::new("form-wizard-dialog-body").child(
                                            Stack::vertical().gap(SpacingStep::S5).child(body),
                                        ),
                                    )
                                    .footer(footer),
                            ),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-form-wizard-dialog", cx, |_, _| {
            FormWizardDialog::default()
        })
        .into_any_element()
}
