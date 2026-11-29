//! Upstream template `table-grouped` ("Grouped Table"): an issue tracker's rows in
//! collapsible sections with per-group counts (grouped by status, priority, project or
//! assignee, or not at all, from a View Options popover), a PowerSearch filter bar, a row
//! actions menu with a delete confirmation, a resizable inspector for the clicked issue,
//! and a Create Issue dialog.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{RadioList, RadioListItem};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    Center, CenterAxis, Divider, Layout, LayoutContent, LayoutFooter, LayoutHeader, LayoutHeight,
    LayoutPanel, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
    VisuallyHidden,
};
use rustryx::components::metadata::{MetadataLabelPosition, MetadataList, MetadataListItem};
use rustryx::components::overlay::{
    AlertDialogController, AlertOptions, Dialog, DialogHeader, DropdownMenu, MenuEntry, MenuItem,
    Popover,
};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::power_search::{
    EnumItem, OperatorValue, PowerSearch, PowerSearchConfig, PowerSearchField, PowerSearchFilter,
    PowerSearchOperator,
};
use rustryx::components::resizable::{ResizeHandle, UseResizable, use_resizable};
use rustryx::components::selector::Selector;
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::table::{
    BodyRowProps, GroupedRowsConfig, Table, TableColumn, TableDensity, TableDividers, TableItem,
    TablePlugin, TableRecord, TableRowContext, TableTextOverflow, TableValue, pixel, proportional,
    use_table_grouped_rows,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::prelude::ElementSize;
use rustryx::primitives::{LayerAlign, Placement};

use super::icons::{icon, outline, solid24, source};
use super::kit::{selector_options, toast};

/// Upstream `TaskStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    InProgress,
    Todo,
    Backlog,
    Done,
}

impl Status {
    /// Upstream `STATUS_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Status::InProgress => "In Progress",
            Status::Todo => "Todo",
            Status::Backlog => "Backlog",
            Status::Done => "Done",
        }
    }

    /// Upstream `STATUS_DOT_VARIANT`.
    fn dot(self) -> StatusDotVariant {
        match self {
            Status::InProgress => StatusDotVariant::Accent,
            Status::Todo => StatusDotVariant::Warning,
            Status::Backlog => StatusDotVariant::Neutral,
            Status::Done => StatusDotVariant::Success,
        }
    }
}

/// Upstream `TaskPriority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Priority {
    Urgent,
    High,
    Medium,
    Low,
    None,
}

impl Priority {
    /// The value upstream stores (`task.priority`).
    fn key(self) -> &'static str {
        match self {
            Priority::Urgent => "urgent",
            Priority::High => "high",
            Priority::Medium => "medium",
            Priority::Low => "low",
            Priority::None => "none",
        }
    }

    /// Upstream `PRIORITY_LABEL` (the inspector's).
    fn label(self) -> &'static str {
        match self {
            Priority::Urgent => "Urgent",
            Priority::High => "High",
            Priority::Medium => "Medium",
            Priority::Low => "Low",
            Priority::None => "None",
        }
    }

    /// Upstream `getGroupLabel` for priorities.
    fn group_label(self) -> &'static str {
        match self {
            Priority::None => "No priority",
            other => other.label(),
        }
    }

    /// Upstream `PRIORITY_COLOR`.
    fn color(self) -> IconColor {
        match self {
            Priority::Urgent | Priority::High => IconColor::Primary,
            Priority::Medium => IconColor::Secondary,
            Priority::Low | Priority::None => IconColor::Disabled,
        }
    }
}

/// Upstream `TaskRow`.
#[derive(Clone, Debug)]
struct Task {
    id: &'static str,
    task_id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    status: Status,
    priority: Priority,
    project: &'static str,
    tags: &'static [&'static str],
    created: &'static str,
    updated: &'static str,
    assignee: &'static str,
}

