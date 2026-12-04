//! Settings (`frontend/src/apps/settings`): General, Display and notifications, and
//! Customize (`Customize.tsx`): the accent and LIVE colors on the ColorPicker, with presets,
//! a contrast check, a preview and a reset. Every section is a draft; the save bar appears
//! while anything is unsaved (DESIGN.md section 6), and Save applies it (the accent colors
//! the whole app).
//!
//! On the web, a device test's Web Push check sits under Notifications when the address
//! gives a VAPID key (`?vapid=`, `device_test`): it subscribes this browser and shows the
//! subscription to send pushes to.

use gpui::{
    AnyElement, App, ClipboardItem, Context, IntoElement, ParentElement, SharedString, Styled,
    Window, div, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::Switch;
use rustryx::components::color_picker::{ColorPicker, ColorSwatch, RgbColor};
use rustryx::components::containers::Card;
use rustryx::components::date_input::DateInput;
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::InputStatus;
use rustryx::components::icon::Icon;
use rustryx::components::input::{NumberInput, TextInput};
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::link::Link;
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::selector::Selector;
use rustryx::components::status::Badge;
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextType, WordBreak};
use rustryx::components::time_input::TimeInput;
use rustryx::i18n::date::{HourFormat, PlainDate, PlainTime};
use rustryx::primitives::route::{self, Route};
use rustryx::primitives::web_push::{self, PushError};
use rustryx::theme::TokenValue;

use crate::{Handle, LamAsm, icons, page_header};

/// LAM ASM's default accent (cyan) and LIVE color (violet).
pub(crate) const DEFAULT_ACCENT: RgbColor = RgbColor::from_u32(0x00a0d0);
pub(crate) const DEFAULT_LIVE: RgbColor = RgbColor::from_u32(0xc084fc);

/// Everything Settings saves.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Settings {
    pub mt5_folder: SharedString,
    pub excel_file: SharedString,
    pub hub_port: Option<f64>,
    pub timezone: SharedString,
    pub compact: bool,
    pub desktop_notifications: bool,
    pub reminder_minutes: Option<f64>,
    pub statement_start: Option<PlainDate>,
    pub report_time: Option<PlainTime>,
    pub accent: RgbColor,
    pub live: RgbColor,
}

pub(crate) struct State {
    pub saved: Settings,
    pub draft: Settings,
    /// The Web Push test (`?vapid=`), which saves nothing.
    pub push: PushTest,
}

/// The Web Push test's state.
#[derive(Default)]
pub(crate) struct PushTest {
    /// A subscription, or its end, is under way.
    pub busy: bool,
    /// The subscription's JSON, while this browser is subscribed.
    pub subscription: Option<SharedString>,
    /// What the last attempt came to, in a sentence.
    pub outcome: Option<(BannerStatus, SharedString)>,
}

impl State {
    pub fn new() -> Self {
        let saved = Settings {
            mt5_folder: "C:\\Users\\trader\\AppData\\Roaming\\MetaQuotes\\Terminal\\Common\\Files"
                .into(),
            excel_file: "C:\\Users\\trader\\Documents\\Trading_Statistics.xlsx".into(),
            hub_port: Some(8765.),
            timezone: "Europe/London".into(),
            compact: false,
            desktop_notifications: true,
            reminder_minutes: Some(15.),
            statement_start: Some(PlainDate {
                year: 2026,
                month: 1,
                day: 5,
            }),
            report_time: Some(PlainTime {
                hour: 22,
                minute: 5,
                second: 0,
            }),
            accent: DEFAULT_ACCENT,
            live: DEFAULT_LIVE,
        };
        State {
            draft: saved.clone(),
            saved,
            push: PushTest::default(),
        }
    }

    fn changes(&self) -> usize {
        let (a, b) = (&self.saved, &self.draft);
        [
            a.mt5_folder != b.mt5_folder,
            a.excel_file != b.excel_file,
            a.hub_port != b.hub_port,
            a.timezone != b.timezone,
            a.compact != b.compact,
            a.desktop_notifications != b.desktop_notifications,
            a.reminder_minutes != b.reminder_minutes,
            a.statement_start != b.statement_start,
            a.report_time != b.report_time,
            a.accent != b.accent,
            a.live != b.live,
        ]
        .iter()
        .filter(|c| **c)
        .count()
    }
}

