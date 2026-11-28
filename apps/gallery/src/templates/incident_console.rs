//! Upstream template `incident-console` ("Incident Console"): an on-call incident tool: a
//! header with a status filter, a PowerSearch over the incidents, rows grouped by status
//! (severity dots, state tokens, start times), and a resizable inspector (details, the
//! next-step and escalate actions, the timeline), a bottom sheet at 1024 px and below.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::EmptyState;
use rustryx::components::icon::IconSize;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeader, LayoutHeight, LayoutPanel, SpacingStep, Stack,
    StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::metadata::{
    MetadataColumns, MetadataLabelPosition, MetadataList, MetadataListItem,
};
use rustryx::components::overlay::{BottomSheet, ToastOptions, show_toast};
use rustryx::components::power_search::{
    EnumItem, FieldDefinition, FieldKind, FilterRow, PowerSearch, PowerSearchConfigured,
    PowerSearchFilter, RowValue, create_power_search_config,
};
use rustryx::components::resizable::{ResizeDirection, ResizeHandle, UseResizable, use_resizable};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::status::{StatusDot, StatusDotVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::components::time::{Timestamp, TimestampFormat, TimestampValue};
use rustryx::components::token::{Token, TokenColor};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::max_width;

/// Upstream `Severity`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Severity {
    Sev1,
    Sev2,
    Sev3,
}

impl Severity {
    fn key(self) -> &'static str {
        match self {
            Severity::Sev1 => "sev1",
            Severity::Sev2 => "sev2",
            Severity::Sev3 => "sev3",
        }
    }

    /// Upstream `severity.toUpperCase()`.
    fn label(self) -> &'static str {
        match self {
            Severity::Sev1 => "SEV1",
            Severity::Sev2 => "SEV2",
            Severity::Sev3 => "SEV3",
        }
    }

    /// Upstream `SEVERITY_DOT`.
    fn dot(self) -> StatusDotVariant {
        match self {
            Severity::Sev1 => StatusDotVariant::Error,
            Severity::Sev2 => StatusDotVariant::Warning,
            Severity::Sev3 => StatusDotVariant::Neutral,
        }
    }
}

/// Upstream `Status`, in `STATUS_ORDER`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Investigating,
    Mitigated,
    Resolved,
}

impl Status {
    const ORDER: [Status; 3] = [Status::Investigating, Status::Mitigated, Status::Resolved];

    fn key(self) -> &'static str {
        match self {
            Status::Investigating => "investigating",
            Status::Mitigated => "mitigated",
            Status::Resolved => "resolved",
        }
    }

    /// Upstream `STATUS_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Status::Investigating => "Investigating",
            Status::Mitigated => "Mitigated",
            Status::Resolved => "Resolved",
        }
    }

    /// Upstream `NEXT_STATUS`.
    fn next(self) -> Status {
        match self {
            Status::Investigating => Status::Mitigated,
            Status::Mitigated => Status::Resolved,
            Status::Resolved => Status::Investigating,
        }
    }

    /// Upstream `NEXT_ACTION_LABEL`.
    fn next_action(self) -> &'static str {
        match self {
            Status::Investigating => "Mark mitigated",
            Status::Mitigated => "Resolve",
            Status::Resolved => "Reopen",
        }
    }

    /// Upstream `STATUS_TOKEN_COLOR`.
    fn token(self) -> TokenColor {
        match self {
            Status::Investigating => TokenColor::Red,
            Status::Mitigated => TokenColor::Yellow,
            Status::Resolved => TokenColor::Green,
        }
    }
}

