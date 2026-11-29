//! Upstream template `table-filter` ("Filterable Table"): a service-jobs table with a
//! filter bar (a search, an Upcoming preset, status, customer and technician
//! multi-selectors, a priority selector and a quote range, folding into "+N" when space
//! runs out) or PowerSearch, saved views with create and edit dialogs, view options
//! (columns shown, hidden and reordered by drag or keyboard, density, sticky columns,
//! grouping), rows that load in batches as the list scrolls (skeleton rows while a batch
//! loads), selection with bulk edit, and a job detail panel (a bottom sheet on a compact
//! screen, where the view options become a sheet too).

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Context, ElementId, Entity, IntoElement,
    KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, Role,
    SharedString, Styled, Window, canvas, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant, IconButton, ToggleButton};
use rustryx::components::choice::{RadioList, RadioListItem};
use rustryx::components::complex_selector::ComplexSelector;
use rustryx::components::containers::{EmptyState, Section, SectionVariant};
use rustryx::components::feedback::ProgressBar;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextInput;
use rustryx::components::item::{Item, ItemAlign, ItemDensity};
use rustryx::components::layout::{
    AspectRatio, Divider, Layout, LayoutContent, LayoutHeader, LayoutHeight, LayoutPanel,
    SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::link::Link;
use rustryx::components::list::{List, ListItem};
use rustryx::components::metadata::{
    MetadataColumns, MetadataLabelPosition, MetadataList, MetadataListItem,
};
use rustryx::components::multi_selector::{MultiSelector, TriggerDisplay};
use rustryx::components::overflow::{OverflowBehavior, OverflowItem, OverflowList};
use rustryx::components::overlay::{
    BottomSheet, Dialog, DialogHeader, DialogPurpose, Popover, SheetHeight,
};
use rustryx::components::power_search::{
    EnumItem, FieldDefinition, FieldKind, FilterRow, FilterValue, PowerSearch,
    PowerSearchConfigured, PowerSearchFilter, RowValue, create_power_search_config,
};
use rustryx::components::resizable::{ResizeHandle, UseResizable, use_resizable};
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::slider::{Slider, SliderValue, ValueDisplay};
use rustryx::components::status::{
    Badge, BadgeVariant, Skeleton, SkeletonRadius, StatusDot, StatusDotVariant,
};
use rustryx::components::table::{
    BodyRowProps, GroupedRowsConfig, RowKind, SELECTION_COLUMN_KEY, SelectionStateConfig,
    SortDirection, SortEntry, Table, TableColumn, TableColumnAlign, TableDensity, TableDividers,
    TableItem, TablePlugin, TableRecord, TableRowContext, TableSortable, TableTextOverflow,
    TableValue, TableVerticalAlign, pixel, proportional_min, use_table_grouped_rows,
    use_table_selection_state, use_table_sticky_columns,
};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::components::token::Token;
use rustryx::i18n::Direction;
use rustryx::prelude::{ElementSize, LogicalStyled};
use rustryx::primitives::announce::{Politeness, announce};
use rustryx::primitives::{LayerAlign, Placement};

use super::icons::{icon, lucide};
use super::kit::{locale_int, toast};
use super::table_tree::locale_cmp;
use super::{container_width, max_width};

/// Upstream `JobStatus`, in `STATUS_META`'s order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Status {
    Scheduled,
    InProgress,
    OnHold,
    Overdue,
    Completed,
}

impl Status {
    const ALL: [Status; 5] = [
        Status::Scheduled,
        Status::InProgress,
        Status::OnHold,
        Status::Overdue,
        Status::Completed,
    ];

    /// The stored value, the label and the badge (upstream `STATUS_META`).
    fn meta(self) -> (&'static str, &'static str, BadgeVariant) {
        match self {
            Status::Scheduled => ("scheduled", "Scheduled", BadgeVariant::Blue),
            Status::InProgress => ("in_progress", "In progress", BadgeVariant::Teal),
            Status::OnHold => ("on_hold", "On hold", BadgeVariant::Neutral),
            Status::Overdue => ("overdue", "Overdue", BadgeVariant::Red),
            Status::Completed => ("completed", "Completed", BadgeVariant::Green),
        }
    }

    fn key(self) -> &'static str {
        self.meta().0
    }

    fn label(self) -> &'static str {
        self.meta().1
    }

    /// Upstream `NEXT_ACTION`.
    fn next_action(self) -> &'static str {
        match self {
            Status::Scheduled => "Dispatch technician",
            Status::InProgress => "Mark complete",
            Status::OnHold => "Check parts order",
            Status::Overdue => "Reschedule",
            Status::Completed => "Create follow-up",
        }
    }

    /// Upstream `SORT_RANKS.status`.
    fn rank(self) -> usize {
        match self {
            Status::Overdue => 0,
            Status::OnHold => 1,
            Status::InProgress => 2,
            Status::Scheduled => 3,
            Status::Completed => 4,
        }
    }

    fn badge(self) -> Badge {
        Badge::new(self.label()).variant(self.meta().2)
    }
}

/// Upstream `Priority`, in `PRIORITY_META`'s order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Priority {
    Urgent,
    High,
    Normal,
}

impl Priority {
    const ALL: [Priority; 3] = [Priority::Urgent, Priority::High, Priority::Normal];

    /// The stored value, the label and the dot (upstream `PRIORITY_META`).
    fn meta(self) -> (&'static str, &'static str, StatusDotVariant) {
        match self {
            Priority::Urgent => ("urgent", "Urgent", StatusDotVariant::Error),
            Priority::High => ("high", "High", StatusDotVariant::Warning),
            Priority::Normal => ("normal", "Normal", StatusDotVariant::Neutral),
        }
    }

    fn key(self) -> &'static str {
        self.meta().0
    }

    fn label(self) -> &'static str {
        self.meta().1
    }

    /// Upstream `SORT_RANKS.priority`.
    fn rank(self) -> usize {
        match self {
            Priority::Urgent => 0,
            Priority::High => 1,
            Priority::Normal => 2,
        }
    }
}

/// Upstream `SeedJob`.
struct SeedJob {
    id: &'static str,
    summary: &'static str,
    customer: &'static str,
    address: &'static str,
    technician: &'static str,
    status: Status,
    priority: Priority,
    scheduled_at: &'static str,
    quoted: f64,
    equipment: &'static str,
}

/// Upstream `seedJobs`: one cycle of authored jobs; the page repeats it four times
/// further back in time.
static SEED_JOBS: [SeedJob; 25] = [
    SeedJob {
        id: "SJ-2148",
        summary: "No cooling \u{2014} rooftop unit 3",
        customer: "Harborview Grand Hotel",
        address: "1200 Harbor Blvd, Bayside",
        technician: "Luis Camarena",
        status: Status::InProgress,
        priority: Priority::Urgent,
        scheduled_at: "2026-07-02T08:00:00Z",
        quoted: 1480.,
        equipment: "Trane RTU-3, 25-ton (2019)",
    },
    SeedJob {
        id: "SJ-2147",
        summary: "Quarterly preventive maintenance",
        customer: "Northgate Dental Group",
        address: "88 Northgate Mall, Suite 210",
        technician: "Dana Whitfield",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-02T10:30:00Z",
        quoted: 420.,
        equipment: "Carrier split system, 5-ton",
    },
    SeedJob {
        id: "SJ-2146",
        summary: "Walk-in freezer overshooting setpoint",
        customer: "Beacon Street Bistro",
        address: "412 Beacon St",
        technician: "Marcus Osei",
        status: Status::OnHold,
        priority: Priority::High,
        scheduled_at: "2026-07-01T13:00:00Z",
        quoted: 2150.,
        equipment: "Kolpak walk-in, Copeland compressor",
    },
    SeedJob {
        id: "SJ-2145",
        summary: "Thermostat replacement, suite 400",
        customer: "Pinnacle Property Mgmt",
        address: "500 Commerce Tower, Floor 4",
        technician: "Dana Whitfield",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-02T14:00:00Z",
        quoted: 310.,
        equipment: "Honeywell T6 Pro (2 units)",
    },
    SeedJob {
        id: "SJ-2144",
        summary: "Boiler pilot fails to stay lit",
        customer: "Elm & 5th Lofts",
        address: "501 Elm St",
        technician: "Luis Camarena",
        status: Status::Overdue,
        priority: Priority::High,
        scheduled_at: "2026-07-01T09:00:00Z",
        quoted: 760.,
        equipment: "Weil-McLain CGa boiler (2011)",
    },
    SeedJob {
        id: "SJ-2143",
        summary: "Condenser coil cleaning",
        customer: "Riverside Athletic Club",
        address: "9 Riverside Way",
        technician: "Priya Raman",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-03T07:30:00Z",
        quoted: 540.,
        equipment: "Lennox RTU, 20-ton (2018)",
    },
    SeedJob {
        id: "SJ-2142",
        summary: "Intermittent short cycling",
        customer: "Harborview Grand Hotel",
        address: "1200 Harbor Blvd, Bayside",
        technician: "Marcus Osei",
        status: Status::OnHold,
        priority: Priority::High,
        scheduled_at: "2026-07-01T15:30:00Z",
        quoted: 890.,
        equipment: "Trane RTU-1, 25-ton (2019)",
    },
    SeedJob {
        id: "SJ-2141",
        summary: "Emergency steam leak, basement",
        customer: "Elm & 5th Lofts",
        address: "501 Elm St",
        technician: "Priya Raman",
        status: Status::InProgress,
        priority: Priority::Urgent,
        scheduled_at: "2026-07-01T06:00:00Z",
        quoted: 3200.,
        equipment: "Weil-McLain CGa boiler (2011)",
    },
    SeedJob {
        id: "SJ-2140",
        summary: "Annual fire damper inspection",
        customer: "Pinnacle Property Mgmt",
        address: "500 Commerce Tower, Floor 4",
        technician: "Dana Whitfield",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-06T09:00:00Z",
        quoted: 1250.,
        equipment: "Building-wide duct network",
    },
    SeedJob {
        id: "SJ-2139",
        summary: "Ice machine not producing",
        customer: "Beacon Street Bistro",
        address: "412 Beacon St",
        technician: "Luis Camarena",
        status: Status::Overdue,
        priority: Priority::Urgent,
        scheduled_at: "2026-06-30T11:00:00Z",
        quoted: 680.,
        equipment: "Hoshizaki KM-660, air cooled",
    },
    SeedJob {
        id: "SJ-2138",
        summary: "Makeup air unit rebalancing",
        customer: "Northgate Dental Group",
        address: "88 Northgate Mall, Suite 210",
        technician: "Priya Raman",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-07T13:00:00Z",
        quoted: 495.,
        equipment: "Greenheck MAU, 4000 CFM",
    },
    SeedJob {
        id: "SJ-2137",
        summary: "Chiller low refrigerant alarm",
        customer: "Summit Medical Plaza",
        address: "77 Summit Ridge Rd",
        technician: "Marcus Osei",
        status: Status::InProgress,
        priority: Priority::Urgent,
        scheduled_at: "2026-07-01T08:30:00Z",
        quoted: 4100.,
        equipment: "Daikin air-cooled chiller, 80-ton",
    },
    SeedJob {
        id: "SJ-2136",
        summary: "VAV box actuator replacement",
        customer: "Summit Medical Plaza",
        address: "77 Summit Ridge Rd",
        technician: "Dana Whitfield",
        status: Status::Scheduled,
        priority: Priority::High,
        scheduled_at: "2026-07-03T10:00:00Z",
        quoted: 720.,
        equipment: "Titus VAV, zones 12\u{2013}15",
    },
    SeedJob {
        id: "SJ-2135",
        summary: "Exhaust fan bearing noise",
        customer: "Riverside Athletic Club",
        address: "9 Riverside Way",
        technician: "Luis Camarena",
        status: Status::OnHold,
        priority: Priority::Normal,
        scheduled_at: "2026-06-30T14:30:00Z",
        quoted: 380.,
        equipment: "Greenheck exhaust fan, pool deck",
    },
    SeedJob {
        id: "SJ-2134",
        summary: "Humidifier control board fault",
        customer: "Summit Medical Plaza",
        address: "77 Summit Ridge Rd",
        technician: "Priya Raman",
        status: Status::Overdue,
        priority: Priority::High,
        scheduled_at: "2026-06-29T09:30:00Z",
        quoted: 1340.,
        equipment: "DriSteem steam humidifier",
    },
    SeedJob {
        id: "SJ-2133",
        summary: "Rooftop economizer stuck closed",
        customer: "Northgate Dental Group",
        address: "88 Northgate Mall, Suite 210",
        technician: "Marcus Osei",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-08T08:00:00Z",
        quoted: 610.,
        equipment: "Carrier split system, 5-ton",
    },
    SeedJob {
        id: "SJ-2132",
        summary: "Hot water recirculation pump seized",
        customer: "Elm & 5th Lofts",
        address: "501 Elm St",
        technician: "Dana Whitfield",
        status: Status::InProgress,
        priority: Priority::High,
        scheduled_at: "2026-07-01T12:00:00Z",
        quoted: 950.,
        equipment: "Taco 007 circulator",
    },
    SeedJob {
        id: "SJ-2131",
        summary: "Split system quote, new tenant build",
        customer: "Pinnacle Property Mgmt",
        address: "500 Commerce Tower, Floor 4",
        technician: "Priya Raman",
        status: Status::Scheduled,
        priority: Priority::Normal,
        scheduled_at: "2026-07-09T11:00:00Z",
        quoted: 8600.,
        equipment: "Proposed: Mitsubishi VRF, 6 zones",
    },
    SeedJob {
        id: "SJ-2101",
        summary: "Compressor contactor replacement",
        customer: "Harborview Grand Hotel",
        address: "1200 Harbor Blvd, Bayside",
        technician: "Marcus Osei",
        status: Status::Completed,
        priority: Priority::High,
        scheduled_at: "2026-06-24T09:00:00Z",
        quoted: 640.,
        equipment: "Trane RTU-3, 25-ton (2019)",
    },
    SeedJob {
        id: "SJ-2095",
        summary: "Pool dehumidifier service",
        customer: "Riverside Athletic Club",
        address: "9 Riverside Way",
        technician: "Dana Whitfield",
        status: Status::Completed,
        priority: Priority::Normal,
        scheduled_at: "2026-06-22T08:00:00Z",
        quoted: 720.,
        equipment: "Seresco NP series dehumidifier",
    },
    SeedJob {
        id: "SJ-2088",
        summary: "Refrigerant leak diagnostic",
        customer: "Beacon Street Bistro",
        address: "412 Beacon St",
        technician: "Luis Camarena",
        status: Status::Completed,
        priority: Priority::Normal,
        scheduled_at: "2026-06-18T11:00:00Z",
        quoted: 390.,
        equipment: "Kolpak walk-in, Copeland compressor",
    },
    SeedJob {
        id: "SJ-2081",
        summary: "Chiller annual certification",
        customer: "Summit Medical Plaza",
        address: "77 Summit Ridge Rd",
        technician: "Priya Raman",
        status: Status::Completed,
        priority: Priority::High,
        scheduled_at: "2026-06-15T07:00:00Z",
        quoted: 2450.,
        equipment: "Daikin air-cooled chiller, 80-ton",
    },
    SeedJob {
        id: "SJ-2067",
        summary: "RTU belt and filter service",
        customer: "Pinnacle Property Mgmt",
        address: "500 Commerce Tower, Floor 4",
        technician: "Dana Whitfield",
        status: Status::Completed,
        priority: Priority::Normal,
        scheduled_at: "2026-06-12T08:30:00Z",
        quoted: 280.,
        equipment: "York RTU, 15-ton (2016)",
    },
    SeedJob {
        id: "SJ-2044",
        summary: "Cooling tower fan bearing replacement",
        customer: "Harborview Grand Hotel",
        address: "1200 Harbor Blvd, Bayside",
        technician: "Marcus Osei",
        status: Status::Completed,
        priority: Priority::High,
        scheduled_at: "2026-05-28T07:30:00Z",
        quoted: 1120.,
        equipment: "BAC cooling tower, cell 2",
    },
    SeedJob {
        id: "SJ-2019",
        summary: "Spring maintenance visit",
        customer: "Northgate Dental Group",
        address: "88 Northgate Mall, Suite 210",
        technician: "Dana Whitfield",
        status: Status::Completed,
        priority: Priority::Normal,
        scheduled_at: "2026-04-15T10:00:00Z",
        quoted: 420.,
        equipment: "Carrier split system, 5-ton",
    },
];

