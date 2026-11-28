//! Upstream template `kanban-board` ("Kanban Board"): a sprint board: a toolbar with the
//! sprint selector and sort, filter, search and add actions, and four status lanes of work
//! item cards (reference and priority badges, title, description, dates, an actions menu
//! that moves a card). Cards drag between and within lanes with the pointer, a finger lifts
//! one with a long press, and a ghost marks where it lands. Below 768 px the lanes stack.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase, ElementId, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, Role,
    SharedString, Styled, TouchPhase, Window, anchored, canvas, deferred, div, point, prelude::*,
    px,
};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::containers::{Card, CardVariant, EmptyState};
use rustryx::components::gestures::{LongPressOptions, use_long_press};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    Divider, DividerVariant, Layout, LayoutContent, LayoutHeader, LayoutHeight, Orientation,
    SpacingStep, Stack, StackAlign, StackWrap,
};
use rustryx::components::overlay::{InfoTip, MenuEntry, MenuItem, MoreMenu};
use rustryx::components::selector::Selector;
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::components::toolbar::Toolbar;
use rustryx::prelude::ElementSize;
use rustryx::theme::ThemeStyled;

use super::icons::{icon, outline};
use super::kit::{selector_options, toast};
use super::max_width;

/// Upstream `ColumnId`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ColumnId {
    Todo,
    InProgress,
    InReview,
    Done,
}

/// Upstream `Priority`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Priority {
    High,
    Medium,
    Low,
}

impl Priority {
    /// Upstream `PRIORITY_META`.
    fn meta(self) -> (&'static str, BadgeVariant) {
        match self {
            Priority::High => ("High", BadgeVariant::Error),
            Priority::Medium => ("Medium", BadgeVariant::Warning),
            Priority::Low => ("Low", BadgeVariant::Teal),
        }
    }
}

/// Upstream `WorkItem`.
#[derive(Clone, Debug)]
struct WorkItem {
    id: &'static str,
    column: ColumnId,
    reference: &'static str,
    priority: Priority,
    title: &'static str,
    description: &'static str,
    last_edited: &'static str,
    due_date: &'static str,
}

/// Upstream `ColumnMeta`.
struct ColumnMeta {
    id: ColumnId,
    title: &'static str,
    variant: StatusDotVariant,
    tooltip: &'static str,
    empty_title: &'static str,
    empty_description: &'static str,
    empty_icon: &'static str,
}

/// Upstream `COLUMNS`.
const COLUMNS: [ColumnMeta; 4] = [
    ColumnMeta {
        id: ColumnId::Todo,
        title: "To-do",
        variant: StatusDotVariant::Neutral,
        tooltip: "Items assigned to this sprint, waiting to be picked up.",
        empty_title: "To-do is empty",
        empty_description: "Items pulled into this sprint appear here.",
        empty_icon: outline::INBOX,
    },
    ColumnMeta {
        id: ColumnId::InProgress,
        title: "In progress",
        variant: StatusDotVariant::Accent,
        tooltip: "Items currently in progress.",
        empty_title: "Nothing in progress",
        empty_description: "Items being worked on appear here.",
        empty_icon: outline::REFRESH,
    },
    ColumnMeta {
        id: ColumnId::InReview,
        title: "In review",
        variant: StatusDotVariant::Warning,
        tooltip: "Items waiting for your review.",
        empty_title: "Nothing in review",
        empty_description: "Items awaiting your review appear here.",
        empty_icon: outline::CHECKLIST,
    },
    ColumnMeta {
        id: ColumnId::Done,
        title: "Done",
        variant: StatusDotVariant::Success,
        tooltip: "Items that have been handled.",
        empty_title: "Nothing done yet",
        empty_description: "Completed items appear here.",
        empty_icon: outline::SUCCESS,
    },
];