impl TableRecord for Task {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "taskId" => self.task_id.into(),
            "title" => self.title.into(),
            "project" => self.project.into(),
            "created" => self.created.into(),
            "updated" => self.updated.into(),
            "assignee" => self.assignee.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `allTasks`.
const ALL_TASKS: [Task; 30] = [
    Task {
        id: "1",
        task_id: "TASK-1001",
        title: "Update user interface",
        subtitle: "Update payment gateway integration",
        status: Status::InProgress,
        priority: Priority::Medium,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 3",
        assignee: "Olivia Martin",
    },
    Task {
        id: "2",
        task_id: "TASK-1002",
        title: "Use Projects to organize work for features or releases",
        subtitle: "",
        status: Status::InProgress,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Jackson Lee",
    },
    Task {
        id: "3",
        task_id: "TASK-1003",
        title: "Use Cycles to focus work over n-weeks",
        subtitle: "",
        status: Status::InProgress,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Isabella Nguyen",
    },
    Task {
        id: "4",
        task_id: "TASK-1004",
        title: "Testing code",
        subtitle: "Update payment gateway integration",
        status: Status::Todo,
        priority: Priority::Medium,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 3",
        assignee: "William Kim",
    },
    Task {
        id: "5",
        task_id: "TASK-1005",
        title: "Update backend code",
        subtitle: "Update payment gateway integration",
        status: Status::Todo,
        priority: Priority::Medium,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 3",
        assignee: "Sofia Davis",
    },
    Task {
        id: "6",
        task_id: "TASK-1006",
        title: "Update front end code",
        subtitle: "Update payment gateway integration",
        status: Status::Todo,
        priority: Priority::Medium,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 3",
        assignee: "Mia Wilson",
    },
    Task {
        id: "7",
        task_id: "TASK-1007",
        title: "Update payment gateway integration",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::High,
        project: "Payment gateway integration 2.0",
        tags: &["Improvement", "3rd Party"],
        created: "Jul 3",
        updated: "Jul 3",
        assignee: "Lucas Brown",
    },
    Task {
        id: "8",
        task_id: "TASK-1008",
        title: "Update payment gateway backend code",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 3",
        assignee: "Ethan Jones",
    },
    Task {
        id: "9",
        task_id: "TASK-1009",
        title: "Invite your teammates",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::Low,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 1",
        assignee: "Ava Taylor",
    },
    Task {
        id: "10",
        task_id: "TASK-1010",
        title: "Next steps",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Noah Garcia",
    },
    Task {
        id: "11",
        task_id: "TASK-1011",
        title: "Welcome to Linear",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Olivia Martin",
    },
    Task {
        id: "12",
        task_id: "TASK-1012",
        title: "Connect GitHub or GitLab",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Jackson Lee",
    },
    Task {
        id: "13",
        task_id: "TASK-1013",
        title: "Customize settings",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Isabella Nguyen",
    },
    Task {
        id: "14",
        task_id: "TASK-1014",
        title: "Try 3 ways to navigate: Command menu, keyboard or mouse",
        subtitle: "",
        status: Status::Done,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "William Kim",
    },
    Task {
        id: "15",
        task_id: "TASK-1015",
        title: "Connect to Slack",
        subtitle: "",
        status: Status::Done,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 3",
        assignee: "Sofia Davis",
    },
    Task {
        id: "16",
        task_id: "TASK-1016",
        title: "Migrate database schema to v2",
        subtitle: "Payment gateway integration",
        status: Status::InProgress,
        priority: Priority::High,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 4",
        updated: "Jul 5",
        assignee: "Lucas Brown",
    },
    Task {
        id: "17",
        task_id: "TASK-1017",
        title: "Write integration tests for checkout flow",
        subtitle: "",
        status: Status::InProgress,
        priority: Priority::Medium,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 4",
        updated: "Jul 5",
        assignee: "Ethan Jones",
    },
    Task {
        id: "18",
        task_id: "TASK-1018",
        title: "Set up CI/CD pipeline for staging",
        subtitle: "",
        status: Status::InProgress,
        priority: Priority::High,
        project: "",
        tags: &[],
        created: "Jul 2",
        updated: "Jul 5",
        assignee: "Ava Taylor",
    },
    Task {
        id: "19",
        task_id: "TASK-1019",
        title: "Add rate limiting to public API endpoints",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::Urgent,
        project: "",
        tags: &[],
        created: "Jul 5",
        updated: "Jul 5",
        assignee: "Noah Garcia",
    },
    Task {
        id: "20",
        task_id: "TASK-1020",
        title: "Refactor auth middleware to support OAuth2",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::High,
        project: "",
        tags: &[],
        created: "Jul 4",
        updated: "Jul 5",
        assignee: "Olivia Martin",
    },
    Task {
        id: "21",
        task_id: "TASK-1021",
        title: "Design error pages for 404 and 500",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::Low,
        project: "",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 4",
        assignee: "Mia Wilson",
    },
    Task {
        id: "22",
        task_id: "TASK-1022",
        title: "Audit third-party dependencies for vulnerabilities",
        subtitle: "",
        status: Status::Todo,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jul 5",
        updated: "Jul 5",
        assignee: "Jackson Lee",
    },
    Task {
        id: "23",
        task_id: "TASK-1023",
        title: "Implement webhook retry logic with exponential backoff",
        subtitle: "Payment gateway integration",
        status: Status::Todo,
        priority: Priority::Medium,
        project: "Payment gateway integration 2.0",
        tags: &[],
        created: "Jul 4",
        updated: "Jul 5",
        assignee: "William Kim",
    },
    Task {
        id: "24",
        task_id: "TASK-1024",
        title: "Add dark mode support to dashboard",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::Low,
        project: "",
        tags: &[],
        created: "Jul 2",
        updated: "Jul 3",
        assignee: "Sofia Davis",
    },
    Task {
        id: "25",
        task_id: "TASK-1025",
        title: "Create onboarding flow for new team members",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::None,
        project: "",
        tags: &[],
        created: "Jul 1",
        updated: "Jul 2",
        assignee: "Isabella Nguyen",
    },
    Task {
        id: "26",
        task_id: "TASK-1026",
        title: "Set up error tracking with Sentry",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jul 3",
        updated: "Jul 4",
        assignee: "Ethan Jones",
    },
    Task {
        id: "27",
        task_id: "TASK-1027",
        title: "Improve search performance with indexing",
        subtitle: "",
        status: Status::Backlog,
        priority: Priority::Low,
        project: "",
        tags: &[],
        created: "Jul 2",
        updated: "Jul 3",
        assignee: "Ava Taylor",
    },
    Task {
        id: "28",
        task_id: "TASK-1028",
        title: "Write API documentation for v2 endpoints",
        subtitle: "",
        status: Status::Done,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jun 28",
        updated: "Jul 3",
        assignee: "Noah Garcia",
    },
    Task {
        id: "29",
        task_id: "TASK-1029",
        title: "Set up staging environment",
        subtitle: "",
        status: Status::Done,
        priority: Priority::High,
        project: "",
        tags: &[],
        created: "Jun 25",
        updated: "Jul 1",
        assignee: "Lucas Brown",
    },
    Task {
        id: "30",
        task_id: "TASK-1030",
        title: "Fix flaky end-to-end tests in CI",
        subtitle: "",
        status: Status::Done,
        priority: Priority::Medium,
        project: "",
        tags: &[],
        created: "Jun 30",
        updated: "Jul 2",
        assignee: "Mia Wilson",
    },
];

/// Upstream `GroupByField`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GroupBy {
    Status,
    Priority,
    Project,
    Assignee,
    None,
}

