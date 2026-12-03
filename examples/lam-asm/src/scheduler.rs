//! The Scheduler (`frontend/src/apps/scheduler`): an account's timetable for its Algo
//! Trading button. Each row is a weekly window (day chips, From and Until time fields, a
//! switch); the week those windows make shows as a week grid. Edits are a draft until
//! saved (DESIGN.md section 6), and saving asks first (T2).

use std::rc::Rc;

use gpui::{
    AnyElement, Context, ElementId, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::*, px,
};
use rustryx::components::button::{
    Button, ButtonVariant, IconButton, SelectionMode, ToggleButton, ToggleButtonGroup,
};
use rustryx::components::choice::Switch;
use rustryx::components::containers::Card;
use rustryx::components::icon::Icon;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextType};
use rustryx::components::time_input::TimeInput;
use rustryx::i18n::TimeZoneChoice;
use rustryx::i18n::date::{HourFormat, PlainDate, PlainDateTime, PlainTime};
use rustryx::i18n::datetime::instant_in_zone;
use rustryx::lab::schedule::{
    CalendarEvent, Schedule, ScheduleCategory, ScheduleEventColor, ScheduleTimeGridViewOptions,
    ScheduleView, ScheduleWeeklyViewOptions, create_schedule_weekly_view,
};

use crate::safety::{self, Confirm, Tier};
use crate::{LamAsm, icons, page_header};

/// The days, as their chips name them, Monday first.
pub(crate) const DAYS: [(&str, &str); 7] = [
    ("mon", "Mon"),
    ("tue", "Tue"),
    ("wed", "Wed"),
    ("thu", "Thu"),
    ("fri", "Fri"),
    ("sat", "Sat"),
    ("sun", "Sun"),
];

/// One weekly window: Algo Trading on from `from` until `until` on `days`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TimeWindow {
    pub days: Vec<SharedString>,
    pub from: Option<PlainTime>,
    pub until: Option<PlainTime>,
    pub enabled: bool,
}

/// What a schedule card saves.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Draft {
    pub managed: bool,
    pub close_on_off: bool,
    pub windows: Vec<TimeWindow>,
}

pub(crate) struct State {
    pub saved: Draft,
    pub draft: Draft,
    /// Accounts whose Algo Trading was switched off by hand.
    pub algo_off: Vec<SharedString>,
    /// The week grid's view, made the first time the page draws: nothing at the app's start
    /// reaches the grid's code, so a split build (`split.rs`) leaves it in the page's module.
    view: Option<ScheduleView>,
}

fn time(hour: u8, minute: u8) -> PlainTime {
    PlainTime {
        hour,
        minute,
        second: 0,
    }
}

impl State {
    pub fn new() -> Self {
        let weekdays: Vec<SharedString> = DAYS[..5]
            .iter()
            .map(|(k, _)| SharedString::from(*k))
            .collect();
        let saved = Draft {
            managed: true,
            close_on_off: false,
            windows: vec![
                TimeWindow {
                    days: weekdays,
                    from: Some(time(8, 0)),
                    until: Some(time(17, 30)),
                    enabled: true,
                },
                TimeWindow {
                    days: vec!["tue".into(), "thu".into()],
                    from: Some(time(19, 0)),
                    until: Some(time(23, 0)),
                    enabled: true,
                },
                TimeWindow {
                    days: vec!["sun".into()],
                    from: Some(time(22, 0)),
                    until: Some(time(23, 59)),
                    enabled: false,
                },
            ],
        };
        State {
            draft: saved.clone(),
            saved,
            algo_off: Vec::new(),
            view: None,
        }
    }

    /// The week grid's view, made once.
    fn view(&mut self) -> ScheduleView {
        self.view
            .get_or_insert_with(|| {
                create_schedule_weekly_view(ScheduleWeeklyViewOptions {
                    week_starts_on: 1,
                    time_grid: ScheduleTimeGridViewOptions {
                        min_hour: 6.,
                        max_hour: 24.,
                        ..Default::default()
                    },
                })
            })
            .clone()
    }

