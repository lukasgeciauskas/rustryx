//! Upstream template `work-item-detail` ("Work Item Detail"): a task's page: breadcrumbs, the
//! title and header actions, editable status, priority, assignee and labels, then the
//! description with success criteria, subtasks with progress, attachments with edit and
//! delete, comments and activity with a comment box, and a details rail (folded into the
//! page at 1024 px and below) with metadata, watchers and linked items.

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::choice::{CheckboxList, CheckboxListItem};
use rustryx::components::containers::{Card, CardVariant, ClickableCard, Section};
use rustryx::components::feedback::{ProgressBar, ProgressVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextArea;
use rustryx::components::item::{ItemAlign, ItemDensity};
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeader, LayoutHeight, LayoutPanel, Orientation,
    SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::link::Link;
use rustryx::components::list::{List, ListItem, ListStyle};
use rustryx::components::metadata::{MetadataList, MetadataListItem};
use rustryx::components::overlay::{
    AlertDialogController, AlertOptions, MenuEntry, MenuItem, MoreMenu, PopoverPresentation,
};
use rustryx::components::people::{Avatar, AvatarGroup, AvatarSize};
use rustryx::components::search::{Searchable, static_source};
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::time::{Timestamp, TimestampFormat, TimestampValue};
use rustryx::components::token::{Token, TokenColor};
use rustryx::components::tokenizer::Tokenizer;
use rustryx::prelude::LogicalStyled;

use super::icons::{icon, outline, source};
use super::kit::toast;
use super::max_width;

/// Upstream `STATUS_OPTIONS`: value, label and the dot drawn before it.
const STATUS_OPTIONS: [(&str, &str, StatusDotVariant); 4] = [
    ("todo", "To Do", StatusDotVariant::Neutral),
    ("in_progress", "In Progress", StatusDotVariant::Accent),
    ("in_review", "In Review", StatusDotVariant::Warning),
    ("done", "Done", StatusDotVariant::Success),
];

/// Upstream `ASSIGNEE_OPTIONS`.
const ASSIGNEE_OPTIONS: [(&str, &str); 3] = [
    ("priya-shah", "Priya Shah"),
    ("marcus-chen", "Marcus Chen"),
    ("sofia-alvarez", "Sofia Alvarez"),
];

/// Upstream `PRIORITY_OPTIONS`: value, label and badge.
const PRIORITY_OPTIONS: [(&str, &str, BadgeVariant); 4] = [
    ("high", "High", BadgeVariant::Red),
    ("mid", "Mid", BadgeVariant::Orange),
    ("low", "Low", BadgeVariant::Yellow),
    ("none", "None", BadgeVariant::Neutral),
];

/// Upstream `LabelOption`.
#[derive(Clone, Debug, PartialEq)]
struct LabelOption {
    id: &'static str,
    label: &'static str,
    color: TokenColor,
}

impl Searchable for LabelOption {
    fn id(&self) -> SharedString {
        self.id.into()
    }

    fn label(&self) -> SharedString {
        self.label.into()
    }
}

/// Upstream `LABEL_OPTIONS`.
fn label_options() -> Vec<LabelOption> {
    vec![
        LabelOption {
            id: "onboarding",
            label: "Onboarding",
            color: TokenColor::Purple,
        },
        LabelOption {
            id: "q1-goal",
            label: "Q1 goal",
            color: TokenColor::Blue,
        },
        LabelOption {
            id: "growth",
            label: "Growth",
            color: TokenColor::Green,
        },
    ]
}

/// Upstream `optionFor`: the entry for a value, else the first.
fn option_for<T: Copy>(options: &[T], value: &str, key: impl Fn(&T) -> &str) -> T {
    options
        .iter()
        .find(|o| key(o) == value)
        .copied()
        .unwrap_or(options[0])
}

/// Upstream `PriorityBadge`.
fn priority_badge(value: &str) -> AnyElement {
    let (_, label, badge) = option_for(&PRIORITY_OPTIONS, value, |o| o.0);
    Badge::new(label).variant(badge).into_any_element()
}

/// Upstream `SUBTASKS`: title, done, assignee and due date.
const SUBTASKS: [(&str, bool, &str, &str); 5] = [
    (
        "Audit current onboarding flow and note friction points",
        true,
        "Priya Shah",
        "2026-03-04",
    ),
    (
        "Interview five recent sign-ups about their first-run experience",
        true,
        "Marcus Chen",
        "2026-03-06",
    ),
    (
        "Draft revised welcome sequence with three variants",
        false,
        "Priya Shah",
        "2026-03-11",
    ),
    (
        "Review copy with content design and legal",
        false,
        "Sofia Alvarez",
        "2026-03-13",
    ),
    (
        "Ship variant A to 10% of new accounts and measure activation",
        false,
        "Marcus Chen",
        "2026-03-18",
    ),
];

/// Upstream `ATTACHMENTS`: id, icon, title and subtitle.
const ATTACHMENTS: [(&str, &str, &str, &str); 4] = [
    (
        "audit-notes",
        outline::LINK,
        "Onboarding audit notes",
        "docs.example.com",
    ),
    (
        "funnel-dashboard",
        outline::LINK,
        "Sign-up funnel dashboard",
        "analytics.example.com",
    ),
    (
        "welcome-screen",
        outline::IMAGE,
        "welcome-screen-v3.png",
        "1.4 MB · Added 2 days ago",
    ),
    (
        "transcripts",
        outline::DOCUMENT,
        "Interview transcripts.pdf",
        "820 KB · Added 3 days ago",
    ),
];

/// Upstream `HEADER_ACTIONS`.
const HEADER_ACTIONS: [(&str, &str); 3] = [
    ("Watch", outline::EYE),
    ("Share", outline::SHARE),
    ("Notify", outline::NOTIFICATION),
];

/// Upstream `WATCHERS`.
const WATCHERS: [&str; 6] = [
    "Priya Shah",
    "Marcus Chen",
    "Sofia Alvarez",
    "Jordan Blake",
    "Lin Wei",
    "Aisha Okafor",
];

/// Upstream `LINKED_ITEMS`.
const LINKED_ITEMS: [(&str, &str); 2] = [
    ("PLT-238", "Track activation rate by acquisition channel"),
    ("PLT-241", "Welcome email A/B test — copy variants"),
];

/// Upstream `ACTIVITY`: whether it is a comment, author, time and body.
const ACTIVITY: [(bool, &str, &str, &str); 5] = [
    (
        false,
        "Sofia Alvarez",
        "2026-03-02T14:12:00Z",
        "created this task",
    ),
    (
        true,
        "Priya Shah",
        "2026-03-03T09:41:00Z",
        "Finished the audit — three biggest friction points are the account form length, the empty first-run dashboard, and the tour tooltip cluster on step two. Full notes in the linked doc.",
    ),
    (
        false,
        "Marcus Chen",
        "2026-03-03T15:20:00Z",
        "changed status from To Do to In Progress",
    ),
    (
        true,
        "Marcus Chen",
        "2026-03-04T10:05:00Z",
        "Interviews wrapped. A consistent theme: people expect a personalized starting workspace and get an empty one. Suggest we scope a template step into variant A.",
    ),
    (
        false,
        "Sofia Alvarez",
        "2026-03-04T16:48:00Z",
        "assigned this task to Priya Shah",
    ),
];

/// Upstream `SECTION_PADDING`.
const SECTION_PADDING: SpacingStep = SpacingStep::S6;

/// A day as an instant: JavaScript reads a date-only string as that day's UTC midnight.
fn day(date: &str) -> TimestampValue {
    TimestampValue::Iso(format!("{date}T00:00:00Z").into())
}

/// Upstream `SectionHeader`.
fn section_header(
    title: &'static str,
    level: HeadingLevel,
    action: Option<AnyElement>,
) -> AnyElement {
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .h_align(StackAlign::Between)
        .wrap(StackWrap::Wrap)
        .child(Heading::new(level, title))
        .children(action)
        .into_any_element()
}

/// Upstream `PersonRow`.
fn person_row(id: &'static str, name: &'static str) -> AnyElement {
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(Avatar::new(id).name(name).size(AvatarSize::Xsm))
        .child(Text::new(name).text_type(TextType::Body))
        .into_any_element()
}

/// A demo button's toast.
fn demo(
    body: impl Into<SharedString> + Clone + 'static,
    id: impl Into<SharedString> + Clone + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| toast(body.clone(), id.clone(), window, cx)
}

/// The page's state.
pub struct WorkItemDetail {
    status: SharedString,
    assignee: SharedString,
    priority: SharedString,
    labels: Vec<LabelOption>,
    subtasks: Vec<bool>,
    comment: SharedString,
    details_open: bool,
}

impl WorkItemDetail {
    /// Upstream `PageHeader`.
    fn page_header(&self, narrow: bool, cx: &mut Context<Self>) -> LayoutHeader {
        let this = cx.entity();
        let dir = rustryx::i18n::use_direction(cx);
        let set = |f: fn(&mut WorkItemDetail, SharedString)| {
            let this = this.clone();
            move |v: Option<SharedString>, _: &mut Window, cx: &mut App| {
                if let Some(v) = v {
                    this.update(cx, |s, cx| {
                        f(s, v);
                        cx.notify();
                    })
                }
            }
        };
        let rule = || Divider::new().orientation(Orientation::Vertical).h(px(12.));
        LayoutHeader::new()
            .padding(SpacingStep::S6)
            .has_divider(true)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S4)
                            .v_align(StackAlign::Start)
                            .h_align(StackAlign::Between)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S2)
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S4)
                                            .v_align(StackAlign::Center)
                                            .wrap(StackWrap::Wrap)
                                            .child(
                                                // The link's content is its arrow and label (upstream's HStack).
                                                Link::new("work-item-all-tasks", "")
                                                    .label("All Tasks")
                                                    .href("#")
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary)
                                                    .child(
                                                        Stack::horizontal()
                                                            .gap(SpacingStep::S1)
                                                            .v_align(StackAlign::Center)
                                                            .child(
                                                                icon(outline::ARROW_LEFT)
                                                                    .size(IconSize::Sm)
                                                                    .mirror_in_rtl(dir),
                                                            )
                                                            .child("All Tasks"),
                                                    ),
                                            )
                                            .child(rule())
                                            .child(
                                                Text::new("PLT-247")
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary),
                                            )
                                            .child(rule())
                                            .child(
                                                Text::new("Platform / Onboarding")
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary),
                                            ),
                                    )
                                    .child(
                                        Heading::new(
                                            HeadingLevel::H1,
                                            "Refresh onboarding flow for workspaces",
                                        )
                                        .max_lines(2),
                                    ),
                            )
                            .when(!narrow, |el| {
                                let toggle = this.clone();
                                el.child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S1)
                                        .children(HEADER_ACTIONS.iter().map(|(label, glyph)| {
                                            IconButton::new(
                                                ElementId::Name(
                                                    format!("work-item-{label}").into(),
                                                ),
                                                *label,
                                                icon(glyph).size(IconSize::Sm),
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            // Demo only: replace this toast with the call that performs the action.
                                            .on_click(
                                                demo(
                                                    format!("Demo: {label} would happen here"),
                                                    format!("header-{label}"),
                                                ),
                                            )
                                        }))
                                        .child(
                                            Button::new(
                                                "work-item-toggle-details",
                                                if self.details_open {
                                                    "Hide details"
                                                } else {
                                                    "Show details"
                                                },
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            .icon(icon(outline::VIEW_COLUMNS).size(IconSize::Sm))
                                            .on_click(
                                                move |_, _, cx| {
                                                    toggle.update(cx, |s, cx| {
                                                        s.details_open = !s.details_open;
                                                        cx.notify();
                                                    })
                                                },
                                            ),
                                        ),
                                )
                            }),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .v_align(StackAlign::Center)
                            .wrap(StackWrap::Wrap)
                            .child(
                                Selector::new(
                                    "work-item-status",
                                    "Status",
                                    STATUS_OPTIONS
                                        .iter()
                                        .map(|(v, l, _)| SelectorOptionData::new(*v).label(*l))
                                        .collect::<Vec<_>>(),
                                )
                                .label_hidden(true)
                                .value(Some(self.status.clone()))
                                .on_change(set(|s, v| s.status = v))
                                // Upstream's option icons: each status's dot before its label.
                                .render_option(|o, _, _| status_row(&o.value))
                                .render_value(|o, _, _| status_row(&o.value)),
                            )
                            .child(
                                Selector::new(
                                    "work-item-priority",
                                    "Priority",
                                    PRIORITY_OPTIONS
                                        .iter()
                                        .map(|(v, l, _)| SelectorOptionData::new(*v).label(*l))
                                        .collect::<Vec<_>>(),
                                )
                                .label_hidden(true)
                                .value(Some(self.priority.clone()))
                                .on_change(set(|s, v| s.priority = v))
                                .render_value(|o, _, _| priority_badge(&o.value))
                                .render_option(|o, _, _| priority_badge(&o.value)),
                            )
                            .child(
                                Selector::new(
                                    "work-item-assignee",
                                    "Assignee",
                                    ASSIGNEE_OPTIONS
                                        .iter()
                                        .map(|(v, l)| SelectorOptionData::new(*v).label(*l))
                                        .collect::<Vec<_>>(),
                                )
                                .label_hidden(true)
                                .search(true)
                                .search_placeholder("Search assignees...")
                                .value(Some(self.assignee.clone()))
                                .on_change(set(|s, v| s.assignee = v))
                                // Upstream's option icons: each person's avatar.
                                .render_option(|o, _, _| assignee_row(&o.value))
                                .render_value(|o, _, _| assignee_row(&o.value)),
                            )
                            .child({
                                let this = this.clone();
                                Tokenizer::new(
                                    "work-item-labels",
                                    "Labels",
                                    static_source(label_options()),
                                    self.labels.clone(),
                                )
                                .label_hidden(true)
                                .on_change(move |labels, _, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.labels = labels;
                                        cx.notify();
                                    })
                                })
                                .render_token(
                                    |label, remove, _, _| {
                                        Token::new(
                                            ElementId::Name(
                                                format!("work-item-label-{}", label.id).into(),
                                            ),
                                            label.label,
                                        )
                                        .color(label.color)
                                        .on_remove(move |_, window, cx| remove(window, cx))
                                        .into_any_element()
                                    },
                                )
                            }),
                    ),
            )
    }

    /// Upstream `DescriptionSection`.
    fn description(&self) -> AnyElement {
        Section::new()
            .padding(SECTION_PADDING)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(section_header("Description", HeadingLevel::H2, None))
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S2)
                            .child(Text::new("Reduce the drop-off between account creation and first meaningful action in a new workspace. Recent cohorts activate at 42 percent by day seven, and interview evidence points to an empty starting state and a long welcome sequence as the two largest contributors.").text_type(TextType::Body))
                            .child(Text::new("Ship a revised flow that shortens the sequence, seeds every new workspace with a sample project, and measures activation as the percentage of workspaces that reach three completed actions in the first three days.").text_type(TextType::Body)),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S2)
                            .child(Heading::new(HeadingLevel::H4, "Success criteria").accessibility_level(HeadingLevel::H3))
                            .child(
                                List::new("work-item-criteria")
                                    .list_style(ListStyle::Disc)
                                    .density(ItemDensity::Compact)
                                    .child(ListItem::new_element("work-item-criterion-1", Text::new("Day-seven activation rises from 42 to 55 percent for new workspaces in the variant.")))
                                    .child(ListItem::new_element("work-item-criterion-2", Text::new("Median time to first completed action drops below eight minutes.")))
                                    .child(ListItem::new_element("work-item-criterion-3", Text::new("No regression in day-thirty retention."))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Upstream `SubtasksSection`.
    fn subtasks(&self, cx: &mut Context<Self>) -> AnyElement {
        let done = self.subtasks.iter().filter(|d| **d).count();
        let total = self.subtasks.len();
        // On a phone the date and assignee move under the title.
        let phone = max_width(640., cx);
        let this = cx.entity();
        Section::new()
            .padding(SECTION_PADDING)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(section_header(
                        "Subtasks",
                        HeadingLevel::H2,
                        // Demo only: replace this toast with the call that adds a subtask.
                        Some(
                            Button::new("work-item-add-subtask", "Add subtask")
                                .on_click(demo(
                                    "Demo: a new subtask would be added here",
                                    "add-subtask",
                                ))
                                .into_any_element(),
                        ),
                    ))
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .child(
                                Text::new(format!("{done} of {total} complete"))
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            )
                            .child(
                                StackItem::new().size(StackItemSize::Fill).child(
                                    ProgressBar::new(
                                        "work-item-subtask-progress",
                                        "Subtask progress",
                                    )
                                    .label_hidden(true)
                                    .value(if total > 0 {
                                        done as f64 / total as f64 * 100.
                                    } else {
                                        0.
                                    })
                                    .variant(ProgressVariant::Success),
                                ),
                            ),
                    )
                    // Upstream lists standalone CheckboxListItems; here they are a CheckboxList's
                    // items (a hidden "Subtasks" label), each checked by its own value.
                    .child(
                        CheckboxList::new("work-item-subtasks", "Subtasks")
                            .label_hidden(true)
                            .value(
                                self.subtasks
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, d)| **d)
                                    .map(|(i, _)| SharedString::from(i.to_string()))
                                    .collect::<Vec<_>>(),
                            )
                            .on_change(move |checked, _, cx| {
                                this.update(cx, |s, cx| {
                                    for (i, done) in s.subtasks.iter_mut().enumerate() {
                                        *done = checked.iter().any(|c| c.as_ref() == i.to_string());
                                    }
                                    cx.notify();
                                })
                            })
                            .items(SUBTASKS.iter().enumerate().map(
                                |(i, (title, _, assignee, due))| {
                                    let meta = || {
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .v_align(StackAlign::Center)
                                            .child(
                                                Timestamp::new(
                                                    ("work-item-subtask-due", i),
                                                    day(due),
                                                )
                                                .format(TimestampFormat::Date)
                                                .text_type(TextType::Supporting)
                                                .color(TextColor::Secondary),
                                            )
                                            .child(
                                                Avatar::new(("work-item-subtask-assignee", i))
                                                    .name(*assignee)
                                                    .size(AvatarSize::Sm),
                                            )
                                    };
                                    // On a phone the date and assignee sit under the title (upstream's node
                                    // `description`; an item here takes text descriptions only).
                                    let label = if phone {
                                        Stack::vertical()
                                            .gap(SpacingStep::S1)
                                            .child(Text::new(*title))
                                            .child(meta())
                                            .into_any_element()
                                    } else {
                                        Text::new(*title).into_any_element()
                                    };
                                    let item =
                                        CheckboxListItem::new_element(label).value(i.to_string());
                                    if phone {
                                        item.align(ItemAlign::FirstLine)
                                    } else {
                                        item.end_content(meta())
                                    }
                                },
                            )),
                    ),
            )
            .into_any_element()
    }

    /// Upstream `AttachmentsSection`.
    fn attachments(
        &self,
        confirm: &AlertDialogController,
        t: &rustryx::theme::Tokens,
    ) -> AnyElement {
        Section::new()
            .padding(SECTION_PADDING)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(section_header(
                        "Attachments",
                        HeadingLevel::H2,
                        // Demo only: replace this toast with the call that performs the action.
                        Some(Button::new("work-item-add-attachment", "Add attachment").on_click(demo("Demo: a file picker would open here", "add-attachment")).into_any_element()),
                    ))
                    .child(Stack::vertical().gap(SpacingStep::S1).children(ATTACHMENTS.iter().map(|(id, glyph, title, subtitle)| {
                        let (id, title) = (*id, *title);
                        let confirm = confirm.clone();
                        ClickableCard::new(ElementId::Name(format!("work-item-attachment-{id}").into()), format!("Open {title}"))
                            .href("#")
                            .padding(SpacingStep::S3)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S4)
                                    .v_align(StackAlign::Center)
                                    // Upstream's square tile, 40 px wide, its icon centered.
                                    .child(
                                        div()
                                            .size(px(40.))
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(t.color.background_muted)
                                            .rounded(t.radius.element)
                                            .child(icon(glyph).size(IconSize::Lg).color(IconColor::Secondary)),
                                    )
                                    .child(
                                        StackItem::new().size(StackItemSize::Fill).child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S0)
                                                .child(Text::new(title).text_type(TextType::Body).weight(TextWeight::Semibold))
                                                .child(Text::new(*subtitle).text_type(TextType::Supporting).color(TextColor::Secondary)),
                                        ),
                                    )
                                    .child(
                                        MoreMenu::new(
                                            ElementId::Name(format!("work-item-attachment-menu-{id}").into()),
                                            [
                                                MenuItem::new("edit", "Edit")
                                                    .icon(source(outline::EDIT))
                                                    .on_click(move |window, cx| {
                                                        // Demo only: replace this toast with the call that edits the attachment.
                                                        toast(format!("Demo: {title} would open for editing here"), format!("edit-{id}"), window, cx)
                                                    })
                                                    .into(),
                                                MenuEntry::from(
                                                    MenuItem::new("delete", "Delete")
                                                        .icon(source(outline::DELETE))
                                                        .destructive(true)
                                                        .on_click(move |window, cx| {
                                                            let hide = confirm.clone();
                                                            confirm.show(
                                                                AlertOptions::new(format!("Delete {title}?"), "This demo won't delete anything.", "Delete", move |window, cx| {
                                                                    hide.hide(window, cx);
                                                                    // Demo only: replace this toast with the call that performs the action.
                                                                    toast(format!("Demo: {title} would be deleted here"), format!("delete-{id}"), window, cx);
                                                                }),
                                                                window,
                                                                cx,
                                                            );
                                                        }),
                                                ),
                                            ],
                                        )
                                        .presentation(PopoverPresentation::Adaptive)
                                        .label(format!("Actions for {title}")),
                                    ),
                            )
                    }))),
            )
            .into_any_element()
    }

    /// Upstream `ActivitySection`.
    fn activity(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let empty = self.comment.trim().is_empty();
        Section::new()
            .padding(SECTION_PADDING)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S10)
                    // Upstream scrolls the comment box into view and focuses it; the box here is
                    // a field without an exposed focus handle.
                    .child(section_header(
                        "Comments and activity",
                        HeadingLevel::H2,
                        Some(
                            Button::new("work-item-add-comment", "Add comment").into_any_element(),
                        ),
                    ))
                    .child(
                        Stack::vertical().gap(SpacingStep::S6).children(
                            ACTIVITY.iter().enumerate().map(
                                |(i, (comment, author, time, body))| {
                                    Stack::horizontal()
                                        .gap(SpacingStep::S3)
                                        .v_align(StackAlign::Start)
                                        .child(
                                            Avatar::new(("work-item-activity-avatar", i))
                                                .name(*author)
                                                .size(AvatarSize::Sm),
                                        )
                                        .child(
                                            StackItem::new().size(StackItemSize::Fill).child(
                                                Stack::vertical()
                                                    .gap(SpacingStep::S1)
                                                    .child(
                                                        Stack::horizontal()
                                                            .gap(SpacingStep::S2)
                                                            .v_align(StackAlign::Center)
                                                            .child(
                                                                Text::new(*author)
                                                                    .text_type(TextType::Body)
                                                                    .weight(TextWeight::Semibold),
                                                            )
                                                            // An event is one line: its body rides the byline.
                                                            .when(!comment, |el| {
                                                                el.child(
                                                                    Text::new(*body)
                                                                        .text_type(
                                                                            TextType::Supporting,
                                                                        )
                                                                        .color(
                                                                            TextColor::Secondary,
                                                                        ),
                                                                )
                                                            })
                                                            .child(
                                                                StackItem::new()
                                                                    .size(StackItemSize::Fill),
                                                            )
                                                            .child(
                                                                Timestamp::new(
                                                                    ("work-item-activity-time", i),
                                                                    TimestampValue::Iso(
                                                                        (*time).into(),
                                                                    ),
                                                                )
                                                                .format(TimestampFormat::Relative)
                                                                .text_type(TextType::Supporting)
                                                                .color(TextColor::Secondary),
                                                            ),
                                                    )
                                                    .when(*comment, |el| {
                                                        el.child(
                                                            Card::new()
                                                                .variant(CardVariant::Muted)
                                                                .padding(SpacingStep::S3)
                                                                .child(
                                                                    Text::new(*body)
                                                                        .text_type(TextType::Body),
                                                                ),
                                                        )
                                                        .child(
                                                            Link::new(
                                                                ("work-item-reply", i),
                                                                "Reply",
                                                            )
                                                            .href("#")
                                                            .color(TextColor::Secondary),
                                                        )
                                                    }),
                                            ),
                                        )
                                },
                            ),
                        ),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S2)
                            .h_align(StackAlign::Stretch)
                            .child({
                                let this = this.clone();
                                TextArea::new(
                                    "work-item-comment",
                                    "Add a comment",
                                    self.comment.clone(),
                                )
                                .width(relative(1.))
                                .label_hidden(true)
                                .placeholder("Write a comment\u{2026}")
                                .rows(5)
                                .on_change(move |v, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.comment = v;
                                        cx.notify();
                                    })
                                })
                            })
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .h_align(StackAlign::End)
                                    .child({
                                        let this = this.clone();
                                        Button::new("work-item-cancel-comment", "Cancel")
                                            .variant(ButtonVariant::Ghost)
                                            .on_click(move |_, _, cx| {
                                                this.update(cx, |s, cx| {
                                                    s.comment = SharedString::default();
                                                    cx.notify();
                                                })
                                            })
                                    })
                                    .child(
                                        Button::new("work-item-post-comment", "Comment")
                                            .variant(ButtonVariant::Primary)
                                            .disabled(empty)
                                            .on_click(move |_, window, cx| {
                                                // Demo only: replace this toast with the call that posts the comment.
                                                toast(
                                                    "Demo: the comment would be posted here",
                                                    "comment",
                                                    window,
                                                    cx,
                                                );
                                                this.update(cx, |s, cx| {
                                                    s.comment = SharedString::default();
                                                    cx.notify();
                                                })
                                            }),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Upstream `DetailsPanel`.
    fn details(&self) -> AnyElement {
        let (_, status_label, dot) = option_for(&STATUS_OPTIONS, &self.status, |o| o.0);
        let (_, assignee) = option_for(&ASSIGNEE_OPTIONS, &self.assignee, |o| o.0);
        let item = |label: &'static str, value: AnyElement| MetadataListItem::new(label, value);
        Stack::vertical()
            .gap(SpacingStep::S10)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(section_header("Details", HeadingLevel::H3, None))
                    .child(
                        MetadataList::new("work-item-details")
                            .child(item(
                                "Status",
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(StatusDot::new(
                                        "work-item-details-dot",
                                        dot,
                                        status_label,
                                    ))
                                    .child(Text::new(status_label).text_type(TextType::Body))
                                    .into_any_element(),
                            ))
                            .child(item("Priority", priority_badge(&self.priority)))
                            .child(item(
                                "Assignee",
                                person_row("work-item-details-assignee", assignee),
                            ))
                            .child(item(
                                "Reporter",
                                person_row("work-item-details-reporter", "Sofia Alvarez"),
                            ))
                            .child(item(
                                "Start date",
                                Timestamp::new("work-item-start", day("2026-03-02"))
                                    .format(TimestampFormat::Date)
                                    .text_type(TextType::Body)
                                    .color(TextColor::Primary)
                                    .into_any_element(),
                            ))
                            .child(item(
                                "Due date",
                                Timestamp::new("work-item-due", day("2026-03-18"))
                                    .format(TimestampFormat::Date)
                                    .text_type(TextType::Body)
                                    .color(TextColor::Primary)
                                    .into_any_element(),
                            ))
                            .child(item(
                                "Sprint",
                                Text::new("Sprint 24 \u{b7} Mar 2 \u{2013} Mar 15")
                                    .text_type(TextType::Body)
                                    .into_any_element(),
                            ))
                            .child(item(
                                "Parent",
                                Link::new(
                                    "work-item-parent",
                                    "PLT-192 \u{b7} Activation initiative",
                                )
                                .href("#")
                                .into_any_element(),
                            ))
                            .child(item(
                                "Labels",
                                Stack::horizontal()
                                    .gap(SpacingStep::S1)
                                    .wrap(StackWrap::Wrap)
                                    .children(self.labels.iter().map(|l| {
                                        Token::new(
                                            ElementId::Name(
                                                format!("work-item-details-label-{}", l.id).into(),
                                            ),
                                            l.label,
                                        )
                                        .color(l.color)
                                        .size(rustryx::prelude::ElementSize::Sm)
                                    }))
                                    .into_any_element(),
                            ))
                            .child(item(
                                "Team",
                                Text::new("Platform \u{b7} Growth pod")
                                    .text_type(TextType::Body)
                                    .into_any_element(),
                            )),
                    ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(section_header("Watchers", HeadingLevel::H3, None))
                    .child(
                        AvatarGroup::new("work-item-watchers")
                            .size(AvatarSize::Md)
                            .children(WATCHERS.iter().enumerate().map(|(i, name)| {
                                Avatar::new(("work-item-watcher", i)).name(*name)
                            })),
                    ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(section_header("Linked items", HeadingLevel::H3, None))
                    .child(Stack::vertical().gap(SpacingStep::S1).children(
                        LINKED_ITEMS.iter().map(|(id, title)| {
                            ClickableCard::new(
                                ElementId::Name(format!("work-item-linked-{id}").into()),
                                format!("Open {id}: {title}"),
                            )
                            .href("#")
                            .padding(SpacingStep::S3)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S0)
                                    .child(
                                        Text::new(*id)
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary),
                                    )
                                    .child(
                                        Text::new(*title)
                                            .text_type(TextType::Body)
                                            .weight(TextWeight::Semibold),
                                    ),
                            )
                        }),
                    )),
            )
            .into_any_element()
    }
}