impl GroupBy {
    /// Upstream `GROUP_BY_OPTIONS`.
    const OPTIONS: [(GroupBy, &'static str, &'static str); 5] = [
        (GroupBy::None, "none", "None"),
        (GroupBy::Status, "status", "Status"),
        (GroupBy::Priority, "priority", "Priority"),
        (GroupBy::Project, "project", "Project"),
        (GroupBy::Assignee, "assignee", "Assignee"),
    ];

    fn key(self) -> &'static str {
        Self::OPTIONS
            .iter()
            .find(|(g, _, _)| *g == self)
            .map_or("none", |(_, key, _)| key)
    }

    fn from_key(key: &str) -> GroupBy {
        Self::OPTIONS
            .iter()
            .find(|(_, k, _)| *k == key)
            .map_or(GroupBy::None, |(g, _, _)| *g)
    }

    /// Upstream's `groupBy` callback: `getGroupLabel(groupBy, String(task[groupBy]) || '—')`.
    fn group_of(self, task: &Task) -> SharedString {
        let or_dash = |s: &'static str| if s.is_empty() { "\u{2014}" } else { s };
        match self {
            GroupBy::None => "",
            GroupBy::Status => task.status.label(),
            GroupBy::Priority => task.priority.group_label(),
            GroupBy::Project => or_dash(task.project),
            GroupBy::Assignee => or_dash(task.assignee),
        }
        .into()
    }
}