/// Upstream `ServiceJob`: a seed shifted in time, its status re-read for the date.
#[derive(Clone, Debug, PartialEq)]
struct Job {
    id: SharedString,
    summary: &'static str,
    customer: &'static str,
    address: &'static str,
    technician: &'static str,
    status: Status,
    priority: Priority,
    /// Upstream `scheduledOn` (ms since the epoch) and `scheduledAt` (its ISO text).
    scheduled_ms: f64,
    scheduled_at: SharedString,
    quoted: f64,
    equipment: &'static str,
}

impl TableRecord for Job {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.clone().into(),
            "summary" => self.summary.into(),
            "customer" => self.customer.into(),
            "technician" => self.technician.into(),
            "scheduledAt" => self.scheduled_at.clone().into(),
            _ => TableValue::Null,
        }
    }
}

impl FilterRow for Job {
    fn value(&self, field: &str) -> Option<RowValue> {
        Some(match field {
            "summary" => RowValue::String(self.summary.into()),
            "customer" => RowValue::String(self.customer.into()),
            "technician" => RowValue::String(self.technician.into()),
            "status" => RowValue::String(self.status.key().into()),
            "priority" => RowValue::String(self.priority.key().into()),
            "quoted" => RowValue::Number(self.quoted),
            "scheduledOn" => RowValue::Date((self.scheduled_ms / 1000.).floor() as i64),
            _ => return None,
        })
    }
}

/// Upstream `DAY_MS`.
const DAY_MS: f64 = 86_400_000.;

