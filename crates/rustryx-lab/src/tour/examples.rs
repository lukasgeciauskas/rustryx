//! The Tour gallery (upstream's \`Lab/Tour\` stories and the doc's examples).

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Entity, IntoElement, ParentElement, SharedString,
    Styled, Window, div, px,
};
use rustryx_components::button::{Button, ButtonVariant};
use rustryx_components::containers::Card;
use rustryx_components::layout::{
    Layout, LayoutContent, LayoutFooter, SpacingStep, Stack, StackAlign,
};
use rustryx_components::overlay::{Dialog, DialogHeader, Popover};
use rustryx_components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx_components::theming::theme_provider;
use rustryx_primitives::{LayerAlign, Placement};
use rustryx_theme::ThemeMode;
use rustryx_theme::authoring::define::{DefineThemeInput, TokenInput, TokenInputs, define_theme};

use super::{Tour, TourAnchor, TourEndReason, TourShow, TourStep};

fn example(title: &'static str, body: impl IntoElement) -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S2)
        .child(Text::new(title).text_type(TextType::Large))
        .child(div().p(px(32.)).child(body))
        .into_any_element()
}

/// A story's value, kept between frames.
fn keyed<T: 'static>(
    name: &str,
    init: impl FnOnce() -> T,
    window: &mut Window,
    cx: &mut App,
) -> Entity<T> {
    window.use_keyed_state(ElementId::Name(name.to_string().into()), cx, move |_, _| {
        init()
    })
}

/// The app's side of a tour: the active step it owns and the last reason it ended.
#[derive(Clone)]
struct Demo {
    active: Entity<Option<SharedString>>,
    ended: Entity<Option<TourEndReason>>,
}

impl Demo {
    fn new(name: &str, window: &mut Window, cx: &mut App) -> Self {
        Demo {
            active: keyed(&format!("{name}-active"), || None, window, cx),
            ended: keyed(&format!("{name}-ended"), || None, window, cx),
        }
    }

    fn active(&self, cx: &App) -> Option<SharedString> {
        self.active.read(cx).clone()
    }

    /// Starts the tour at \`id\`.
    fn start(&self, id: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let active = self.active.clone();
        move |_, window, cx| {
            active.update(cx, |a, _| *a = Some(id.into()));
            window.refresh();
        }
    }

    /// Upstream \`onActiveIdChange={setActiveId}\`.
    fn on_change(&self) -> impl Fn(SharedString, &mut Window, &mut App) + 'static {
        let active = self.active.clone();
        move |id, window, cx| {
            active.update(cx, |a, _| *a = Some(id));
            window.refresh();
        }
    }

    /// Upstream \`onEnd\`: remember why, and stop.
    fn on_end(&self) -> impl Fn(TourEndReason, &mut Window, &mut App) + 'static {
        let (active, ended) = (self.active.clone(), self.ended.clone());
        move |reason, window, cx| {
            ended.update(cx, |e, _| *e = Some(reason));
            active.update(cx, |a, _| *a = None);
            window.refresh();
        }
    }

    fn status(&self, cx: &App) -> impl IntoElement {
        let active = self.active(cx);
        let ended = *self.ended.read(cx);
        Text::new(format!(
            "active: {}; ended: {}",
            active.as_deref().unwrap_or("none"),
            ended.map_or("none", TourEndReason::as_str)
        ))
        .text_type(TextType::Supporting)
        .color(TextColor::Secondary)
    }
}

/// A Button that a step points at.
fn anchor_button(id: &'static str, label: &'static str) -> Button {
    Button::new(id, label).variant(ButtonVariant::Secondary)
}

/// Wraps a Button as a step's anchor; the ring follows its corners.
fn anchored(
    anchor: &TourAnchor,
    id: &'static str,
    button: Button,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = rustryx_theme::current(window, cx);
    let radius = theme.tokens().radius.element.to_pixels(window.rem_size());
    anchor
        .wrap(button)
        .control(id)
        .radius(radius)
        .into_any_element()
}

