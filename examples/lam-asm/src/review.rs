//! AI Review (`frontend/src/apps/ai-review`): the review of an account's trades as
//! Markdown, its headline numbers, and its export: `save_file` asks where natively and
//! downloads in the browser.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, Window, div,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::icon::Icon;
use rustryx::components::layout::{
    Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep,
    Stack, StackAlign,
};
use rustryx::components::markdown::Markdown;
use rustryx::components::overlay::{ToastOptions, ToastType, show_toast};
use rustryx::components::text::{Text, TextType};
use rustryx::lab::Stat;
use rustryx::primitives::save_file::{SaveFile, Saved, save_file};

use crate::data;
use crate::{LamAsm, icons, page_header};

#[derive(Default)]
pub(crate) struct State {
    /// What the last export did.
    pub last_export: Option<SharedString>,
}

/// Exports `file` and says how it went.
fn export(file: SaveFile, handle: crate::Handle, window: &mut Window, cx: &mut App) {
    let task = save_file(file, cx);
    let window_handle = window.window_handle();
    cx.spawn(async move |cx| {
        let outcome = task.await;
        let (message, error) = match outcome {
            Ok(Saved::File(path)) => (format!("Saved to {}", path.display()), false),
            Ok(Saved::Downloaded) => ("Downloading the review.".to_string(), false),
            Ok(Saved::Cancelled) => return,
            Err(error) => (format!("Not saved: {error}"), true),
        };
        cx.update(|cx| {
            handle.update(cx, |this, _| {
                this.review.last_export = Some(message.clone().into())
            });
            window_handle
                .update(cx, |_, window, cx| {
                    show_toast(
                        ToastOptions::new(message).kind(if error {
                            ToastType::Error
                        } else {
                            ToastType::Info
                        }),
                        window,
                        cx,
                    );
                })
                .ok();
        });
    })
    .detach();
}

pub(crate) fn page(app: &mut LamAsm, _window: &mut Window, cx: &mut Context<LamAsm>) -> AnyElement {
    let handle = LamAsm::handle(cx);
    let account = app.account().name;
    let markdown = {
        let handle = handle.clone();
        Button::new("export-markdown", "Export Markdown")
            .icon(Icon::new(icons::source(icons::DOWNLOAD)))
            .on_click(move |_, window, cx| {
                export(
                    SaveFile::new(
                        format!("AI review {account}.md"),
                        "text/markdown",
                        data::REVIEW.as_bytes().to_vec(),
                    ),
                    handle.clone(),
                    window,
                    cx,
                )
            })
    };
    let csv = {
        let handle = handle.clone();
        Button::new("export-csv", "Download trades (CSV)")
            .variant(ButtonVariant::Secondary)
            .on_click(move |_, window, cx| {
                export(
                    SaveFile::new(
                        "ReviewHistory.csv",
                        "text/csv",
                        data::review_csv().into_bytes(),
                    ),
                    handle.clone(),
                    window,
                    cx,
                )
            })
    };
    let numbers = Grid::new(GridColumns::Responsive {
        min_width: gpui::px(140.),
        max: Some(5),
        repeat: GridRepeat::Fit,
    })
    .gap(SpacingStep::S4)
    .children(
        [
            ("Trades", "59"),
            ("Win rate", "57.6%"),
            ("Net", "+3,481.20"),
            ("Profit factor", "1.62"),
            ("Max drawdown", "-2.9%"),
        ]
        .map(|(label, value)| Card::new().child(Stat::new(label, value))),
    );
    let body = Stack::vertical()
        .gap(SpacingStep::S6)
        .child(numbers)
        .child(
            Card::new().child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                div()
                                    .flex_1()
                                    .child(Text::new("The review").text_type(TextType::Large)),
                            )
                            .child(csv)
                            .child(markdown),
                    )
                    .child(Markdown::new("ai-review-markdown", data::REVIEW)),
            ),
        )
        .children(
            app.review
                .last_export
                .clone()
                .map(|m| Text::new(m).text_type(TextType::Supporting)),
        );
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(gpui::px(24.))
                .pt(gpui::px(16.))
                .child(page_header(
                    format!("AI Review · {account}"),
                    "Nov 1 to Nov 28, 2026 · broker server time · every strategy",
                    None,
                )),
        )
        .content(
            LayoutContent::new("ai-review")
                .padding(SpacingStep::S6)
                .child(div().max_w(crate::content_width(true)).child(body)),
        )
        .into_any_element()
}