/// Upstream `INITIAL_ITEMS`.
const INITIAL_ITEMS: [WorkItem; 7] = [
    WorkItem {
        id: "t1",
        column: ColumnId::Todo,
        reference: "Task 4821",
        priority: Priority::Low,
        title: "Draft project kickoff brief",
        description: "Write a short brief outlining goals, scope, and success criteria for the upcoming project.",
        last_edited: "2h ago",
        due_date: "Jul 8",
    },
    WorkItem {
        id: "t2",
        column: ColumnId::Todo,
        reference: "Task 4842",
        priority: Priority::Low,
        title: "Collect feedback from stakeholders",
        description: "Gather input from key stakeholders and summarize the main themes for the next review.",
        last_edited: "1d ago",
        due_date: "Jul 11",
    },
    WorkItem {
        id: "p1",
        column: ColumnId::InProgress,
        reference: "Task 4825",
        priority: Priority::High,
        title: "Design the landing page layout",
        description: "Create a first-pass layout for the landing page and share it for early feedback.",
        last_edited: "18m ago",
        due_date: "Jul 3",
    },
    WorkItem {
        id: "p2",
        column: ColumnId::InProgress,
        reference: "Task 4833",
        priority: Priority::Medium,
        title: "Set up the project workspace",
        description: "Configure the shared workspace and invite the team so everyone has access.",
        last_edited: "5m ago",
        due_date: "Jul 4",
    },
    WorkItem {
        id: "r1",
        column: ColumnId::Done,
        reference: "Task 4788",
        priority: Priority::Low,
        title: "Write the weekly status update",
        description: "Summarize progress, blockers, and next steps in a short update for the team.",
        last_edited: "Yesterday",
        due_date: "Jul 1",
    },
    WorkItem {
        id: "r2",
        column: ColumnId::Done,
        reference: "Task 4789",
        priority: Priority::High,
        title: "Prepare the demo walkthrough",
        description: "Put together a short walkthrough covering the main features for the demo.",
        last_edited: "3d ago",
        due_date: "Jun 30",
    },
    WorkItem {
        id: "r3",
        column: ColumnId::Done,
        reference: "Task 4790",
        priority: Priority::Medium,
        title: "Review and merge open changes",
        description: "Go through the pending changes, leave comments, and merge the ones that are ready.",
        last_edited: "4d ago",
        due_date: "Jun 28",
    },
];

/// Upstream `DRAG_THRESHOLD`: pointer travel (px) before a press becomes a drag, so
/// clicks on a card's controls still register.
const DRAG_THRESHOLD: f32 = 5.;

/// Upstream `COLUMN_WIDTH`: every lane's width side by side.
const COLUMN_WIDTH: f32 = 300.;

/// Upstream `SIDE_BY_SIDE`: lanes sit side by side from 768 px.
const SIDE_BY_SIDE_MIN: f32 = 768.;

/// Upstream `DropTarget`: a lane and an insertion index among the cards that stay.
#[derive(Clone, Copy, Debug, PartialEq)]
struct DropTarget {
    column: ColumnId,
    index: usize,
}

/// Upstream `DragState`: a card being carried, in window coordinates.
#[derive(Clone, Copy, Debug)]
struct DragState {
    id: &'static str,
    width: Pixels,
    height: Pixels,
    offset: Point<Pixels>,
    pointer: Point<Pixels>,
    target: Option<DropTarget>,
}

/// A press on a card that is not yet a drag (upstream's closure state in
/// `onCardPointerDown`).
#[derive(Clone, Copy, Debug)]
struct Press {
    id: &'static str,
    start: Point<Pixels>,
    offset: Point<Pixels>,
    size: gpui::Size<Pixels>,
    /// A finger's press, lifted by the long press rather than by travel.
    touch: bool,
}

/// Where the lanes and cards were drawn last frame, for hit-testing (upstream's element
/// registries).
#[derive(Default)]
struct Geometry {
    columns: Vec<(ColumnId, Bounds<Pixels>)>,
    cards: HashMap<&'static str, Bounds<Pixels>>,
}

type SharedGeometry = Rc<RefCell<Geometry>>;

/// The board's state.
pub struct KanbanBoard {
    items: Vec<WorkItem>,
    sprint: SharedString,
    drag: Option<DragState>,
    press: Option<Press>,
    geometry: SharedGeometry,
}

impl KanbanBoard {
    fn column_items(&self, column: ColumnId) -> Vec<&WorkItem> {
        self.items.iter().filter(|i| i.column == column).collect()
    }

    /// Upstream `moveItem`.
    fn move_item(&mut self, id: &str, to: ColumnId) {
        for item in &mut self.items {
            if item.id == id {
                item.column = to;
            }
        }
    }

