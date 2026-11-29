//! Upstream template `form-wizard` ("Form Wizard"): a four-step page wizard that creates a
//! workspace: details (name, URL, region, who can join), an optional team step
//! (invitations, default role, invite timing and note), a plan (plan cards, seats,
//! add-ons, digest, the monthly estimate) and a review with the outstanding problems.
//! Steps validate on Next, the stepper jumps between steps and marks the ones in error.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{
    CheckboxInput, CheckboxList, CheckboxListItem, LabelPosition, LabelSpacing, RadioList,
    RadioListItem, Switch,
};
use rustryx::components::containers::{Card, CardVariant, SelectableCard};
use rustryx::components::feedback::{Banner, BannerStatus, Collapsible as BannerCollapsible};
use rustryx::components::field::{Field, FormLayout, InputStatus, Optionality};
use rustryx::components::input::{NumberInput, TextArea, TextInput};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutFooter, LayoutHeader,
    LayoutHeight, Orientation, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::metadata::{MetadataList, MetadataListItem, MetadataOrientation};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::stepper::{IndicatorPosition, Step, StepStatus, Stepper};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};

use super::max_width;

/// Upstream `STEPS`: label and whether the step is optional.
const STEPS: [(&str, bool); 4] = [
    ("Workspace", false),
    ("Team", true),
    ("Plan", false),
    ("Review", false),
];

/// Upstream `REGIONS`.
const REGIONS: [(&str, &str); 4] = [
    ("us-east", "US East (N. Virginia)"),
    ("us-west", "US West (Oregon)"),
    ("eu-central", "EU Central (Frankfurt)"),
    ("ap-southeast", "Asia Pacific (Singapore)"),
];

/// Upstream `PLANS`.
struct Plan {
    id: &'static str,
    label: &'static str,
    price_per_seat: u64,
    seat_limit: u64,
    description: &'static str,
}

const PLANS: [Plan; 3] = [
    Plan {
        id: "starter",
        label: "Starter",
        price_per_seat: 0,
        seat_limit: 5,
        description: "Up to 5 members, 3 projects, community support.",
    },
    Plan {
        id: "growth",
        label: "Growth",
        price_per_seat: 24,
        seat_limit: 250,
        description: "Unlimited projects, integrations, and standard support.",
    },
    Plan {
        id: "scale",
        label: "Scale",
        price_per_seat: 48,
        seat_limit: 2000,
        description: "Advanced controls, a 99.9% SLA, and a dedicated CSM.",
    },
];

/// Upstream `ADDONS`: id, label, price per seat and description.
const ADDONS: [(&str, &str, u64, &str); 3] = [
    (
        "sso",
        "SSO / SAML",
        3,
        "Single sign-on through Okta, Entra ID, or Google.",
    ),
    (
        "audit",
        "Audit log export",
        2,
        "Stream workspace audit events to your SIEM.",
    ),
    (
        "support",
        "Priority support",
        6,
        "Four-hour response target, 24/5.",
    ),
];

const TAKEN_SLUGS: [&str; 5] = ["admin", "app", "api", "northwind", "support"];

/// Upstream `EMAIL_PATTERN`: `/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/`.
fn is_email(text: &str) -> bool {
    if text.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = text.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    // Some dot with a non-empty name before it and at least two characters after it.
    !local.is_empty()
        && domain
            .char_indices()
            .any(|(i, c)| c == '.' && i > 0 && domain[i + 1..].chars().count() >= 2)
}

/// Upstream `SLUG_PATTERN`: `/^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/`.
fn is_slug(text: &str) -> bool {
    let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let (Some(first), Some(last)) = (text.chars().next(), text.chars().last()) else {
        return false;
    };
    ok(first) && ok(last) && text.chars().all(|c| ok(c) || c == '-')
}