    fn changes(&self) -> usize {
        let mut n = usize::from(self.saved.managed != self.draft.managed)
            + usize::from(self.saved.close_on_off != self.draft.close_on_off);
        let (a, b) = (&self.saved.windows, &self.draft.windows);
        n += a.len().abs_diff(b.len());
        n += a.iter().zip(b).filter(|(x, y)| x != y).count();
        n
    }
}

/// The week the grid shows: Monday, November 30, 2026, in UTC.
const WEEK: PlainDate = PlainDate {
    year: 2026,
    month: 11,
    day: 30,
};

fn at(date: PlainDate, t: PlainTime) -> f64 {
    instant_in_zone(
        PlainDateTime::new(date, t),
        &TimeZoneChoice::Iana("UTC".into()),
    ) as f64
        * 1000.
}

/// The windows as this week's events (a window past midnight ends the next day).
fn events(draft: &Draft) -> Vec<CalendarEvent> {
    let mut events = Vec::new();
    for (w, window) in draft.windows.iter().enumerate() {
        let (Some(from), Some(until)) = (window.from, window.until) else {
            continue;
        };
        if !window.enabled || !draft.managed {
            continue;
        }
        for (d, (key, label)) in DAYS.iter().enumerate() {
            if !window.days.iter().any(|k| k == key) {
                continue;
            }
            let day = WEEK.add_days(d as i64);
            let end_day = if (until.hour, until.minute) <= (from.hour, from.minute) {
                day.add_days(1)
            } else {
                day
            };
            events.push(
                CalendarEvent::instant(
                    format!("window-{w}-{key}"),
                    format!("Algo on · {label}"),
                    at(day, from),
                    at(end_day, until),
                )
                .category("Algo on".to_string()),
            );
        }
    }
    events
}

fn fmt(t: Option<PlainTime>) -> String {
    t.map_or_else(
        || "--:--".into(),
        |t| format!("{:02}:{:02}", t.hour, t.minute),
    )
}