/// The doc's "Steps as data, with a conditional step": the Share step is in the array
/// only while its control is on the page, and the last step has no anchor.
fn steps_as_data(window: &mut Window, cx: &mut App) -> AnyElement {
    let demo = Demo::new("tour-data", window, cx);
    let can_share = keyed("tour-data-share", || true, window, cx);
    let share_on = *can_share.read(cx);
    let (save, share) = (
        TourAnchor::new("tour-data-save"),
        TourAnchor::new("tour-data-share"),
    );

    let mut steps = vec![
        TourStep::new("save", "Save your work")
            .body("Changes save to the cloud.")
            .anchor(&save),
    ];
    // Leave a step out when its control is not on the page.
    if share_on {
        steps.push(
            TourStep::new("share", "Share it")
                .body("Invite people from here.")
                .anchor(&share),
        );
    }
    steps.push(TourStep::new("done", "You are set").body("That is everything new on this page."));

    let save_button = anchor_button("tour-data-save-button", "Save");
    let share_button = anchor_button("tour-data-share-button", "Share");
    let toggle = {
        let can_share = can_share.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            can_share.update(cx, |on, _| *on = !*on);
            window.refresh();
        }
    };
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .child(
                    Button::new("tour-data-start", "Take the tour")
                        .variant(ButtonVariant::Primary)
                        .on_click(demo.start("save")),
                )
                .child(anchored(
                    &save,
                    "tour-data-save-button",
                    save_button,
                    window,
                    cx,
                ))
                .children(
                    share_on.then(|| {
                        anchored(&share, "tour-data-share-button", share_button, window, cx)
                    }),
                )
                .child(
                    Button::new(
                        "tour-data-toggle",
                        if share_on {
                            "Remove Share"
                        } else {
                            "Restore Share"
                        },
                    )
                    .variant(ButtonVariant::Ghost)
                    .on_click(toggle),
                ),
        )
        .child(demo.status(cx))
        .child(
            Tour::new(
                "tour-data",
                steps,
                demo.active(cx),
                demo.on_change(),
                demo.on_end(),
            )
            .step_count(true)
            .skip_button(true),
        )
        .into_any_element()
}

/// The doc's "An intro dialog before the first step": the app composes the Dialog and
/// starts the tour from it.
fn intro_dialog(window: &mut Window, cx: &mut App) -> AnyElement {
    let demo = Demo::new("tour-intro", window, cx);
    let intro = keyed("tour-intro-open", || false, window, cx);
    let is_open = *intro.read(cx);
    let (export, filters) = (
        TourAnchor::new("tour-intro-export"),
        TourAnchor::new("tour-intro-filters"),
    );
    let steps = vec![
        TourStep::new("export", "Export moved")
            .body("Download a copy from here.")
            .anchor(&export),
        TourStep::new("filters", "Filters moved")
            .body("Narrow the list from here.")
            .anchor(&filters),
    ];
    let set_open = |open: bool| {
        let intro = intro.clone();
        move |window: &mut Window, cx: &mut App| {
            intro.update(cx, |o, _| *o = open);
            window.refresh();
        }
    };
    let (open, close, close_header) = (set_open(true), set_open(false), set_open(false));
    let begin = {
        let (close, start) = (set_open(false), demo.start("export"));
        move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
            close(window, cx);
            start(event, window, cx);
        }
    };
    let export_button = anchor_button("tour-intro-export-button", "Export");
    let filters_button = anchor_button("tour-intro-filters-button", "Filters");
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .child(
                    Button::new("tour-intro-show", "What is new")
                        .variant(ButtonVariant::Primary)
                        .on_click(move |_, window, cx| open(window, cx)),
                )
                .child(anchored(
                    &export,
                    "tour-intro-export-button",
                    export_button,
                    window,
                    cx,
                ))
                .child(anchored(
                    &filters,
                    "tour-intro-filters-button",
                    filters_button,
                    window,
                    cx,
                )),
        )
        .child(demo.status(cx))
        .child(
            Dialog::new("tour-intro-dialog", is_open)
                .on_open_change(move |open, window, cx| {
                    if !open {
                        close(window, cx)
                    }
                })
                .child(
                    Layout::new()
                        .header(
                            DialogHeader::new("What is new")
                                .on_open_change(move |_, window, cx| close_header(window, cx)),
                        )
                        .content(
                            LayoutContent::new("tour-intro-body").child(
                                Text::new("Two controls moved. Take a short tour?")
                                    .text_type(TextType::Body),
                            ),
                        )
                        .footer(
                            LayoutFooter::new().child(
                                Stack::horizontal().h_align(StackAlign::End).child(
                                    Button::new("tour-intro-begin", "Start")
                                        .variant(ButtonVariant::Primary)
                                        .on_click(begin),
                                ),
                            ),
                        ),
                ),
        )
        .child(Tour::new(
            "tour-intro",
            steps,
            demo.active(cx),
            demo.on_change(),
            demo.on_end(),
        ))
        .into_any_element()
}