/// Upstream `powerSearchConfig`.
fn power_search_config() -> PowerSearchConfig {
    let is = |values: &[(&'static str, &'static str)]| {
        PowerSearchOperator::new(
            "is",
            "is",
            OperatorValue::Enum {
                values: values.iter().map(|(v, l)| EnumItem::new(*v, *l)).collect(),
            },
        )
    };
    let contains = || {
        PowerSearchOperator::new(
            "contains",
            "contains",
            OperatorValue::String {
                search_source: None,
                arbitrary_allowed: true,
            },
        )
    };
    PowerSearchConfig::new("IssueSearch")
        .field(PowerSearchField::new("status", "Status").operator(is(&[
            ("in_progress", "In Progress"),
            ("todo", "Todo"),
            ("backlog", "Backlog"),
            ("done", "Done"),
        ])))
        .field(PowerSearchField::new("priority", "Priority").operator(is(&[
            ("urgent", "Urgent"),
            ("high", "High"),
            ("medium", "Medium"),
            ("low", "Low"),
            ("none", "None"),
        ])))
        .field(PowerSearchField::new("title", "Title").operator(contains()))
        .field(PowerSearchField::new("assignee", "Assignee").operator(contains()))
        .field(PowerSearchField::new("project", "Project").operator(contains()))
}

/// Opens a task's details by its id.
type OpenFn = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

/// Upstream `openTaskPlugin`: a click on an issue row opens its details (group header
/// rows keep their own toggle).
struct OpenTask(OpenFn);

impl TablePlugin<Task> for OpenTask {
    fn transforms_body(&self) -> bool {
        true
    }

    fn transform_body_row(
        &self,
        mut props: BodyRowProps,
        item: &TableItem<Task>,
        _: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> BodyRowProps {
        let open = self.0.clone();
        let id = item.id;
        props.hooks.push(Box::new(move |row| {
            row.on_click(move |_, window, cx| open(id, window, cx))
        }));
        props
    }
}

type TaskAction = fn(&mut GroupedTable, &Task, &mut Window, &mut Context<GroupedTable>);

/// The tracker's state.
pub struct GroupedTable {
    /// Upstream `search` and `priorityFilter`, which the page never changes.
    search: SharedString,
    priority_filter: &'static str,
    dialog_open: bool,
    selected: Option<&'static str>,
    filters: Vec<PowerSearchFilter>,
    group_by: GroupBy,
    collapsed: HashSet<SharedString>,
    config: Rc<PowerSearchConfig>,
}

impl GroupedTable {
    /// Upstream `filtered`.
    fn filtered(&self) -> Vec<Task> {
        let q = self.search.trim().to_lowercase();
        ALL_TASKS
            .iter()
            .filter(|t| {
                q.is_empty()
                    || t.title.to_lowercase().contains(&q)
                    || t.task_id.to_lowercase().contains(&q)
                    || t.subtitle.to_lowercase().contains(&q)
            })
            .filter(|t| self.priority_filter == "all" || t.priority.key() == self.priority_filter)
            .cloned()
            .collect()
    }