/// The Scheduler for the current account.
pub(crate) fn page(app: &mut LamAsm, _window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let account: SharedString = app.account().name.into();
    let live = app.account().live;
    let draft = app.scheduler.draft.clone();
    let algo_on = app.account().algo_on && !app.scheduler.algo_off.contains(&account);

    let mut rows = Stack::vertical().gap(SpacingStep::S3);
    for (i, window) in draft.windows.iter().enumerate() {
        let key = |part: &str| ElementId::Name(format!("window-{i}-{part}").into());
        let days = {
            let handle = handle.clone();
            ToggleButtonGroup::new(key("days"), "Days", SelectionMode::Multiple)
                .value(window.days.clone())
                .on_change(move |days, _, cx| {
                    handle.update(cx, |this, _| {
                        if let Some(w) = this.scheduler.draft.windows.get_mut(i) {
                            w.days = days;
                        }
                    })
                })
                .children(DAYS.iter().map(|(value, label)| {
                    ToggleButton::new(
                        ElementId::Name(format!("window-{i}-day-{value}").into()),
                        *label,
                    )
                    .value(*value)
                }))
        };
        let from = {
            let handle = handle.clone();
            TimeInput::new(key("from"), "From", window.from)
                .hour_format(HourFormat::H24)
                .on_change(move |t, _, cx| {
                    handle.update(cx, |this, _| {
                        if let Some(w) = this.scheduler.draft.windows.get_mut(i) {
                            w.from = t;
                        }
                    })
                })
        };
        let until = {
            let handle = handle.clone();
            TimeInput::new(key("until"), "Until", window.until)
                .hour_format(HourFormat::H24)
                .on_change(move |t, _, cx| {
                    handle.update(cx, |this, _| {
                        if let Some(w) = this.scheduler.draft.windows.get_mut(i) {
                            w.until = t;
                        }
                    })
                })
        };
        let enabled = {
            let handle = handle.clone();
            Switch::new(key("enabled"), "On", window.enabled).on_change(move |on, _, cx| {
                handle.update(cx, |this, _| {
                    if let Some(w) = this.scheduler.draft.windows.get_mut(i) {
                        w.enabled = on;
                    }
                })
            })
        };
        let remove = {
            let handle = handle.clone();
            let removed = window.clone();
            IconButton::new(
                key("remove"),
                format!(
                    "Remove the {}–{} window",
                    fmt(window.from),
                    fmt(window.until)
                ),
                Icon::new(icons::source(icons::TRASH)),
            )
            .variant(ButtonVariant::Ghost)
            .on_click(move |_, window, cx| {
                // T1: the draft loses the row at once; Undo puts it back.
                handle.update(cx, |this, _| {
                    if i < this.scheduler.draft.windows.len() {
                        this.scheduler.draft.windows.remove(i);
                    }
                });
                let restore = handle.clone();
                let row = removed.clone();
                safety::undo_toast(
                    format!("Removed the {}–{} window.", fmt(row.from), fmt(row.until)),
                    move |_, cx| {
                        let row = row.clone();
                        restore.update(cx, |this, _| {
                            let windows = &mut this.scheduler.draft.windows;
                            windows.insert(i.min(windows.len()), row);
                        })
                    },
                    window,
                    cx,
                );
            })
        };
        let past_midnight = matches!((window.from, window.until), (Some(f), Some(u)) if (u.hour, u.minute) <= (f.hour, f.minute));
        rows = rows.child(
            Card::new().child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S4)
                            .v_align(StackAlign::End)
                            .wrap(rustryx::components::layout::StackWrap::Wrap)
                            .child(days)
                            .child(div().w(px(120.)).child(from))
                            .child(div().w(px(120.)).child(until))
                            .child(enabled)
                            .child(div().flex_1())
                            .child(remove),
                    )
                    .when(past_midnight, |s| {
                        s.child(Text::new("Runs past midnight.").text_type(TextType::Supporting))
                    }),
            ),
        );
    }
    let add = {
        let handle = handle.clone();
        Button::new("add-window", "Add a time")
            .variant(ButtonVariant::Secondary)
            .icon(Icon::new(icons::source(icons::PLUS)))
            .on_click(move |_, _, cx| {
                handle.update(cx, |this, _| {
                    this.scheduler.draft.windows.push(TimeWindow {
                        days: DAYS[..5]
                            .iter()
                            .map(|(k, _)| SharedString::from(*k))
                            .collect(),
                        from: Some(time(9, 0)),
                        until: Some(time(12, 0)),
                        enabled: true,
                    })
                })
            })
    };

    let algo = {
        let handle = handle.clone();
        let account = account.clone();
        Switch::new("scheduler-algo", "Algo Trading", algo_on)
            .description("This terminal's own button. A switch by hand holds until the schedule's next change.")
            .on_change(move |on, _, cx| {
                let target = handle.clone();
                let name = account.clone();
                safety::ask(
                    &handle,
                    Confirm {
                        tier: Tier::Confirm,
                        title: format!("turn Algo {} for {account}", if on { "on" } else { "off" }).into(),
                        what: if on {
                            format!("The EAs on {account} start opening trades again.").into()
                        } else {
                            format!("3 EAs on {account} stop opening trades. Open trades stay open.").into()
                        },
                        account: (account.clone(), live),
                        effects: Vec::new(),
                        verb: if on { "Turn Algo on" } else { "Turn Algo off" }.into(),
                        password: false,
                        run: Rc::new(move |window, cx| {
                            let name = name.clone();
                            target.update(cx, |this, _| {
                                if on {
                                    this.scheduler.algo_off.retain(|a| *a != name);
                                } else if !this.scheduler.algo_off.contains(&name) {
                                    this.scheduler.algo_off.push(name.clone());
                                }
                            });
                            show_toast(ToastOptions::new(format!("Algo Trading is {} on {name}.", if on { "on" } else { "off" })), window, cx);
                        }),
                    },
                    cx,
                );
            })
    };
    let managed = {
        let handle = handle.clone();
        Switch::new("scheduler-managed", "Account Scheduler", draft.managed)
            .description("Manage this account's Algo Trading button by the timetable below.")
            .on_change(move |on, _, cx| {
                handle.update(cx, |this, _| this.scheduler.draft.managed = on)
            })
    };
    let close_on_off = {
        let handle = handle.clone();
        Switch::new(
            "scheduler-close",
            "Close all trades when switched off",
            draft.close_on_off,
        )
        .description(
            "Every switch-off by this schedule closes all open positions and pending orders.",
        )
        .on_change(move |on, _, cx| {
            handle.update(cx, |this, _| this.scheduler.draft.close_on_off = on)
        })
    };

    let week = Schedule::new(
        "scheduler-week",
        app.scheduler.view(),
        events(&draft),
        at(WEEK.add_days(2), time(12, 0)),
    )
    .categories([ScheduleCategory::new("Algo on", ScheduleEventColor::Green)])
    .timezone_id("UTC".to_string())
    .heading_level(3);

    let body = Stack::vertical()
        .gap(SpacingStep::S6)
        .child(
            Card::new().child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(managed)
                    .child(Divider::new())
                    .child(algo)
                    .child(close_on_off),
            ),
        )
        .child(Heading::new(HeadingLevel::H2, "Timetable"))
        .child(
            Text::new("Times are 24-hour, in UTC (the broker's server time).")
                .text_type(TextType::Supporting),
        )
        .child(rows)
        .child(div().child(add))
        .child(Heading::new(HeadingLevel::H2, "This week"))
        .child(div().h(px(520.)).flex().flex_col().child(week.h_full()));

    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(gpui::px(24.))
                .pt(gpui::px(16.))
                .child(page_header(
                    format!("Scheduler · {account}"),
                    format!("When {account}'s Algo Trading goes on and off"),
                    None,
                )),
        )
        .content(
            LayoutContent::new("scheduler")
                .padding(SpacingStep::S6)
                .child(body),
        )
        .into_any_element()
}