/// The doc's "A step that opens the panel its anchor is in": the step's \`show_action\`
/// opens the Filters popover and settles once its content is on the page; the callout
/// then shows above the popover.
fn panel_step(window: &mut Window, cx: &mut App) -> AnyElement {
    let demo = Demo::new("tour-panel", window, cx);
    let panel = keyed("tour-panel-open", || false, window, cx);
    let applied = keyed("tour-panel-applied", || 0usize, window, cx);
    let is_open = *panel.read(cx);
    let count = *applied.read(cx);
    let (search, status) = (
        TourAnchor::new("tour-panel-search"),
        TourAnchor::new("tour-panel-status"),
    );
    let show = |open: bool| {
        let panel = panel.clone();
        move |window: &mut Window, cx: &mut App| {
            panel.update(cx, |o, _| *o = open);
            window.refresh();
            // The panel renders, then it is on the page: the step waits for that.
            TourShow::waiting(cx.background_executor().timer(Duration::from_millis(48)))
        }
    };
    let steps = vec![
        TourStep::new("search", "Search the list")
            .body("Type a name to find it.")
            .anchor(&search)
            .show_action(show(false)),
        TourStep::new("status", "Filter the list")
            .body("This control is inside the Filters panel.")
            .anchor(&status)
            .show_action(show(true)),
    ];
    let set_panel = {
        let panel = panel.clone();
        move |open: bool, window: &mut Window, cx: &mut App| {
            panel.update(cx, |o, _| *o = open);
            window.refresh();
        }
    };
    let theme = rustryx_theme::current(window, cx);
    let radius = theme.tokens().radius.element.to_pixels(window.rem_size());
    let status_button = status
        .wrap(
            Button::new("tour-panel-status-button", "Status")
                .variant(ButtonVariant::Secondary)
                .on_click(move |_, window, cx| {
                    applied.update(cx, |n, _| *n += 1);
                    window.refresh();
                }),
        )
        .control("tour-panel-status-button")
        .radius(radius);
    let search_button = anchor_button("tour-panel-search-button", "Search");
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .child(
                    Button::new("tour-panel-start", "Start tour")
                        .variant(ButtonVariant::Primary)
                        .on_click(demo.start("search")),
                )
                .child(anchored(
                    &search,
                    "tour-panel-search-button",
                    search_button,
                    window,
                    cx,
                ))
                .child(
                    Popover::new("tour-panel-filters", "Filters")
                        .open(is_open)
                        .on_open_change(set_panel)
                        .light_dismiss(false)
                        .content(status_button)
                        .child(
                            Button::new("tour-panel-filters-button", "Filters")
                                .variant(ButtonVariant::Secondary),
                        ),
                ),
        )
        .child(
            Text::new(format!("applied: {count}"))
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
        .child(demo.status(cx))
        .child(
            Tour::new(
                "tour-panel",
                steps,
                demo.active(cx),
                demo.on_change(),
                demo.on_end(),
            )
            .step_count(true),
        )
        .into_any_element()
}

