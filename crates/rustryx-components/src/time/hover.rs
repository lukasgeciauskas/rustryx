//! Timestamp's hover card, upstream `TimestampHoverCard`: the instant in
//! full, or in each of `tooltip_entries`' zones and formats, one line each,
//! with copy buttons on the copyable ones.

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClipboardItem, ElementId, GridTrack, IntoElement, ParentElement, SharedString,
    Styled, Window, div,
};
use rustryx_i18n::{I18n, InstantFormat, LogicalStyled, TimeZoneChoice};
use rustryx_primitives::{Politeness, announce};
use rustryx_theme::current;
use web_time::Instant;

use crate::button::{ButtonVariant, IconButton};
use crate::icon::IconSize;
use crate::layout::VisuallyHidden;
use rustryx_primitives::ElementSize;

/// How long a copy button shows that it copied.
const COPY_FEEDBACK: Duration = Duration::from_millis(1500);

/// One line of a Timestamp's hover card, upstream `TimestampTooltipEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TimestampEntry {
    /// An IANA zone, or `"local"` for the viewer's; else the Timestamp's
    /// zone.
    pub timezone_id: Option<String>,
    /// The format; the full style by default.
    pub format: Option<InstantFormat>,
    /// A label before the time, such as the zone's name.
    pub label: Option<SharedString>,
    /// Shows a copy button for the line.
    pub copyable: bool,
}

impl TimestampEntry {
    /// A line in the Timestamp's zone, in the full style, with no label or copy button.
    pub fn new() -> Self {
        Self::default()
    }

    /// Upstream `timezoneID`.
    #[must_use]
    pub fn timezone_id(mut self, id: impl Into<String>) -> Self {
        self.timezone_id = Some(id.into());
        self
    }