/// `Number.prototype.toLocaleString()` for a whole number (en-US).
fn grouped(n: u64) -> String {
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

/// Upstream `money`.
fn money(n: u64) -> String {
    if n == 0 {
        "$0".into()
    } else {
        format!("${}", grouped(n))
    }
}

/// Upstream `parseEmails`.
fn parse_emails(raw: &str) -> Vec<String> {
    raw.split(['\n', ','])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn options(choices: &'static [(&'static str, &'static str)]) -> Vec<SelectorOptionData> {
    choices
        .iter()
        .map(|(value, label)| SelectorOptionData::new(*value).label(*label))
        .collect()
}

/// A step's errors, by field.
type Errors = Vec<(&'static str, String)>;

/// The wizard's state.
pub struct FormWizard {
    step: usize,
    attempted: [bool; 4],
    name: SharedString,
    slug: SharedString,
    region: SharedString,
    visibility: SharedString,
    invites: SharedString,
    role: SharedString,
    send_now: bool,
    invite_note: SharedString,
    plan_id: &'static str,
    seats: f64,
    addons: Vec<SharedString>,
    digest: bool,
    accepted_terms: bool,
}

impl FormWizard {
    fn new() -> Self {
        FormWizard {
            step: 0,
            attempted: [false; 4],
            name: "Northwind Robotics".into(),
            slug: "northwind-robotics".into(),
            region: "us-east".into(),
            visibility: "invite".into(),
            invites:
                "amara.diallo@northwind.dev\nfelix.tran@northwind.dev\nrosa.marchetti@northwind.dev"
                    .into(),
            role: "member".into(),
            send_now: true,
            invite_note: SharedString::default(),
            plan_id: "growth",
            seats: 8.,
            addons: vec!["audit".into()],
            digest: true,
            accepted_terms: false,
        }
    }

    fn plan(&self) -> &'static Plan {
        PLANS
            .iter()
            .find(|p| p.id == self.plan_id)
            .unwrap_or(&PLANS[0])
    }

    fn addon_cost_per_seat(&self) -> u64 {
        ADDONS
            .iter()
            .filter(|a| self.addons.iter().any(|v| v == a.0))
            .map(|a| a.2)
            .sum()
    }

    fn seats(&self) -> u64 {
        self.seats.max(0.) as u64
    }

    fn monthly_total(&self) -> u64 {
        (self.plan().price_per_seat + self.addon_cost_per_seat()) * self.seats()
    }

    /// Upstream `errorsByStep`.
    fn errors(&self, step: usize) -> Errors {
        let mut errors = Vec::new();
        let emails = parse_emails(&self.invites);
        match step {
            0 => {
                if self.name.trim().is_empty() {
                    errors.push(("name", "Enter a name for the workspace.".to_string()));
                }
                if self.slug.trim().is_empty() {
                    errors.push(("slug", "Enter a URL for the workspace.".to_string()));
                } else if !is_slug(&self.slug) {
                    errors.push(("slug", "Use lowercase letters, numbers, and hyphens, starting and ending with a letter or number.".to_string()));
                } else if TAKEN_SLUGS.contains(&self.slug.as_ref()) {
                    errors.push((
                        "slug",
                        format!("terrace.app/{} is already taken.", self.slug),
                    ));
                }
            }
            1 => {
                let invalid: Vec<&String> = emails.iter().filter(|e| !is_email(e)).collect();
                if !invalid.is_empty() {
                    errors.push((
                        "invites",
                        format!(
                            "Not a valid email address: {}",
                            invalid
                                .iter()
                                .map(|s| s.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                    ));
                }
            }
            2 => {
                let plan = self.plan();
                if self.seats < 1. {
                    errors.push(("seats", "A workspace needs at least one seat.".to_string()));
                } else if self.seats > plan.seat_limit as f64 {
                    errors.push((
                        "seats",
                        format!("{} tops out at {} seats. Choose a larger plan or reduce the seat count.", plan.label, plan.seat_limit),
                    ));
                } else if self.seats < (emails.len() + 1) as f64 {
                    errors.push((
                        "seats",
                        format!(
                            "You are inviting {} {} plus yourself, so you need at least {} seats.",
                            emails.len(),
                            if emails.len() == 1 {
                                "person"
                            } else {
                                "people"
                            },
                            emails.len() + 1
                        ),
                    ));
                }
            }
            _ => {
                if !self.accepted_terms {
                    errors.push((
                        "terms",
                        "Accept the terms to create the workspace.".to_string(),
                    ));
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

    fn mark_attempted(&mut self, step: usize) {
        if let Some(seen) = self.attempted.get_mut(step) {
            *seen = true;
        }
    }

    /// Upstream `goNext`: a blocked step sends focus to its first field in error, which
    /// shows that field and makes its message the field's description.
    fn go_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_attempted(self.step);
        cx.notify();
        if let Some((first, _)) = self.errors(self.step).first() {
            match *first {
                "name" => TextInput::focus("form-wizard-name", window, cx),
                "slug" => TextInput::focus("form-wizard-slug", window, cx),
                "invites" => TextArea::focus("form-wizard-invites", window, cx),
                "seats" => NumberInput::focus("form-wizard-seats", window, cx),
                // The terms checkbox takes no focus request.
                _ => {}
            }
            return;
        }
        if self.step == STEPS.len() - 1 {
            if let Some(broken) = (0..STEPS.len()).find(|i| !self.errors(*i).is_empty()) {
                self.mark_attempted(broken);
                self.step = broken;
                return;
            }
            show_toast(
                ToastOptions::new("Demo: your workspace would be created here")
                    .unique_id("create-workspace"),
                window,
                cx,
            );
            return;
        }
        self.step += 1;
    }
}

fn status(errors: &Errors, field: &str) -> Option<InputStatus> {
    errors
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, m)| InputStatus::error(m.clone()))
}

fn intro(title: &'static str, blurb: &'static str) -> Stack {
    Stack::vertical()
        .gap(SpacingStep::S1)
        .child(Heading::new(HeadingLevel::H2, title))
        .child(
            Text::new(blurb)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
}

type TextSetter = fn(&mut FormWizard, SharedString);

impl Render for FormWizard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let narrow = max_width(640., cx);
        let current = self.shown(self.step);
        let last = self.step == STEPS.len() - 1;
        let emails = parse_emails(&self.invites);
        let plan = self.plan();
        let set = |f: TextSetter| {
            let this = this.clone();
            move |v: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        let flag = |f: fn(&mut FormWizard, bool)| {
            let this = this.clone();
            move |v: bool, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            }
        };
        let body: AnyElement = match self.step {
            0 => Stack::vertical()
                .gap(SpacingStep::S5)
                .child(intro(
                    "Workspace details",
                    "Name your workspace and pick where its data lives. The region is permanent \u{2014} moving data later means a migration.",
                ))
                .child(
                    FormLayout::new("form-wizard-workspace")
                        .optionality(Optionality::Optional)
                        .child({
                            let mut el = TextInput::new("form-wizard-name", "Workspace name", self.name.clone())
                                .required(true)
                                .on_change(set(|s, v| s.name = v))
                                .placeholder("Acme Inc.");
                            if let Some(st) = status(&current, "name") { el = el.status(st); }
                            el
                        })
                        .child({
                            let slug = self.slug.trim();
                            let mut el = TextInput::new("form-wizard-slug", "Workspace URL", self.slug.clone())
                                .required(true)
                                .on_change(set(|s, v| s.slug = v))
                                .placeholder("acme")
                                .description(format!("terrace.app/{}", if slug.is_empty() { "your-workspace" } else { slug }));
                            if let Some(st) = status(&current, "slug") { el = el.status(st); }
                            el
                        })
                        .child({
                            let set = set(|s, v| s.region = v);
                            Selector::new("form-wizard-region", "Data region", options(&REGIONS))
                                .value(Some(self.region.clone()))
                                .on_change(move |v, window, cx| if let Some(v) = v { set(v, window, cx) })
                                .description("Where projects, files, and audit logs are stored at rest.")
                        })
                        .child(
                            RadioList::new("form-wizard-visibility", "Who can join", self.visibility.clone())
                                .on_change(set(|s, v| s.visibility = v))
                                .item(RadioListItem::new("invite", "Invite only").description("People join only when an admin invites them."))
                                .item(RadioListItem::new("domain", "Same domain").description("Anyone with a verified @northwind.dev address can join without an invite."))
                                .item(RadioListItem::new("open", "Anyone").description("Anyone with the workspace link can request to join.")),
                        ),
                )
                .into_any_element(),
            1 => Stack::vertical()
                .gap(SpacingStep::S5)
                .child(intro(
                    "Invite your team",
                    "Teammates get an email when the workspace is created. You can skip this and invite people later from settings.",
                ))
                .child(
                    FormLayout::new("form-wizard-team")
                        .optionality(Optionality::Optional)
                        .child({
                            let el = TextArea::new("form-wizard-invites", "Email addresses", self.invites.clone())
                                .rows(4)
                                .on_change(set(|s, v| s.invites = v))
                                .placeholder("jordan@acme.com\npriya@acme.com")
                                .description("One address per line, or separate them with commas.");
                            match status(&current, "invites") {
                                Some(st) => el.status(st),
                                None if !emails.is_empty() => el.status(InputStatus::success(format!(
                                    "{} {} ready to invite.",
                                    emails.len(),
                                    if emails.len() == 1 { "address" } else { "addresses" }
                                ))),
                                None => el,
                            }
                        })
                        .child(
                            RadioList::new("form-wizard-role", "Default role for invitees", self.role.clone())
                                .on_change(set(|s, v| s.role = v))
                                .description("Each person's role can be changed individually after they join.")
                                .item(RadioListItem::new("admin", "Admin").description("Manage billing, members, and workspace settings."))
                                .item(RadioListItem::new("member", "Member").description("Create and edit projects. No access to admin settings."))
                                .item(RadioListItem::new("guest", "Guest").description("View and comment on projects they are added to.")),
                        )
                        .child(Divider::new())
                        .child(
                            Switch::new("form-wizard-send-now", "Send invites as soon as the workspace is created", self.send_now)
                                .description("Turn this off to create the workspace now and send invites yourself later.")
                                .on_change(flag(|s, v| s.send_now = v))
                                .label_position(LabelPosition::Start)
                                .label_spacing(LabelSpacing::Spread),
                        )
                        .when(self.send_now, |el| {
                            el.child(
                                TextArea::new("form-wizard-note", "Add a note to the invite", self.invite_note.clone())
                                    .rows(2)
                                    .max_length(280)
                                    .on_change(set(|s, v| s.invite_note = v))
                                    .placeholder("We're moving planning off email \u{2014} join us here."),
                            )
                        }),
                )
                .into_any_element(),
            2 => {
                let per_seat = plan.price_per_seat + self.addon_cost_per_seat();
                let seats = self.seats();
                Stack::vertical()
                    .gap(SpacingStep::S5)
                    .child(intro(
                        "Choose a plan",
                        "Billed monthly per seat. Change plans or add capabilities at any time from workspace settings.",
                    ))
                    .child(
                        FormLayout::new("form-wizard-plan")
                            .optionality(Optionality::Optional)
                            .child(Field::new("form-wizard-plan-field", "Plan").child(
                                Grid::new(GridColumns::Responsive { min_width: px(200.), max: None, repeat: GridRepeat::Fill })
                                    .gap(SpacingStep::S3)
                                    .children(PLANS.iter().map(|p| {
                                        let this = this.clone();
                                        let id = p.id;
                                        SelectableCard::new(ElementId::Name(format!("form-wizard-plan-{id}").into()), format!("{} plan", p.label), self.plan_id == id)
                                            .on_change(move |_, _, cx| this.update(cx, |s, cx| { s.plan_id = id; cx.notify(); }))
                                            .padding(SpacingStep::S4)
                                            .child(
                                                Stack::vertical()
                                                    .gap(SpacingStep::S2)
                                                    .child(
                                                        Stack::horizontal()
                                                            .gap(SpacingStep::S2)
                                                            .v_align(StackAlign::Center)
                                                            .h_align(StackAlign::Between)
                                                            .child(Text::new(p.label).text_type(TextType::Label))
                                                            .when(id == "growth", |el| el.child(Badge::new("Recommended").variant(BadgeVariant::Success))),
                                                    )
                                                    .child(
                                                        Text::new(if p.price_per_seat == 0 { "Free".to_string() } else { format!("{}/seat", money(p.price_per_seat)) })
                                                            .text_type(TextType::Large)
                                                            .weight(TextWeight::Bold),
                                                    )
                                                    .child(Text::new(p.description).text_type(TextType::Supporting).color(TextColor::Secondary)),
                                            )
                                    })),
                            ))
                            .child({
                                let this = this.clone();
                                let mut el = NumberInput::new("form-wizard-seats", "Seats", Some(self.seats))
                                    .on_change(move |v, _, cx| this.update(cx, |s, cx| { s.seats = v.unwrap_or(0.); cx.notify(); }))
                                    .min(1.)
                                    .max(plan.seat_limit as f64)
                                    .integer_only(true)
                                    .description(format!("Includes you. {} allows up to {}.", plan.label, plan.seat_limit));
                                if let Some(st) = status(&current, "seats") { el = el.status(st); }
                                el
                            })
                            .child({
                                let this = this.clone();
                                CheckboxList::new("form-wizard-addons", "Add-ons")
                                    .description("Billed per seat alongside the plan.")
                                    .value(self.addons.clone())
                                    .on_change(move |v, _, cx| this.update(cx, |s, cx| { s.addons = v; cx.notify(); }))
                                    .items(ADDONS.iter().map(|(id, label, price, description)| {
                                        CheckboxListItem::new(format!("{label} \u{2014} {}/seat", money(*price))).value(*id).description(*description)
                                    }))
                            })
                            .child(Divider::new())
                            .child(
                                Switch::new("form-wizard-digest", "Weekly usage digest", self.digest)
                                    .description("Email admins a summary of seats and activity every Monday.")
                                    .on_change(flag(|s, v| s.digest = v))
                                    .label_position(LabelPosition::Start)
                                    .label_spacing(LabelSpacing::Spread),
                            ),
                    )
                    .child(
                        Card::new().variant(CardVariant::Muted).padding(SpacingStep::S5).child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .h_align(StackAlign::Between)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S0_5)
                                        .child(Text::new("Estimated monthly cost").text_type(TextType::Label))
                                        .child(
                                            Text::new(format!(
                                                "{seats} {} \u{d7} {}{}",
                                                if seats == 1 { "seat" } else { "seats" },
                                                money(per_seat),
                                                if self.addon_cost_per_seat() > 0 {
                                                    format!(" ({} plan + {} add-ons)", money(plan.price_per_seat), money(self.addon_cost_per_seat()))
                                                } else {
                                                    String::new()
                                                }
                                            ))
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary),
                                        ),
                                )
                                .child(Text::new(money(self.monthly_total())).text_type(TextType::Display3)),
                        ),
                    )
                    .into_any_element()
            }
            _ => {
                let outstanding: Vec<(usize, &str, Vec<String>)> = STEPS
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.step)
                    .map(|(i, (label, _))| (i, *label, self.shown(i).into_iter().map(|(_, m)| m).collect::<Vec<_>>()))
                    .filter(|(_, _, issues)| !issues.is_empty())
                    .collect();
                let seats = self.seats();
                let invitations = if emails.is_empty() {
                    "None".to_string()
                } else {
                    let role = match self.role.as_ref() { "admin" => "Admin", "guest" => "Guest", _ => "Member" };
                    format!("{} {} as {role}{}", emails.len(), if emails.len() == 1 { "person" } else { "people" }, if self.send_now { "" } else { ", sent later" })
                };
                let addons: Vec<&str> = ADDONS.iter().filter(|a| self.addons.iter().any(|v| v == a.0)).map(|a| a.1).collect();
                let dash = |s: &str| if s.trim().is_empty() { "\u{2014}".to_string() } else { s.trim().to_string() };
                let banner = outstanding.first().map(|(first, first_label, _)| {
                    let first = *first;
                    let this = this.clone();
                    Banner::new(
                        "form-wizard-outstanding",
                        BannerStatus::Error,
                        format!("{} {} attention", outstanding.len(), if outstanding.len() == 1 { "step needs" } else { "steps need" }),
                    )
                    .collapsible(BannerCollapsible::No)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S2)
                            .children(outstanding.iter().map(|(_, label, issues)| {
                                Stack::vertical().gap(SpacingStep::S1).child(
                                    Text::new("")
                                        .text_type(TextType::Supporting)
                                        .child(Text::new(label.to_string()).text_type(TextType::Inherit).weight(TextWeight::Bold))
                                        .child(format!(": {}", issues.join(" "))),
                                )
                            }))
                            .child(
                                Stack::horizontal().gap(SpacingStep::S2).child(
                                    Button::new("form-wizard-go-to", format!("Go to {first_label}"))
                                        .variant(ButtonVariant::Secondary)
                                        .size(rustryx::prelude::ElementSize::Sm)
                                        .on_click(move |_, _, cx| this.update(cx, |s, cx| { s.step = first; cx.notify(); })),
                                ),
                            ),
                    )
                });
                Stack::vertical()
                    .gap(SpacingStep::S5)
                    .child(intro(
                        "Review and create",
                        "Nothing is saved until you create the workspace. Use the steps above to go back and edit.",
                    ))
                    .children(banner)
                    .child(
                        MetadataList::new("form-wizard-review")
                            .orientation(MetadataOrientation::Vertical)
                            .child(MetadataListItem::new("Workspace name", Text::new(dash(&self.name))))
                            .child(MetadataListItem::new("Workspace URL", Text::new(format!("terrace.app/{}", dash(&self.slug)))))
                            .child(MetadataListItem::new(
                                "Data region",
                                Text::new(REGIONS.iter().find(|(v, _)| self.region == *v).map_or(self.region.to_string(), |(_, l)| l.to_string())),
                            ))
                            .child(MetadataListItem::new(
                                "Who can join",
                                Text::new(match self.visibility.as_ref() {
                                    "invite" => "Invite only",
                                    "domain" => "Anyone at northwind.dev",
                                    _ => "Anyone with the link",
                                }),
                            ))
                            .child(MetadataListItem::new("Invitations", Text::new(invitations)))
                            .child(MetadataListItem::new(
                                "Plan",
                                Text::new(if plan.price_per_seat == 0 {
                                    format!("{} (Free)", plan.label)
                                } else {
                                    format!("{} \u{b7} {}/seat", plan.label, money(plan.price_per_seat))
                                }),
                            ))
                            .child(MetadataListItem::new("Add-ons", Text::new(if addons.is_empty() { "None".to_string() } else { addons.join(", ") })))
                            .child(MetadataListItem::new(
                                "Estimated monthly cost",
                                Text::new(format!("{} \u{b7} {seats} {}", money(self.monthly_total()), if seats == 1 { "seat" } else { "seats" })),
                            )),
                    )
                    .child(Divider::new())
                    .child({
                        let mut el = CheckboxInput::new(
                            "form-wizard-terms",
                            "I agree to the Terms of Service and the Data Processing Addendum",
                            self.accepted_terms,
                        )
                        .on_change(flag(|s, v| s.accepted_terms = v));
                        if let Some(st) = status(&current, "terms") { el = el.status(st); }
                        el
                    })
                    .into_any_element()
            }
        };
        let stepper = Stepper::new("form-wizard-stepper", self.step)
            .orientation(Orientation::Horizontal)
            .on_step_click({
                let this = this.clone();
                // Upstream `goTo`: leaving forward marks the step attempted.
                move |index, _, cx| {
                    this.update(cx, |s, cx| {
                        if index > s.step {
                            s.mark_attempted(s.step);
                        }
                        s.step = index;
                        cx.notify();
                    })
                }
            })
            .label("Create workspace progress")
            .density(ItemDensity::Balanced)
            .indicator_position(IndicatorPosition::OnTrack)
            .steps(STEPS.iter().enumerate().map(|(i, (label, optional))| {
                let step = Step::new(*label).optional(*optional);
                if self.shown(i).is_empty() {
                    step
                } else {
                    step.status(StepStatus::Error)
                }
            }));
        let header = LayoutHeader::new().has_divider(false).child(
            Stack::vertical()
                .gap(if narrow { SpacingStep::S3 } else { SpacingStep::S5 })
                .child(
                    Stack::horizontal()
                        .wrap(StackWrap::Wrap)
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .child(StackItem::new().size(StackItemSize::Fill).child(Heading::new(HeadingLevel::H1, "Create workspace")))
                        .child(Button::new("form-wizard-cancel", "Cancel").variant(ButtonVariant::Ghost).on_click(|_, window, cx| {
                            show_toast(
                                ToastOptions::new("Demo: leaving workspace setup would return you to the app here").unique_id("cancel-workspace"),
                                window,
                                cx,
                            );
                        })),
                )
                .child(stepper),
        );
        let footer = LayoutFooter::new().child(
            Stack::horizontal()
                .wrap(StackWrap::Wrap)
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(
                    StackItem::new()
                        .size(StackItemSize::Fill)
                        .flex_basis(px(0.))
                        .when(STEPS[self.step].1, |el| {
                            el.child(
                                Button::new("form-wizard-skip", "Skip")
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        // Upstream `goSkip`.
                                        this.invites = SharedString::default();
                                        this.invite_note = SharedString::default();
                                        this.step = (this.step + 1).min(STEPS.len() - 1);
                                        cx.notify();
                                    })),
                            )
                        }),
                )
                .child(
                    Text::new(format!("{} of {}", self.step + 1, STEPS.len()))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .child(
                    StackItem::new()
                        .size(StackItemSize::Fill)
                        .flex_basis(px(0.))
                        .min_w(gpui::Length::Auto)
                        .child(
                            Stack::horizontal()
                                .wrap(StackWrap::Wrap)
                                .gap(SpacingStep::S3)
                                .h_align(StackAlign::End)
                                .child(
                                    Button::new("form-wizard-back", "Back")
                                        .variant(ButtonVariant::Secondary)
                                        .disabled(self.step == 0)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.step = this.step.saturating_sub(1);
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(
                                        "form-wizard-next",
                                        if last { "Create workspace" } else { "Next" },
                                    )
                                    .variant(ButtonVariant::Primary)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.go_next(window, cx)),
                                    ),
                                ),
                        ),
                ),
        );
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(720.))
            .padding(SpacingStep::S5)
            .default_has_dividers(true)
            .header(header)
            .content(
                LayoutContent::new("form-wizard-content")
                    .role(Role::Main)
                    .child(body),
            )
            .footer(footer)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-form-wizard", cx, |_, _| FormWizard::new())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_upstream() {
        assert!(is_email("amara.diallo@northwind.dev"));
        assert!(!is_email("a@b.c"));
        assert!(is_email("a@b.co"));
        assert!(!is_email("a@.co"));
        assert!(!is_email("no-at.dev"));
        assert!(is_slug("northwind-robotics"));
        assert!(is_slug("a"));
        assert!(!is_slug("-a"));
        assert!(!is_slug("a-"));
        assert!(!is_slug("Acme"));
        assert_eq!(money(0), "$0");
        assert_eq!(money(118_000), "$118,000");
        assert_eq!(parse_emails(" a@b.co ,\n\nc@d.ef"), ["a@b.co", "c@d.ef"]);
    }

    /// 600 strings run through upstream's regular expressions under Node
    /// (`fixtures/patterns.rs`: text, the SSO email test, this email test, the slug test).
    #[test]
    fn patterns_match_upstream_under_node() {
        let cases: &[(&str, bool, bool, bool)] = include!("fixtures/patterns.rs");
        assert_eq!(cases.len(), 600);
        for (text, _, email, slug) in cases {
            assert_eq!(is_email(text), *email, "email {text:?}");
            assert_eq!(is_slug(text), *slug, "slug {text:?}");
        }
    }
}