/// The save bar: how many changes wait, Discard and Save.
pub(crate) fn save_bar(
    id: &'static str,
    changes: usize,
    on_discard: impl Fn(&mut Window, &mut App) + 'static,
    on_save: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    Stack::horizontal()
        .id(id)
        .gap(SpacingStep::S3)
        .v_align(StackAlign::Center)
        .child(
            div().flex_1().child(
                Text::new(if changes == 1 {
                    "1 unsaved change".to_string()
                } else {
                    format!("{changes} unsaved changes")
                })
                .text_type(TextType::Label),
            ),
        )
        .child(
            Button::new(format!("{id}-discard"), "Discard")
                .variant(ButtonVariant::Ghost)
                .on_click(move |_, window, cx| on_discard(window, cx)),
        )
        .child(
            Button::new(format!("{id}-save"), "Save")
                .on_click(move |_, window, cx| on_save(window, cx)),
        )
        .into_any_element()
}

/// LAM ASM's accent presets (`lib/theme.ts`).
fn accent_presets() -> Vec<ColorSwatch> {
    [
        (0x00a0d0, "Cyan"),
        (0x3b82f6, "Blue"),
        (0x8b5cf6, "Violet"),
        (0x14b8a6, "Teal"),
        (0xf59e0b, "Amber"),
        (0xf43f5e, "Rose"),
    ]
    .into_iter()
    .map(|(rgb, name)| ColorSwatch::new(RgbColor::from_u32(rgb), name))
    .collect()
}

/// WCAG's contrast of two colors.
fn contrast(a: RgbColor, b: RgbColor) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The dark surface accent text sits on.
const SURFACE: RgbColor = RgbColor::from_u32(0x1b1b1b);

/// LAM ASM's `accentProblem`: accent text must read on the dark surface (4.5:1).
pub(crate) fn accent_problem(color: RgbColor) -> Option<String> {
    let ratio = contrast(color, SURFACE);
    (ratio < 4.5).then(|| {
        format!("Links and accent text in this color would be hard to read ({ratio:.1}:1; needs 4.5:1). Pick a lighter or brighter color.")
    })
}

pub(crate) fn page(
    app: &mut LamAsm,
    route: &Route,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> AnyElement {
    let section = route.segment(1).unwrap_or("general").to_string();
    let tabs = TabList::new("settings-tabs", section.clone())
        .tab(Tab::new("general", "General"))
        .tab(Tab::new("display", "Display"))
        .tab(Tab::new("customize", "Customize"))
        .on_change(|tab, _, cx| {
            route::navigate(Route::from_segments(["settings", tab.as_ref()]), cx)
        });
    let body = match section.as_str() {
        "display" => display(app, window, cx),
        "customize" => customize(app, window, cx),
        _ => general(app, cx),
    };
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(gpui::px(24.))
                .pt(gpui::px(16.))
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S3)
                        .child(page_header("Settings", "This PC and this browser", None))
                        .child(tabs),
                ),
        )
        .content(
            LayoutContent::new("settings")
                .padding(SpacingStep::S6)
                .child(div().max_w(crate::content_width(true)).child(body)),
        )
        .into_any_element()
}

/// The save bar while Settings has unsaved edits.
pub(crate) fn page_save_bar(app: &LamAsm, cx: &mut Context<LamAsm>) -> Option<AnyElement> {
    let changes = app.settings.changes();
    if changes == 0 {
        return None;
    }
    let handle = LamAsm::handle(cx);
    let save = handle.clone();
    Some(save_bar(
        "settings-save-bar",
        changes,
        move |_, cx| {
            handle.update(cx, |this, _| {
                this.settings.draft = this.settings.saved.clone()
            })
        },
        move |window, cx| {
            let problem = save
                .read(cx, |this| accent_problem(this.settings.draft.accent))
                .flatten();
            if let Some(problem) = problem {
                show_toast(ToastOptions::new(problem), window, cx);
                return;
            }
            save.update(cx, |this, _| {
                this.settings.saved = this.settings.draft.clone()
            });
            show_toast(ToastOptions::new("Settings saved."), window, cx);
        },
    ))
}

fn section(title: &'static str, hint: &'static str, body: impl IntoElement) -> AnyElement {
    Card::new()
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .child(Heading::new(HeadingLevel::H2, title))
                        .child(Text::new(hint).text_type(TextType::Supporting)),
                )
                .child(body),
        )
        .into_any_element()
}