    /// Upstream `format`.
    #[must_use]
    pub fn format(mut self, format: InstantFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// Upstream `label`.
    #[must_use]
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Upstream `isCopyable`.
    #[must_use]
    pub fn copyable(mut self, copyable: bool) -> Self {
        self.copyable = copyable;
        self
    }
}

/// A line as shown.
pub(crate) struct Line {
    pub label: Option<SharedString>,
    pub zone_name: SharedString,
    pub value: SharedString,
    pub copyable: bool,
}

fn resolve(id: Option<&str>) -> Option<TimeZoneChoice> {
    match id {
        None => None,
        Some(id) if id.eq_ignore_ascii_case("local") => Some(TimeZoneChoice::Local),
        Some(id) => Some(TimeZoneChoice::Iana(id.to_string())),
    }
}

/// Upstream `formatTooltipLines`; with no entries, the full time, copyable.
pub(crate) fn lines(
    i18n: &I18n,
    seconds: i64,
    entries: &[TimestampEntry],
    default_zone: &TimeZoneChoice,
) -> Vec<Line> {
    if entries.is_empty() {
        return vec![Line {
            label: None,
            zone_name: i18n
                .format_zone_name(seconds, &TimeZoneChoice::Local)
                .into(),
            value: i18n
                .format_instant(seconds, InstantFormat::Full, &TimeZoneChoice::Local, true)
                .into(),
            copyable: true,
        }];
    }
    let zones: Vec<TimeZoneChoice> = entries
        .iter()
        .map(|e| resolve(e.timezone_id.as_deref()).unwrap_or_else(|| default_zone.clone()))
        .collect();
    let key = |z: &TimeZoneChoice| match z {
        TimeZoneChoice::Local => "local".to_string(),
        TimeZoneChoice::Iana(id) => id.to_lowercase(),
    };
    let mut keys: Vec<String> = zones.iter().map(key).collect();
    keys.push(key(default_zone));
    keys.sort();
    keys.dedup();
    let multiple = keys.len() > 1;
    entries
        .iter()
        .zip(zones)
        .map(|(entry, zone)| {
            let format = entry.format.unwrap_or(InstantFormat::Full);
            let named = matches!(zone, TimeZoneChoice::Iana(_));
            let show_zone = match format {
                InstantFormat::Full | InstantFormat::FullLongZone => true,
                InstantFormat::DateTime | InstantFormat::Time => multiple || named,
                _ => false,
            };
            Line {
                label: entry.label.clone(),
                zone_name: i18n.format_zone_name(seconds, &zone).into(),
                value: i18n
                    .format_instant(seconds, format, &zone, show_zone)
                    .into(),
                copyable: entry.copyable,
            }
        })
        .collect()
}

/// The card's content: a grid of label, value and copy-action columns, each
/// present only when a line needs it.
pub(crate) fn card_content(
    id: &ElementId,
    lines: Vec<Line>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let dir = rustryx_i18n::use_direction(cx);
    let theme = current(window, cx);
    let t = theme.tokens();
    let label_column = lines
        .iter()
        .any(|l| l.label.as_ref().is_some_and(|l| !l.is_empty()));
    let action_column = lines.iter().any(|l| l.copyable);
    let mut columns = Vec::new();
    if label_column {
        columns.push(GridTrack::Auto);
    }
    columns.push(GridTrack::Fr(1.));
    if action_column {
        columns.push(GridTrack::Auto);
    }
    let mut grid = div()
        .grid()
        .grid_template_columns(columns)
        .items_center()
        .gap_x(t.spacing.s4)
        .gap_y(t.spacing.s2);
    for (i, line) in lines.into_iter().enumerate() {
        let hidden_zone = VisuallyHidden::new().child(line.zone_name.clone());
        if label_column {
            let label = div()
                .whitespace_nowrap()
                .text_size(t.text.supporting.size)
                .line_height(gpui::relative(t.text.supporting.leading))
                .text_color(t.color.text_secondary);
            grid = grid.child(match line.label.filter(|l| !l.is_empty()) {
                Some(text) => label.child(text).into_any_element(),
                None => label.relative().child(hidden_zone).into_any_element(),
            });
        }
        let mut value = div()
            .relative()
            .whitespace_nowrap()
            .text_size(t.text.body.size)
            .line_height(gpui::relative(t.text.body.leading))
            .text_color(t.color.text_primary)
            .child(line.value.clone());
        if !label_column {
            // The zone names the row for assistive technology.
            value = value.child(VisuallyHidden::new().child(line.zone_name));
        }
        grid = grid.child(value);
        if action_column {
            grid = grid.child(
                div()
                    .flex_row_logical(dir)
                    .map(|mut el| {
                        // Toward the row's main end, which a mirrored row puts on the left.
                        el.style().justify_content = Some(gpui::JustifyContent::FlexEnd);
                        el
                    })
                    .items_center()
                    .children(
                        line.copyable
                            .then(|| copy_button(id, i, line.value, window, cx)),
                    ),
            );
        }
    }
    grid.into_any_element()
}

/// A line's copy button, upstream `CopyButton`: it copies the value and
/// shows a check for a moment.
fn copy_button(
    id: &ElementId,
    index: usize,
    value: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let i18n = rustryx_i18n::current(cx);
    let button_id = ElementId::NamedInteger(format!("{id}-copy").into(), index as u64);
    // When the last copy succeeded and when the last write failed (upstream
    // useClipboardCopy's `isCopied` and `isFailed`).
    let copied_at = window.use_keyed_state(
        ElementId::NamedInteger(format!("{id}-copied").into(), index as u64),
        cx,
        |_, _| (None::<Instant>, None::<Instant>),
    );
    let now = cx.background_executor().now();
    let recent = |at: Option<Instant>| {
        at.is_some_and(|at| now.saturating_duration_since(at) < COPY_FEEDBACK)
    };
    let (copied, failed) = {
        let (copied, failed) = *copied_at.read(cx);
        (recent(copied), recent(failed))
    };
    let (icon, tooltip, label) = if failed {
        let failed = i18n.t("@astryx.timestamp.copyFailed");
        ("close", failed.clone(), failed)
    } else if copied {
        let copied = i18n.t("@astryx.timestamp.copied");
        ("check", copied.clone(), copied)
    } else {
        (
            "copy",
            i18n.t("@astryx.timestamp.copy"),
            i18n.format(
                "@astryx.timestamp.copyValue",
                &[("value", value.to_string().into())],
            ),
        )
    };
    let announcement = i18n.t("@astryx.timestamp.copied");
    let failure = i18n.t("@astryx.timestamp.copyFailed");
    // The theme's `timestamp-copy` slot over the row's own icon; a hidden glyph keeps the
    // button, its size and its name.
    let glyph: gpui::AnyElement = match crate::icon::component_slot_icon(
        crate::icon::TIMESTAMP_COPY,
        if copied && !failed { "copied" } else { "idle" },
        crate::icon::ResolvedComponentIcon::new(icon).size(IconSize::Sm),
        cx,
    ) {
        Some(icon) => gpui::IntoElement::into_any_element(icon),
        None => gpui::IntoElement::into_any_element(gpui::Styled::size(gpui::div(), gpui::px(16.))),
    };
    IconButton::new(button_id, label, glyph)
        .variant(ButtonVariant::Ghost)
        .size(ElementSize::Sm)
        .tooltip(tooltip)
        .tooltip_in_name()
        .on_click(move |_, window, cx| {
            // The write reports its outcome (fork patch R40): a failure leaves the copied
            // state as it was and shows the cross for as long, announced assertively.
            let write = cx.write_to_clipboard_async(ClipboardItem::new_string(value.to_string()));
            let (copied_at, announcement, failure) =
                (copied_at.clone(), announcement.clone(), failure.clone());
            window
                .spawn(cx, async move |cx| {
                    let ok = write.await.is_ok();
                    let timer = cx.update(|window, cx| {
                        let now = cx.background_executor().now();
                        if ok {
                            copied_at.update(cx, |at, _| *at = (Some(now), None));
                            announce(announcement, Politeness::Polite, window, cx);
                        } else {
                            copied_at.update(cx, |at, _| at.1 = Some(now));
                            announce(failure, Politeness::Assertive, window, cx);
                        }
                        window.refresh();
                        // Back to the copy icon once the feedback ends.
                        cx.background_executor().timer(COPY_FEEDBACK)
                    });
                    if let Ok(timer) = timer {
                        timer.await;
                        cx.update(|window, _| window.refresh()).ok();
                    }
                })
                .detach();
        })
        .into_any_element()
}

#[cfg(test)]
mod copy_tests {
    use gpui::{
        Context, InteractiveElement as _, IntoElement, Modifiers, Render, TestAppContext,
        VisualTestContext, Window, div,
    };