/// Days from 1970-01-01 to a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day count: (year, month 1-12, day).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `Date.parse` of the seeds' `YYYY-MM-DDTHH:MM:SSZ`.
fn parse_iso(iso: &str) -> f64 {
    let n = |from: usize, to: usize| {
        iso.get(from..to)
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let days = days_from_civil(n(0, 4), n(5, 7), n(8, 10));
    ((days * 86_400 + n(11, 13) * 3600 + n(14, 16) * 60 + n(17, 19)) * 1000) as f64
}

/// A time's UTC parts: (year, month 1-12, day, hours, minutes, seconds, ms).
fn utc_parts(ms: f64) -> (i64, i64, i64, i64, i64, i64, i64) {
    let ms = ms as i64;
    let (days, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil_from_days(days);
    (
        y,
        m,
        d,
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000,
    )
}

/// `Date.prototype.toISOString`.
fn to_iso(ms: f64) -> String {
    let (y, mo, d, h, mi, s, milli) = utc_parts(ms);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{milli:03}Z")
}

/// Upstream `MONTHS`.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Upstream `formatTime`: `9:05am` in UTC.
fn format_time(ms: f64) -> String {
    let (_, _, _, hours, minutes, _, _) = utc_parts(ms);
    let suffix = if hours < 12 { "am" } else { "pm" };
    let hour12 = if hours % 12 == 0 { 12 } else { hours % 12 };
    format!("{hour12}:{minutes:02}{suffix}")
}

/// Upstream `formatDate`: `Jul 2`, or `Jul 2, 2026` with the year, in UTC.
fn format_date(ms: f64, with_year: bool) -> String {
    let (y, m, d, _, _, _, _) = utc_parts(ms);
    let base = format!("{} {d}", MONTHS[(m - 1) as usize]);
    if with_year {
        format!("{base}, {y}")
    } else {
        base
    }
}

/// Upstream `formatScheduled`.
fn format_scheduled(ms: f64) -> String {
    format!("{}, {}", format_date(ms, false), format_time(ms))
}

/// Upstream `formatMoney`: whole dollars with separators.
fn format_money(amount: f64) -> String {
    let mut text = String::from("$");
    text.push_str(&locale_int(amount.round() as i64));
    text
}

/// Upstream `statusForDate`: a job ahead is scheduled; one behind that never ran is
/// overdue (recent) or completed; an old one in progress has completed.
fn status_for_date(authored: Status, when: f64, now: f64) -> Status {
    if when > now {
        return Status::Scheduled;
    }
    let recent = when > now - 45. * DAY_MS;
    match authored {
        Status::Scheduled if recent => Status::Overdue,
        Status::Scheduled => Status::Completed,
        Status::InProgress if !recent => Status::Completed,
        other => other,
    }
}

/// Upstream `allJobs`: five cycles of the seeds, the newest three weeks past `now`, each
/// older cycle 37 days (and a spread) further back.
fn all_jobs(now: f64) -> Vec<Job> {
    let latest = SEED_JOBS
        .iter()
        .map(|j| parse_iso(j.scheduled_at))
        .fold(f64::MIN, f64::max);
    let shift = now + 21. * DAY_MS - latest;
    let count = SEED_JOBS.len();
    (0..5)
        .flat_map(|cycle| {
            SEED_JOBS.iter().enumerate().map(move |(index, job)| {
                let cycle_days = if cycle == 0 {
                    0
                } else {
                    cycle * 37 + (index * 13) % 29
                };
                let when = parse_iso(job.scheduled_at) + shift - cycle_days as f64 * DAY_MS;
                Job {
                    id: if cycle == 0 {
                        job.id.into()
                    } else {
                        format!("SJ-{}", 1999 - (cycle - 1) * count - index).into()
                    },
                    summary: job.summary,
                    customer: job.customer,
                    address: job.address,
                    technician: job.technician,
                    status: status_for_date(job.status, when, now),
                    priority: job.priority,
                    scheduled_ms: when,
                    scheduled_at: to_iso(when).into(),
                    quoted: if cycle == 0 {
                        job.quoted
                    } else {
                        job.quoted + ((index * 17) % 9) as f64 * 10.
                    },
                    equipment: job.equipment,
                }
            })
        })
        .collect()
}

/// Upstream's derived lists: the jobs at `now`, `TECHNICIANS`, `CUSTOMERS`, `QUOTE_MAX` and
/// the PowerSearch config over `fieldDefs`.
struct Catalog {
    now: f64,
    jobs: Vec<Job>,
    technicians: Vec<&'static str>,
    customers: Vec<&'static str>,
    quote_max: f64,
    search: Rc<PowerSearchConfigured>,
}

fn unique_sorted(values: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    let mut list: Vec<&'static str> = values.collect::<HashSet<_>>().into_iter().collect();
    list.sort();
    list
}

impl Catalog {
    fn new(now: f64) -> Catalog {
        let jobs = all_jobs(now);
        let technicians = unique_sorted(jobs.iter().map(|j| j.technician));
        let customers = unique_sorted(jobs.iter().map(|j| j.customer));
        let quote_max = (jobs.iter().map(|j| j.quoted).fold(0., f64::max) / 500.).ceil() * 500.;
        let enum_items = |values: &[&'static str]| {
            values
                .iter()
                .map(|v| EnumItem::new(*v, *v))
                .collect::<Vec<_>>()
        };
        let search = create_power_search_config(
            [
                FieldDefinition::new("summary", FieldKind::String).label("Summary"),
                FieldDefinition::new("customer", FieldKind::Enum)
                    .label("Customer")
                    .enum_values(enum_items(&customers)),
                FieldDefinition::new("technician", FieldKind::Enum)
                    .label("Technician")
                    .enum_values(enum_items(&technicians)),
                FieldDefinition::new("status", FieldKind::Enum)
                    .label("Status")
                    .enum_values(Status::ALL.map(|s| EnumItem::new(s.key(), s.label()))),
                FieldDefinition::new("priority", FieldKind::Enum)
                    .label("Priority")
                    .enum_values(Priority::ALL.map(|p| EnumItem::new(p.key(), p.label()))),
                FieldDefinition::new("quoted", FieldKind::Number).label("Quote"),
                FieldDefinition::new("scheduledOn", FieldKind::Date).label("Scheduled"),
            ],
            Some("Jobs"),
        );
        Catalog {
            now,
            jobs,
            technicians,
            customers,
            quote_max,
            search: Rc::new(search),
        }
    }

    /// Upstream `MULTI_FILTER_FIELDS`: key, label and (value, label) options.
    fn multi_fields(&self) -> Vec<MultiField> {
        let plain = |values: &[&'static str]| {
            values
                .iter()
                .map(|v| (SharedString::from(*v), SharedString::from(*v)))
                .collect::<Vec<_>>()
        };
        vec![
            (
                "status",
                "Status",
                Status::ALL
                    .iter()
                    .map(|s| (s.key().into(), s.label().into()))
                    .collect(),
            ),
            ("customer", "Customer", plain(&self.customers)),
            ("technician", "Technician", plain(&self.technicians)),
        ]
    }
}

/// Upstream `QUOTE_MIN` and `QUOTE_STEP`.
const QUOTE_MIN: f64 = 0.;
const QUOTE_STEP: f64 = 100.;

/// Upstream `VALUE_LABELS`: a stored status or priority's label, else the value.
fn value_label(value: &str) -> String {
    Status::ALL
        .iter()
        .find(|s| s.key() == value)
        .map(|s| s.label())
        .or_else(|| {
            Priority::ALL
                .iter()
                .find(|p| p.key() == value)
                .map(|p| p.label())
        })
        .unwrap_or(value)
        .to_string()
}

/// Upstream `filterValueText`: the value (a list joined), stored values as labels.
fn filter_value_text(filter: &PowerSearchFilter) -> String {
    match &filter.value {
        FilterValue::StringList(list) | FilterValue::EnumList(list) => list
            .iter()
            .map(|v| value_label(v))
            .collect::<Vec<_>>()
            .join(", "),
        FilterValue::String(s)
        | FilterValue::Enum(s)
        | FilterValue::Custom(s)
        | FilterValue::Time(s) => value_label(s),
        FilterValue::Integer(n) => n.to_string(),
        FilterValue::Float(n) => n.to_string(),
        _ => String::new(),
    }
}

/// Upstream `fieldDefs`' labels.
fn field_label(field: &str) -> &str {
    match field {
        "summary" => "Summary",
        "customer" => "Customer",
        "technician" => "Technician",
        "status" => "Status",
        "priority" => "Priority",
        "quoted" => "Quote",
        "scheduledOn" => "Scheduled",
        other => other,
    }
}

/// Upstream `OPERATOR_LABELS`.
fn operator_label(operator: &str) -> &str {
    match operator {
        "is" => "is",
        "is_any_of" => "is any of",
        "greater_than_or_equal" => "\u{2265}",
        "less_than_or_equal" => "\u{2264}",
        "after" => "after",
        other => other,
    }
}

/// Upstream `filterTokenLabel`: field, operator and a short value.
fn filter_token_label(filter: &PowerSearchFilter) -> String {
    let value = match &filter.value {
        FilterValue::DateAbsolute { unix_seconds } => {
            format_date(*unix_seconds as f64 * 1000., true)
        }
        FilterValue::StringList(list) | FilterValue::EnumList(list) if list.len() > 1 => {
            format!("{} +{}", value_label(&list[0]), list.len() - 1)
        }
        FilterValue::Integer(n) if filter.field.as_ref() == "quoted" => format_money(*n as f64),
        FilterValue::Float(n) if filter.field.as_ref() == "quoted" => format_money(*n),
        _ => filter_value_text(filter),
    };
    format!(
        "{} {} {value}",
        field_label(&filter.field),
        operator_label(&filter.operator)
    )
}

/// Upstream `groupKeyOf`: the job's group (a label for stored values).
fn group_key_of(job: &Job, field: &str) -> String {
    match field {
        "status" => job.status.label().to_string(),
        "priority" => job.priority.label().to_string(),
        "technician" => job.technician.to_string(),
        "customer" => job.customer.to_string(),
        _ => String::new(),
    }
}

/// Upstream `GROUP_ORDERS`.
fn group_order(field: &str, catalog: &Catalog) -> Vec<String> {
    match field {
        "status" => Status::ALL.iter().map(|s| s.label().to_string()).collect(),
        "priority" => Priority::ALL
            .iter()
            .map(|p| p.label().to_string())
            .collect(),
        "technician" => catalog.technicians.iter().map(|s| s.to_string()).collect(),
        "customer" => catalog.customers.iter().map(|s| s.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// Upstream's `results`: the filters, then the query over summary, customer and id, then
/// the group order and the sort (ranks for priority and status, numbers for the quote,
/// `localeCompare` for the rest).
fn results(
    catalog: &Catalog,
    filters: &[PowerSearchFilter],
    query: &str,
    sort: &[SortEntry],
    grouping: &str,
) -> Vec<Job> {
    let by_filters = catalog.search.apply_filters(filters, &catalog.jobs);
    let q = query.trim().to_lowercase();
    let mut out: Vec<Job> = if q.is_empty() {
        by_filters
    } else {
        by_filters
            .into_iter()
            .filter(|j| {
                j.summary.to_lowercase().contains(&q)
                    || j.customer.to_lowercase().contains(&q)
                    || j.id.to_lowercase().contains(&q)
            })
            .collect()
    };
    let grouped = grouping != "none";
    if sort.is_empty() && !grouped {
        return out;
    }
    let ranks: HashMap<String, usize> = if grouped {
        group_order(grouping, catalog)
            .into_iter()
            .enumerate()
            .map(|(i, k)| (k, i))
            .collect()
    } else {
        HashMap::new()
    };
    out.sort_by(|a, b| {
        if grouped {
            let rank = |j: &Job| {
                ranks
                    .get(&group_key_of(j, grouping))
                    .copied()
                    .unwrap_or(usize::MAX)
            };
            let cmp = rank(a).cmp(&rank(b));
            if cmp != Ordering::Equal {
                return cmp;
            }
        }
        for entry in sort {
            let cmp = match entry.sort_key.as_ref() {
                "priority" => a.priority.rank().cmp(&b.priority.rank()),
                "status" => a.status.rank().cmp(&b.status.rank()),
                "quoted" => a.quoted.partial_cmp(&b.quoted).unwrap_or(Ordering::Equal),
                key => locale_cmp(&text_of(a, key), &text_of(b, key)),
            };
            if cmp != Ordering::Equal {
                return if entry.direction == SortDirection::Ascending {
                    cmp
                } else {
                    cmp.reverse()
                };
            }
        }
        Ordering::Equal
    });
    out
}

/// `String(job[key] ?? '')` for the text columns.
fn text_of(job: &Job, key: &str) -> String {
    match key {
        "summary" => job.summary.to_string(),
        "customer" => job.customer.to_string(),
        "technician" => job.technician.to_string(),
        "scheduledAt" => job.scheduled_at.to_string(),
        "equipment" => job.equipment.to_string(),
        "address" => job.address.to_string(),
        "id" => job.id.to_string(),
        _ => String::new(),
    }
}

/// Upstream `PAGE_SIZE`.
const PAGE_SIZE: usize = 15;

/// Upstream `useInfiniteBatches`' `visibleCount`: the loaded rows, extended to finish the
/// group the last one is in, so a batch never splits a group.
fn visible_count(items: &[Job], loaded: usize, grouping: &str) -> usize {
    if loaded >= items.len() {
        return items.len();
    }
    if grouping == "none" || loaded == 0 {
        return loaded;
    }
    let open = group_key_of(&items[loaded - 1], grouping);
    let mut end = loaded;
    while end < items.len() && group_key_of(&items[end], grouping) == open {
        end += 1;
    }
    end
}

/// Upstream `stickyKeys`.
fn sticky_keys(edge: &str, keys: &[&'static str], from_end: bool) -> Vec<&'static str> {
    let count = match edge {
        "one" => 1,
        "two" => 2,
        _ => 0,
    }
    .min(keys.len());
    if count == 0 {
        Vec::new()
    } else if from_end {
        keys[keys.len() - count..].to_vec()
    } else {
        keys[..count].to_vec()
    }
}

/// Upstream `COLUMN_LABELS`.
fn column_label(key: &str) -> &'static str {
    match key {
        "summary" => "Job",
        "customer" => "Customer",
        "technician" => "Technician",
        "status" => "Status",
        "priority" => "Priority",
        "scheduledAt" => "Scheduled",
        "quoted" => "Quote",
        "equipment" => "Equipment",
        "address" => "Address",
        _ => "",
    }
}

/// Upstream `ALL_COLUMN_KEYS` and `DEFAULT_COLUMN_KEYS`.
const ALL_COLUMN_KEYS: [&str; 9] = [
    "summary",
    "customer",
    "technician",
    "status",
    "priority",
    "scheduledAt",
    "quoted",
    "equipment",
    "address",
];
const DEFAULT_COLUMN_KEYS: [&str; 7] = [
    "summary",
    "customer",
    "technician",
    "status",
    "priority",
    "scheduledAt",
    "quoted",
];
/// Upstream `LOCKED_COLUMN_KEY` and `LOCKED_COLUMN_MESSAGE`.
const LOCKED_COLUMN_KEY: &str = "summary";
const LOCKED_COLUMN_MESSAGE: &str = "Job names every row, so it cannot be removed.";
/// Upstream `REORDER_DRAG_THRESHOLD`.
const REORDER_DRAG_THRESHOLD: f32 = 5.;

/// A column's width: pixels, or a share with a floor (upstream `pixel` / `proportional`).
#[derive(Clone, Copy)]
enum Width {
    Pixel(f32),
    Share(f32, f32),
}

/// Each column's width (upstream `allColumns`).
fn column_width(key: &str) -> Width {
    match key {
        "summary" => Width::Share(2., 240.),
        "customer" => Width::Share(1., 180.),
        "technician" => Width::Pixel(200.),
        "status" => Width::Pixel(150.),
        "priority" => Width::Pixel(120.),
        "scheduledAt" => Width::Pixel(160.),
        "quoted" => Width::Pixel(110.),
        _ => Width::Share(1., 200.),
    }
}

/// Upstream `ViewState`.
#[derive(Clone, Debug, PartialEq)]
struct ViewState {
    column_keys: Vec<&'static str>,
    density: &'static str,
    sticky_start: &'static str,
    sticky_end: &'static str,
    grouping: &'static str,
}

/// Upstream `INITIAL_VIEW`.
fn initial_view() -> ViewState {
    ViewState {
        column_keys: DEFAULT_COLUMN_KEYS.to_vec(),
        density: "balanced",
        sticky_start: "one",
        sticky_end: "none",
        grouping: "customer",
    }
}

/// Upstream `DENSITY_OPTIONS`, `STICKY_START_OPTIONS`, `STICKY_END_OPTIONS` and
/// `GROUPING_OPTIONS`.
const DENSITY_OPTIONS: [(&str, &str); 3] = [
    ("compact", "Compact"),
    ("balanced", "Balanced"),
    ("spacious", "Spacious"),
];
const STICKY_START_OPTIONS: [(&str, &str); 3] = [
    ("none", "None"),
    ("one", "First column"),
    ("two", "First two columns"),
];
const STICKY_END_OPTIONS: [(&str, &str); 3] = [
    ("none", "None"),
    ("one", "Last column"),
    ("two", "Last two columns"),
];
const GROUPING_OPTIONS: [(&str, &str); 5] = [
    ("none", "None"),
    ("status", "Status"),
    ("priority", "Priority"),
    ("technician", "Technician"),
    ("customer", "Customer"),
];

fn option_label(options: &[(&'static str, &'static str)], value: &'static str) -> &'static str {
    options.iter().find(|o| o.0 == value).map_or(value, |o| o.1)
}

/// Upstream `VIEW_SECTIONS`: key, label, icon (the title is the label).
const VIEW_SECTIONS: [(&str, &str, &str); 4] = [
    ("columns", "Columns", lucide::VIEW_COLUMNS),
    ("density", "Density", lucide::TABLE),
    ("sticky", "Sticky Columns", lucide::PIN),
    ("grouping", "Grouping", lucide::GROUP_ROWS),
];

/// Upstream `BULK_EDIT_ACTIONS`: key, label, icon.
const BULK_EDIT_ACTIONS: [(&str, &str, &str); 3] = [
    ("assign", "Assign", lucide::USER_ADD),
    ("reschedule", "Reschedule", lucide::CALENDAR),
    ("cancel", "Cancel", lucide::ERROR),
];

fn bulk_demo(key: &str, ids: &str) -> String {
    match key {
        "assign" => format!("Demo: a technician would be assigned to {ids} here"),
        "reschedule" => format!("Demo: {ids} would be rescheduled here"),
        _ => format!("Demo: {ids} would be canceled here"),
    }
}

/// Upstream `INITIAL_FILTERS`: every status but completed.
fn initial_filters() -> Vec<PowerSearchFilter> {
    vec![PowerSearchFilter::new(
        "status",
        "is_any_of",
        FilterValue::EnumList(
            Status::ALL
                .iter()
                .filter(|s| **s != Status::Completed)
                .map(|s| s.key().into())
                .collect(),
        ),
    )]
}

/// Upstream `PRESET_FILTERS`' Upcoming: scheduled after now.
fn upcoming(now: f64) -> PowerSearchFilter {
    PowerSearchFilter::new(
        "scheduledOn",
        "after",
        FilterValue::DateAbsolute {
            unix_seconds: (now / 1000.).floor() as i64,
        },
    )
}

/// Upstream `SavedView`.
#[derive(Clone, Debug, PartialEq)]
struct SavedView {
    id: SharedString,
    name: SharedString,
    filters: Vec<PowerSearchFilter>,
    view: ViewState,
}

/// Upstream `INITIAL_SAVED_VIEWS`.
fn initial_saved_views() -> Vec<SavedView> {
    let view = initial_view();
    vec![
        SavedView {
            id: "needs-dispatch".into(),
            name: "Needs dispatch".into(),
            filters: vec![PowerSearchFilter::new(
                "status",
                "is",
                FilterValue::Enum("scheduled".into()),
            )],
            view: view.clone(),
        },
        SavedView {
            id: "luis-open".into(),
            name: "Luis's jobs".into(),
            filters: vec![PowerSearchFilter::new(
                "technician",
                "is",
                FilterValue::Enum("Luis Camarena".into()),
            )],
            view: ViewState {
                column_keys: DEFAULT_COLUMN_KEYS
                    .iter()
                    .copied()
                    .filter(|k| *k != "technician")
                    .collect(),
                grouping: "status",
                ..view.clone()
            },
        },
        SavedView {
            id: "high-value".into(),
            name: "High value".into(),
            filters: vec![PowerSearchFilter::new(
                "quoted",
                "greater_than_or_equal",
                FilterValue::Integer(1000),
            )],
            view: ViewState {
                density: "compact",
                sticky_end: "one",
                ..view
            },
        },
    ]
}

/// The wall clock in ms (upstream `Date.now()`).
fn now_ms() -> f64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0., |d| d.as_millis() as f64)
}

/// Upstream `ColumnReorderSession`.
#[derive(Clone, Debug)]
struct Reorder {
    key: &'static str,
    pointer: bool,
    original: Vec<&'static str>,
    from: usize,
    to: usize,
    start_y: f32,
    moved: bool,
}

/// Upstream `SKELETON_ROWS`, `SELECTION_COLUMN_WIDTH` and `DENSITY_PADDING`.
const SKELETON_ROWS: usize = 5;
const SELECTION_COLUMN_WIDTH: f32 = 48.;
fn density_padding(density: &str) -> f32 {
    match density {
        "compact" => 8.,
        "spacious" => 16.,
        _ => 12.,
    }
}

/// Upstream `READOUT_RESERVE`: room kept for the result count beside the filters.
const READOUT_RESERVE: f32 = 184.;

/// The page's state.
struct TableFilter {
    catalog: Rc<Catalog>,
    filters: Vec<PowerSearchFilter>,
    power_search: bool,
    query: SharedString,
    saved_views: Vec<SavedView>,
    saved_bar_open: bool,
    active_saved: Option<SharedString>,
    creating_name: Option<SharedString>,
    editing: Option<SavedView>,
    selected: HashSet<SharedString>,
    active_job: Option<SharedString>,
    sort: Vec<SortEntry>,
    view: ViewState,
    view_section: &'static str,
    view_open: bool,
    reorder: Option<Reorder>,
    suppress_grip_click: bool,
    /// The displayed columns' rows in the column panel, last frame (upstream
    /// `columnRowRefs`).
    row_bounds: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    collapsed: HashSet<SharedString>,
    /// Upstream's loading bar after a filter or query change, by generation.
    loading: bool,
    loading_generation: usize,
    loading_signature: String,
    /// Upstream `useInfiniteBatches`' state, reset when the results change.
    loaded: usize,
    loading_next: bool,
    in_flight: bool,
    batch_signature: String,
    last_visible: usize,
    quote_draft: (f64, f64),
    quote_bounds: (f64, f64),
    search_focused: bool,
    overflow_sheet: bool,
}

/// A multi-select filter field: key, label and (value, label) options.
type MultiField = (
    &'static str,
    &'static str,
    Vec<(SharedString, SharedString)>,
);

/// Opens a job's details.
type OpenJob = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

type Act = Rc<dyn Fn(Box<dyn FnOnce(&mut TableFilter) -> Option<String>>, &mut Window, &mut App)>;

/// A change to the page's state, then its announcement if it has one.
fn actor(this: &Entity<TableFilter>) -> Act {
    let this = this.clone();
    Rc::new(move |f, window, cx| {
        let message = this.update(cx, |s, cx| {
            let message = f(s);
            cx.notify();
            message
        });
        if let Some(message) = message {
            announce(message, Politeness::Polite, window, cx);
        }
    })
}

/// Runs a state change with nothing to announce.
fn run(act: &Act, f: impl FnOnce(&mut TableFilter) + 'static, window: &mut Window, cx: &mut App) {
    act(
        Box::new(move |s| {
            f(s);
            None
        }),
        window,
        cx,
    )
}

fn cid(parts: &[&str]) -> ElementId {
    ElementId::Name(format!("table-filter-{}", parts.join("-")).into())
}

impl TableFilter {
    fn new(now: f64) -> TableFilter {
        let catalog = Rc::new(Catalog::new(now));
        let quote = (QUOTE_MIN, catalog.quote_max);
        TableFilter {
            catalog,
            filters: initial_filters(),
            power_search: false,
            query: SharedString::default(),
            saved_views: initial_saved_views(),
            saved_bar_open: false,
            active_saved: None,
            creating_name: None,
            editing: None,
            selected: HashSet::new(),
            active_job: None,
            sort: vec![SortEntry::ascending("priority")],
            view: initial_view(),
            view_section: "columns",
            view_open: false,
            reorder: None,
            suppress_grip_click: false,
            row_bounds: Rc::new(RefCell::new(HashMap::new())),
            collapsed: HashSet::new(),
            loading: false,
            loading_generation: 0,
            loading_signature: String::from("unset"),
            loaded: PAGE_SIZE,
            loading_next: false,
            in_flight: false,
            batch_signature: String::new(),
            last_visible: 0,
            quote_draft: quote,
            quote_bounds: quote,
            search_focused: false,
            overflow_sheet: false,
        }
    }

    /// Upstream `setFieldFilter`: the field's filter replaced (or removed).
    fn set_field_filter(&mut self, field: &str, next: Option<PowerSearchFilter>) {
        self.active_saved = None;
        self.filters.retain(|f| f.field.as_ref() != field);
        self.filters.extend(next);
    }

    /// Upstream `togglePreset`.
    fn toggle_preset(&mut self, filter: PowerSearchFilter) {
        self.active_saved = None;
        if self.filters.contains(&filter) {
            self.filters.retain(|f| *f != filter);
        } else {
            self.filters.retain(|f| f.field != filter.field);
            self.filters.push(filter);
        }
    }

    /// Upstream `clearAll`.
    fn clear_all(&mut self) {
        self.filters.clear();
        self.query = SharedString::default();
        self.active_saved = None;
    }

    /// Upstream `multiValues`: a field's selected values.
    fn multi_values(&self, field: &str) -> Vec<SharedString> {
        match self
            .filters
            .iter()
            .find(|f| f.field.as_ref() == field)
            .map(|f| &f.value)
        {
            Some(FilterValue::EnumList(list) | FilterValue::StringList(list)) => list.clone(),
            Some(FilterValue::Enum(v) | FilterValue::String(v)) => vec![v.clone()],
            _ => Vec::new(),
        }
    }

    /// Upstream `setMultiValues`.
    fn set_multi_values(&mut self, field: &'static str, next: Vec<SharedString>) {
        let filter = (!next.is_empty())
            .then(|| PowerSearchFilter::new(field, "is_any_of", FilterValue::EnumList(next)));
        self.set_field_filter(field, filter);
    }

    /// Upstream `boundValue`: the quote bound a filter sets.
    fn quote_bound(&self, operator: &str, fallback: f64) -> f64 {
        self.filters
            .iter()
            .find(|f| f.field.as_ref() == "quoted" && f.operator.as_ref() == operator)
            .and_then(|f| match f.value {
                FilterValue::Integer(n) => Some(n as f64),
                FilterValue::Float(n) => Some(n),
                _ => None,
            })
            .unwrap_or(fallback)
    }

    fn quote(&self) -> (f64, f64) {
        (
            self.quote_bound("greater_than_or_equal", QUOTE_MIN),
            self.quote_bound("less_than_or_equal", self.catalog.quote_max),
        )
    }

    /// Upstream `commitQuote`: bounds only where they narrow the range.
    fn commit_quote(&mut self, next: (f64, f64)) {
        self.active_saved = None;
        self.filters.retain(|f| f.field.as_ref() != "quoted");
        if next.0 > QUOTE_MIN {
            self.filters.push(PowerSearchFilter::new(
                "quoted",
                "greater_than_or_equal",
                FilterValue::Integer(next.0 as i64),
            ));
        }
        if next.1 < self.catalog.quote_max {
            self.filters.push(PowerSearchFilter::new(
                "quoted",
                "less_than_or_equal",
                FilterValue::Integer(next.1 as i64),
            ));
        }
    }

    /// Upstream `applySavedView`.
    fn apply_saved_view(&mut self, saved: Option<SavedView>) {
        self.active_saved = saved.as_ref().map(|s| s.id.clone());
        self.filters = saved
            .as_ref()
            .map(|s| s.filters.clone())
            .unwrap_or_default();
        self.power_search = false;
        if let Some(saved) = saved {
            self.view = saved.view;
            self.collapsed.clear();
        }
    }

    /// Upstream `createSavedView`.
    fn create_saved_view(&mut self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let id: SharedString = format!("saved-{}", now_ms() as i64).into();
        self.saved_views.push(SavedView {
            id: id.clone(),
            name: trimmed.to_string().into(),
            filters: self.filters.clone(),
            view: self.view.clone(),
        });
        self.active_saved = Some(id);
        self.creating_name = None;
    }

    /// Upstream `updateView`.
    fn update_view(&mut self, patch: impl FnOnce(&mut ViewState)) {
        let mut next = self.view.clone();
        patch(&mut next);
        if next.grouping != self.view.grouping {
            self.collapsed.clear();
        }
        self.view = next;
        self.active_saved = None;
    }

    /// Upstream `moveColumn`.
    fn move_column(&mut self, key: &'static str, requested: isize) -> bool {
        let keys = &self.view.column_keys;
        let Some(from) = keys.iter().position(|k| *k == key) else {
            return false;
        };
        let to = requested.clamp(0, keys.len() as isize - 1) as usize;
        if to == from {
            return false;
        }
        let mut next = keys.clone();
        next.remove(from);
        next.insert(to, key);
        self.update_view(|v| v.column_keys = next);
        true
    }

    /// Upstream `handleGripClick`: pick a column up, or drop it.
    fn grip_click(&mut self, key: &'static str) -> Option<String> {
        if std::mem::take(&mut self.suppress_grip_click) {
            return None;
        }
        let keys = &self.view.column_keys;
        let index = keys.iter().position(|k| *k == key).unwrap_or(0);
        let count = keys.len();
        if self.reorder.as_ref().is_some_and(|r| r.key == key) {
            self.reorder = None;
            return Some(format!(
                "{} dropped at position {} of {count}.",
                column_label(key),
                index + 1
            ));
        }
        self.reorder = Some(Reorder {
            key,
            pointer: false,
            original: keys.clone(),
            from: index,
            to: index,
            start_y: 0.,
            moved: false,
        });
        Some(format!(
            "{} picked up, position {} of {count}. Use the arrow keys to move it, Space or Enter to drop, or Escape to cancel.",
            column_label(key),
            index + 1
        ))
    }

    /// Upstream `handleGripKeyDown`: Escape cancels a pick-up; the arrows, Home and End
    /// move the column. Whether the key was taken, and what to announce.
    fn grip_key(&mut self, key: &'static str, pressed: &str) -> (bool, Option<String>) {
        if pressed == "escape"
            && let Some(session) = self.reorder.clone().filter(|r| r.key == key)
        {
            if session.original != self.view.column_keys && self.view.column_keys.contains(&key) {
                self.update_view(|v| v.column_keys = session.original.clone());
            }
            self.reorder = None;
            return (true, Some(format!("{} move cancelled.", column_label(key))));
        }
        let count = self.view.column_keys.len() as isize;
        let index = self
            .view
            .column_keys
            .iter()
            .position(|k| *k == key)
            .map_or(-1, |i| i as isize);
        let target = match pressed {
            "up" => index - 1,
            "down" => index + 1,
            "home" => 0,
            "end" => count - 1,
            _ => return (false, None),
        };
        let message = self.move_column(key, target).then(|| {
            format!(
                "{}, position {} of {count}.",
                column_label(key),
                target.clamp(0, count - 1) + 1
            )
        });
        (true, message)
    }

    /// Upstream `handleGripPointerMove`: past the threshold, the drop index under the pointer.
    fn grip_pointer_move(&mut self, y: f32) {
        let Some(mut session) = self.reorder.clone().filter(|r| r.pointer) else {
            return;
        };
        if !session.moved && (y - session.start_y).abs() < REORDER_DRAG_THRESHOLD {
            return;
        }
        let remaining: Vec<&'static str> = session
            .original
            .iter()
            .copied()
            .filter(|k| *k != session.key)
            .collect();
        let bounds = self.row_bounds.borrow();
        let to = remaining
            .iter()
            .position(|k| {
                bounds
                    .get(k)
                    .is_some_and(|b| y < f32::from(b.top()) + f32::from(b.size.height) / 2.)
            })
            .unwrap_or(remaining.len());
        drop(bounds);
        if session.moved && session.to == to {
            return;
        }
        session.moved = true;
        session.to = to;
        self.reorder = Some(session);
    }

    /// Upstream `handleGripPointerEnd`: a drag drops where it ended.
    fn grip_pointer_end(&mut self) -> Option<String> {
        let session = self.reorder.clone().filter(|r| r.pointer)?;
        self.reorder = None;
        if !session.moved {
            return None;
        }
        // The click that ends a drag does not pick the column up.
        self.suppress_grip_click = true;
        if session.to == session.from {
            return None;
        }
        let mut next = session.original.clone();
        next.remove(session.from);
        next.insert(session.to.min(next.len()), session.key);
        self.update_view(|v| v.column_keys = next);
        Some(format!(
            "{} dropped at position {} of {}.",
            column_label(session.key),
            session.to + 1,
            session.original.len()
        ))
    }

    /// Upstream `columnDropPlacement`: the row the drop line sits on, and its side.
    fn drop_placement(&self) -> Option<(&'static str, bool)> {
        let session = self
            .reorder
            .as_ref()
            .filter(|r| r.pointer && r.moved && r.to != r.from)?;
        let remaining: Vec<&'static str> = session
            .original
            .iter()
            .copied()
            .filter(|k| *k != session.key)
            .collect();
        match remaining.get(session.to) {
            Some(before) => Some((*before, true)),
            None => remaining.last().map(|after| (*after, false)),
        }
    }
}

/// Upstream `rowActivationPlugin`: the selection column at 48 px, and every job row a tab
/// stop that opens its details on a press (not on its controls), Enter or Space, the open
/// one washed.
struct RowActivation {
    active: Option<SharedString>,
    open: OpenJob,
    wash: gpui::Hsla,
}

impl TablePlugin<Job> for RowActivation {
    fn transforms_body(&self) -> bool {
        true
    }

    fn transform_body_cell(
        &self,
        mut props: rustryx::components::table::BodyCellProps,
        _: &TableColumn<Job>,
        item: &TableItem<Job>,
        _: &[TableColumn<Job>],
        context: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> rustryx::components::table::BodyCellProps {
        if matches!(context.kind, RowKind::Product)
            && self.active.as_ref() == Some(&item.data()[item.index()].id)
        {
            props.style.background = Some(self.wash.into());
        }
        props
    }

    fn transform_columns(
        &self,
        columns: Vec<TableColumn<Job>>,
        _: &mut Window,
        _: &mut App,
    ) -> Vec<TableColumn<Job>> {
        columns
            .into_iter()
            .enumerate()
            .map(|(i, column)| {
                if i == 0 && column.key.as_ref() == SELECTION_COLUMN_KEY {
                    column.width(pixel(SELECTION_COLUMN_WIDTH))
                } else {
                    column
                }
            })
            .collect()
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        item: &TableItem<Job>,
        context: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> BodyRowProps {
        if !matches!(context.kind, RowKind::Product) {
            return props;
        }
        let id = item.data()[item.index()].id.clone();
        let active = self.active.as_ref() == Some(&id);
        let open = self.open.clone();
        props.tab_stop = Some(true);
        props.row_action = Some(Rc::new(move |window, cx| open(id.clone(), window, cx)));
        props.hooks.push(Box::new(move |row| {
            let row = row.cursor_pointer();
            if active {
                row.aria_current(gpui::AriaCurrent::True)
            } else {
                row
            }
        }));
        props
    }
}

/// Body text, one line when `lines` is 1 (upstream's compact cells).
fn body(text: impl Into<SharedString>, lines: usize) -> Text {
    let text = Text::new(text).text_type(TextType::Body);
    if lines > 0 {
        text.max_lines(lines)
    } else {
        text
    }
}

/// Upstream `allColumns`' cells.
fn cell(job: &Job, key: &str, density: &str, t: &rustryx::theme::Tokens) -> AnyElement {
    let lines = if density == "compact" { 1 } else { 0 };
    match key {
        "summary" if density == "compact" => body(job.summary, 1).into_any_element(),
        "summary" => Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .when(density == "spacious", |row| {
                row.child(
                    div()
                        .w(t.spacing.s12)
                        .flex_none()
                        .rounded(t.radius.element)
                        .bg(t.color.background_muted)
                        .child(
                            AspectRatio::new(4. / 3.).child(
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        icon(lucide::IMAGE)
                                            .size(IconSize::Sm)
                                            .color(IconColor::Secondary),
                                    ),
                            ),
                        ),
                )
            })
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .child(body(job.summary, 0))
                    .child(
                        Text::new(job.id.clone())
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    ),
            )
            .into_any_element(),
        "customer" => body(job.customer, lines).into_any_element(),
        "technician" => Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Center)
            .child(
                rustryx::components::people::Avatar::new(cid(&["avatar", &job.id]))
                    .name(job.technician)
                    .size(rustryx::components::people::AvatarSize::Sm),
            )
            .child(body(job.technician, lines))
            .into_any_element(),
        "status" => job.status.badge().into_any_element(),
        "priority" => {
            let (_, label, dot) = job.priority.meta();
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(
                    StatusDot::new(cid(&["priority", &job.id]), dot, label)
                        .pulsing(job.priority == Priority::Urgent),
                )
                .child(body(label, lines))
                .into_any_element()
        }
        "scheduledAt" => body(format_scheduled(job.scheduled_ms), lines).into_any_element(),
        "quoted" => body(format_money(job.quoted), lines).into_any_element(),
        "equipment" => body(job.equipment, lines).into_any_element(),
        _ => body(job.address, lines).into_any_element(),
    }
}

/// The table's columns, in the view's order.
fn columns(view: &ViewState, t: &rustryx::theme::Tokens) -> Vec<TableColumn<Job>> {
    view.column_keys
        .iter()
        .map(|key| {
            let key: &'static str = key;
            let width = match column_width(key) {
                Width::Pixel(w) => pixel(w),
                Width::Share(grow, min) => proportional_min(grow, min),
            };
            let mut column = TableColumn::new(key)
                .header(column_label(key))
                .width(width)
                .sortable(!matches!(key, "equipment" | "address"));
            if key == "quoted" {
                column = column.align(TableColumnAlign::End);
            }
            let (density, t) = (view.density, t.clone());
            column.render_cell(move |job: &Job, _, _| cell(job, key, density, &t))
        })
        .collect()
}

/// Upstream `LoadingRows`: skeleton rows in the table's columns while a batch loads.
fn loading_rows(view: &ViewState, t: &rustryx::theme::Tokens, dir: Direction) -> AnyElement {
    let pad = density_padding(view.density);
    let edge = px(16.);
    let last = view.column_keys.len().saturating_sub(1);
    div()
        .id("table-filter-loading")
        .role(Role::Status)
        .aria_label("Loading more jobs")
        .flex()
        .flex_col()
        // Upstream `skeletonBleed`: out to the content's edges, as the table's rows are.
        .mx(-edge)
        .children((0..SKELETON_ROWS).map(|row| {
            let start = div()
                .w(px(SELECTION_COLUMN_WIDTH))
                .flex_none()
                .flex()
                .flex_col()
                .justify_center()
                .when(dir.is_rtl(), |d| d.pr(edge))
                .when(!dir.is_rtl(), |d| d.pl(edge))
                .child(
                    Skeleton::new()
                        .width(px(16.))
                        .height(px(16.))
                        .radius(SkeletonRadius::R1)
                        .index(row as u32),
                );
            div()
                .flex()
                .flex_row_logical(dir)
                .border_t_1()
                .border_color(t.color.border)
                .py(px(pad))
                .child(start)
                .children(view.column_keys.iter().enumerate().map(|(index, key)| {
                    let mut cell = match column_width(key) {
                        Width::Pixel(w) => div().w(px(w)).flex_none(),
                        Width::Share(grow, min) => {
                            let mut d = div().flex_basis(px(0.)).min_w(px(min));
                            d.style().flex_grow = Some(grow);
                            d
                        }
                    }
                    .px(px(pad))
                    .flex()
                    .flex_col()
                    .justify_center();
                    if index == last {
                        cell = if dir.is_rtl() {
                            cell.pl(edge)
                        } else {
                            cell.pr(edge)
                        };
                    }
                    let n = (row * 4 + index) as u32;
                    if *key == "summary" && view.density != "compact" {
                        cell.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(t.spacing.s2)
                                .child(Skeleton::new().height(px(14.)).index(n))
                                .child(
                                    Skeleton::new()
                                        .width(relative(0.4))
                                        .height(px(11.))
                                        .index(n + 1),
                                ),
                        )
                    } else {
                        cell.child(Skeleton::new().height(px(12.)).index(n))
                    }
                }))
        }))
        .into_any_element()
}

/// Upstream `ViewSummaryList`: what a saved view captures.
fn view_summary(id: &str, view: &ViewState, filters: &[PowerSearchFilter]) -> AnyElement {
    let text = |s: String| Text::new(s).text_type(TextType::Body);
    let filters_value: AnyElement = if filters.is_empty() {
        text("None".into()).into_any_element()
    } else {
        Stack::horizontal()
            .gap(SpacingStep::S1)
            .wrap(StackWrap::Wrap)
            .children(filters.iter().enumerate().map(|(i, f)| {
                Token::new(
                    cid(&["summary-token", id, &i.to_string()]),
                    filter_token_label(f),
                )
                .description(format!(
                    "{} {} {}",
                    f.field,
                    f.operator,
                    filter_value_text(f)
                ))
                .size(ElementSize::Sm)
                .min_w_0()
                .max_w_full()
            }))
            .into_any_element()
    };
    MetadataList::new(cid(&["summary", id]))
        .columns(MetadataColumns::Single)
        .label_position(MetadataLabelPosition::Start)
        .label_width(px(104.))
        .child(MetadataListItem::new("Filters", filters_value))
        .child(MetadataListItem::new(
            "Columns",
            text(format!(
                "{} of {}",
                view.column_keys.len(),
                ALL_COLUMN_KEYS.len()
            )),
        ))
        .child(MetadataListItem::new(
            "Density",
            text(option_label(&DENSITY_OPTIONS, view.density).into()),
        ))
        .child(MetadataListItem::new(
            "Grouping",
            text(option_label(&GROUPING_OPTIONS, view.grouping).into()),
        ))
        .child(MetadataListItem::new(
            "Frozen start",
            text(option_label(&STICKY_START_OPTIONS, view.sticky_start).into()),
        ))
        .child(MetadataListItem::new(
            "Frozen end",
            text(option_label(&STICKY_END_OPTIONS, view.sticky_end).into()),
        ))
        .into_any_element()
}

/// Upstream `AdaptiveSavedViewForm`: a dialog, or a tall sheet on a compact screen.
#[allow(clippy::too_many_arguments)]
fn saved_view_form(
    id: &str,
    open: bool,
    on_open_change: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
    title: &'static str,
    subtitle: &'static str,
    compact: bool,
    children: Vec<AnyElement>,
) -> AnyElement {
    if compact {
        let close = on_open_change.clone();
        return BottomSheet::new(cid(&["form-sheet", id]), open, title)
            .on_open_change(on_open_change)
            .purpose(DialogPurpose::Form)
            .height(SheetHeight::Tall)
            .child(
                Section::new()
                    .variant(SectionVariant::Transparent)
                    .padding(SpacingStep::S4)
                    .padding_block_start(SpacingStep::S0)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .child(
                                        StackItem::new().size(StackItemSize::Fill).child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S1)
                                                .child(Heading::new(HeadingLevel::H3, title))
                                                .child(
                                                    Text::new(subtitle)
                                                        .text_type(TextType::Supporting)
                                                        .color(TextColor::Secondary),
                                                ),
                                        ),
                                    )
                                    .child(
                                        IconButton::new(
                                            cid(&["form-close", id]),
                                            format!("Close {}", title.to_lowercase()),
                                            icon(lucide::CLOSE).size(IconSize::Sm),
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ElementSize::Sm)
                                        .on_click(move |_, window, cx| close(false, window, cx)),
                                    ),
                            )
                            .children(children),
                    ),
            )
            .into_any_element();
    }
    let header_close = on_open_change.clone();
    Dialog::new(cid(&["form-dialog", id]), open)
        .on_open_change(on_open_change)
        .purpose(DialogPurpose::Form)
        .width(px(400.))
        .child(
            DialogHeader::new(title)
                .subtitle(subtitle)
                .on_open_change(move |open, window, cx| header_close(open, window, cx)),
        )
        .child(
            Section::new()
                .variant(SectionVariant::Transparent)
                .padding(SpacingStep::S4)
                .child(Stack::vertical().gap(SpacingStep::S4).children(children)),
        )
        .into_any_element()
}