    /// Upstream `computeTarget`: the lane under the pointer, and the index before the
    /// first remaining card whose middle is below it.
    fn compute_target(&self, at: Point<Pixels>, dragged: &str) -> Option<DropTarget> {
        let geometry = self.geometry.borrow();
        for (column, bounds) in &geometry.columns {
            if at.x < bounds.left()
                || at.x > bounds.right()
                || at.y < bounds.top()
                || at.y > bounds.bottom()
            {
                continue;
            }
            let ids: Vec<&str> = self
                .column_items(*column)
                .into_iter()
                .filter(|i| i.id != dragged)
                .map(|i| i.id)
                .collect();
            let mut index = ids.len();
            for (i, id) in ids.iter().enumerate() {
                let Some(card) = geometry.cards.get(id) else {
                    continue;
                };
                if at.y < card.top() + card.size.height / 2. {
                    index = i;
                    break;
                }
            }
            return Some(DropTarget {
                column: *column,
                index,
            });
        }
        None
    }

    /// Upstream `commitDrag`: the card lands at the slot; every other card keeps its
    /// relative order.
    fn commit_drag(&mut self, id: &str, target: DropTarget) {
        let Some(moved) = self.items.iter().find(|i| i.id == id).cloned() else {
            return;
        };
        let mut rest: Vec<WorkItem> = self.items.iter().filter(|i| i.id != id).cloned().collect();
        let updated = WorkItem {
            column: target.column,
            ..moved
        };
        let anchor = rest
            .iter()
            .filter(|i| i.column == target.column)
            .nth(target.index)
            .map(|i| i.id);
        match anchor.and_then(|a| rest.iter().position(|i| i.id == a)) {
            Some(at) => rest.insert(at, updated),
            None => rest.push(updated),
        }
        self.items = rest;
    }

    /// Upstream `follow`: the drag starts, or follows the pointer.
    fn follow(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(press) = self.press else {
            return;
        };
        let target = self.compute_target(at, press.id);
        self.drag = Some(DragState {
            id: press.id,
            width: press.size.width,
            height: press.size.height,
            offset: press.offset,
            pointer: at,
            target,
        });
        cx.notify();
    }

    /// Upstream `onCardPointerDown`: a press on a card, from its bounds last frame.
    fn press_card(&mut self, id: &'static str, at: Point<Pixels>, touch: bool) {
        let Some(bounds) = self.geometry.borrow().cards.get(id).copied() else {
            return;
        };
        self.press = Some(Press {
            id,
            start: at,
            offset: at - bounds.origin,
            size: bounds.size,
            touch,
        });
    }

    /// Upstream `onMove`: travel past the threshold makes a mouse press a drag.
    fn pointer_moved(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(press) = self.press else {
            return;
        };
        if self.drag.is_none() {
            if press.touch {
                return;
            }
            let travel = (at.x - press.start.x).abs() + (at.y - press.start.y).abs();
            if f32::from(travel) < DRAG_THRESHOLD {
                return;
            }
        }
        self.follow(at, cx);
    }

    /// Upstream `onUp`: a drag lands where its target is.
    fn pointer_up(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take()
            && let Some(target) = drag.target
        {
            self.commit_drag(drag.id, target);
        }
        self.press = None;
        cx.notify();
    }