    use super::*;

    struct Host;

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(
                    div()
                        .absolute()
                        .debug_selector(|| "wrap".into())
                        .child(copy_button(
                            &ElementId::Name("ts".into()),
                            0,
                            "2026-11-30".into(),
                            window,
                            cx,
                        )),
                )
        }
    }

    /// The copy button's accessible name.
    fn name(cx: &mut VisualTestContext) -> Option<String> {
        cx.activate_accessibility();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let tree = cx
            .accessibility_tree()
            .expect("a screen reader is attached");
        tree.nodes
            .iter()
            .find(|(_, node)| node.role() == gpui::accesskit::Role::Button)
            .and_then(|(_, node)| node.label().map(str::to_string))
    }

    fn click(cx: &mut VisualTestContext) {
        let at = cx.debug_bounds("wrap").expect("the button").center();
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
    }

    // Upstream's CopyButton (useClipboardCopy): a write the platform refuses (fork patch
    // R40) names the button with the failure, as long as a copy would show its check;
    // the next write that succeeds is a copy.
    #[gpui::test]
    fn a_refused_write_names_the_failure_and_a_later_one_copies(cx: &mut TestAppContext) {
        cx.update(|cx| {
            rustryx_theme::init(cx);
            rustryx_primitives::focus::init(cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.run_until_parked();
        let t = |key: &str, cx: &mut VisualTestContext| {
            cx.update(|_, cx| rustryx_i18n::current(cx).t(key).to_string())
        };
        cx.set_clipboard_write_error(Some(gpui::ClipboardWriteError::Failed("busy".into())));
        click(cx);
        assert_eq!(name(cx), Some(t("@astryx.timestamp.copyFailed", cx)));
        cx.set_clipboard_write_error(None);
        cx.executor().advance_clock(COPY_FEEDBACK);
        cx.run_until_parked();
        click(cx);
        assert_eq!(name(cx), Some(t("@astryx.timestamp.copied", cx)));
        let held = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert_eq!(held.as_deref(), Some("2026-11-30"));
    }
}