/// Upstream's \`WithBackdrop\`: a backdrop dims the page and makes each step modal.
fn with_backdrop(window: &mut Window, cx: &mut App) -> AnyElement {
    let demo = Demo::new("tour-dim", window, cx);
    let (save, share, export) = (
        TourAnchor::new("tour-dim-save"),
        TourAnchor::new("tour-dim-share"),
        TourAnchor::new("tour-dim-export"),
    );
    let steps = vec![
        TourStep::new("save", "Save your work")
            .body("Changes save to the cloud.")
            .anchor(&save),
        TourStep::new("share", "Share it")
            .body("Invite people from here.")
            .anchor(&share),
        TourStep::new("export", "Export")
            .body("Download a copy.")
            .anchor(&export)
            .placement(Placement::Above),
    ];
    let save_button = anchor_button("tour-dim-save-button", "Save");
    let share_button = anchor_button("tour-dim-share-button", "Share");
    let export_button = anchor_button("tour-dim-export-button", "Export");
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .child(
                    Button::new("tour-dim-start", "Start tour")
                        .variant(ButtonVariant::Primary)
                        .on_click(demo.start("save")),
                )
                .child(anchored(
                    &save,
                    "tour-dim-save-button",
                    save_button,
                    window,
                    cx,
                ))
                .child(anchored(
                    &share,
                    "tour-dim-share-button",
                    share_button,
                    window,
                    cx,
                ))
                .child(anchored(
                    &export,
                    "tour-dim-export-button",
                    export_button,
                    window,
                    cx,
                )),
        )
        .child(demo.status(cx))
        .child(
            Tour::new(
                "tour-dim",
                steps,
                demo.active(cx),
                demo.on_change(),
                demo.on_end(),
            )
            .step_count(true)
            .backdrop(true),
        )
        .into_any_element()
}

/// Upstream's \`CardAnchor\`: a step on a card, which takes no focus, then one on a control
/// the person can press while the tour stays open.
fn card_anchor(window: &mut Window, cx: &mut App) -> AnyElement {
    let demo = Demo::new("tour-card", window, cx);
    let refreshed = keyed("tour-card-refreshed", || 0usize, window, cx);
    let count = *refreshed.read(cx);
    let theme = rustryx_theme::current(window, cx);
    let card_radius = theme.tokens().radius.container.to_pixels(window.rem_size());
    let (card, refresh) = (
        TourAnchor::new("tour-card"),
        TourAnchor::new("tour-card-refresh"),
    );
    let steps = vec![
        TourStep::new("revenue", "Your revenue")
            .body("Totals for the quarter, updated daily.")
            .anchor(&card),
        TourStep::new("refresh", "Refresh it")
            .body("Press Refresh to try it. The tour stays open.")
            .anchor(&refresh),
    ];
    let refresh_button = Button::new("tour-card-refresh-button", "Refresh")
        .variant(ButtonVariant::Secondary)
        .on_click(move |_, window, cx| {
            refreshed.update(cx, |n, _| *n += 1);
            window.refresh();
        });
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            div().child(
                Button::new("tour-card-start", "Start tour")
                    .variant(ButtonVariant::Primary)
                    .on_click(demo.start("revenue")),
            ),
        )
        .child(
            div().w(px(240.)).child(
                card.wrap(
                    Card::new().padding(SpacingStep::S4).child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(Heading::new(HeadingLevel::H4, "Revenue"))
                            .child(Text::new("$1.2M this quarter").text_type(TextType::Body)),
                    ),
                )
                .radius(card_radius),
            ),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(anchored(
                    &refresh,
                    "tour-card-refresh-button",
                    refresh_button,
                    window,
                    cx,
                ))
                .child(
                    Text::new(format!("refreshes: {count}"))
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                ),
        )
        .child(demo.status(cx))
        .child(
            Tour::new(
                "tour-card",
                steps,
                demo.active(cx),
                demo.on_change(),
                demo.on_end(),
            )
            .step_count(true),
        )
        .into_any_element()
}