    /// Upstream `getColumns`.
    fn columns(
        this: &gpui::Entity<Self>,
        confirm: &AlertDialogController,
    ) -> Vec<TableColumn<Task>> {
        let this = this.clone();
        let confirm = confirm.clone();
        let actions = move |task: &Task, _: &mut Window, _: &mut App| -> AnyElement {
            let act = |f: TaskAction| {
                let this = this.clone();
                let task = task.clone();
                move |window: &mut Window, cx: &mut App| {
                    this.update(cx, |s, cx| f(s, &task, window, cx))
                }
            };
            let demo = |action: &'static str| {
                let task = task.clone();
                move |window: &mut Window, cx: &mut App| {
                    // Demo only: replace this toast with the call that performs the action.
                    toast(
                        format!("Demo: {action} {} would happen here", task.task_id),
                        format!("{action}-{}", task.task_id),
                        window,
                        cx,
                    )
                }
            };
            let delete = {
                let confirm = confirm.clone();
                let task_id = task.task_id;
                move |window: &mut Window, cx: &mut App| {
                    let hide = confirm.clone();
                    confirm.show(
                        AlertOptions::new(
                            format!("Delete {task_id}?"),
                            "This demo won't delete anything.",
                            "Delete issue",
                            move |window, cx| {
                                hide.hide(window, cx);
                                // Demo only: replace this toast with the call that performs the action.
                                toast(
                                    format!("Demo: {task_id} would be deleted here"),
                                    format!("delete-{task_id}"),
                                    window,
                                    cx,
                                );
                            },
                        ),
                        window,
                        cx,
                    )
                }
            };
            DropdownMenu::new(ElementId::Name(
                format!("table-grouped-actions-{}", task.id).into(),
            ))
            .button_label("Actions")
            .button_variant(ButtonVariant::Ghost)
            .button_size(ElementSize::Sm)
            .button_icon(icon(outline::MORE_HORIZONTAL).size(IconSize::Sm))
            .icon_only(true)
            .chevron(false)
            .items([
                MenuEntry::from(
                    MenuItem::new("edit", "Edit issue")
                        .icon(source(outline::EDIT))
                        .on_click(act(|_, task, window, cx| {
                            // Demo only: replace this toast with the call that performs the action.
                            toast(
                                format!("Demo: editing {} would open here", task.task_id),
                                format!("edit-{}", task.task_id),
                                window,
                                cx,
                            )
                        })),
                ),
                MenuItem::new("assign", "Assign to...")
                    .icon(source(outline::USER))
                    .on_click(demo("assigning"))
                    .into(),
                MenuItem::new("label", "Add label")
                    .icon(source(outline::TAG))
                    .on_click(demo("labeling"))
                    .into(),
                MenuItem::new("duplicate", "Duplicate")
                    .icon(source(outline::COPY))
                    .on_click(act(|_, task, window, cx| {
                        // Demo only: replace this toast with the call that performs the action.
                        toast(
                            format!("Demo: {} would be duplicated here", task.task_id),
                            format!("duplicate-{}", task.task_id),
                            window,
                            cx,
                        )
                    }))
                    .into(),
                // Upstream draws this icon secondary and mirrored right to left.
                MenuItem::new("move", "Move to project")
                    .icon_element(|_, cx| {
                        use rustryx::prelude::LogicalStyled as _;
                        let dir = rustryx::i18n::use_direction(cx);
                        icon(outline::ARROW_RIGHT)
                            .size(IconSize::Sm)
                            .color(IconColor::Secondary)
                            .mirror_in_rtl(dir)
                            .into_any_element()
                    })
                    .on_click(demo("moving"))
                    .into(),
                MenuEntry::Divider,
                MenuItem::new("delete", "Delete issue")
                    .icon(source(outline::DELETE))
                    .on_click(delete)
                    .into(),
            ])
            .into_any_element()
        };
        vec![
            TableColumn::new("status")
                .header_element(|_, _| VisuallyHidden::new().child("Status").into_any_element())
                .width(pixel(44.))
                .render_cell(|task: &Task, _, _| {
                    Center::new()
                        .axis(CenterAxis::Horizontal)
                        .child(status_dot("table-grouped-status", task))
                        .into_any_element()
                }),
            TableColumn::new("title")
                .header("Issue")
                .width(proportional(1.))
                .render_cell(|task: &Task, _, _| {
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .child(priority_icon(task.priority))
                        .child(
                            Text::new(task.task_id)
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        )
                        .child(Text::new(task.title).text_type(TextType::Body).max_lines(1))
                        .when(!task.subtitle.is_empty(), |el| {
                            el.child(
                                Text::new(format!("\u{203a} {}", task.subtitle))
                                    .text_type(TextType::Body)
                                    .color(TextColor::Secondary)
                                    .max_lines(1),
                            )
                        })
                        .into_any_element()
                }),
            TableColumn::new("project")
                .header("Project")
                .width(pixel(180.))
                .render_cell(|task: &Task, _, _| {
                    if task.project.is_empty() {
                        Text::new("\u{2014}")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                            .into_any_element()
                    } else {
                        Text::new(task.project)
                            .text_type(TextType::Body)
                            .max_lines(1)
                            .into_any_element()
                    }
                }),
            TableColumn::new("created")
                .header("Created")
                .width(pixel(88.))
                .render_cell(|task: &Task, _, _| supporting(task.created)),
            TableColumn::new("updated")
                .header("Updated")
                .width(pixel(88.))
                .render_cell(|task: &Task, _, _| supporting(task.updated)),
            TableColumn::new("assignee")
                .header("Assignee")
                .width(pixel(88.))
                .render_cell(|task: &Task, _, _| {
                    Avatar::new(ElementId::Name(
                        format!("table-grouped-avatar-{}", task.id).into(),
                    ))
                    .name(task.assignee)
                    .size(AvatarSize::Sm)
                    .into_any_element()
                }),
            TableColumn::new("actions")
                .header_element(|_, _| VisuallyHidden::new().child("Actions").into_any_element())
                .width(pixel(56.))
                .render_cell(actions),
        ]
    }