/// A timeline event: when, what and the detail.
type Event = (&'static str, &'static str, &'static str);

/// Upstream `Incident`.
#[derive(Clone, Debug)]
pub struct Incident {
    id: &'static str,
    title: &'static str,
    service: &'static str,
    severity: Severity,
    status: Status,
    commander: &'static str,
    started_at: &'static str,
    impact: &'static str,
    timeline: &'static [Event],
}

impl FilterRow for Incident {
    fn value(&self, field: &str) -> Option<RowValue> {
        Some(RowValue::String(match field {
            "title" => self.title.into(),
            "service" => self.service.into(),
            "severity" => self.severity.key().into(),
            "commander" => self.commander.into(),
            _ => return None,
        }))
    }
}

/// Upstream `INCIDENTS`: deterministic fixtures with fixed ISO timestamps.
const INCIDENTS: [Incident; 7] = [
    Incident {
        id: "INC-2417",
        title: "Checkout API elevated 5xx rate",
        service: "checkout-api",
        severity: Severity::Sev1,
        status: Status::Investigating,
        commander: "Priya Raman",
        started_at: "2026-06-30T21:14:00Z",
        impact: "12% of checkout requests failing in us-east",
        timeline: &[
            (
                "2026-06-30T21:14:00Z",
                "Incident declared",
                "Paging monitor: checkout-api 5xx > 5% for 10m",
            ),
            (
                "2026-06-30T21:19:00Z",
                "Commander assigned",
                "Priya Raman took command",
            ),
            (
                "2026-06-30T21:31:00Z",
                "Suspect identified",
                "Deploy 8f31c2 correlates with error onset",
            ),
        ],
    },
    Incident {
        id: "INC-2416",
        title: "Search indexing lag above 30 minutes",
        service: "search-indexer",
        severity: Severity::Sev2,
        status: Status::Investigating,
        commander: "Marcus Webb",
        started_at: "2026-06-30T19:42:00Z",
        impact: "New listings not searchable; stale results served",
        timeline: &[
            (
                "2026-06-30T19:42:00Z",
                "Incident declared",
                "Indexing lag alarm crossed 30m threshold",
            ),
            (
                "2026-06-30T20:05:00Z",
                "Mitigation attempted",
                "Doubled indexer worker pool; lag still climbing",
            ),
        ],
    },
    Incident {
        id: "INC-2415",
        title: "Webhook delivery retries exhausting queue",
        service: "webhooks",
        severity: Severity::Sev3,
        status: Status::Investigating,
        commander: "Ana Duarte",
        started_at: "2026-06-30T18:20:00Z",
        impact: "Third-party webhook delivery delayed up to 15m",
        timeline: &[(
            "2026-06-30T18:20:00Z",
            "Incident declared",
            "Queue depth alarm on webhook-delivery",
        )],
    },
    Incident {
        id: "INC-2414",
        title: "Payments settlement job stalled",
        service: "payments",
        severity: Severity::Sev1,
        status: Status::Mitigated,
        commander: "Priya Raman",
        started_at: "2026-06-30T14:03:00Z",
        impact: "Settlement batch delayed; no customer-visible impact",
        timeline: &[
            (
                "2026-06-30T14:03:00Z",
                "Incident declared",
                "Settlement job heartbeat missed twice",
            ),
            (
                "2026-06-30T14:26:00Z",
                "Mitigated",
                "Job restarted on standby worker; batch draining",
            ),
        ],
    },
    Incident {
        id: "INC-2413",
        title: "CDN cache hit ratio degraded in eu-west",
        service: "edge-cdn",
        severity: Severity::Sev2,
        status: Status::Mitigated,
        commander: "Tom Okafor",
        started_at: "2026-06-30T11:47:00Z",
        impact: "Origin load 3x baseline; p95 latency +180ms in EU",
        timeline: &[
            (
                "2026-06-30T11:47:00Z",
                "Incident declared",
                "Cache hit ratio dropped below 80%",
            ),
            (
                "2026-06-30T12:12:00Z",
                "Mitigated",
                "Rolled back cache-key config change",
            ),
        ],
    },
    Incident {
        id: "INC-2412",
        title: "Login rate limiting misfiring for SSO users",
        service: "auth",
        severity: Severity::Sev2,
        status: Status::Resolved,
        commander: "Ana Duarte",
        started_at: "2026-06-29T22:31:00Z",
        impact: "SSO users intermittently blocked at login",
        timeline: &[
            (
                "2026-06-29T22:31:00Z",
                "Incident declared",
                "Support surge: SSO login failures",
            ),
            (
                "2026-06-29T23:02:00Z",
                "Mitigated",
                "Raised limiter threshold for SSO IdP ranges",
            ),
            (
                "2026-06-30T09:15:00Z",
                "Resolved",
                "Limiter keying fixed to per-user; monitors green 8h",
            ),
        ],
    },
    Incident {
        id: "INC-2411",
        title: "Notification digests sent twice",
        service: "notifications",
        severity: Severity::Sev3,
        status: Status::Resolved,
        commander: "Marcus Webb",
        started_at: "2026-06-29T08:12:00Z",
        impact: "Duplicate daily digest for ~40k users",
        timeline: &[
            (
                "2026-06-29T08:12:00Z",
                "Incident declared",
                "Duplicate-send reports from support",
            ),
            (
                "2026-06-29T10:40:00Z",
                "Resolved",
                "Dedup key restored in scheduler; backfill verified",
            ),
        ],
    },
];

const SERVICE_VALUES: [&str; 7] = [
    "checkout-api",
    "search-indexer",
    "webhooks",
    "payments",
    "edge-cdn",
    "auth",
    "notifications",
];

/// Upstream `fieldDefs`, through `usePowerSearchConfig`.
fn power_search_config() -> PowerSearchConfigured {
    create_power_search_config(
        [
            FieldDefinition::new("title", FieldKind::String).label("Title"),
            FieldDefinition::new("service", FieldKind::Enum)
                .label("Service")
                .enum_values(SERVICE_VALUES.iter().map(|v| EnumItem::new(*v, *v))),
            FieldDefinition::new("severity", FieldKind::Enum)
                .label("Severity")
                .enum_values([
                    EnumItem::new("sev1", "SEV1"),
                    EnumItem::new("sev2", "SEV2"),
                    EnumItem::new("sev3", "SEV3"),
                ]),
            FieldDefinition::new("commander", FieldKind::String).label("Commander"),
        ],
        Some("Incidents"),
    )
}

fn timestamp(id: String, at: &'static str, format: TimestampFormat) -> Timestamp {
    Timestamp::new(ElementId::Name(id.into()), TimestampValue::Iso(at.into())).format(format)
}

/// The console's state.
pub struct IncidentConsole {
    incidents: Vec<Incident>,
    status_filter: SharedString,
    sheet_open: bool,
    filters: Vec<PowerSearchFilter>,
    selected_id: Option<&'static str>,
    was_narrow: Option<bool>,
    search: Rc<PowerSearchConfigured>,
}

impl IncidentConsole {
    /// Upstream `IncidentRows`.
    fn rows(
        &self,
        visible: &[Incident],
        selected: Option<&'static str>,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let groups: Vec<(Status, Vec<&Incident>)> = Status::ORDER
            .iter()
            .map(|status| {
                (
                    *status,
                    visible
                        .iter()
                        .filter(|i| i.status == *status)
                        .collect::<Vec<_>>(),
                )
            })
            .filter(|(_, items)| !items.is_empty())
            .collect();
        if groups.is_empty() {
            return EmptyState::new("No matching incidents")
                .description("Adjust the status filter or clear search filters.")
                .icon(icon(outline::NOTIFICATION_ACTIVE).size(IconSize::Lg))
                .into_any_element();
        }
        let this = cx.entity();
        Stack::vertical()
            .gap(SpacingStep::S0)
            .children(groups.into_iter().map(|(status, items)| {
                Stack::vertical()
                    .id(ElementId::Name(
                        format!("incident-console-group-{}", status.key()).into(),
                    ))
                    .gap(SpacingStep::S0)
                    .child(GroupHeader {
                        status,
                        count: items.len(),
                    })
                    .child(
                        List::new(ElementId::Name(
                            format!("incident-console-list-{}", status.key()).into(),
                        ))
                        .density(rustryx::components::item::ItemDensity::Compact)
                        .dividers(true)
                        .children(items.into_iter().map(|incident| {
                            let this = this.clone();
                            let id = incident.id;
                            ListItem::new(
                                ElementId::Name(format!("incident-console-row-{id}").into()),
                                incident.title,
                            )
                            .description(format!(
                                "{} \u{b7} {} \u{b7} {}",
                                incident.id, incident.service, incident.impact
                            ))
                            .start_content(
                                StatusDot::new(
                                    ElementId::Name(format!("incident-console-dot-{id}").into()),
                                    incident.severity.dot(),
                                    incident.severity.label(),
                                )
                                .pulsing(
                                    incident.severity == Severity::Sev1
                                        && incident.status == Status::Investigating,
                                ),
                            )
                            .end_content(
                                Stack::horizontal()
                                    .gap(SpacingStep::S3)
                                    .v_align(StackAlign::Center)
                                    // The group header already names the status, so a narrow
                                    // row gives the title the token's width.
                                    .when(!narrow, |el| {
                                        el.child(
                                            Token::new(
                                                ElementId::Name(
                                                    format!("incident-console-token-{id}").into(),
                                                ),
                                                incident.status.label(),
                                            )
                                            .size(ElementSize::Sm)
                                            .color(incident.status.token()),
                                        )
                                    })
                                    .child(
                                        timestamp(
                                            format!("incident-console-started-{id}"),
                                            incident.started_at,
                                            TimestampFormat::DateTime,
                                        )
                                        .color(TextColor::Secondary),
                                    ),
                            )
                            .on_click(move |_, _, cx| {
                                this.update(cx, |s, cx| {
                                    // Upstream `selectIncident`.
                                    s.selected_id = Some(id);
                                    if s.was_narrow == Some(true) {
                                        s.sheet_open = true;
                                    }
                                    cx.notify();
                                })
                            })
                            .selected(selected == Some(id))
                        })),
                    )
            }))
            .into_any_element()
    }

    /// Upstream `IncidentInspector`.
    fn inspector(&self, incident: &Incident, padded: bool, cx: &mut Context<Self>) -> Stack {
        let id = incident.id;
        let advance = cx.listener(
            move |this: &mut IncidentConsole, _: &gpui::ClickEvent, _, cx| {
                for i in &mut this.incidents {
                    if i.id == id {
                        i.status = i.status.next();
                    }
                }
                cx.notify();
            },
        );
        let stack = Stack::vertical().gap(SpacingStep::S4);
        let stack = if padded {
            stack.padding(SpacingStep::S4).h_full()
        } else {
            stack
        };
        stack
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(StatusDot::new(ElementId::Name(format!("incident-console-inspector-dot-{id}").into()), incident.severity.dot(), incident.severity.label()))
                            .child(Text::new(incident.id).text_type(TextType::Supporting).color(TextColor::Secondary))
                            .child(
                                Token::new(ElementId::Name(format!("incident-console-inspector-token-{id}").into()), incident.status.label())
                                    .size(ElementSize::Sm)
                                    .color(incident.status.token()),
                            ),
                    )
                    .child(Heading::new(HeadingLevel::H2, incident.title)),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .child(Button::new("incident-console-advance", incident.status.next_action()).size(ElementSize::Sm).on_click(advance))
                    .child(
                        Button::new("incident-console-escalate", "Escalate")
                            .variant(ButtonVariant::Secondary)
                            .size(ElementSize::Sm)
                            .on_click(move |_, window, cx| {
                                // Demo only: replace this toast with the call that performs the action.
                                show_toast(
                                    ToastOptions::new(format!("Demo: escalating {id} to the next on-call tier would start here"))
                                        .unique_id(format!("escalate-{id}")),
                                    window,
                                    cx,
                                );
                            }),
                    ),
            )
            .child(Divider::new())
            .child(
                MetadataList::new("incident-console-details")
                    .columns(MetadataColumns::Single)
                    .label_position(MetadataLabelPosition::Start)
                    .label_width(px(96.))
                    .child(MetadataListItem::new("Service", Text::new(incident.service).text_type(TextType::Body)))
                    .child(MetadataListItem::new("Severity", Text::new(incident.severity.label()).text_type(TextType::Body)))
                    .child(MetadataListItem::new("Commander", Text::new(incident.commander).text_type(TextType::Body)))
                    .child(MetadataListItem::new("Started", timestamp(format!("incident-console-inspector-started-{id}"), incident.started_at, TimestampFormat::DateTime)))
                    .child(MetadataListItem::new("Impact", Text::new(incident.impact).text_type(TextType::Body))),
            )
            .child(Divider::new())
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(Heading::new(HeadingLevel::H3, "Timeline"))
                    .child(List::new("incident-console-timeline").density(rustryx::components::item::ItemDensity::Compact).children(
                        incident.timeline.iter().map(|(at, label, detail)| {
                            ListItem::new(ElementId::Name(format!("incident-console-event-{at}-{label}").into()), *label)
                                .description(*detail)
                                .end_content(timestamp(format!("incident-console-event-time-{at}-{label}"), at, TimestampFormat::Time).color(TextColor::Secondary))
                        }),
                    )),
            )
    }
}