    /// Upstream `onCancel`.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.press = None;
        self.drag = None;
        cx.notify();
    }

    /// Upstream `isColumnEmpty`.
    fn is_column_empty(&self, column: ColumnId) -> bool {
        let dragged = self.drag.map(|d| d.id);
        !self
            .column_items(column)
            .iter()
            .any(|i| Some(i.id) != dragged)
            && self.drag.and_then(|d| d.target).map(|t| t.column) != Some(column)
    }

    /// Upstream `BoardCard`: a card that a press can carry.
    fn board_card(
        &self,
        item: &WorkItem,
        carried: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let id = item.id;
        let geometry = self.geometry.clone();
        let lift = {
            let this = this.clone();
            move |at: rustryx::primitives::gestures::Point, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    let at = point(px(at.x as f32), px(at.y as f32));
                    s.press_card(id, at, true);
                    s.follow(at, cx);
                })
            }
        };
        let long_press = use_long_press(
            ElementId::Name(format!("kanban-card-hold-{id}").into()),
            LongPressOptions::new(lift),
            window,
            cx,
        );
        let probe = canvas(
            move |bounds, _, _| {
                geometry.borrow_mut().cards.insert(id, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let card = div()
            .id(ElementId::Name(format!("kanban-card-{id}").into()))
            .relative()
            .rounded(t.radius.container)
            .cursor(CursorStyle::OpenHand)
            .hover(|s| s.shadow_token(&t.shadow.med))
            .when(carried, |el| el.hidden())
            .on_mouse_down(MouseButton::Left, {
                let this = this.clone();
                move |event, _, cx| this.update(cx, |s, _| s.press_card(id, event.position, false))
            })
            .child(
                Card::new()
                    .padding(SpacingStep::S3)
                    .child(self.card_body(item, cx)),
            )
            .child(probe);
        long_press.area(card).into_any_element()
    }

    /// Upstream `BoardCardBody`, shared by the lane's card and the carried clone.
    fn card_body(&self, item: &WorkItem, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let (priority, variant) = item.priority.meta();
        let (id, reference) = (item.id, item.reference);
        let mut entries: Vec<MenuEntry> = vec![
            MenuItem::new("open", "Open")
                .on_click(move |window, cx| {
                    // Demo only: replace this toast with the call that performs the action.
                    toast(
                        format!("Demo: {reference} would open here"),
                        format!("open-{reference}"),
                        window,
                        cx,
                    )
                })
                .into(),
            MenuItem::new("assign", "Assign to me")
                .on_click(move |window, cx| {
                    // Demo only: replace this toast with the call that performs the action.
                    toast(
                        format!("Demo: {reference} would be assigned to you here"),
                        format!("assign-{id}"),
                        window,
                        cx,
                    )
                })
                .into(),
            MenuEntry::Divider,
        ];
        entries.extend(COLUMNS.iter().filter(|c| c.id != item.column).map(|c| {
            let this = this.clone();
            let to = c.id;
            MenuEntry::from(
                MenuItem::new(
                    SharedString::from(format!("move-{}", c.title)),
                    format!("Move to {}", c.title),
                )
                .on_click(move |_, cx| {
                    this.update(cx, |s, cx| {
                        s.move_item(id, to);
                        cx.notify();
                    })
                }),
            )
        }));
        Stack::vertical()
            .gap(SpacingStep::S2)
            .child(
                Stack::horizontal()
                    .h_align(StackAlign::Between)
                    .v_align(StackAlign::Start)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .v_align(StackAlign::Center)
                            .wrap(StackWrap::Wrap)
                            .child(Badge::new(item.reference).variant(BadgeVariant::Neutral))
                            .child(Badge::new(priority).variant(variant)),
                    )
                    // The card's own controls take their presses: a press here never
                    // starts a drag.
                    .child(
                        div()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(
                                MoreMenu::new(
                                    ElementId::Name(format!("kanban-card-menu-{id}").into()),
                                    entries,
                                )
                                .label("Work item actions")
                                .size(ElementSize::Sm),
                            ),
                    ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        Heading::new(HeadingLevel::H4, item.title)
                            .accessibility_level(HeadingLevel::H3),
                    )
                    .child(
                        Text::new(item.description)
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                            .max_lines(2),
                    ),
            )
            .child(
                Text::new(format!(
                    "Edited {} \u{b7} Due {}",
                    item.last_edited, item.due_date
                ))
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
            )
            .into_any_element()
    }

    /// Upstream `renderColumnCards`: the lane's cards, the ghost at the landing slot, and
    /// the carried card kept mounted, hidden, in its own lane.
    fn column_cards(
        &self,
        column: ColumnId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let items: Vec<WorkItem> = self.column_items(column).into_iter().cloned().collect();
        let dragged = self.drag.map(|d| d.id);
        let visible: Vec<&WorkItem> = items.iter().filter(|i| Some(i.id) != dragged).collect();
        let carried = items.iter().find(|i| Some(i.id) == dragged);
        let ghost = self
            .drag
            .filter(|d| d.target.is_some_and(|t| t.column == column));
        if visible.is_empty() && ghost.is_none() && carried.is_none() {
            return None;
        }
        let mut nodes: Vec<AnyElement> = visible
            .iter()
            .map(|item| self.board_card(item, false, window, cx))
            .collect();
        if let Some(drag) = ghost
            && let Some(target) = drag.target
        {
            let index = target.index.min(nodes.len());
            nodes.insert(
                index,
                div()
                    .h(drag.height)
                    .flex_none()
                    .rounded(t.radius.container)
                    .bg(t.color.background_muted)
                    .into_any_element(),
            );
        }
        if let Some(item) = carried {
            nodes.push(self.board_card(item, true, window, cx));
        }
        Some(
            Stack::vertical()
                .gap(SpacingStep::S2)
                .children(nodes)
                .into_any_element(),
        )
    }

    /// Upstream `BoardColumn`.
    fn board_column(
        &self,
        meta: &ColumnMeta,
        stacked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let geometry = self.geometry.clone();
        let column = meta.id;
        let count = self.column_items(meta.id).len();
        let probe = canvas(
            move |bounds, _, _| {
                let mut g = geometry.borrow_mut();
                g.columns.retain(|(c, _)| *c != column);
                g.columns.push((column, bounds));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let key = format!("{column:?}").to_lowercase();
        let content = LayoutContent::new(ElementId::Name(format!("kanban-lane-{key}").into()))
            .padding(SpacingStep::S2)
            .child(probe)
            .when(self.is_column_empty(meta.id), |el| {
                el.child(
                    EmptyState::new(meta.empty_title)
                        .compact(true)
                        .description(meta.empty_description)
                        .icon(
                            icon(meta.empty_icon)
                                .size(IconSize::Lg)
                                .color(IconColor::Secondary),
                        )
                        .py(rustryx::theme::current(window, cx).tokens().spacing.s10),
                )
            })
            .children(self.column_cards(meta.id, window, cx));
        let card = Card::new()
            .variant(CardVariant::Muted)
            .padding(SpacingStep::S0)
            .flex_none()
            .map(|el| {
                if stacked {
                    el.w_full()
                } else {
                    el.w(px(COLUMN_WIDTH)).h_full()
                }
            })
            .child(
                Layout::new()
                    .height(if stacked {
                        LayoutHeight::Auto
                    } else {
                        LayoutHeight::Fill
                    })
                    .header(
                        LayoutHeader::new()
                            .has_divider(true)
                            .padding(SpacingStep::S3)
                            .child(
                                Stack::horizontal()
                                    .h_align(StackAlign::Between)
                                    .v_align(StackAlign::Center)
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .v_align(StackAlign::Center)
                                            .child(StatusDot::new(
                                                ElementId::Name(format!("kanban-dot-{key}").into()),
                                                meta.variant,
                                                format!("{} status", meta.title),
                                            ))
                                            .child(
                                                Heading::new(HeadingLevel::H4, meta.title)
                                                    .accessibility_level(HeadingLevel::H2),
                                            )
                                            .child(
                                                InfoTip::new(
                                                    ElementId::Name(
                                                        format!("kanban-tip-{key}").into(),
                                                    ),
                                                    meta.tooltip,
                                                )
                                                .label(format!("About {}", meta.title)),
                                            ),
                                    )
                                    .child(
                                        Text::new(count.to_string())
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary)
                                            .tabular_numbers(true),
                                    ),
                            ),
                    )
                    .content(content),
            );
        card.into_any_element()
    }
}