/// The save bar while the schedule has unsaved edits; saving asks first (T2).
pub(crate) fn save_bar(app: &LamAsm, cx: &mut Context<LamAsm>) -> Option<AnyElement> {
    let changes = app.scheduler.changes();
    if changes == 0 {
        return None;
    }
    let handle = LamAsm::handle(cx);
    let account: SharedString = app.account().name.into();
    let live = app.account().live;
    let discard = handle.clone();
    let save = handle.clone();
    let name = account.clone();
    Some(crate::settings::save_bar(
        "scheduler-save-bar",
        changes,
        move |_, cx| {
            discard.update(cx, |this, _| {
                this.scheduler.draft = this.scheduler.saved.clone()
            })
        },
        move |_, cx| {
            let target = save.clone();
            let account = name.clone();
            safety::ask(
                &save,
                Confirm {
                    tier: Tier::Confirm,
                    title: format!("save the schedule for {name}").into(),
                    what: format!(
                        "The schedule for {name} is saved and takes effect straight away."
                    )
                    .into(),
                    account: (name.clone(), live),
                    effects: Vec::new(),
                    verb: "Save schedule".into(),
                    password: false,
                    run: Rc::new(move |window, cx| {
                        target.update(cx, |this, _| {
                            this.scheduler.saved = this.scheduler.draft.clone()
                        });
                        show_toast(
                            ToastOptions::new(format!(
                                "Saved. {account}'s schedule takes effect now."
                            )),
                            window,
                            cx,
                        );
                    }),
                },
                cx,
            );
        },
    ))
}