    /// Upstream `TaskDetailPanel`.
    fn detail_panel(
        &self,
        task: &Task,
        resizable: &rustryx::components::resizable::ResizableRegion,
        cx: &mut Context<Self>,
    ) -> LayoutPanel {
        let this = cx.entity();
        LayoutPanel::new("table-grouped-detail")
            .has_divider(true)
            .resizable(resizable.props.clone())
            .padding(SpacingStep::S4)
            .role(Role::Complementary)
            .label("Task details")
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                StackItem::new().size(StackItemSize::Fill).child(
                                    Text::new(task.task_id)
                                        .text_type(TextType::Supporting)
                                        .color(TextColor::Secondary),
                                ),
                            )
                            .child(
                                Button::new("table-grouped-close-panel", "Close panel")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ElementSize::Sm)
                                    .icon(icon(outline::CLOSE).size(IconSize::Sm))
                                    .icon_only(true)
                                    .on_click(move |_, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.selected = None;
                                            cx.notify();
                                        })
                                    }),
                            ),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(Heading::new(HeadingLevel::H3, task.title))
                            .when(!task.subtitle.is_empty(), |el| {
                                el.child(
                                    Text::new(task.subtitle)
                                        .text_type(TextType::Body)
                                        .color(TextColor::Secondary),
                                )
                            }),
                    )
                    .child(
                        MetadataList::new("table-grouped-detail-list")
                            .label_position(MetadataLabelPosition::Start)
                            .child(MetadataListItem::new(
                                "Status",
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(status_dot("table-grouped-detail-status", task))
                                    .child(
                                        Text::new(task.status.label()).text_type(TextType::Body),
                                    ),
                            ))
                            .child(MetadataListItem::new(
                                "Priority",
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(priority_icon(task.priority))
                                    .child(
                                        Text::new(task.priority.label()).text_type(TextType::Body),
                                    ),
                            ))
                            .child(MetadataListItem::new(
                                "Assignee",
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(
                                        Avatar::new("table-grouped-detail-avatar")
                                            .name(task.assignee)
                                            .size(AvatarSize::Sm),
                                    )
                                    .child(Text::new(task.assignee).text_type(TextType::Body)),
                            ))
                            .child(MetadataListItem::new(
                                "Project",
                                Text::new(if task.project.is_empty() {
                                    "\u{2014}"
                                } else {
                                    task.project
                                }),
                            ))
                            .child(MetadataListItem::new("Created", Text::new(task.created)))
                            .child(MetadataListItem::new("Updated", Text::new(task.updated))),
                    )
                    .when(!task.tags.is_empty(), |el| {
                        el.child(Divider::new()).child(
                            Stack::vertical()
                                .gap(SpacingStep::S2)
                                .child(Text::new("Labels").text_type(TextType::Label))
                                .child(
                                    Stack::horizontal().gap(SpacingStep::S2).children(
                                        task.tags.iter().map(|tag| {
                                            Badge::new(*tag).variant(BadgeVariant::Neutral)
                                        }),
                                    ),
                                ),
                        )
                    }),
            )
    }

    /// The Create Issue dialog.
    fn create_dialog(&self, cx: &mut Context<Self>) -> Dialog {
        let this = cx.entity();
        let set_open = move |open: bool| {
            let this = this.clone();
            move |_: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.dialog_open = open;
                    cx.notify();
                })
            }
        };
        let on_open_change = {
            let this = cx.entity();
            move |open: bool, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.dialog_open = open;
                    cx.notify();
                })
            }
        };
        let close = set_open(false);
        let create = set_open(false);
        Dialog::new("table-grouped-create", self.dialog_open)
            .on_open_change(on_open_change.clone())
            .child(
                Layout::new()
                    .header(DialogHeader::new("Create Issue").on_open_change(on_open_change))
                    .content(
                        LayoutContent::new("table-grouped-create-body")
                            .padding(SpacingStep::S4)
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S4)
                                    .child(
                                        TextInput::new("table-grouped-create-title", "Title", "")
                                            .placeholder("Issue title")
                                            .on_change(|_, _, _| {}),
                                    )
                                    .child(
                                        Selector::new(
                                            "table-grouped-create-status",
                                            "Status",
                                            selector_options(&[
                                                ("in_progress", "In Progress"),
                                                ("todo", "Todo"),
                                                ("backlog", "Backlog"),
                                            ]),
                                        )
                                        .value(Some("todo".into()))
                                        .on_change(|_, _, _| {}),
                                    )
                                    .child(
                                        Selector::new(
                                            "table-grouped-create-priority",
                                            "Priority",
                                            selector_options(&[
                                                ("urgent", "Urgent"),
                                                ("high", "High"),
                                                ("medium", "Medium"),
                                                ("low", "Low"),
                                                ("none", "No priority"),
                                            ]),
                                        )
                                        .value(Some("none".into()))
                                        .on_change(|_, _, _| {}),
                                    )
                                    .child(
                                        TextInput::new(
                                            "table-grouped-create-project",
                                            "Project",
                                            "",
                                        )
                                        .placeholder("Project name")
                                        .on_change(|_, _, _| {}),
                                    ),
                            ),
                    )
                    .footer(
                        LayoutFooter::new().has_divider(true).child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .h_align(StackAlign::End)
                                .child(
                                    Button::new("table-grouped-create-cancel", "Cancel")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ElementSize::Md)
                                        .on_click(move |_, window, cx| close(window, cx)),
                                )
                                .child(
                                    Button::new("table-grouped-create-submit", "Create")
                                        .variant(ButtonVariant::Primary)
                                        .size(ElementSize::Md)
                                        .on_click(move |_, window, cx| create(window, cx)),
                                ),
                        ),
                    ),
            )
    }
}