impl Render for KanbanBoard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let stacked = max_width(SIDE_BY_SIDE_MIN - 1., cx);
        let toolbar = Toolbar::new("kanban-toolbar", "Board actions")
            .gap(SpacingStep::S2)
            .start_content(
                div()
                    .flex()
                    .items_center()
                    .gap(t.spacing.s2)
                    .child(
                        Heading::new(HeadingLevel::H3, "Sprint Board")
                            .accessibility_level(HeadingLevel::H1),
                    )
                    .child(Badge::new(self.items.len().to_string()).variant(BadgeVariant::Neutral)),
            )
            .end_content(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .wrap(StackWrap::Wrap)
                    .child(
                        Selector::new(
                            "kanban-sprint",
                            "Sprint",
                            selector_options(&[
                                ("003", "Sprint 003"),
                                ("002", "Sprint 002"),
                                ("001", "Sprint 001"),
                            ]),
                        )
                        .width(px(200.))
                        .label_hidden(true)
                        .value(Some(self.sprint.clone()))
                        .on_change({
                            let this = this.clone();
                            move |v, _, cx| {
                                if let Some(v) = v {
                                    this.update(cx, |s, cx| {
                                        s.sprint = v;
                                        cx.notify();
                                    })
                                }
                            }
                        }),
                    )
                    .child(
                        Divider::new()
                            .variant(DividerVariant::Strong)
                            .orientation(Orientation::Vertical)
                            .h_auto()
                            .my(t.spacing.s1)
                            .self_stretch(),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .v_align(StackAlign::Center)
                            .child(
                                IconButton::new(
                                    "kanban-sort",
                                    "Sort",
                                    icon(outline::ARROWS_UP_DOWN).size(IconSize::Sm),
                                )
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast("Demo: sort options would open here", "sort", window, cx)
                                }),
                            )
                            .child(
                                IconButton::new(
                                    "kanban-filter",
                                    "Filter",
                                    icon(outline::FUNNEL).size(IconSize::Sm),
                                )
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast("Demo: filters would open here", "filter", window, cx)
                                }),
                            )
                            .child(
                                IconButton::new(
                                    "kanban-search",
                                    "Search",
                                    icon(outline::SEARCH).size(IconSize::Sm),
                                )
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast(
                                        "Demo: search across the board would open here",
                                        "search",
                                        window,
                                        cx,
                                    )
                                }),
                            ),
                    )
                    .child(
                        Button::new("kanban-add", "Add task")
                            .variant(ButtonVariant::Primary)
                            .icon(icon(outline::ADD).size(IconSize::Sm))
                            .on_click(|_, window, cx| {
                                // Demo only: replace this toast with the call that performs the action.
                                toast(
                                    "Demo: a new task form would open here",
                                    "add-task",
                                    window,
                                    cx,
                                )
                            }),
                    ),
            );
        let columns: Vec<AnyElement> = COLUMNS
            .iter()
            .map(|meta| self.board_column(meta, stacked, window, cx))
            .collect();
        let board = div()
            .id("kanban-board-columns")
            .flex()
            .gap(t.spacing.s4)
            .h_full()
            .p(t.spacing.s4)
            .map(|el| {
                if stacked {
                    el.flex_col().overflow_y_scroll()
                } else {
                    el.flex_row().overflow_x_scroll()
                }
            })
            .children(columns);
        // While a press is down, the window's pointer moves and lifts reach the board
        // wherever they happen (upstream's window listeners).
        let listeners = (self.press.is_some() || self.drag.is_some()).then(|| {
            let this = this.clone();
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let (moved, lifted, touched) = (this.clone(), this.clone(), this.clone());
                    window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            moved.update(cx, |s, cx| s.pointer_moved(e.position, cx));
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            lifted.update(cx, |s, cx| s.pointer_up(cx));
                        }
                    });
                    // A finger carries the card: its moves carry it and never scroll the
                    // board.
                    window.on_touch_event(move |e, _, cx| {
                        touched.update(cx, |s, cx| {
                            let carrying = s.drag.is_some();
                            match e.phase {
                                TouchPhase::Moved if carrying => s.follow(e.position, cx),
                                TouchPhase::Ended if carrying => s.pointer_up(cx),
                                TouchPhase::Cancelled => s.cancel(cx),
                                TouchPhase::Ended if s.press.is_some_and(|p| p.touch) => {
                                    s.press = None
                                }
                                _ => {}
                            }
                            carrying
                        })
                    });
                },
            )
            .absolute()
            .size_0()
        });
        let floating = self.drag.and_then(|drag| {
            let item = self.items.iter().find(|i| i.id == drag.id)?.clone();
            let body = self.card_body(&item, cx);
            Some(
                deferred(
                    anchored().position(drag.pointer - drag.offset).child(
                        div()
                            .w(drag.width)
                            .rounded(t.radius.container)
                            .shadow_token(&t.shadow.high)
                            .cursor(CursorStyle::ClosedHand)
                            .child(Card::new().padding(SpacingStep::S3).child(body)),
                    ),
                )
                .with_priority(1),
            )
        });
        // Upstream `<Section height="100dvh">`: the section's surface around a Layout that
        // fills it and takes the section's inset as its own edge (a Section here wraps its
        // children in a box of their own height, so its surface is drawn directly).
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.color.background_surface)
            .relative()
            .when(self.drag.is_some(), |el| el.cursor(CursorStyle::ClosedHand))
            .child(
                Layout::new()
                    .height(LayoutHeight::Fill)
                    .flex_1()
                    .min_h_0()
                    .header(
                        LayoutHeader::new()
                            .has_divider(true)
                            .padding(SpacingStep::S4)
                            .child(toolbar),
                    )
                    // Upstream's LayoutContent (padding 0) holds the board at its full height;
                    // LayoutContent here wraps its children in a box of their own height, so
                    // the board takes the content slot itself, as the main landmark.
                    .content(board.role(Role::Main).flex_1().min_h_0()),
            )
            .children(listeners)
            .children(floating)
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-kanban-board", cx, |_, _| KanbanBoard {
            items: INITIAL_ITEMS.to_vec(),
            sprint: "003".into(),
            drag: None,
            press: None,
            geometry: SharedGeometry::default(),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> KanbanBoard {
        KanbanBoard {
            items: INITIAL_ITEMS.to_vec(),
            sprint: "003".into(),
            drag: None,
            press: None,
            geometry: SharedGeometry::default(),
        }
    }

    fn order(board: &KanbanBoard) -> Vec<(&'static str, ColumnId)> {
        board.items.iter().map(|i| (i.id, i.column)).collect()
    }

    /// Upstream `commitDrag`: the card lands before the card at the index, or at the end
    /// of its lane's items, and the rest keep their order.
    #[test]
    fn a_drop_lands_at_its_slot() {
        let mut b = board();
        b.commit_drag(
            "r2",
            DropTarget {
                column: ColumnId::Todo,
                index: 0,
            },
        );
        assert_eq!(order(&b)[0], ("r2", ColumnId::Todo));
        assert_eq!(
            b.column_items(ColumnId::Todo)
                .iter()
                .map(|i| i.id)
                .collect::<Vec<_>>(),
            ["r2", "t1", "t2"]
        );
        let mut b = board();
        b.commit_drag(
            "t1",
            DropTarget {
                column: ColumnId::InReview,
                index: 0,
            },
        );
        assert_eq!(order(&b).last(), Some(&("t1", ColumnId::InReview)));
        let mut b = board();
        b.commit_drag(
            "p1",
            DropTarget {
                column: ColumnId::InProgress,
                index: 1,
            },
        );
        assert_eq!(
            b.column_items(ColumnId::InProgress)
                .iter()
                .map(|i| i.id)
                .collect::<Vec<_>>(),
            ["p2", "p1"]
        );
    }

    /// Upstream `computeTarget`: the lane under the pointer and the first remaining card
    /// whose middle is below it.
    #[test]
    fn the_target_follows_the_pointer() {
        let b = board();
        {
            let mut g = b.geometry.borrow_mut();
            let lane = |x: f32| Bounds::new(point(px(x), px(0.)), gpui::size(px(300.), px(600.)));
            g.columns = vec![
                (ColumnId::Todo, lane(0.)),
                (ColumnId::InProgress, lane(316.)),
            ];
            let card =
                |x: f32, y: f32| Bounds::new(point(px(x), px(y)), gpui::size(px(280.), px(100.)));
            g.cards.insert("t1", card(10., 10.));
            g.cards.insert("t2", card(10., 120.));
            g.cards.insert("p1", card(326., 10.));
            g.cards.insert("p2", card(326., 120.));
        }
        let at = |x: f32, y: f32| point(px(x), px(y));
        assert_eq!(
            b.compute_target(at(50., 30.), "p1"),
            Some(DropTarget {
                column: ColumnId::Todo,
                index: 0
            })
        );
        assert_eq!(
            b.compute_target(at(50., 100.), "p1"),
            Some(DropTarget {
                column: ColumnId::Todo,
                index: 1
            })
        );
        assert_eq!(
            b.compute_target(at(50., 500.), "p1"),
            Some(DropTarget {
                column: ColumnId::Todo,
                index: 2
            })
        );
        // The dragged card itself is left out.
        assert_eq!(
            b.compute_target(at(400., 30.), "p1"),
            Some(DropTarget {
                column: ColumnId::InProgress,
                index: 0
            })
        );
        assert_eq!(
            b.compute_target(at(400., 200.), "p1"),
            Some(DropTarget {
                column: ColumnId::InProgress,
                index: 1
            })
        );
        assert_eq!(b.compute_target(at(305., 30.), "p1"), None);
    }
}