fn general(app: &mut LamAsm, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let d = &app.settings.draft;
    let edit = |f: fn(&mut Settings, SharedString)| {
        let handle = handle.clone();
        move |text: SharedString, _: &mut Window, cx: &mut App| {
            handle.update(cx, |this, _| f(&mut this.settings.draft, text))
        }
    };
    let port = {
        let handle = handle.clone();
        NumberInput::new("hub-port", "Hub port", d.hub_port)
            .min(1024.)
            .max(65535.)
            .description("The port the dashboard and the connectors reach the hub on.")
            .on_change(move |v, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.hub_port = v)
            })
    };
    let folder_empty = d.mt5_folder.trim().is_empty();
    let mut folder = TextInput::new("mt5-folder", "MT5 monitoring folder", d.mt5_folder.clone())
        .description("The terminals' Common\\Files folder. Each EA writes its account file here.")
        .on_change(edit(|s, v| s.mt5_folder = v));
    if folder_empty {
        folder = folder.status(InputStatus::error("Choose the folder the EAs write to."));
    }
    section(
        "General",
        "Where LAM ASM reads the EAs' files on this PC, and where the Excel export goes.",
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(folder)
            .child(
                TextInput::new("excel-file", "Excel export file", d.excel_file.clone())
                    .on_change(edit(|s, v| s.excel_file = v)),
            )
            .child(div().w(px(220.)).child(port)),
    )
}

fn display(app: &mut LamAsm, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let d = app.settings.draft.clone();
    let timezone = {
        let handle = handle.clone();
        Selector::new(
            "display-timezone",
            "Display timezone",
            [
                "Europe/London",
                "Europe/Berlin",
                "Indian/Mauritius",
                "America/New_York",
                "Asia/Tokyo",
                "UTC",
            ],
        )
        .value(d.timezone.clone())
        .description("Every time in LAM ASM shows in this zone; broker server time shows second.")
        .on_change(move |value, _, cx| {
            if let Some(value) = value {
                handle.update(cx, |this, _| this.settings.draft.timezone = value)
            }
        })
    };
    let switch =
        |id: &'static str, label: &'static str, value: bool, f: fn(&mut Settings, bool)| {
            let handle = handle.clone();
            Switch::new(id, label, value).on_change(move |on, _, cx| {
                handle.update(cx, |this, _| f(&mut this.settings.draft, on))
            })
        };
    let minutes = {
        let handle = handle.clone();
        NumberInput::new(
            "reminder-minutes",
            "News reminder lead time (minutes)",
            d.reminder_minutes,
        )
        .min(1.)
        .max(120.)
        .on_change(move |v, _, cx| {
            handle.update(cx, |this, _| this.settings.draft.reminder_minutes = v)
        })
    };
    let start = {
        let handle = handle.clone();
        DateInput::new("statement-start", "Statements start", d.statement_start)
            .description("The first day Account Stats counts.")
            .on_change(move |v, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.statement_start = v)
            })
    };
    let report = {
        let handle = handle.clone();
        TimeInput::new("report-time", "Daily report at", d.report_time)
            .hour_format(HourFormat::H24)
            .on_change(move |v, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.report_time = v)
            })
    };
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(section(
            "Display",
            "How this browser shows LAM ASM. Saved in this browser only.",
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(div().w(px(320.)).child(timezone))
                .child(switch(
                    "display-compact",
                    "Compact rows",
                    d.compact,
                    |s, v| s.compact = v,
                )),
        ))
        .child(section(
            "Notifications",
            "What reaches you when you're not looking at the dashboard. There is never a sound.",
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(switch(
                    "notify-desktop",
                    "Desktop notifications for critical events",
                    d.desktop_notifications,
                    |s, v| s.desktop_notifications = v,
                ))
                .child(div().w(px(260.)).child(minutes))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S4)
                        .child(div().w(px(220.)).child(start))
                        .child(div().w(px(160.)).child(report)),
                )
                .children(push_test(app, window, cx)),
        ))
        .into_any_element()
}

/// Why the push test could not subscribe (or, `stopping`, end the subscription), in a
/// sentence that says what to do.
pub(crate) fn push_problem(error: &PushError, stopping: bool) -> String {
    match error {
        PushError::Denied => "Notifications are blocked for this site, and the browser won't ask again. Allow them in the site's settings (the icon beside the address), then try again.".into(),
        PushError::Unsupported => "This browser can't receive push notifications here: it has no service worker, Push API or notifications. On an iPhone or iPad, add LAM ASM to the Home Screen and open it from there.".into(),
        PushError::InvalidKey => "The VAPID public key in the address isn't valid. Use the public key that node tools/push-test.mjs keys prints: 87 characters of base64url.".into(),
        PushError::Failed(message) => format!(
            "The browser couldn't {} the subscription: {}.",
            if stopping { "end" } else { "make" },
            message.trim_end_matches('.')
        ),
    }
}