/// A status option's dot and label.
fn status_row(value: &str) -> AnyElement {
    let (key, label, dot) = option_for(&STATUS_OPTIONS, value, |o| o.0);
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(StatusDot::new(
            ElementId::Name(format!("work-item-status-dot-{key}").into()),
            dot,
            label,
        ))
        .child(Text::new(label))
        .into_any_element()
}

/// An assignee option's avatar and name.
fn assignee_row(value: &str) -> AnyElement {
    let (key, label) = option_for(&ASSIGNEE_OPTIONS, value, |o| o.0);
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(
            Avatar::new(ElementId::Name(
                format!("work-item-assignee-avatar-{key}").into(),
            ))
            .name(label)
            .size(AvatarSize::Xsm),
        )
        .child(Text::new(label))
        .into_any_element()
}

impl Render for WorkItemDetail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        // Narrow: the details follow the main column instead of squeezing beside it.
        let narrow = max_width(1024., cx);
        let confirm = AlertDialogController::new("work-item-delete-confirm", window, cx);
        let header = self.page_header(narrow, cx);
        let content = LayoutContent::new("work-item-content")
            .padding(SpacingStep::S6)
            .role(Role::Main)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S6)
                    .child(self.description())
                    .child(Divider::new())
                    .child(self.subtasks(cx))
                    .child(Divider::new())
                    .child(self.attachments(&confirm, t))
                    .child(Divider::new())
                    .child(self.activity(cx))
                    .when(narrow, |el| {
                        el.child(Divider::new())
                            .child(Heading::new(HeadingLevel::H2, "Task details"))
                            .child(self.details())
                    })
                    .child(confirm.element(cx)),
            );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1260.))
            .header(header)
            .content(content);
        if !narrow && self.details_open {
            layout = layout.end(
                LayoutPanel::new("work-item-details-panel")
                    .width(px(340.))
                    .padding(SpacingStep::S6)
                    .role(Role::Complementary)
                    .has_divider(true)
                    .child(self.details()),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-work-item-detail", cx, |_, _| WorkItemDetail {
            status: "in_progress".into(),
            assignee: "priya-shah".into(),
            priority: "high".into(),
            labels: label_options(),
            subtasks: SUBTASKS.iter().map(|s| s.1).collect(),
            comment: SharedString::default(),
            details_open: true,
        })
        .into_any_element()
}