/// Upstream's \`Placement\` story: every side and alignment of the callout around a
/// centered anchor (the story's controls are buttons here).
fn placement(window: &mut Window, cx: &mut App) -> AnyElement {
    let demo = Demo::new("tour-place", window, cx);
    let choice = keyed(
        "tour-place-choice",
        || (Placement::Below, LayerAlign::Start),
        window,
        cx,
    );
    let (side, align) = *choice.read(cx);
    let target = TourAnchor::new("tour-place-target");
    let pick =
        |label: &'static str, id: &'static str, value: (Option<Placement>, Option<LayerAlign>)| {
            let choice = choice.clone();
            let selected = value.0 == Some(side) || value.1 == Some(align);
            Button::new(id, label)
                .variant(if selected {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .on_click(move |_, window, cx| {
                    choice.update(cx, |(s, a), _| {
                        if let Some(p) = value.0 {
                            *s = p;
                        }
                        if let Some(v) = value.1 {
                            *a = v;
                        }
                    });
                    window.refresh();
                })
        };
    let steps = vec![
        TourStep::new("target", "Placed callout")
            .body(format!(
                "placement: {}; alignment: {}",
                side.as_str(),
                align.as_str()
            ))
            .anchor(&target)
            .placement(side)
            .alignment(align),
    ];
    let target_button = anchor_button("tour-place-button", "Target");
    let is_active = demo.active(cx).is_some();
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .child(pick(
                    "above",
                    "tour-place-above",
                    (Some(Placement::Above), None),
                ))
                .child(pick(
                    "below",
                    "tour-place-below",
                    (Some(Placement::Below), None),
                ))
                .child(pick(
                    "start",
                    "tour-place-start",
                    (Some(Placement::Start), None),
                ))
                .child(pick("end", "tour-place-end", (Some(Placement::End), None)))
                .child(pick(
                    "align start",
                    "tour-align-start",
                    (None, Some(LayerAlign::Start)),
                ))
                .child(pick(
                    "align center",
                    "tour-align-center",
                    (None, Some(LayerAlign::Center)),
                ))
                .child(pick(
                    "align end",
                    "tour-align-end",
                    (None, Some(LayerAlign::End)),
                )),
        )
        .child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .h_align(StackAlign::Center)
                .v_align(StackAlign::Center)
                .min_h(px(460.))
                .child(anchored(
                    &target,
                    "tour-place-button",
                    target_button,
                    window,
                    cx,
                ))
                .children((!is_active).then(|| {
                    Button::new("tour-place-show", "Show step").on_click(demo.start("target"))
                })),
        )
        .child(Tour::new(
            "tour-place",
            steps,
            demo.active(cx),
            demo.on_change(),
            demo.on_end(),
        ))
        .into_any_element()
}

/// Upstream's \`ScopedTheme\`: the ring and the callout take the tokens of the theme
/// around the tour, here a violet accent.
fn scoped_theme(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = {
        thread_local! {
            static VIOLET: Arc<rustryx_theme::Theme> = {
                let input = DefineThemeInput {
                    tokens: Some(TokenInputs::from([(
                        "--color-accent",
                        TokenInput::Pair("#6D28D9".into(), "#C4B5FD".into()),
                    )])),
                    ..DefineThemeInput::new("tour-violet-demo")
                };
                Arc::new(define_theme(&input).expect("a token override defines a theme").to_theme())
            };
        }
        VIOLET.with(Arc::clone)
    };
    let demo = Demo::new("tour-violet", window, cx);
    let feature = TourAnchor::new("tour-violet-feature");
    let steps = vec![
        TourStep::new("feature", "Themed ring")
            .body("The ring uses this theme's accent color.")
            .anchor(&feature),
    ];
    let feature_button = anchor_button("tour-violet-button", "New feature");
    theme_provider(
        theme,
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .child(
                        Button::new("tour-violet-start", "Highlight it")
                            .variant(ButtonVariant::Primary)
                            .on_click(demo.start("feature")),
                    )
                    .child(anchored(
                        &feature,
                        "tour-violet-button",
                        feature_button,
                        window,
                        cx,
                    )),
            )
            .child(
                Tour::new(
                    "tour-violet",
                    steps,
                    demo.active(cx),
                    demo.on_change(),
                    demo.on_end(),
                )
                .backdrop(true),
            ),
    )
    .mode(ThemeMode::Light)
    .into_any_element()
}

/// The Tour examples: steps as data with a conditional step, an intro dialog, a step that
/// opens its anchor's panel, a backdrop, a card anchor, every placement and a scoped theme.
#[must_use]
pub fn examples(window: &mut Window, cx: &mut App) -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S8)
        .child(example(
            "Steps as data, with a conditional step",
            steps_as_data(window, cx),
        ))
        .child(example(
            "An intro dialog before the first step",
            intro_dialog(window, cx),
        ))
        .child(example(
            "A step that opens the panel its anchor is in",
            panel_step(window, cx),
        ))
        .child(example("With backdrop", with_backdrop(window, cx)))
        .child(example("Card anchor", card_anchor(window, cx)))
        .child(example("Placement & alignment", placement(window, cx)))
        .child(example("Scoped theme", scoped_theme(window, cx)))
        .into_any_element()
}