/// The muted header above a status group: its label and count.
#[derive(IntoElement)]
struct GroupHeader {
    status: Status,
    count: usize,
}

impl gpui::RenderOnce for GroupHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Center)
            .px(t.spacing.s3)
            .py(t.spacing.s2)
            .bg(t.color.background_muted)
            .child(
                Text::new(self.status.label())
                    .text_type(TextType::Label)
                    .color(TextColor::Secondary),
            )
            .child(
                Text::new(self.count.to_string())
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            )
    }
}

impl Render for IncidentConsole {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        // The inspector hides at 1024 px and below, so the rows keep their full width.
        let narrow = max_width(1024., cx);
        // The sheet exists only on a narrow screen: widening closes it.
        if self.was_narrow != Some(narrow) {
            if self.was_narrow.is_some() && !narrow {
                self.sheet_open = false;
            }
            self.was_narrow = Some(narrow);
        }
        let inspector_panel = use_resizable(
            "incident-console-inspector",
            UseResizable::new()
                .default_size(380.)
                .min_size(320.)
                .max_size(480.),
            window,
            cx,
        );
        let searched = self.search.apply_filters(&self.filters, &self.incidents);
        let visible: Vec<Incident> = if self.status_filter == "all" {
            searched
        } else {
            searched
                .into_iter()
                .filter(|i| self.status_filter == i.status.key())
                .collect()
        };
        // The selection comes from the full list, so moving an incident out of the filtered
        // view keeps its details open.
        let selected = self
            .selected_id
            .and_then(|id| self.incidents.iter().find(|i| i.id == id))
            .cloned();
        let open_count = self
            .incidents
            .iter()
            .filter(|i| i.status == Status::Investigating)
            .count();
        let row_selected = if narrow && !self.sheet_open {
            None
        } else {
            selected.as_ref().map(|i| i.id)
        };
        let rows = self.rows(&visible, row_selected, narrow, cx);
        let header = LayoutHeader::new().has_divider(true).child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(Heading::new(HeadingLevel::H1, "Incidents"))
                            .child(
                                Text::new(format!("{open_count} investigating"))
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    ),
                )
                .child(
                    SegmentedControl::new(
                        "incident-console-status",
                        "Filter by status",
                        self.status_filter.clone(),
                    )
                    .on_change({
                        let this = this.clone();
                        move |v, _, cx| {
                            this.update(cx, |s, cx| {
                                s.status_filter = v;
                                cx.notify();
                            })
                        }
                    })
                    .size(ElementSize::Sm)
                    .item(SegmentedControlItem::new("all", "All"))
                    .item(SegmentedControlItem::new("investigating", "Investigating"))
                    .item(SegmentedControlItem::new("mitigated", "Mitigated"))
                    .item(SegmentedControlItem::new("resolved", "Resolved")),
                )
                .child(
                    Button::new("incident-console-declare", "Declare incident")
                        .icon(icon(outline::ADD).size(IconSize::Sm))
                        .size(ElementSize::Sm)
                        .on_click(|_, window, cx| {
                            // Demo only: replace this toast with the call that performs the action.
                            show_toast(
                                ToastOptions::new("Demo: declaring an incident would open here")
                                    .unique_id("declare-incident"),
                                window,
                                cx,
                            );
                        }),
                ),
        );
        let count = visible.len();
        let search = PowerSearch::new(
            "incident-console-search",
            Rc::new(self.search.config.clone()),
            self.filters.clone(),
            {
                let this = this.clone();
                move |filters, _, _, _, cx| {
                    this.update(cx, |s, cx| {
                        s.filters = filters;
                        cx.notify();
                    })
                }
            },
        )
        .placeholder("Search incidents...")
        .result_count(count);
        let sheet = selected.as_ref().filter(|_| narrow).map(|incident| {
            let this = this.clone();
            BottomSheet::new("incident-console-sheet", self.sheet_open, incident.title)
                .on_open_change(move |open, _, cx| {
                    this.update(cx, |s, cx| {
                        s.sheet_open = open;
                        cx.notify();
                    })
                })
                .padding(SpacingStep::S4)
                .child(self.inspector(incident, false, cx))
        });
        let mut layout =
            Layout::new()
                .height(LayoutHeight::Fill)
                .header(header)
                .content(
                    LayoutContent::new("incident-console-content")
                        .role(Role::Main)
                        .padding(SpacingStep::S0)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .h_full()
                                .min_h_0()
                                .child(Stack::horizontal().p(t.spacing.s3).child(
                                    StackItem::new().size(StackItemSize::Fill).child(search),
                                ))
                                .child(
                                    StackItem::new()
                                        .id("incident-console-rows")
                                        .size(StackItemSize::Fill)
                                        .min_h_0()
                                        .scrollable(true)
                                        .child(rows),
                                ),
                        )
                        .children(sheet),
                );
        if !narrow {
            let panel = LayoutPanel::new("incident-console-panel")
                .width(px(inspector_panel.size))
                .padding(SpacingStep::S0)
                .role(Role::Complementary)
                .label("Incident details")
                .child(match &selected {
                    Some(incident) => self.inspector(incident, true, cx).into_any_element(),
                    None => EmptyState::new("No incident selected")
                        .description("Select an incident to see details and timeline.")
                        .icon(icon(outline::NOTIFICATION_ACTIVE).size(IconSize::Lg))
                        .compact(true)
                        .into_any_element(),
                });
            layout = layout.end(
                div()
                    .flex()
                    .h_full()
                    .child(
                        ResizeHandle::new("incident-console-resize")
                            .direction(ResizeDirection::Horizontal)
                            .divider(true)
                            .always_visible(false)
                            .resizable(&inspector_panel)
                            .label("Resize inspector"),
                    )
                    .child(panel),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-incident-console", cx, |_, _| IncidentConsole {
            incidents: INCIDENTS.to_vec(),
            status_filter: "all".into(),
            sheet_open: false,
            filters: Vec::new(),
            selected_id: Some(INCIDENTS[0].id),
            was_narrow: None,
            search: Rc::new(power_search_config()),
        })
        .into_any_element()
}
