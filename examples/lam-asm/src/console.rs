//! The System Console (`frontend/src/apps/console`): the hub's and the connectors' logs as
//! a live stream, filtered by source and to errors, following the newest line; clearing
//! the view is T1 (Undo brings it back).

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};
use rustryx::components::button::{Button, ButtonVariant, ToggleButton};
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::lab::log_stream::{LogEntry, LogStream, LogStreamLevel, LogStreamVariant};

use crate::data::{self, LogLine};
use crate::{LamAsm, page_header, safety};

pub(crate) struct State {
    pub lines: Vec<LogLine>,
    pub source: String,
    pub errors_only: bool,
    pub following: bool,
}

impl State {
    pub fn new() -> Self {
        State {
            lines: data::log_lines(),
            source: "all".into(),
            errors_only: false,
            following: true,
        }
    }
}

fn level(level: u8) -> LogStreamLevel {
    match level {
        1 => LogStreamLevel::Warn,
        2 => LogStreamLevel::Error,
        3 => LogStreamLevel::Debug,
        _ => LogStreamLevel::Info,
    }
}

pub(crate) fn page(app: &mut LamAsm, _window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let state = &app.console;
    let entries: Vec<LogEntry> = state
        .lines
        .iter()
        .enumerate()
        .filter(|(_, (_, lvl, source, _))| {
            (state.source == "all" || *source == state.source)
                && (!state.errors_only || *lvl >= 1 && *lvl <= 2)
        })
        .map(|(i, (time, lvl, source, message))| {
            LogEntry::new(
                format!("log-{i}"),
                time.clone(),
                level(*lvl),
                message.clone(),
            )
            .source(*source)
        })
        .collect();
    let shown = entries.len();
    let sources = {
        let handle = handle.clone();
        let mut control = SegmentedControl::new("console-source", "Source", state.source.clone())
            .on_change(move |value, _, cx| {
                handle.update(cx, |this, _| this.console.source = value.to_string())
            })
            .item(SegmentedControlItem::new("all", "All"));
        for source in data::SOURCES {
            control = control.item(SegmentedControlItem::new(source, source));
        }
        control
    };
    let errors = {
        let handle = handle.clone();
        ToggleButton::new("console-errors", "Errors only")
            .pressed(state.errors_only)
            .on_pressed_change(move |on, _, _, cx| {
                handle.update(cx, |this, _| this.console.errors_only = on)
            })
    };
    let follow = {
        let handle = handle.clone();
        ToggleButton::new("console-follow", "Follow new logs")
            .pressed(state.following)
            .on_pressed_change(move |on, _, _, cx| {
                handle.update(cx, |this, _| this.console.following = on)
            })
    };
    let clear = {
        let handle = handle.clone();
        Button::new("console-clear", "Clear the view")
            .variant(ButtonVariant::Ghost)
            .on_click(move |_, window, cx| {
                let kept = handle
                    .read(cx, |this| this.console.lines.clone())
                    .unwrap_or_default();
                handle.update(cx, |this, _| this.console.lines.clear());
                let restore = handle.clone();
                safety::undo_toast(
                    "Cleared the view. The hub keeps the history.",
                    move |_, cx| {
                        let kept = kept.clone();
                        restore.update(cx, |this, _| this.console.lines = kept)
                    },
                    window,
                    cx,
                );
            })
    };
    let following = {
        let handle = handle.clone();
        LogStream::new("console-log", entries)
            .variant(LogStreamVariant::Terminal)
            .label("Hub and connector logs")
            .following(state.following)
            .on_follow_change(move |on, _, cx| {
                handle.update(cx, |this, _| this.console.following = on)
            })
            .max_height(px(560.))
    };
    let body = Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(sources)
                .child(div().flex_1())
                .child(errors)
                .child(follow)
                .child(clear),
        )
        .child(following);
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(gpui::px(24.))
                .pt(gpui::px(16.))
                .child(page_header(
                    "System Console",
                    format!("{shown} lines · newest at the bottom"),
                    None,
                )),
        )
        .content(
            LayoutContent::new("console")
                .padding(SpacingStep::S6)
                .child(body),
        )
        .into_any_element()
}