type Controls = Rc<dyn Fn(usize, &mut Window, &mut App) -> AnyElement>;

/// The number of filter controls: Upcoming, three multi-selectors, priority, quote.
const FILTER_CONTROL_COUNT: usize = 6;

impl TableFilter {
    /// Upstream `filterControls`, by index, for the bar and for its overflow.
    fn filter_controls(&self, act: &Act, t: &rustryx::theme::Tokens) -> Controls {
        let catalog = self.catalog.clone();
        let preset = upcoming(catalog.now);
        let preset_pressed = self.filters.contains(&preset);
        let multi: Vec<_> = catalog
            .multi_fields()
            .into_iter()
            .map(|(key, label, options)| {
                let value = self.multi_values(key);
                (key, label, options, value)
            })
            .collect();
        let priority = self
            .filters
            .iter()
            .find(|f| f.field.as_ref() == "priority")
            .and_then(|f| match &f.value {
                FilterValue::Enum(v) | FilterValue::String(v) => Some(v.clone()),
                _ => None,
            });
        let (low, high) = self.quote();
        let quote_max = catalog.quote_max;
        let has_quote = low > QUOTE_MIN || high < quote_max;
        let quote_label = has_quote.then(|| {
            if low > QUOTE_MIN && high < quote_max {
                format!(
                    "Quote {} \u{2013} {}",
                    format_money(low),
                    format_money(high)
                )
            } else if low > QUOTE_MIN {
                format!("Quote over {}", format_money(low))
            } else {
                format!("Quote under {}", format_money(high))
            }
        });
        let draft = self.quote_draft;
        let (border, surface, secondary, fill) = (
            t.color.border_emphasized,
            t.color.background_surface,
            t.color.text_secondary,
            t.color.overlay_pressed,
        );
        let (radius, normal) = (t.radius.element, t.font.weight.normal);
        let act = act.clone();
        Rc::new(move |index, _, _| {
            let filled = |on: bool| {
                let mut style = gpui::StyleRefinement::default();
                if on {
                    style.background = Some(fill.into());
                }
                style
            };
            match index {
                0 => {
                    let (act, preset) = (act.clone(), preset.clone());
                    ToggleButton::new("table-filter-upcoming", "Upcoming")
                        .size(ElementSize::Sm)
                        .pressed(preset_pressed)
                        .border_1()
                        .border_color(border)
                        .rounded(radius)
                        .font_weight(normal)
                        .when(!preset_pressed, |b| b.bg(surface).text_color(secondary))
                        .on_pressed_change(move |_, _, window, cx| {
                            let preset = preset.clone();
                            run(&act, move |s| s.toggle_preset(preset), window, cx)
                        })
                        .into_any_element()
                }
                1..=3 => {
                    let (key, label, options, value) = multi[index - 1].clone();
                    let act = act.clone();
                    let active = !value.is_empty();
                    MultiSelector::new(
                        cid(&["multi", key]),
                        format!("{label} filter"),
                        options
                            .iter()
                            .map(|(v, l)| SelectorOptionData::new(v.clone()).label(l.clone()))
                            .collect::<Vec<_>>(),
                        value,
                    )
                    .label_hidden(true)
                    .placeholder(label)
                    .size(ElementSize::Sm)
                    .clear(true)
                    .trigger_display(TriggerDisplay::Labels)
                    .format_value(|items| match items {
                        [] => SharedString::default(),
                        [(_, first)] => first.clone(),
                        [(_, first), rest @ ..] => format!("{first}, +{}", rest.len()).into(),
                    })
                    .control_style(filled(active))
                    .on_change(move |next, _, window, cx| {
                        run(&act, move |s| s.set_multi_values(key, next), window, cx)
                    })
                    .into_any_element()
                }
                4 => {
                    let act = act.clone();
                    let active = priority.is_some();
                    Selector::new(
                        "table-filter-priority",
                        "Priority filter",
                        Priority::ALL
                            .iter()
                            .map(|p| SelectorOptionData::new(p.key()).label(p.label()))
                            .collect::<Vec<_>>(),
                    )
                    .label_hidden(true)
                    .placeholder("Priority")
                    .size(ElementSize::Sm)
                    .clear(true)
                    .value(priority.clone())
                    .render_value(|option, _, _| {
                        Text::new(format!("Priority is {}", option.label))
                            .max_lines(1)
                            .into_any_element()
                    })
                    .control_style(filled(active))
                    .on_change(move |next, window, cx| {
                        let filter = next.filter(|v| !v.is_empty()).map(|v| {
                            PowerSearchFilter::new("priority", "is", FilterValue::Enum(v))
                        });
                        run(
                            &act,
                            move |s| s.set_field_filter("priority", filter),
                            window,
                            cx,
                        )
                    })
                    .into_any_element()
                }
                _ => {
                    let (commit_act, draft_act) = (act.clone(), act.clone());
                    let mut selector =
                        ComplexSelector::new("table-filter-quote", "Quote filter", draft)
                            .label_hidden(true)
                            .placeholder(Text::new("Quote"))
                            .size(ElementSize::Sm)
                            .control_style(filled(has_quote))
                            .content_style({
                                let mut style = gpui::StyleRefinement::default();
                                style.size.width = Some(px(300.).into());
                                style
                            })
                            .on_change(move |next, window, cx| {
                                run(&commit_act, move |s| s.commit_quote(next), window, cx)
                            })
                            .content(move |range, commit, close, _, _, _| {
                                let draft_act = draft_act.clone();
                                let clear_commit = commit.clone();
                                Stack::vertical()
                                    .gap(SpacingStep::S4)
                                    .child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S0)
                                            .child(
                                                Text::new("Quote range").text_type(TextType::Label),
                                            )
                                            .child(
                                                Text::new(format!(
                                                    "{} \u{2013} {}",
                                                    format_money(range.0),
                                                    format_money(range.1)
                                                ))
                                                .text_type(TextType::Large)
                                                .tabular_numbers(true),
                                            ),
                                    )
                                    .child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S1)
                                            .child(
                                                Slider::new(
                                                    "table-filter-quote-range",
                                                    "Quote range",
                                                    SliderValue::Range(range.0, range.1),
                                                )
                                                .label_hidden(true)
                                                .min(QUOTE_MIN)
                                                .max(quote_max)
                                                .step(QUOTE_STEP)
                                                .value_display(ValueDisplay::None)
                                                .format_value(|v| format_money(v).into())
                                                .min_steps_between_thumbs(1.)
                                                .on_change(move |v, window, cx| {
                                                    if let SliderValue::Range(a, b) = v {
                                                        run(
                                                            &draft_act,
                                                            move |s| s.quote_draft = (a, b),
                                                            window,
                                                            cx,
                                                        )
                                                    }
                                                })
                                                .on_change_end(move |v, window, cx| {
                                                    if let SliderValue::Range(a, b) = v {
                                                        commit((a, b), window, cx)
                                                    }
                                                }),
                                            )
                                            .child(
                                                Stack::horizontal()
                                                    .h_align(StackAlign::Between)
                                                    .v_align(StackAlign::Center)
                                                    .child(
                                                        Text::new(format_money(QUOTE_MIN))
                                                            .text_type(TextType::Supporting)
                                                            .color(TextColor::Secondary),
                                                    )
                                                    .child(
                                                        Text::new(format_money(quote_max))
                                                            .text_type(TextType::Supporting)
                                                            .color(TextColor::Secondary),
                                                    ),
                                            ),
                                    )
                                    .child(Divider::new())
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .h_align(StackAlign::Between)
                                            .v_align(StackAlign::Center)
                                            .child(
                                                Button::new("table-filter-quote-clear", "Clear")
                                                    .variant(ButtonVariant::Ghost)
                                                    .size(ElementSize::Sm)
                                                    .disabled(!has_quote)
                                                    .on_click(move |_, window, cx| {
                                                        clear_commit(
                                                            (QUOTE_MIN, quote_max),
                                                            window,
                                                            cx,
                                                        )
                                                    }),
                                            )
                                            .child(
                                                Button::new("table-filter-quote-done", "Done")
                                                    .variant(ButtonVariant::Secondary)
                                                    .size(ElementSize::Sm)
                                                    .on_click(move |_, window, cx| {
                                                        close(window, cx)
                                                    }),
                                            ),
                                    )
                                    .into_any_element()
                            });
                    if let Some(label) = quote_label.clone() {
                        selector = selector.trigger_label(Text::new(label).max_lines(1));
                    }
                    selector.into_any_element()
                }
            }
        })
    }

    /// Upstream `FilterOverflow`: "+N" opening the controls that did not fit.
    #[allow(clippy::too_many_arguments)]
    fn filter_overflow(
        items: &[OverflowItem],
        controls: &Controls,
        compact: bool,
        sheet_open: bool,
        act: &Act,
        t: &rustryx::theme::Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let count = items.len();
        let label = format!(
            "{count} more {}",
            if count == 1 { "filter" } else { "filters" }
        );
        let body = Stack::vertical()
            .gap(SpacingStep::S2)
            .padding(if compact {
                SpacingStep::S4
            } else {
                SpacingStep::S0
            })
            .padding_block_start(SpacingStep::S0)
            .children(items.iter().map(|item| {
                div()
                    .flex()
                    .flex_col()
                    .child(controls(item.index, window, cx))
            }));
        let trigger = Button::new("table-filter-more", format!("+{count}"))
            .tooltip(label.clone())
            .aria_label(label.clone())
            .variant(ButtonVariant::Ghost)
            .size(ElementSize::Sm)
            .border_1()
            .border_color(t.color.border_emphasized)
            .rounded(t.radius.element)
            .bg(t.color.background_surface);
        if compact {
            let (open, close) = (act.clone(), act.clone());
            return div()
                .child(trigger.on_click(move |_, window, cx| {
                    run(&open, |s| s.overflow_sheet = true, window, cx)
                }))
                .child(
                    BottomSheet::new("table-filter-more-sheet", sheet_open, label)
                        .on_open_change(move |open, window, cx| {
                            run(&close, move |s| s.overflow_sheet = open, window, cx)
                        })
                        .height(SheetHeight::Hug)
                        .padding(SpacingStep::S0)
                        .child(body),
                )
                .into_any_element();
        }
        Popover::new("table-filter-more-popover", label)
            .placement(Placement::Below)
            .alignment(LayerAlign::End)
            .width(px(280.))
            .content(body)
            .child(trigger)
            .into_any_element()
    }

    /// Upstream's columns panel: displayed columns (reorder by drag or keyboard, remove) and
    /// available ones (add).
    fn columns_panel(&self, act: &Act, t: &rustryx::theme::Tokens, dir: Direction) -> AnyElement {
        let keys = self.view.column_keys.clone();
        let available: Vec<&'static str> = ALL_COLUMN_KEYS
            .iter()
            .copied()
            .filter(|k| !keys.contains(k))
            .collect();
        let drop = self.drop_placement();
        let session_key = self.reorder.as_ref().map(|r| r.key);
        let link_button = |id: &str, label: &'static str| {
            Button::new(cid(&["panel-action", id]), label)
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .text_color(t.color.text_accent)
                .p_0()
                .h_auto()
                .min_h_0()
                .rounded_none()
        };
        let header = |label: &'static str, action: Button, start: bool| {
            let row = Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .h_align(StackAlign::Between)
                .padding_block(SpacingStep::S2)
                .border_b_1()
                .border_color(t.color.border);
            let (lead, trail) = if start {
                (t.spacing.s4, t.spacing.s3)
            } else {
                (t.spacing.s3, t.spacing.s4)
            };
            let row = if dir.is_rtl() {
                row.pr(lead).pl(trail)
            } else {
                row.pl(lead).pr(trail)
            };
            row.child(
                Text::new(label)
                    .text_type(TextType::Label)
                    .color(TextColor::Secondary),
            )
            .child(action)
        };
        let pad = |el: gpui::Div, start: bool| {
            let (lead, trail) = if start {
                (t.spacing.s4, t.spacing.s3)
            } else {
                (t.spacing.s3, t.spacing.s4)
            };
            if dir.is_rtl() {
                el.pr(lead).pl(trail)
            } else {
                el.pl(lead).pr(trail)
            }
        };
        let empty = |text: &'static str, start: bool| {
            pad(div(), start)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .min_h_full()
                .py(t.spacing.s4)
                .text_center()
                .child(
                    Text::new(text)
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .into_any_element()
        };
        let restore = {
            let act = act.clone();
            link_button("restore", "Restore").on_click(move |_, window, cx| {
                run(
                    &act,
                    |s| s.update_view(|v| v.column_keys = DEFAULT_COLUMN_KEYS.to_vec()),
                    window,
                    cx,
                )
            })
        };
        let select_all = {
            let act = act.clone();
            link_button("select-all", "Select all")
                .disabled(keys.len() == ALL_COLUMN_KEYS.len())
                .on_click(move |_, window, cx| {
                    run(
                        &act,
                        |s| {
                            s.update_view(|v| {
                                let rest: Vec<&'static str> = ALL_COLUMN_KEYS
                                    .iter()
                                    .copied()
                                    .filter(|k| !v.column_keys.contains(k))
                                    .collect();
                                v.column_keys.extend(rest);
                            })
                        },
                        window,
                        cx,
                    )
                })
        };
        let displayed: AnyElement = if keys.is_empty() {
            empty("No columns are displayed.", true)
        } else {
            List::new("table-filter-displayed")
                .density(ItemDensity::Compact)
                .header(VisuallyHidden::new().child("Displayed columns"))
                .children(keys.iter().map(|key| {
                    let key: &'static str = key;
                    let label = column_label(key);
                    let locked = key == LOCKED_COLUMN_KEY;
                    let session = self.reorder.as_ref().filter(|r| r.key == key);
                    let picked = session.is_some_and(|r| !r.pointer);
                    let dragging = session.is_some_and(|r| r.pointer && r.moved);
                    let (key_act, click_act, down_act, remove_act) =
                        (act.clone(), act.clone(), act.clone(), act.clone());
                    let handles_escape = session_key == Some(key);
                    let grip = div()
                        .id(cid(&["grip-wrap", key]))
                        .when(dir.is_rtl(), |d| d.mr(-t.spacing.s1_5))
                        .when(!dir.is_rtl(), |d| d.ml(-t.spacing.s1_5))
                        .cursor(if dragging {
                            gpui::CursorStyle::ClosedHand
                        } else {
                            gpui::CursorStyle::OpenHand
                        })
                        .on_mouse_down(MouseButton::Left, move |e, window, cx| {
                            let y = f32::from(e.position.y);
                            run(
                                &down_act,
                                move |s| {
                                    let keys = s.view.column_keys.clone();
                                    let index = keys.iter().position(|k| *k == key).unwrap_or(0);
                                    s.reorder = Some(Reorder {
                                        key,
                                        pointer: true,
                                        original: keys,
                                        from: index,
                                        to: index,
                                        start_y: y,
                                        moved: false,
                                    });
                                },
                                window,
                                cx,
                            )
                        })
                        .on_key_down(move |e: &KeyDownEvent, window, cx| {
                            let pressed = e.keystroke.key.clone();
                            let taken = matches!(pressed.as_str(), "up" | "down" | "home" | "end")
                                || (pressed == "escape" && handles_escape);
                            if !taken {
                                return;
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                            key_act(Box::new(move |s| s.grip_key(key, &pressed).1), window, cx)
                        })
                        .child(
                            Button::new(cid(&["grip", key]), format!("Reorder {label}"))
                                .icon(icon(lucide::DRAG).size(IconSize::Sm))
                                .icon_only(true)
                                .variant(ButtonVariant::Ghost)
                                .size(ElementSize::Sm)
                                .on_click(move |_, window, cx| {
                                    click_act(Box::new(move |s| s.grip_click(key)), window, cx)
                                }),
                        );
                    let remove = IconButton::new(
                        cid(&["remove", key]),
                        format!("Remove {label}"),
                        icon(lucide::CLOSE).size(IconSize::Sm),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ElementSize::Sm)
                    .disabled(locked)
                    .when(locked, |b| b.tooltip(LOCKED_COLUMN_MESSAGE))
                    .on_click(move |_, window, cx| {
                        run(
                            &remove_act,
                            move |s| s.update_view(|v| v.column_keys.retain(|k| *k != key)),
                            window,
                            cx,
                        )
                    });
                    let bounds = self.row_bounds.clone();
                    let line = drop.filter(|(k, _)| *k == key).map(|(_, before)| {
                        let line = div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .h(t.spacing.s0_5)
                            .rounded_full()
                            .bg(t.color.accent);
                        if before {
                            line.top(-t.spacing.s0_5)
                        } else {
                            line.bottom(-t.spacing.s0_5)
                        }
                    });
                    div()
                        .relative()
                        .when(picked, |d| d.bg(t.color.accent_muted))
                        .when(dragging, |d| d.opacity(0.5))
                        .child(
                            canvas(
                                move |b, _, _| {
                                    bounds.borrow_mut().insert(key, b);
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        )
                        .child(
                            ListItem::new(cid(&["column", key]), label)
                                .start_content(grip)
                                .end_content(
                                    div()
                                        .when(dir.is_rtl(), |d| d.ml(-t.spacing.s1_5))
                                        .when(!dir.is_rtl(), |d| d.mr(-t.spacing.s1_5))
                                        .child(remove),
                                )
                                .when(dir.is_rtl(), |i| i.pr(t.spacing.s4).pl(t.spacing.s3))
                                .when(!dir.is_rtl(), |i| i.pl(t.spacing.s4).pr(t.spacing.s3)),
                        )
                        .children(line)
                }))
                .into_any_element()
        };
        let available_list: AnyElement = if available.is_empty() {
            empty("All columns are displayed.", false)
        } else {
            List::new("table-filter-available")
                .density(ItemDensity::Compact)
                .header(VisuallyHidden::new().child("Available columns"))
                .children(available.iter().map(|key| {
                    let key: &'static str = key;
                    let act = act.clone();
                    ListItem::new(cid(&["available", key]), column_label(key))
                        .end_content(
                            IconButton::new(
                                cid(&["add", key]),
                                format!("Add {}", column_label(key)),
                                icon(lucide::ADD).size(IconSize::Sm),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .on_click(move |_, window, cx| {
                                run(
                                    &act,
                                    move |s| s.update_view(|v| v.column_keys.push(key)),
                                    window,
                                    cx,
                                )
                            }),
                        )
                        .when(dir.is_rtl(), |i| i.pr(t.spacing.s3).pl(t.spacing.s4))
                        .when(!dir.is_rtl(), |i| i.pl(t.spacing.s3).pr(t.spacing.s4))
                }))
                .into_any_element()
        };
        // While a pointer drag runs, the pointer is followed anywhere in the window.
        let tracker = self.reorder.as_ref().filter(|r| r.pointer).map(|_| {
            let (moving, ending) = (act.clone(), act.clone());
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let moving = moving.clone();
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Bubble {
                            let y = f32::from(e.position.y);
                            run(&moving, move |s| s.grip_pointer_move(y), window, cx)
                        }
                    });
                    let ending = ending.clone();
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Bubble {
                            ending(Box::new(|s| s.grip_pointer_end()), window, cx)
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });
        let panel = |id: &'static str,
                     title: &'static str,
                     action: Button,
                     start: bool,
                     list: AnyElement| {
            div()
                .id(cid(&["transfer", id]))
                .role(Role::Group)
                .aria_label(title)
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .when(!start, |d| {
                    let d = d.border_color(t.color.border);
                    if dir.is_rtl() {
                        d.border_r_1()
                    } else {
                        d.border_l_1()
                    }
                })
                .child(header(title, action, start))
                .child(
                    div()
                        .id(cid(&["transfer-body", id]))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(list),
                )
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(VisuallyHidden::new().child(
                "Press Space or Enter to pick up a column. Use the arrow keys to move it, Space or Enter to drop, or Escape to cancel.",
            ))
            .children(tracker)
            .child(
                div()
                    .flex()
                    .flex_row_logical(dir)
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .child(panel("displayed", "Displayed columns", restore, true, displayed))
                    .child(panel("available", "Available columns", select_all, false, available_list)),
            )
            .into_any_element()
    }

    /// Upstream `viewPanelBody`.
    fn view_panel_body(
        &self,
        act: &Act,
        compact: bool,
        t: &rustryx::theme::Tokens,
        dir: Direction,
    ) -> AnyElement {
        let radios = |id: &str,
                      label: &'static str,
                      hidden: bool,
                      value: &'static str,
                      options: &'static [(&'static str, &'static str)],
                      set: fn(&mut ViewState, &'static str)| {
            let act = act.clone();
            RadioList::new(cid(&["radio", id]), label, value)
                .label_hidden(hidden)
                .items(options.iter().map(|(v, l)| RadioListItem::new(*v, *l)))
                .on_change(move |next, window, cx| {
                    if let Some((value, _)) = options.iter().find(|o| o.0 == next.as_ref()) {
                        let value: &'static str = value;
                        run(&act, move |s| s.update_view(|v| set(v, value)), window, cx)
                    }
                })
        };
        match self.view_section {
            "columns" => self.columns_panel(act, t, dir),
            "density" => Stack::vertical()
                .padding_inline(SpacingStep::S4)
                .padding_block_end(SpacingStep::S4)
                .child(radios(
                    "density",
                    "Density",
                    true,
                    self.view.density,
                    &DENSITY_OPTIONS,
                    |v, x| v.density = x,
                ))
                .into_any_element(),
            "sticky" => {
                let message = "Freezing is off on a narrow screen: a pinned column would leave too little width to scroll the rest.";
                let (start, end) = if compact {
                    ("none", "none")
                } else {
                    (self.view.sticky_start, self.view.sticky_end)
                };
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .padding_inline(SpacingStep::S4)
                    .padding_block_end(SpacingStep::S4)
                    .child(
                        radios(
                            "sticky-start",
                            "First columns",
                            false,
                            start,
                            &STICKY_START_OPTIONS,
                            |v, x| v.sticky_start = x,
                        )
                        .disabled(compact)
                        .disabled_message(message),
                    )
                    .child(
                        radios(
                            "sticky-end",
                            "Last columns",
                            false,
                            end,
                            &STICKY_END_OPTIONS,
                            |v, x| v.sticky_end = x,
                        )
                        .disabled(compact)
                        .disabled_message(message),
                    )
                    .into_any_element()
            }
            _ => Stack::vertical()
                .padding_inline(SpacingStep::S4)
                .padding_block_end(SpacingStep::S4)
                .child(radios(
                    "grouping",
                    "Grouping",
                    true,
                    self.view.grouping,
                    &GROUPING_OPTIONS,
                    |v, x| v.grouping = x,
                ))
                .into_any_element(),
        }
    }

    /// Upstream `detailBody`: the job's status, summary and next step, its details, and
    /// the site's other visits.
    fn detail_body(&self, job: &Job, act: &Act, compact: bool) -> AnyElement {
        let (_, priority_label, dot) = job.priority.meta();
        let history: Vec<Job> = {
            let mut list: Vec<Job> = self
                .catalog
                .jobs
                .iter()
                .filter(|j| j.customer == job.customer && j.id != job.id)
                .cloned()
                .collect();
            list.sort_by(|a, b| locale_cmp(&b.scheduled_at, &a.scheduled_at));
            list
        };
        let (next, edit, close) = (job.status.next_action(), job.id.clone(), act.clone());
        let next_id = job.id.clone();
        let text = |s: String| Text::new(s).text_type(TextType::Body);
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(
                Section::new()
                    .variant(SectionVariant::Transparent)
                    .padding(SpacingStep::S4)
                    .when(compact, |s| s.padding_block_start(SpacingStep::S0))
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .child(
                                        StackItem::new().size(StackItemSize::Fill).child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S2)
                                                .child(
                                                    Stack::horizontal()
                                                        .gap(SpacingStep::S2)
                                                        .v_align(StackAlign::Center)
                                                        .child(job.status.badge())
                                                        .child(
                                                            StatusDot::new(cid(&["detail-dot", &job.id]), dot, format!("{priority_label} priority"))
                                                                .pulsing(job.priority == Priority::Urgent),
                                                        )
                                                        .child(
                                                            Text::new(format!("{priority_label} \u{b7} {}", job.id))
                                                                .text_type(TextType::Supporting)
                                                                .color(TextColor::Secondary),
                                                        ),
                                                )
                                                .child(Heading::new(HeadingLevel::H2, job.summary)),
                                        ),
                                    )
                                    .child(
                                        IconButton::new("table-filter-close-details", "Close details", icon(lucide::CLOSE).size(IconSize::Sm))
                                            .variant(ButtonVariant::Ghost)
                                            .size(ElementSize::Sm)
                                            .on_click(move |_, window, cx| run(&close, |s| s.active_job = None, window, cx)),
                                    ),
                            )
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .child(
                                        Button::new("table-filter-next-action", next)
                                            .size(ElementSize::Sm)
                                            .width(relative(1.))
                                            .on_click(move |_, window, cx| {
                                                toast(
                                                    format!("Demo: \u{201c}{next}\u{201d} would start for {next_id} here"),
                                                    format!("next-{next_id}"),
                                                    window,
                                                    cx,
                                                )
                                            }),
                                    )
                                    .child(
                                        Button::new("table-filter-edit-job", "Edit job")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ElementSize::Sm)
                                            .width(relative(1.))
                                            .on_click(move |_, window, cx| {
                                                toast(format!("Demo: editing {edit} would open here"), format!("edit-{edit}"), window, cx)
                                            }),
                                    ),
                            ),
                    ),
            )
            .child(Divider::new())
            .child(
                Section::new().variant(SectionVariant::Transparent).padding(SpacingStep::S4).child(
                    MetadataList::new("table-filter-detail-meta")
                        .columns(MetadataColumns::Single)
                        .label_position(MetadataLabelPosition::Start)
                        .label_width(px(104.))
                        .child(MetadataListItem::new("Customer", text(job.customer.into())))
                        .child(MetadataListItem::new("Site address", text(job.address.into())))
                        .child(MetadataListItem::new("Technician", text(job.technician.into())))
                        .child(MetadataListItem::new(
                            "Scheduled",
                            text(format!("{}, {}", format_date(job.scheduled_ms, true), format_time(job.scheduled_ms))),
                        ))
                        .child(MetadataListItem::new("Equipment", text(job.equipment.into())))
                        .child(MetadataListItem::new("Quote", text(format_money(job.quoted)))),
                ),
            )
            .child(Divider::new())
            .child(
                Section::new().variant(SectionVariant::Transparent).padding(SpacingStep::S4).child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(Heading::new(HeadingLevel::H3, "Site history"))
                        .child(if history.is_empty() {
                            Text::new("No other visits on file for this site.")
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary)
                                .into_any_element()
                        } else {
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .children(history.iter().map(|related| {
                                    let (act, id) = (act.clone(), related.id.clone());
                                    Item::new(cid(&["history", &related.id]), Text::new(related.summary))
                                        .align(ItemAlign::Center)
                                        .label_lines(2usize)
                                        .description(Text::new(format!(
                                            "{} \u{b7} {}",
                                            format_date(related.scheduled_ms, true),
                                            related.technician
                                        )))
                                        .end_content(related.status.badge())
                                        .on_click(move |_, window, cx| {
                                            let id = id.clone();
                                            run(&act, move |s| s.active_job = Some(id), window, cx)
                                        })
                                }))
                                .into_any_element()
                        }),
                ),
            )
            .into_any_element()
    }
}