/// The Web Push test, for a device test: on the web, when the address gave a VAPID public
/// key. It subscribes this browser and shows the subscription's JSON, which the sender
/// needs (`node tools/push-test.mjs send --sub <json>`).
fn push_test(app: &LamAsm, window: &Window, cx: &mut Context<LamAsm>) -> Option<AnyElement> {
    let key = crate::device_test::vapid_public_key(cx)?;
    // The web's: where the page hosts DOM elements, never natively (a test says which).
    if !rustryx::primitives::dom_overlays_supported(window, cx) {
        return None;
    }
    let handle = LamAsm::handle(cx);
    let push = &app.settings.push;
    let valid = web_push::decode_vapid_key(&key).is_ok();
    let outcome = if valid {
        push.outcome.clone()
    } else {
        Some((
            BannerStatus::Error,
            push_problem(&PushError::InvalidKey, false).into(),
        ))
    };
    let subscribe = {
        let handle = handle.clone();
        Button::new("push-test-subscribe", "Send test pushes to this browser")
            .disabled(push.busy || !valid)
            .on_click(move |_, _, cx| subscribe_for_test(&handle, key.clone(), cx))
    };
    let stop = push.subscription.is_some().then(|| {
        Button::new("push-test-stop", "Stop test pushes")
            .variant(ButtonVariant::Ghost)
            .disabled(push.busy)
            .on_click(move |_, _, cx| stop_test_pushes(&handle, cx))
    });
    Some(
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(Heading::new(HeadingLevel::H3, "Web Push test"))
                    .child(
                        Text::new(
                            "A device test with the VAPID key from the address: this browser subscribes, and a push sent to it arrives with the tab closed too. Send JSON with a title, a body and a url (./#/mt-stats).",
                        )
                        .text_type(TextType::Supporting),
                    ),
            )
            .children(
                outcome.map(|(status, text)| Banner::new("push-test-outcome", status, text)),
            )
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(subscribe)
                    .children(stop),
            )
            // Plain monospace text with a Copy button: a code block's highlighter would add
            // about 40 KB to the Settings part every visitor fetches, for a test.
            .children(push.subscription.clone().map(|json| {
                let copy = {
                    let json = json.clone();
                    Button::new("push-subscription-copy", "Copy subscription")
                        .variant(ButtonVariant::Secondary)
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard_async(ClipboardItem::new_string(json.to_string()))
                                .detach();
                        })
                };
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(
                        Card::new().child(
                            Text::new(json)
                                .id("push-subscription")
                                .text_type(TextType::Code)
                                .word_break(WordBreak::BreakAll),
                        ),
                    )
                    .child(div().child(copy))
            }))
            .into_any_element(),
    )
}

/// Subscribes this browser for the push test, and says what came of it.
fn subscribe_for_test(handle: &Handle, key: SharedString, cx: &mut App) {
    handle.update(cx, |this, _| {
        this.settings.push.busy = true;
        this.settings.push.outcome = None;
    });
    let handle = handle.clone();
    cx.spawn(async move |cx| {
        let subscribed = web_push::subscribe(&key).await;
        cx.update(|cx| {
            handle.update(cx, |this, _| {
                let push = &mut this.settings.push;
                push.busy = false;
                push.outcome = Some(match subscribed {
                    Ok(subscription) => {
                        push.subscription = Some(subscription.json.into());
                        (
                            BannerStatus::Success,
                            "This browser is subscribed. Send a push to the subscription below: the service worker shows it.".into(),
                        )
                    }
                    Err(error) => (BannerStatus::Error, push_problem(&error, false).into()),
                });
            })
        });
    })
    .detach();
}

/// Ends the push test's subscription, and says what came of it.
fn stop_test_pushes(handle: &Handle, cx: &mut App) {
    handle.update(cx, |this, _| {
        this.settings.push.busy = true;
        this.settings.push.outcome = None;
    });
    let handle = handle.clone();
    cx.spawn(async move |cx| {
        let ended = web_push::unsubscribe().await;
        cx.update(|cx| {
            handle.update(cx, |this, _| {
                let push = &mut this.settings.push;
                push.busy = false;
                push.outcome = Some(match ended {
                    Ok(had) => {
                        push.subscription = None;
                        if had {
                            (
                                BannerStatus::Success,
                                "Test pushes stopped: this browser's subscription has ended, and pushes to it fail from now on.".into(),
                            )
                        } else {
                            (
                                BannerStatus::Info,
                                "This browser had no subscription to end.".into(),
                            )
                        }
                    }
                    Err(error) => (BannerStatus::Error, push_problem(&error, true).into()),
                });
            })
        });
    })
    .detach();
}