fn status_dot(prefix: &str, task: &Task) -> StatusDot {
    StatusDot::new(
        ElementId::Name(format!("{prefix}-{}", task.id).into()),
        task.status.dot(),
        task.status.label(),
    )
}

/// The priority's chart glyph (upstream `<Icon icon={ChartIcon} size="sm" color=..>`).
fn priority_icon(priority: Priority) -> rustryx::components::icon::Icon {
    icon(solid24::CHART)
        .size(IconSize::Sm)
        .color(priority.color())
}

fn supporting(text: &'static str) -> AnyElement {
    Text::new(text)
        .text_type(TextType::Supporting)
        .color(TextColor::Secondary)
        .into_any_element()
}

impl Render for GroupedTable {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let confirm = AlertDialogController::new("table-grouped-confirm", window, cx);
        let columns = Self::columns(&this, &confirm);
        let filtered = self.filtered();
        let count = filtered.len();
        let group_by = self.group_by;
        let grouped = use_table_grouped_rows(
            GroupedRowsConfig::new(
                filtered.clone(),
                move |task: &Task| group_by.group_of(task),
                self.collapsed.iter().cloned(),
                {
                    let this = this.clone();
                    move |key, _, cx| {
                        this.update(cx, |s, cx| {
                            if !s.collapsed.remove(&key) {
                                s.collapsed.insert(key);
                            }
                            cx.notify();
                        })
                    }
                },
            )
            .row_key(|task: &Task| task.id.into())
            .render_group_header(|key, count, _| {
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Text::new(key.clone())
                            .text_type(TextType::Body)
                            .weight(TextWeight::Bold),
                    )
                    .child(Badge::new(count.to_string()).variant(BadgeVariant::Neutral))
                    .into_any_element()
            }),
        );
        let open_task = OpenTask(Rc::new({
            let this = this.clone();
            move |id, _, cx| {
                this.update(cx, |s, cx| {
                    s.selected = Some(id);
                    cx.notify();
                })
            }
        }));
        let detail = use_resizable(
            "table-grouped-detail",
            UseResizable::new()
                .default_size(360.)
                .min_size(280.)
                .max_size(500.),
            window,
            cx,
        );
        let search = PowerSearch::new(
            "table-grouped-search",
            self.config.clone(),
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
        .placeholder("Filter issues...")
        .result_count(SharedString::from(format!(
            "{count} issue{}",
            if count != 1 { "s" } else { "" }
        )));
        let view_options = Popover::new("table-grouped-view-options", "Grouping options")
            .placement(Placement::Below)
            .alignment(LayerAlign::End)
            .width(px(320.))
            .content(
                Stack::vertical().gap(SpacingStep::S4).child(
                    GroupBy::OPTIONS
                        .iter()
                        .fold(
                            RadioList::new("table-grouped-group-by", "Group by", group_by.key()),
                            |list, (_, value, label)| list.item(RadioListItem::new(*value, *label)),
                        )
                        .on_change({
                            let this = this.clone();
                            move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.group_by = GroupBy::from_key(&v);
                                    s.collapsed.clear();
                                    cx.notify();
                                })
                            }
                        }),
                ),
            )
            .child(
                Button::new("table-grouped-view-options-button", "View Options")
                    .variant(ButtonVariant::Secondary)
                    .size(ElementSize::Md),
            );
        let header = LayoutHeader::new()
            .has_divider(true)
            .padding(SpacingStep::S4)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    // On a narrow screen the action moves under the title instead of
                    // squeezing it.
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .wrap(StackWrap::Wrap)
                            .child(
                                StackItem::new()
                                    .size(StackItemSize::Fill)
                                    .child(Heading::new(HeadingLevel::H1, "All Issues")),
                            )
                            .child(
                                Button::new("table-grouped-create-issue", "Create issue")
                                    .variant(ButtonVariant::Primary)
                                    .size(ElementSize::Lg)
                                    .on_click({
                                        let this = this.clone();
                                        move |_, _, cx| {
                                            this.update(cx, |s, cx| {
                                                s.dialog_open = true;
                                                cx.notify();
                                            })
                                        }
                                    }),
                            ),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(StackItem::new().size(StackItemSize::Fill).child(search))
                            .child(view_options),
                    ),
            );
        let mut table = Table::new("table-grouped-issues")
            .columns(columns)
            .density(TableDensity::Balanced)
            .dividers(TableDividers::Rows)
            .text_overflow(TableTextOverflow::Truncate)
            .hover(true);
        table = if group_by == GroupBy::None {
            table
                .data(filtered)
                .id_key("id")
                .plugin("openTask", open_task)
        } else {
            table
                .data(grouped.data.clone())
                .id_key_with(grouped.id_key)
                .plugin("grouped", grouped.plugin)
                .plugin("openTask", open_task)
        };
        let selected = self
            .selected
            .and_then(|id| ALL_TASKS.iter().find(|t| t.id == id));
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .header(header)
            .content(
                LayoutContent::new("table-grouped-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S0)
                    .child(table),
            );
        if let Some(task) = selected {
            // The panel owns the separator (its full-height border); the handle beside it
            // stays divider-less and hides its pill until hovered.
            layout = layout.end(
                div()
                    .flex()
                    .h_full()
                    .child(
                        ResizeHandle::new("table-grouped-resize")
                            .reversed(true)
                            .always_visible(false)
                            .resizable(detail.props.clone()),
                    )
                    .child(self.detail_panel(task, &detail, cx)),
            );
        }
        div()
            .size_full()
            .child(layout)
            .child(self.create_dialog(cx))
            .child(confirm.element(cx))
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-grouped", cx, |_, _| GroupedTable {
            search: SharedString::default(),
            priority_filter: "all",
            dialog_open: false,
            selected: None,
            filters: Vec::new(),
            group_by: GroupBy::Status,
            collapsed: HashSet::new(),
            config: Rc::new(power_search_config()),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream's groups under Node: first-seen order and their counts.
    #[test]
    fn groups_follow_first_seen_order() {
        let count = |by: GroupBy| {
            let mut keys: Vec<(SharedString, usize)> = Vec::new();
            for task in &ALL_TASKS {
                let key = by.group_of(task);
                match keys.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, n)) => *n += 1,
                    None => keys.push((key, 1)),
                }
            }
            keys.into_iter()
                .map(|(k, n)| format!("{k}:{n}"))
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(
            count(GroupBy::Status),
            "In Progress:6,Todo:12,Backlog:7,Done:5"
        );
        assert_eq!(
            count(GroupBy::Priority),
            "Medium:13,High:5,Low:4,No priority:7,Urgent:1"
        );
        assert_eq!(
            count(GroupBy::Project),
            "Payment gateway integration 2.0:8,\u{2014}:22"
        );
        assert_eq!(
            count(GroupBy::Assignee),
            "Olivia Martin:3,Jackson Lee:3,Isabella Nguyen:3,William Kim:3,Sofia Davis:3,Mia Wilson:3,Lucas Brown:3,Ethan Jones:3,Ava Taylor:3,Noah Garcia:3"
        );
    }
}