impl Render for TableFilter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let act = actor(&this);
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let dir = rustryx::i18n::use_direction(cx);
        // Upstream `COMPACT_SURFACE_QUERY`: a narrow window, or a mid-size touch screen.
        let compact = max_width(768., cx)
            || (max_width(1024., cx) && rustryx::primitives::coarse_primary_pointer(window, cx));
        let grouping = self.view.grouping;
        let grouped = grouping != "none";

        // Upstream's loading bar: 450 ms after the filters or the query change.
        let filter_signature = format!("{:?}|{}", self.filters, self.query);
        if filter_signature != self.loading_signature {
            self.loading_signature = filter_signature.clone();
            self.loading = true;
            self.loading_generation += 1;
            let generation = self.loading_generation;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(450))
                    .await;
                this.update(cx, |s, cx| {
                    if s.loading_generation == generation {
                        s.loading = false;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        // The quote draft follows the committed bounds.
        let quote = self.quote();
        if quote != self.quote_bounds {
            self.quote_bounds = quote;
            self.quote_draft = quote;
        }

        let results = results(
            &self.catalog,
            &self.filters,
            &self.query,
            &self.sort,
            grouping,
        );
        // Upstream `useInfiniteBatches`: new results start again at one page.
        let batch_signature = format!("{filter_signature}|{:?}|{grouping}", self.sort);
        if batch_signature != self.batch_signature {
            self.batch_signature = batch_signature;
            self.loaded = PAGE_SIZE;
            self.loading_next = false;
            self.in_flight = false;
        }
        let visible = visible_count(&results, self.loaded, grouping);
        self.last_visible = visible;
        let has_next = visible < results.len();
        let rows: Rc<[Job]> = results[..visible].to_vec().into();

        let selection = use_table_selection_state(
            "table-filter-selection",
            SelectionStateConfig::new(rows.clone(), "id").selected_keys(
                self.selected.iter().cloned(),
                {
                    let act = act.clone();
                    move |next, window, cx| run(&act, move |s| s.selected = next, window, cx)
                },
            ),
            window,
            cx,
        );
        let selection_plugin = selection
            .plugin
            .row_label(|j: &Job| format!("{} {}", j.id, j.summary).into())
            .row_highlight(false);
        let sortable = TableSortable::new(self.sort.clone(), {
            let act = act.clone();
            move |next, window, cx| run(&act, move |s| s.sort = next, window, cx)
        })
        .allow_unsorted_state(true)
        .multi_sort(true);
        let (sticky_start, sticky_end) = if compact {
            ("none", "none")
        } else {
            (self.view.sticky_start, self.view.sticky_end)
        };
        let sticky = use_table_sticky_columns(
            sticky_keys(sticky_start, &self.view.column_keys, false),
            sticky_keys(sticky_end, &self.view.column_keys, true),
        );
        let activation = RowActivation {
            active: self.active_job.clone(),
            open: {
                let act = act.clone();
                Rc::new(move |id, window, cx| {
                    run(&act, move |s| s.active_job = Some(id), window, cx)
                })
            },
            wash: t.color.overlay_pressed,
        };
        let density = match self.view.density {
            "compact" => TableDensity::Compact,
            "spacious" => TableDensity::Spacious,
            _ => TableDensity::Balanced,
        };
        let mut table = Table::new("table-filter-table")
            .columns(columns(&self.view, &t))
            .density(density)
            .dividers(TableDividers::Rows)
            .hover(true)
            .text_overflow(TableTextOverflow::Wrap)
            .vertical_align(TableVerticalAlign::Top)
            .row_count(results.len());
        table = if grouped {
            let catalog = self.catalog.clone();
            let toggle = act.clone();
            let grouped_rows = use_table_grouped_rows(
                GroupedRowsConfig::new(
                    rows.clone(),
                    move |j: &Job| group_key_of(j, grouping).into(),
                    self.collapsed.iter().cloned(),
                    move |key, window, cx| {
                        run(
                            &toggle,
                            move |s| {
                                if !s.collapsed.remove(&key) {
                                    s.collapsed.insert(key);
                                }
                            },
                            window,
                            cx,
                        )
                    },
                )
                .row_key(|j: &Job| j.id.clone())
                .group_order(group_order(grouping, &catalog)),
            );
            table
                .data(grouped_rows.data.clone())
                .id_key_with(grouped_rows.id_key)
                .plugin("selection", selection_plugin)
                .plugin("sortable", sortable)
                .plugin("sticky", sticky)
                .plugin("rowActivation", activation)
                .plugin("grouped", grouped_rows.plugin)
        } else {
            table
                .data(rows.clone())
                .id_key("id")
                .plugin("selection", selection_plugin)
                .plugin("sortable", sortable)
                .plugin("sticky", sticky)
                .plugin("rowActivation", activation)
        };

        // Upstream's sentinel: the next batch once the list's end comes within 240 px.
        let load_next: Rc<dyn Fn(&mut App)> = {
            let this = this.clone();
            Rc::new(move |cx| {
                this.update(cx, |s, cx| {
                    if s.in_flight {
                        return;
                    }
                    s.in_flight = true;
                    s.loading_next = true;
                    cx.notify();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(500))
                            .await;
                        this.update(cx, |s, cx| {
                            s.loaded = s.last_visible + PAGE_SIZE;
                            s.loading_next = false;
                            s.in_flight = false;
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                })
            })
        };
        let footer: Option<AnyElement> = if results.is_empty() {
            None
        } else if has_next {
            let watch = !self.in_flight;
            Some(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .min_h(px(56.))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds: Bounds<Pixels>, _, window, cx| {
                                let view = window.content_mask().bounds;
                                let reach = px(240.);
                                if watch
                                    && bounds.top() < view.bottom() + reach
                                    && bounds.bottom() > view.top() - reach
                                {
                                    let load = load_next.clone();
                                    cx.defer(move |cx| load(cx));
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .when(self.loading_next, |d| {
                        d.child(loading_rows(&self.view, &t, dir))
                    })
                    .into_any_element(),
            )
        } else if results.len() > PAGE_SIZE {
            Some(
                div()
                    .min_h(px(56.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Text::new(format!("All {} jobs loaded", results.len()))
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    )
                    .into_any_element(),
            )
        } else {
            None
        };

        let content_body: AnyElement = if results.is_empty() {
            let (clear, power) = (act.clone(), act.clone());
            EmptyState::new("No jobs match these filters")
                .description(
                    "Try clearing a filter, or switch to power search to build a broader query.",
                )
                .icon(icon(lucide::SEARCH).size(IconSize::Lg))
                .actions(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .child(
                            Button::new("table-filter-empty-clear", "Clear all").on_click(
                                move |_, window, cx| run(&clear, |s| s.clear_all(), window, cx),
                            ),
                        )
                        .child(
                            Button::new("table-filter-empty-power", "Power search")
                                .variant(ButtonVariant::Secondary)
                                .on_click(move |_, window, cx| {
                                    run(&power, |s| s.power_search = true, window, cx)
                                }),
                        ),
                )
                .into_any_element()
        } else {
            table.into_any_element()
        };

        let header = self.header(&act, &results, compact, &t, dir, window, cx);
        let active_job = self
            .active_job
            .as_ref()
            .and_then(|id| self.catalog.jobs.iter().find(|j| &j.id == id))
            .cloned();
        let detail = active_job
            .as_ref()
            .map(|job| self.detail_body(job, &act, compact));
        let detail_width = use_resizable(
            "table-filter-detail",
            UseResizable::new()
                .default_size(380.)
                .min_size(320.)
                .max_size(560.),
            window,
            cx,
        );
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .padding(SpacingStep::S0)
            .header(header)
            .content(
                LayoutContent::new("table-filter-content")
                    .role(Role::Main)
                    .label("Service jobs")
                    .padding(SpacingStep::S4)
                    .child(content_body)
                    .children(footer),
            );
        let mut sheet_detail = None;
        match (detail, compact) {
            (Some(body), false) => {
                layout = layout.end(
                    div()
                        .flex()
                        .flex_row_logical(dir)
                        .h_full()
                        .child(
                            ResizeHandle::new("table-filter-detail-resize")
                                .resizable(&detail_width)
                                .reversed(true)
                                .always_visible(false)
                                .label("Resize job details"),
                        )
                        .child(
                            LayoutPanel::new("table-filter-detail-panel")
                                .resizable(&detail_width)
                                .has_divider(true)
                                .padding(SpacingStep::S0)
                                .label("Job details")
                                .child(body),
                        ),
                );
            }
            (body, true) => sheet_detail = body,
            _ => {}
        }
        let detail_sheet = {
            let act = act.clone();
            BottomSheet::new(
                "table-filter-detail-sheet",
                compact && active_job.is_some(),
                "Job details",
            )
            .on_open_change(move |open, window, cx| {
                if !open {
                    run(&act, |s| s.active_job = None, window, cx)
                }
            })
            .height(SheetHeight::Tall)
            .padding(SpacingStep::S0)
            .children(sheet_detail)
        };
        let view_sheet = {
            let (set_open, set_section) = (act.clone(), act.clone());
            BottomSheet::new(
                "table-filter-view-sheet",
                compact && self.view_open,
                "View options",
            )
            .on_open_change(move |open, window, cx| {
                run(&set_open, move |s| s.view_open = open, window, cx)
            })
            .height(SheetHeight::Tall)
            .padding(SpacingStep::S0)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .child(
                        div().px(px(16.)).child(
                            TabList::new("table-filter-view-tabs", self.view_section)
                                .divider(true)
                                .on_change(move |value, window, cx| {
                                    if let Some((key, _, _)) =
                                        VIEW_SECTIONS.iter().find(|s| s.0 == value.as_ref())
                                    {
                                        let key: &'static str = key;
                                        run(&set_section, move |s| s.view_section = key, window, cx)
                                    }
                                })
                                .tabs(VIEW_SECTIONS.iter().map(|(key, label, glyph)| {
                                    Tab::new(*key, *label).icon(icon(glyph).size(IconSize::Sm))
                                })),
                        ),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0)
                            .padding_block_start(SpacingStep::S3)
                            .child(self.view_panel_body(&act, compact, &t, dir)),
                    ),
            )
        };
        let create_form = {
            let (set_open, typed, create) = (act.clone(), act.clone(), act.clone());
            let name = self.creating_name.clone().unwrap_or_default();
            let blank = name.trim().is_empty();
            saved_view_form(
                "create",
                self.creating_name.is_some(),
                move |open, window, cx| {
                    run(
                        &set_open,
                        move |s| s.creating_name = open.then(SharedString::default),
                        window,
                        cx,
                    )
                },
                "Create new saved view",
                "Captures the filters and the table configuration as they are now.",
                compact,
                vec![
                    TextInput::new("table-filter-create-name", "Name", name.clone())
                        .auto_focus(true)
                        .on_change(move |v, window, cx| {
                            run(&typed, move |s| s.creating_name = Some(v), window, cx)
                        })
                        .into_any_element(),
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(Text::new("This view saves").text_type(TextType::Label))
                        .child(view_summary("create", &self.view, &self.filters))
                        .into_any_element(),
                    Stack::horizontal()
                        .h_align(StackAlign::End)
                        .child(
                            Button::new("table-filter-create", "Create")
                                .variant(ButtonVariant::Primary)
                                .disabled(blank)
                                .on_click(move |_, window, cx| {
                                    let name = name.clone();
                                    run(&create, move |s| s.create_saved_view(&name), window, cx)
                                }),
                        )
                        .into_any_element(),
                ],
            )
        };
        let edit_form = {
            let (set_open, typed, delete, save) =
                (act.clone(), act.clone(), act.clone(), act.clone());
            let editing = self.editing.clone();
            saved_view_form(
                "edit",
                editing.is_some(),
                move |open, window, cx| {
                    if !open {
                        run(&set_open, |s| s.editing = None, window, cx)
                    }
                },
                "Edit saved view",
                "Renaming only. The configuration is what was captured when the view was saved.",
                compact,
                vec![
                    TextInput::new(
                        "table-filter-edit-name",
                        "Name",
                        editing.as_ref().map(|e| e.name.clone()).unwrap_or_default(),
                    )
                    .on_change(move |v, window, cx| {
                        run(
                            &typed,
                            move |s| {
                                if let Some(e) = s.editing.as_mut() {
                                    e.name = v;
                                }
                            },
                            window,
                            cx,
                        )
                    })
                    .into_any_element(),
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(Text::new("This view saves").text_type(TextType::Label))
                        .child(match &editing {
                            None => Text::new("(Empty)")
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary)
                                .into_any_element(),
                            Some(e) => view_summary("edit", &e.view, &e.filters),
                        })
                        .into_any_element(),
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            Button::new("table-filter-delete-view", "Delete")
                                .variant(ButtonVariant::Destructive)
                                .on_click(move |_, window, cx| {
                                    run(
                                        &delete,
                                        |s| {
                                            if let Some(id) = s.editing.take().map(|e| e.id) {
                                                s.saved_views.retain(|v| v.id != id);
                                                if s.active_saved.as_ref() == Some(&id) {
                                                    s.active_saved = None;
                                                }
                                            }
                                        },
                                        window,
                                        cx,
                                    )
                                }),
                        )
                        .child(
                            StackItem::new().size(StackItemSize::Fill).child(
                                Stack::horizontal().h_align(StackAlign::End).child(
                                    Button::new("table-filter-save-view", "Save")
                                        .variant(ButtonVariant::Primary)
                                        .on_click(move |_, window, cx| {
                                            run(
                                                &save,
                                                |s| {
                                                    if let Some(edited) = s.editing.take() {
                                                        for view in &mut s.saved_views {
                                                            if view.id == edited.id {
                                                                view.name = edited.name.clone();
                                                            }
                                                        }
                                                    }
                                                },
                                                window,
                                                cx,
                                            )
                                        }),
                                ),
                            ),
                        )
                        .into_any_element(),
                ],
            )
        };
        div()
            .size_full()
            .bg(t.color.background_surface)
            .child(layout)
            .child(view_sheet)
            .child(detail_sheet)
            .child(create_form)
            .child(edit_form)
    }
}

impl TableFilter {
    /// Upstream's header: the loading bar, the title and New job, then the bulk band or
    /// the filters (or PowerSearch, or the saved views) and the view controls.
    #[allow(clippy::too_many_arguments)]
    fn header(
        &self,
        act: &Act,
        results: &[Job],
        compact: bool,
        t: &rustryx::theme::Tokens,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (toolbar_width, toolbar_probe) = container_width("table-filter-toolbar", window, cx);
        let (row_width, row_probe) = container_width("table-filter-row", window, cx);
        let narrow_toolbar = toolbar_width.is_some_and(|w| w <= 860.);
        let narrow_row = row_width.is_some_and(|w| w <= 355.);
        let count = results.len();
        let selected_count = self.selected.len();
        let has_filters = !self.filters.is_empty() || !self.query.is_empty();
        let chrome = |b: ToggleButton, pressed: bool| {
            b.border_1()
                .border_color(t.color.border_emphasized)
                .rounded(t.radius.element)
                .font_weight(t.font.weight.normal)
                .flex_shrink_0()
                .when(!pressed, |b| {
                    b.bg(t.color.background_surface)
                        .text_color(t.color.text_secondary)
                })
        };
        let power_label = if self.power_search {
            "Switch to filter tokens"
        } else {
            "Advanced search"
        };
        let power_toggle = || {
            let act = act.clone();
            ToggleButton::new("table-filter-power", power_label)
                .tooltip(power_label)
                .icon_only(true)
                .size(ElementSize::Sm)
                .pressed(self.power_search)
                .icon(icon(lucide::ADJUSTMENTS).size(IconSize::Sm))
                .pressed_icon(icon(lucide::ADJUSTMENTS).size(IconSize::Sm))
                .on_pressed_change(move |next, _, window, cx| {
                    run(&act, move |s| s.power_search = next, window, cx)
                })
        };
        let primary: AnyElement = if self.power_search {
            let act = act.clone();
            PowerSearch::new(
                "table-filter-power-search",
                Rc::new(self.catalog.search.config.clone()),
                self.filters.clone(),
                move |next, _, _, window, cx| run(&act, move |s| s.filters = next, window, cx),
            )
            .placeholder("Try \"quote > 1000\" or \"status is Overdue\"")
            .result_count(count)
            .into_any_element()
        } else if self.saved_bar_open {
            // Upstream `savedViewsBar`.
            let all = {
                let act = act.clone();
                chrome(
                    ToggleButton::new("table-filter-view-all", "All")
                        .size(ElementSize::Sm)
                        .pressed(self.active_saved.is_none()),
                    self.active_saved.is_none(),
                )
                .on_pressed_change(move |_, _, window, cx| {
                    run(&act, |s| s.apply_saved_view(None), window, cx)
                })
            };
            let edit = self.active_saved.clone().map(|id| {
                let act = act.clone();
                IconButton::new(
                    "table-filter-edit-view",
                    "Edit saved view",
                    icon(lucide::EDIT).size(IconSize::Sm),
                )
                .tooltip("Edit saved view")
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .flex_shrink_0()
                .on_click(move |_, window, cx| {
                    let id = id.clone();
                    run(
                        &act,
                        move |s| s.editing = s.saved_views.iter().find(|v| v.id == id).cloned(),
                        window,
                        cx,
                    )
                })
            });
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .min_h(px(32.))
                .child(
                    div()
                        .flex_shrink_0()
                        .child(Text::new("Saved views:").text_type(TextType::Label)),
                )
                .child(
                    div()
                        .id("table-filter-saved-scroller")
                        .flex()
                        .flex_row_logical(dir)
                        .items_center()
                        .gap(t.spacing.s2)
                        .min_w_0()
                        .flex_shrink(1.)
                        .overflow_x_scroll()
                        .child(all)
                        .children(self.saved_views.iter().map(|saved| {
                            let pressed = self.active_saved.as_ref() == Some(&saved.id);
                            let (act, saved_view) = (act.clone(), saved.clone());
                            chrome(
                                ToggleButton::new(cid(&["saved", &saved.id]), saved.name.clone())
                                    .size(ElementSize::Sm)
                                    .pressed(pressed)
                                    .icon(icon(lucide::BOOKMARK).size(IconSize::Sm)),
                                pressed,
                            )
                            .on_pressed_change(
                                move |next, _, window, cx| {
                                    let saved_view = saved_view.clone();
                                    run(
                                        &act,
                                        move |s| s.apply_saved_view(next.then_some(saved_view)),
                                        window,
                                        cx,
                                    )
                                },
                            )
                        }))
                        .children(edit),
                )
                .into_any_element()
        } else {
            // Upstream `filterBar`.
            let controls = self.filter_controls(act, t);
            let overflow = {
                let (controls, act, t) = (controls.clone(), act.clone(), t.clone());
                let sheet_open = self.overflow_sheet;
                move |items: &[OverflowItem], window: &mut Window, cx: &mut App| {
                    Self::filter_overflow(
                        items, &controls, compact, sheet_open, &act, &t, window, cx,
                    )
                }
            };
            let list = (0..FILTER_CONTROL_COUNT).fold(
                OverflowList::new("table-filter-controls")
                    .gap(SpacingStep::S2)
                    .behavior(OverflowBehavior::ObserveParent)
                    .min_visible_items(if compact { 0 } else { 1 })
                    .overflow_renderer(overflow),
                |list, index| {
                    let controls = controls.clone();
                    list.keyed_item(index.to_string(), move |window, cx| {
                        controls(index, window, cx)
                    })
                },
            );
            let focused = self.search_focused;
            let (from, to) = if focused { (120., 240.) } else { (240., 120.) };
            let search = {
                let (typed, focus, blur) = (act.clone(), act.clone(), act.clone());
                TextInput::new("table-filter-search", "Search jobs", self.query.clone())
                    .label_hidden(true)
                    .placeholder("Job name")
                    .size(ElementSize::Sm)
                    .start_icon(icon(lucide::SEARCH).size(IconSize::Sm))
                    .on_change(move |v, window, cx| run(&typed, move |s| s.query = v, window, cx))
                    .on_focus(move |window, cx| {
                        run(&focus, |s| s.search_focused = true, window, cx)
                    })
                    .on_blur(move |window, cx| run(&blur, |s| s.search_focused = false, window, cx))
            };
            // Upstream `searchSlot`: 120 px, 240 while focus is inside, eased.
            let slot = div().flex_shrink(1.).min_w(px(120.)).child(search);
            let slot: AnyElement = if rustryx::primitives::prefers_reduced_motion(cx) {
                slot.w(px(to)).into_any_element()
            } else {
                let ease = t.ease.standard;
                slot.with_animation(
                    ElementId::Name(format!("table-filter-search-width-{focused}").into()),
                    Animation::new(t.duration.fast).with_easing(move |p| ease.ease(p)),
                    move |el, delta| el.w(px(from + (to - from) * delta)),
                )
                .into_any_element()
            };
            let clear = act.clone();
            let meta = Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .flex_shrink_0()
                .when(dir.is_rtl(), |m| m.mr(px(8.)).ml(px(-READOUT_RESERVE)))
                .when(!dir.is_rtl(), |m| m.ml(px(8.)).mr(px(-READOUT_RESERVE)))
                .child(power_toggle())
                .child(
                    Text::new(format!(
                        "{count} {}",
                        if count == 1 { "result" } else { "results" }
                    ))
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
                )
                .when(has_filters, |m| {
                    m.child(
                        Text::new("\u{2022}")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    )
                    .child(
                        Link::new("table-filter-clear-all", "Clear all")
                            .text_type(TextType::Supporting)
                            .on_click(move |_, window, cx| {
                                run(&clear, |s| s.clear_all(), window, cx)
                            }),
                    )
                });
            let reserve = px(READOUT_RESERVE);
            let mut overflow_slot = div()
                .flex()
                .flex_row_logical(dir)
                .items_center()
                .min_w(px(44. + READOUT_RESERVE))
                .child(div().flex_1().min_w_0().child(list))
                .child(meta);
            overflow_slot.style().flex_grow = Some(1.);
            overflow_slot.style().flex_shrink = Some(100.);
            let overflow_slot = if dir.is_rtl() {
                overflow_slot.pl(reserve)
            } else {
                overflow_slot.pr(reserve)
            };
            div()
                .relative()
                .w_full()
                .child(row_probe)
                .child(
                    div()
                        .flex()
                        .flex_row_logical(dir)
                        .items_center()
                        .gap(t.spacing.s2)
                        .min_h(px(32.))
                        .when(narrow_row, |d| d.flex_wrap().gap_y(px(6.)))
                        .child(slot)
                        .child(overflow_slot),
                )
                .into_any_element()
        };
        let end = {
            let view_trigger = |on_click: Option<Act>| {
                let button = Button::new("table-filter-view-options", "View options")
                    .variant(ButtonVariant::Ghost)
                    .size(ElementSize::Sm)
                    .end_content(icon(lucide::CHEVRON_DOWN).size(IconSize::Sm));
                match on_click {
                    Some(act) => button.on_click(move |_, window, cx| {
                        run(&act, |s| s.view_open = true, window, cx)
                    }),
                    None => button,
                }
            };
            let view_options: AnyElement = if compact {
                view_trigger(Some(act.clone())).into_any_element()
            } else {
                let set_open = act.clone();
                let rail = div()
                    .p(t.spacing.s1)
                    .border_color(t.color.border)
                    .when(dir.is_rtl(), |d| d.border_l_1())
                    .when(!dir.is_rtl(), |d| d.border_r_1())
                    .w(px(184.))
                    .flex_shrink_0()
                    .child(Stack::vertical().gap(SpacingStep::S1).children(
                        VIEW_SECTIONS.iter().map(|(key, label, glyph)| {
                            let (act, key): (Act, &'static str) = (act.clone(), key);
                            Button::new(cid(&["section", key]), *label)
                                .variant(if self.view_section == key {
                                    ButtonVariant::Secondary
                                } else {
                                    ButtonVariant::Ghost
                                })
                                .icon(icon(glyph).size(IconSize::Sm))
                                .w_full()
                                .justify_row_start()
                                .on_click(move |_, window, cx| {
                                    run(&act, move |s| s.view_section = key, window, cx)
                                })
                        }),
                    ));
                let title = VIEW_SECTIONS
                    .iter()
                    .find(|s| s.0 == self.view_section)
                    .map_or("", |s| s.1);
                let content = div()
                    .flex()
                    .flex_row_logical(dir)
                    .h(px(448.))
                    .child(rail)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .h_full()
                            .child(
                                Stack::vertical()
                                    .padding(SpacingStep::S4)
                                    .padding_block_end(SpacingStep::S3)
                                    .child(Heading::new(HeadingLevel::H3, title)),
                            )
                            .child(self.view_panel_body(act, compact, t, dir)),
                    );
                Popover::new("table-filter-view-popover", "View options")
                    .placement(Placement::Below)
                    .alignment(LayerAlign::End)
                    .width(px(660.))
                    .padding(SpacingStep::S0)
                    .open(self.view_open)
                    .on_open_change(move |open, window, cx| {
                        run(&set_open, move |s| s.view_open = open, window, cx)
                    })
                    .content(content)
                    .child(view_trigger(None))
                    .into_any_element()
            };
            let create = {
                let act = act.clone();
                IconButton::new(
                    "table-filter-create-view",
                    "Create saved view",
                    icon(lucide::BOOKMARK_ADD).size(IconSize::Sm),
                )
                .tooltip("Create saved view")
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .on_click(move |_, window, cx| {
                    run(
                        &act,
                        |s| s.creating_name = Some(SharedString::default()),
                        window,
                        cx,
                    )
                })
            };
            let saved_toggle = {
                let act = act.clone();
                ToggleButton::new("table-filter-saved-views", "Saved views")
                    .tooltip("Saved views")
                    .icon_only(true)
                    .size(ElementSize::Sm)
                    .pressed(self.saved_bar_open)
                    .icon(icon(lucide::BOOKMARK).size(IconSize::Sm))
                    .pressed_icon(icon(lucide::BOOKMARK).size(IconSize::Sm))
                    .on_pressed_change(move |next, _, window, cx| {
                        run(
                            &act,
                            move |s| {
                                s.saved_bar_open = next;
                                if next {
                                    s.power_search = false;
                                }
                            },
                            window,
                            cx,
                        )
                    })
            };
            div()
                .flex()
                .flex_row_logical(dir)
                .items_center()
                .gap(t.spacing.s3)
                .when(narrow_toolbar, |d| d.w_full().justify_end())
                .when(!self.saved_bar_open, |d| {
                    d.when(self.power_search, |d| d.child(power_toggle()))
                        .child(view_options)
                        .child(create)
                })
                .child(saved_toggle)
        };
        let below: AnyElement = if selected_count > 0 {
            // Upstream `bulkBar`.
            let ids: Vec<SharedString> = self
                .catalog
                .jobs
                .iter()
                .filter(|j| self.selected.contains(&j.id))
                .map(|j| j.id.clone())
                .collect();
            let ids = ids.join(", ");
            let unselect = act.clone();
            let band = Section::new()
                .variant(SectionVariant::Muted)
                .padding_inline(SpacingStep::S3)
                .padding_block(SpacingStep::S1_5)
                .rounded(t.radius.element)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .wrap(StackWrap::Wrap)
                        .min_h(px(32.))
                        .child(
                            StackItem::new().size(StackItemSize::Fill).child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S1)
                                    .v_align(StackAlign::Center)
                                    .children(BULK_EDIT_ACTIONS.iter().map(
                                        |(key, label, glyph)| {
                                            let (key, ids): (&'static str, String) =
                                                (key, ids.clone());
                                            Button::new(cid(&["bulk", key]), *label)
                                                .variant(ButtonVariant::Ghost)
                                                .size(ElementSize::Sm)
                                                .icon(icon(glyph).size(IconSize::Sm))
                                                .on_click(move |_, window, cx| {
                                                    toast(
                                                        bulk_demo(key, &ids),
                                                        format!("bulk-{key}"),
                                                        window,
                                                        cx,
                                                    )
                                                })
                                        },
                                    )),
                            ),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .child(Text::new(format!(
                                    "{selected_count} {} selected",
                                    if selected_count == 1 { "job" } else { "jobs" }
                                )))
                                .child(
                                    Text::new("\u{2022}")
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                )
                                .child(
                                    Button::new("table-filter-unselect", "Unselect All")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ElementSize::Sm)
                                        .on_click(move |_, window, cx| {
                                            run(&unselect, |s| s.selected.clear(), window, cx)
                                        }),
                                ),
                        ),
                );
            // Upstream `bulkBandEnter`: the band rises a step and fades in.
            if rustryx::primitives::prefers_reduced_motion(cx) {
                band.into_any_element()
            } else {
                let (ease, lift) = (
                    t.ease.standard,
                    f32::from(t.spacing.s3.to_pixels(window.rem_size())),
                );
                div()
                    .relative()
                    .child(band)
                    .with_animation(
                        "table-filter-bulk-enter",
                        Animation::new(t.duration.medium).with_easing(move |p| ease.ease(p)),
                        move |el, delta| el.opacity(delta).top(px(lift * (1. - delta))),
                    )
                    .into_any_element()
            }
        } else {
            let mut item = StackItem::new()
                .size(StackItemSize::Fill)
                .min_w_0()
                .child(primary);
            if narrow_toolbar {
                item = item.flex_basis(relative(1.));
            } else {
                item = item.flex_basis(px(0.));
            }
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .child(item)
                .child(end)
                .into_any_element()
        };
        let new_job = Button::new("table-filter-new-job", "New job")
            .variant(ButtonVariant::Primary)
            .on_click(|_, window, cx| {
                toast(
                    "Demo: a new job form would open here",
                    "new-job",
                    window,
                    cx,
                )
            });
        LayoutHeader::new()
            .has_divider(true)
            .label("Job filters and table actions")
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .when(self.loading, |d| {
                        d.child(
                            div().absolute().top_0().left_0().right_0().child(
                                ProgressBar::new("table-filter-loading-bar", "Loading jobs")
                                    .label_hidden(true)
                                    .indeterminate(true),
                            ),
                        )
                    })
                    .child(
                        div().relative().child(toolbar_probe).child(
                            Section::new()
                                .variant(SectionVariant::Transparent)
                                .padding(SpacingStep::S4)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S4)
                                        .child(
                                            Stack::horizontal()
                                                .gap(SpacingStep::S3)
                                                .v_align(StackAlign::Center)
                                                .wrap(StackWrap::Wrap)
                                                .child(
                                                    StackItem::new()
                                                        .size(StackItemSize::Fill)
                                                        .child(Heading::new(
                                                            HeadingLevel::H1,
                                                            "Service jobs",
                                                        )),
                                                )
                                                .child(new_job),
                                        )
                                        .child(below),
                                ),
                        ),
                    ),
            )
            .into_any_element()
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-filter", cx, |_, _| {
            TableFilter::new(now_ms())
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Golden = (
        f64,
        &'static [(&'static str, &'static str, &'static str, f64)],
        &'static [&'static str],
        &'static [&'static str],
        f64,
        &'static [(&'static str, &'static str)],
        &'static [(&'static str, &'static [&'static str], [usize; 3])],
        &'static [(&'static str, &'static str)],
        &'static [&'static [&'static str]],
    );

    fn enum_list(field: &str, values: &[&str]) -> PowerSearchFilter {
        PowerSearchFilter::new(
            field.to_string(),
            "is_any_of",
            FilterValue::EnumList(
                values
                    .iter()
                    .map(|v| SharedString::from(v.to_string()))
                    .collect(),
            ),
        )
    }

    /// Upstream's jobs, lists, formats, results pipeline, batches, filter labels and
    /// sticky keys at a fixed now, against Node (`fixtures/table_filter.rs`).
    #[test]
    fn jobs_and_results_match_upstream() {
        let (now, jobs, technicians, customers, quote_max, scheduled, scenarios, tokens, sticky): Golden =
            include!("fixtures/table_filter.rs");
        let catalog = Catalog::new(now);
        assert_eq!(catalog.jobs.len(), jobs.len());
        for (job, (id, status, at, quoted)) in catalog.jobs.iter().zip(jobs) {
            assert_eq!(job.id.as_ref(), *id);
            assert_eq!(job.status.key(), *status, "{id}");
            assert_eq!(job.scheduled_at.as_ref(), *at, "{id}");
            assert_eq!(job.quoted, *quoted, "{id}");
        }
        assert_eq!(catalog.technicians, technicians);
        assert_eq!(catalog.customers, customers);
        assert_eq!(catalog.quote_max, quote_max);
        for (job, (when, dated)) in catalog.jobs.iter().zip(scheduled) {
            assert_eq!(format_scheduled(job.scheduled_ms), *when);
            assert_eq!(format_date(job.scheduled_ms, true), *dated);
        }
        let saved = initial_saved_views();
        let range = vec![
            PowerSearchFilter::new("quoted", "greater_than_or_equal", FilterValue::Integer(500)),
            PowerSearchFilter::new("quoted", "less_than_or_equal", FilterValue::Integer(1500)),
            PowerSearchFilter::new("priority", "is", FilterValue::Enum("high".into())),
        ];
        let inputs: [(Vec<PowerSearchFilter>, &str, Vec<SortEntry>, &str); 8] = [
            (
                initial_filters(),
                "",
                vec![SortEntry::ascending("priority")],
                "customer",
            ),
            (Vec::new(), "", Vec::new(), "none"),
            (
                saved[0].filters.clone(),
                "",
                vec![SortEntry::ascending("priority")],
                "customer",
            ),
            (
                saved[1].filters.clone(),
                "",
                vec![SortEntry::descending("scheduledAt")],
                "status",
            ),
            (
                saved[2].filters.clone(),
                "",
                vec![
                    SortEntry::descending("quoted"),
                    SortEntry::ascending("customer"),
                ],
                "none",
            ),
            (
                vec![upcoming(now)],
                "",
                vec![SortEntry::ascending("summary")],
                "technician",
            ),
            (
                Vec::new(),
                "harbor",
                vec![SortEntry::descending("status")],
                "priority",
            ),
            (
                range,
                "sj-1",
                vec![
                    SortEntry::ascending("technician"),
                    SortEntry::descending("equipment"),
                ],
                "none",
            ),
        ];
        for ((filters, query, sort, grouping), (name, ids, counts)) in inputs.iter().zip(scenarios)
        {
            let got = results(&catalog, filters, query, sort, grouping);
            let got_ids: Vec<&str> = got.iter().map(|j| j.id.as_ref()).collect();
            assert_eq!(got_ids, *ids, "{name}");
            for (loaded, count) in [15, 30, 45].iter().zip(counts) {
                assert_eq!(
                    visible_count(&got, *loaded, grouping),
                    *count,
                    "{name} {loaded}"
                );
            }
        }
        let labelled: Vec<PowerSearchFilter> = initial_filters()
            .into_iter()
            .chain(saved.iter().flat_map(|v| v.filters.clone()))
            .chain([
                upcoming(now),
                PowerSearchFilter::new("quoted", "less_than_or_equal", FilterValue::Integer(2500)),
                enum_list("status", &["overdue"]),
                enum_list(
                    "customer",
                    &["Harborview Grand Hotel", "Oakridge Medical Center"],
                ),
            ])
            .collect();
        for (filter, (label, text)) in labelled.iter().zip(tokens) {
            assert_eq!(filter_token_label(filter), *label);
            assert_eq!(filter_value_text(filter), *text);
        }
        let edges = [
            ("none", false),
            ("one", false),
            ("two", false),
            ("one", true),
            ("two", true),
        ];
        for ((edge, end), want) in edges.iter().zip(sticky) {
            assert_eq!(sticky_keys(edge, &DEFAULT_COLUMN_KEYS, *end), *want);
        }
    }
}