fn customize(app: &mut LamAsm, window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let d = app.settings.draft.clone();
    let problem = accent_problem(d.accent);
    let mut accent = {
        let handle = handle.clone();
        ColorPicker::new("accent-color", "Accent color")
            .value(d.accent)
            .swatches(accent_presets())
            .description("Buttons, links, selection and focus")
            .on_change(move |color, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.accent = color)
            })
    };
    if let Some(problem) = problem.clone() {
        accent = accent.status(InputStatus::warning(problem));
    }
    let reset_accent = {
        let handle = handle.clone();
        Button::new("reset-accent", "Reset to cyan")
            .variant(ButtonVariant::Ghost)
            .icon(Icon::new(icons::source(icons::RESET)))
            .disabled(d.accent == DEFAULT_ACCENT)
            .on_click(move |_, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.accent = DEFAULT_ACCENT)
            })
    };
    let on_accent = if d.accent.prefers_dark_text() {
        gpui::black()
    } else {
        gpui::white()
    };
    let preview = rustryx::theme::with_tokens(
        [
            ("--color-accent", TokenValue::Color(d.accent.to_hsla())),
            ("--color-on-accent", TokenValue::Color(on_accent)),
        ],
        Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .child(Text::new("Preview").text_type(TextType::Supporting))
            .child(Button::new("preview-primary", "Primary button"))
            .child(Link::new("preview-link", "A link").href(crate::href("/settings/customize")))
            .child(Switch::new("preview-switch", "Selected", true)),
        window,
        cx,
    );
    let live = {
        let handle = handle.clone();
        ColorPicker::new("live-color", "LIVE color")
            .value(d.live)
            .description("The pill and page edge on real-money accounts")
            .on_change(move |color, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.live = color)
            })
    };
    let reset_live = {
        let handle = handle.clone();
        Button::new("reset-live", "Reset to violet")
            .variant(ButtonVariant::Ghost)
            .icon(Icon::new(icons::source(icons::RESET)))
            .disabled(d.live == DEFAULT_LIVE)
            .on_click(move |_, _, cx| {
                handle.update(cx, |this, _| this.settings.draft.live = DEFAULT_LIVE)
            })
    };
    let live_fg = if d.live.prefers_dark_text() {
        gpui::black()
    } else {
        gpui::white()
    };
    let live_preview = Stack::horizontal()
        .gap(SpacingStep::S4)
        .v_align(StackAlign::Center)
        .child(Text::new("Preview").text_type(TextType::Supporting))
        .child(
            div()
                .px(px(8.))
                .py(px(1.))
                .rounded_full()
                .bg(d.live.to_hsla())
                .text_color(live_fg)
                .text_size(px(11.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("LIVE"),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(
                    div()
                        .w(px(3.))
                        .h(px(24.))
                        .rounded_full()
                        .bg(d.live.to_hsla()),
                )
                .child(Text::new("Page edge").text_type(TextType::Body)),
        )
        .child(Badge::new(d.live.to_hex()));
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(section(
            "Accent color",
            "Picked from the presets, any color, or its hex. Saved when you press Save.",
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::End)
                        .child(accent)
                        .child(reset_accent),
                )
                .child(preview),
        ))
        .child(section(
            "LIVE color",
            "Real-money accounts keep this color and nothing else uses it: pick one that stands apart from your accent and the status colors.",
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::End)
                        .child(live)
                        .child(reset_live),
                )
                .child(live_preview),
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_push_problem_says_what_happened_and_what_to_do() {
        let denied = push_problem(&PushError::Denied, false);
        assert!(denied.contains("won't ask again") && denied.contains("site's settings"));
        assert!(push_problem(&PushError::Unsupported, false).contains("can't receive push"));
        assert!(push_problem(&PushError::InvalidKey, false).contains("isn't valid"));
        assert_eq!(
            push_problem(
                &PushError::Failed("AbortError: no push service.".into()),
                false
            ),
            "The browser couldn't make the subscription: AbortError: no push service."
        );
        assert!(push_problem(&PushError::Failed("x".into()), true).contains("couldn't end"));
    }

    #[test]
    fn the_accent_must_read_on_the_dark_surface() {
        assert!(
            accent_problem(DEFAULT_ACCENT).is_none(),
            "LAM ASM's cyan passes"
        );
        assert!(
            accent_problem(RgbColor::from_u32(0x1e3a8a)).is_some(),
            "a dark blue doesn't"
        );
    }
}
