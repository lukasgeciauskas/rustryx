//! Upstream template `settings-dialog` ("Settings Dialog"): a settings dialog with a side navigation
//! of ten panels in three groups (profile, login and security, billing, appearance,
//! notifications, keyboard shortcuts with a recorder, language and region, privacy,
//! connected apps, developer), a search across the settings that jumps to a panel, rows
//! that stack in a narrow panel, theme preview cards drawn in the neutral theme, and a
//! single-column shell with panel tabs at 640 px and below.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, IntoElement, KeyDownEvent, ParentElement, Render,
    Role, SharedString, Styled, Window, div, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::choice::Switch;
use rustryx::components::containers::{Card, CardVariant, SelectableCard};
use rustryx::components::content::Kbd;
use rustryx::components::icon::{Icon, IconColor, IconSize};
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::layout::{
    AspectRatio, Center, Divider, DividerVariant, Grid, GridColumns, GridRepeat, Layout,
    LayoutContent, SpacingStep, Stack, StackAlign, StackItem, StackItemSize,
};
use rustryx::components::list::ListItem;
use rustryx::components::nav::NavItemIcon;
use rustryx::components::overlay::{
    AlertDialogController, AlertOptions, Dialog, DialogPurpose, Tooltip,
};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::Selector;
use rustryx::components::side_nav::{SideNav, SideNavItem, SideNavSection};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::token::{Token, TokenColor};
use rustryx::prelude::{ElementSize, LogicalStyled};
use rustryx::theme::{Appearance, FontStack, Pointer, ResolvedTheme, Theme, TokenValue};

use super::icons::{icon, outline};
use super::kit::{selector_options, toast};
use super::{container_width, max_width};

/// Upstream \`ROW_STACK\`: rows stack below this panel width.
const ROW_STACK: f32 = 480.;
/// Upstream \`ROW_PADDING\`.
const ROW_PADDING: SpacingStep = SpacingStep::S4;
/// Upstream \`CONTROL_WIDTH\`.
const CONTROL_WIDTH: f32 = 192.;
/// Upstream \`RECORDER_WIDTH\`.
const RECORDER_WIDTH: f32 = 96.;

/// Upstream \`PanelId\`, in \`PANELS\` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Panel {
    Profile,
    Security,
    Billing,
    Appearance,
    Notifications,
    Shortcuts,
    Language,
    Privacy,
    Integrations,
    Developer,
}

/// Upstream \`PanelConfig\`: id, label, description and icon.
type PanelConfig = (Panel, &'static str, &'static str, &'static str);

/// Upstream \`PANEL_GROUPS\`.
const PANEL_GROUPS: [(&str, &[PanelConfig]); 3] = [
    (
        "Account",
        &[
            (
                Panel::Profile,
                "Profile",
                "How you appear to everyone else in the workspace.",
                outline::USER_CIRCLE,
            ),
            (
                Panel::Security,
                "Login & security",
                "Sign-in methods and the devices signed in right now.",
                outline::LOCK,
            ),
            (
                Panel::Billing,
                "Billing",
                "Your plan, seats, and where invoices are sent.",
                outline::CREDIT_CARD,
            ),
        ],
    ),
    (
        "Workspace",
        &[
            (
                Panel::Appearance,
                "Appearance",
                "Theme and density for this browser.",
                outline::PAINT_BRUSH,
            ),
            (
                Panel::Notifications,
                "Notifications",
                "What reaches you, and where it arrives.",
                outline::NOTIFICATION,
            ),
            (
                Panel::Shortcuts,
                "Keyboard shortcuts",
                "Rebind or switch off any shortcut on this surface.",
                outline::KEYBOARD,
            ),
            (
                Panel::Language,
                "Language & region",
                "Language, formats, and time zone.",
                outline::GLOBE,
            ),
        ],
    ),
    (
        "Advanced",
        &[
            (
                Panel::Privacy,
                "Privacy",
                "What you share, and what we keep.",
                outline::SHIELD,
            ),
            (
                Panel::Integrations,
                "Connected apps",
                "Services with access to this workspace.",
                outline::INTEGRATION,
            ),
            (
                Panel::Developer,
                "Developer",
                "API access and pre-release features.",
                outline::CODE,
            ),
        ],
    ),
];

fn panels() -> impl Iterator<Item = &'static PanelConfig> {
    PANEL_GROUPS.iter().flat_map(|(_, panels)| panels.iter())
}

/// Upstream \`panelConfig\`.
fn panel_config(id: Panel) -> &'static PanelConfig {
    panels()
        .find(|p| p.0 == id)
        .unwrap_or(&PANEL_GROUPS[0].1[0])
}

/// Upstream \`SEARCHABLE_SETTINGS\`: title, description, panel and icon.
const SEARCHABLE_SETTINGS: [(&str, &str, Panel, &str); 14] = [
    (
        "Display name",
        "The name shown on your posts and comments",
        Panel::Profile,
        outline::USER_CIRCLE,
    ),
    (
        "Two-factor authentication",
        "Require a second step when signing in",
        Panel::Security,
        outline::KEY,
    ),
    (
        "Active sessions",
        "Devices currently signed in to this account",
        Panel::Security,
        outline::DESKTOP,
    ),
    (
        "Plan",
        "Your current subscription and seat count",
        Panel::Billing,
        outline::CREDIT_CARD,
    ),
    (
        "Color theme",
        "Light, dark, or follow the system",
        Panel::Appearance,
        outline::PAINT_BRUSH,
    ),
    (
        "Interface density",
        "How much breathing room rows and lists get",
        Panel::Appearance,
        outline::PAINT_BRUSH,
    ),
    (
        "Email notifications",
        "Mentions, comments, and the weekly digest",
        Panel::Notifications,
        outline::MAIL,
    ),
    (
        "Quiet hours",
        "Hold desktop notifications until the morning",
        Panel::Notifications,
        outline::CLOCK,
    ),
    (
        "Keyboard shortcuts",
        "Rebind a shortcut, or switch one off",
        Panel::Shortcuts,
        outline::KEYBOARD,
    ),
    (
        "Time zone",
        "Used for scheduling and timestamps",
        Panel::Language,
        outline::GLOBE,
    ),
    (
        "Read receipts",
        "Let people see when you have read a message",
        Panel::Privacy,
        outline::SHIELD,
    ),
    (
        "Export my data",
        "Download everything this account holds",
        Panel::Privacy,
        outline::DOWNLOAD,
    ),
    (
        "Connected apps",
        "Calendar, storage, and chat integrations",
        Panel::Integrations,
        outline::INTEGRATION,
    ),
    (
        "API access",
        "Personal access tokens and webhooks",
        Panel::Developer,
        outline::CODE,
    ),
];

type Searchable = (&'static str, &'static str, Panel, &'static str);

/// Upstream \`settingMatchesSearch\`.
fn matches(setting: &Searchable, query: &str) -> bool {
    setting.0.to_lowercase().contains(query)
        || setting.1.to_lowercase().contains(query)
        || panel_config(setting.2).1.to_lowercase().contains(query)
}

/// Upstream \`SettingsState\` with \`INITIAL_SETTINGS\`.
#[derive(Clone)]
struct Settings {
    display_name: SharedString,
    job_title: SharedString,
    pronouns: SharedString,
    show_local_time: bool,
    presence: SharedString,
    two_factor: bool,
    billing_email: SharedString,
    email_invoices: bool,
    theme: SharedString,
    accent: SharedString,
    font: SharedString,
    density: SharedString,
    reduce_motion: bool,
    email_mentions: bool,
    email_comments: bool,
    weekly_digest: bool,
    desktop_alerts: bool,
    notification_sounds: bool,
    quiet_hours: SharedString,
    language: SharedString,
    region: SharedString,
    timezone: SharedString,
    week_start: SharedString,
    discoverable: bool,
    read_receipts: bool,
    activity_status: bool,
    personalization: bool,
    api_access: bool,
    webhook_url: SharedString,
    early_access: bool,
    verbose_logging: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            display_name: "Alex Johnson".into(),
            job_title: "Product designer".into(),
            pronouns: "they".into(),
            show_local_time: true,
            presence: "available".into(),
            two_factor: true,
            billing_email: "billing@example.com".into(),
            email_invoices: true,
            theme: "system".into(),
            accent: "blue".into(),
            font: "system".into(),
            density: "comfortable".into(),
            reduce_motion: false,
            email_mentions: true,
            email_comments: false,
            weekly_digest: true,
            desktop_alerts: true,
            notification_sounds: false,
            quiet_hours: "none".into(),
            language: "en-US".into(),
            region: "US".into(),
            timezone: "PT".into(),
            week_start: "sun".into(),
            discoverable: true,
            read_receipts: true,
            activity_status: false,
            personalization: true,
            api_access: false,
            webhook_url: SharedString::default(),
            early_access: false,
            verbose_logging: false,
        }
    }
}

/// Upstream \`Chord\`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Chord {
    modifier: bool,
    shift: bool,
    alt: bool,
    key: SharedString,
}

const fn chord(modifier: bool, shift: bool, key: &'static str) -> (bool, bool, &'static str) {
    (modifier, shift, key)
}

/// Upstream \`SHORTCUTS\`: id, label, icon and default binding.
/// A shortcut: id, label, icon, and its default chord (modifier, shift, key).
type ShortcutDef = (
    &'static str,
    &'static str,
    &'static str,
    (bool, bool, &'static str),
);

const SHORTCUTS: [ShortcutDef; 6] = [
    (
        "search",
        "Search everything",
        outline::SEARCH,
        chord(true, false, "k"),
    ),
    ("new", "New item", outline::COMPOSE, chord(true, false, "n")),
    ("save", "Save", outline::SAVE, chord(true, false, "s")),
    (
        "settings",
        "Open settings",
        outline::SETTINGS,
        chord(true, false, ","),
    ),
    (
        "sidebar",
        "Toggle the sidebar",
        outline::PANEL_LEFT,
        chord(true, true, "b"),
    ),
    (
        "help",
        "Shortcut cheat sheet",
        outline::HELP,
        chord(false, true, "?"),
    ),
];

fn default_chord(binding: (bool, bool, &'static str)) -> Chord {
    Chord {
        modifier: binding.0,
        shift: binding.1,
        alt: false,
        key: binding.2.into(),
    }
}

/// Upstream \`chordKeys\`: the chord as Kbd keys (\`mod+shift+b\`).
fn chord_keys(chord: &Chord) -> String {
    let mut parts: Vec<String> = Vec::new();
    if chord.modifier {
        parts.push("mod".into());
    }
    if chord.shift {
        parts.push("shift".into());
    }
    if chord.alt {
        parts.push("alt".into());
    }
    parts.push(
        match chord.key.as_ref() {
            "ArrowUp" => "up",
            "ArrowDown" => "down",
            "ArrowLeft" => "left",
            "ArrowRight" => "right",
            "+" => "plus",
            " " => "space",
            other => other,
        }
        .to_string(),
    );
    parts.join("+")
}

/// Upstream \`chordLabel\`: the chord in words (\`Mod + Shift + B\`).
fn chord_label(chord: &Chord) -> String {
    let mut parts: Vec<String> = Vec::new();
    if chord.modifier {
        parts.push("Mod".into());
    }
    if chord.shift {
        parts.push("Shift".into());
    }
    if chord.alt {
        parts.push("Alt".into());
    }
    parts.push(if chord.key.as_ref() == " " {
        "Space".into()
    } else {
        chord.key.to_uppercase()
    });
    parts.join(" + ")
}

/// Upstream \`THEME_CHOICES\`: value, label, scheme and icon.
const THEME_CHOICES: [(&str, &str, &str); 3] = [
    ("light", "Light", outline::SUN),
    ("dark", "Dark", outline::MOON),
    ("system", "System", outline::DESKTOP),
];

/// Upstream \`INTERFACE_FONTS\`.
const INTERFACE_FONTS: [(&str, &str); 3] = [
    ("system", "System"),
    ("serif", "Serif"),
    ("mono", "Monospace"),
];

/// The settings dialog's state.
pub struct SettingsDialog {
    panel: Panel,
    settings: Settings,
    query: SharedString,
    active_index: usize,
    /// Upstream \`ShortcutsPanel\`'s overrides: a new chord, or \`None\` when switched off.
    overrides: HashMap<&'static str, Option<Chord>>,
    /// The shortcut whose recorder is open.
    recording: Option<&'static str>,
    /// The neutral theme the preview cards draw in (upstream \`neutralTheme\`).
    neutral: Arc<Theme>,
}

type Pick<V> = fn(&mut SettingsDialog, V);

/// A change handler that writes the settings.
fn setter<V: 'static>(
    this: &Entity<SettingsDialog>,
    f: Pick<V>,
) -> impl Fn(V, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |v, _, cx| {
        this.update(cx, |s, cx| {
            f(s, v);
            cx.notify();
        })
    }
}

fn demo(
    body: &'static str,
    id: &'static str,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        toast(body, id, window, cx)
    }
}

/// A settings button that runs a demo toast.
fn demo_button(
    id: &'static str,
    label: &'static str,
    variant: ButtonVariant,
    body: &'static str,
) -> AnyElement {
    Button::new(
        ElementId::Name(format!("settings-dialog-{id}").into()),
        label,
    )
    .variant(variant)
    .size(ElementSize::Sm)
    .on_click(demo(body, id))
    .into_any_element()
}

/// Upstream \`SettingsCard\`: an optional title over a muted card of divided rows.
fn settings_card(title: Option<&'static str>, rows: Vec<AnyElement>) -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S1_5)
        .children(title.map(|title| {
            Text::new(title)
                .text_type(TextType::Supporting)
                .weight(TextWeight::Semibold)
                .color(TextColor::Secondary)
        }))
        .child(
            Card::new()
                .padding(SpacingStep::S0)
                .w_full()
                .variant(CardVariant::Muted)
                .child(
                    div()
                        .id(ElementId::Name(
                            format!("settings-dialog-card-{}", title.unwrap_or("untitled")).into(),
                        ))
                        .role(Role::List)
                        .flex()
                        .flex_col()
                        .children(rows.into_iter().enumerate().map(|(index, row)| {
                            Stack::vertical()
                                .gap(SpacingStep::S0)
                                .when(index > 0, |el| {
                                    el.child(Divider::new().variant(DividerVariant::Subtle))
                                })
                                .child(row)
                        })),
                ),
        )
        .into_any_element()
}

/// Upstream \`SettingsRow\`'s optional parts.
#[derive(Default)]
struct Row {
    accessory: Option<AnyElement>,
    description: Option<SharedString>,
    control: Option<AnyElement>,
    detail: Option<AnyElement>,
}

/// Upstream \`SettingsRow\`: icon, title and description, with the control beside them, or
/// under them once the panel is narrower than 480 px (\`stacked\`).
fn settings_row(
    title: impl Into<SharedString>,
    glyph: &'static str,
    parts: Row,
    stacked: bool,
) -> AnyElement {
    let title: SharedString = title.into();
    let label = Text::new(title.clone()).text_type(TextType::Label);
    let text = Stack::vertical()
        .gap(SpacingStep::S0_5)
        .when(!stacked, |el| el.max_w(px(420.)))
        .child(match parts.accessory {
            None => label.into_any_element(),
            Some(accessory) => Stack::horizontal()
                .gap(SpacingStep::S1_5)
                .v_align(StackAlign::Center)
                .child(label)
                .child(accessory)
                .into_any_element(),
        })
        .children(parts.description.map(|d| {
            Text::new(d)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary)
        }));
    let lead = StackItem::new().size(StackItemSize::Fill).child(
        Stack::horizontal()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Start)
            .child(
                Stack::vertical()
                    .padding_block_start(SpacingStep::S0_5)
                    .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary)),
            )
            .child(text),
    );
    let line = if stacked {
        Stack::vertical()
            .gap(SpacingStep::S2)
            .v_align(StackAlign::Stretch)
    } else {
        Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
    };
    Stack::vertical()
        .padding(ROW_PADDING)
        .gap(SpacingStep::S2)
        .child(
            line.child(lead).children(
                parts
                    .control
                    .map(|control| div().flex().flex_col().flex_shrink_0().child(control)),
            ),
        )
        .children(parts.detail)
        .into_any_element()
}

impl SettingsDialog {
    /// Upstream \`useSettingsSearch\`'s results.
    fn results(&self) -> Vec<Searchable> {
        let query = rustryx::theme::authoring::js::js_trim(&self.query).to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        SEARCHABLE_SETTINGS
            .iter()
            .filter(|s| matches(s, &query))
            .copied()
            .collect()
    }

    /// Upstream \`selectPanel\`: shows the panel and clears the search.
    fn select_panel(&mut self, panel: Panel) {
        self.panel = panel;
        self.query = SharedString::default();
        self.active_index = 0;
    }

    /// The search field (upstream \`SettingsSearchInput\`) with its keys: Escape clears,
    /// the arrows move through the results and Enter opens one.
    fn search_input(&self, this: &Entity<Self>) -> TextInput {
        let on_key = {
            let this = this.clone();
            move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                let key = event.keystroke.key.clone();
                this.update(cx, |s, cx| {
                    if key == "escape" && !s.query.is_empty() {
                        s.query = SharedString::default();
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    let results = s.results();
                    if results.is_empty() {
                        return;
                    }
                    match key.as_str() {
                        "down" => s.active_index = (s.active_index + 1) % results.len(),
                        "up" => {
                            s.active_index = (s.active_index + results.len() - 1) % results.len()
                        }
                        "enter" => {
                            if let Some(result) = results.get(s.active_index) {
                                s.select_panel(result.2);
                            }
                        }
                        _ => return,
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                })
            }
        };
        let this = this.clone();
        TextInput::new(
            "settings-dialog-search",
            "Search settings",
            self.query.clone(),
        )
        .label_hidden(true)
        .placeholder("Search settings")
        .size(ElementSize::Sm)
        .w_full()
        .clear(true)
        .start_icon(icon(outline::SEARCH).size(IconSize::Sm))
        .on_key_down(on_key)
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.query = v;
                s.active_index = 0;
                cx.notify();
            })
        })
    }

    /// Upstream \`SettingsSearchResults\`.
    fn search_results(&self, this: &Entity<Self>, dir: rustryx::i18n::Direction) -> AnyElement {
        let results = self.results();
        if results.is_empty() {
            return Stack::vertical()
                .gap(SpacingStep::S0_5)
                .padding(SpacingStep::S2)
                .child(Text::new("No settings found").text_type(TextType::Label))
                .child(
                    Text::new("Try theme, notifications, or sessions.")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .into_any_element();
        }
        div()
            .id("settings-search-results")
            .flex()
            .flex_col()
            .role(Role::ListBox)
            .aria_label("Search results")
            .children(results.into_iter().enumerate().map(
                |(index, (title, description, panel, glyph))| {
                    let (hover, click) = (this.clone(), this.clone());
                    div()
                        .id(ElementId::Name(
                            format!("settings-search-result-{index}").into(),
                        ))
                        .on_hover(move |hovered, _, cx| {
                            if *hovered {
                                hover.update(cx, |s, cx| {
                                    s.active_index = index;
                                    cx.notify();
                                })
                            }
                        })
                        .child(
                            ListItem::new(
                                ElementId::Name(format!("settings-search-item-{index}").into()),
                                title,
                            )
                            .description(format!("{} \u{b7} {description}", panel_config(panel).1))
                            .start_content(
                                icon(glyph).size(IconSize::Sm).color(IconColor::Secondary),
                            )
                            .end_content(
                                icon(outline::CHEVRON_RIGHT)
                                    .size(IconSize::Sm)
                                    .color(IconColor::Secondary)
                                    .mirror_in_rtl(dir),
                            )
                            .selected(index == self.active_index)
                            .on_click(move |_, _, cx| {
                                click.update(cx, |s, cx| {
                                    s.select_panel(panel);
                                    cx.notify();
                                })
                            }),
                        )
                },
            ))
            .into_any_element()
    }
}

/// One labelled-but-hidden control's id.
fn cid(name: &str) -> ElementId {
    ElementId::Name(format!("settings-dialog-{name}").into())
}

/// A hidden-label switch.
fn switch(
    name: &'static str,
    label: &'static str,
    value: bool,
    on: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    Switch::new(cid(name), label, value)
        .label_hidden(true)
        .on_change(on)
        .into_any_element()
}

/// A hidden-label, small selector at the control width.
fn select(
    name: &'static str,
    label: &'static str,
    value: &SharedString,
    options: &'static [(&'static str, &'static str)],
    on: impl Fn(SharedString, &mut Window, &mut App) + 'static,
) -> AnyElement {
    Selector::new(cid(name), label, selector_options(options))
        .label_hidden(true)
        .size(ElementSize::Sm)
        .width(px(CONTROL_WIDTH))
        .value(Some(value.clone()))
        .on_change(move |v, window, cx| {
            if let Some(v) = v {
                on(v, window, cx)
            }
        })
        .into_any_element()
}

/// A hidden-label, small text field at the control width.
fn field(
    name: &'static str,
    label: &'static str,
    value: &SharedString,
    on: impl Fn(SharedString, &mut Window, &mut App) + 'static,
) -> TextInput {
    TextInput::new(cid(name), label, value.clone())
        .label_hidden(true)
        .size(ElementSize::Sm)
        .width(px(CONTROL_WIDTH))
        .on_change(on)
}

fn token(name: &'static str, label: &'static str, color: Option<TokenColor>) -> AnyElement {
    let t = Token::new(cid(name), label).size(ElementSize::Sm);
    match color {
        Some(c) => t.color(c),
        None => t,
    }
    .into_any_element()
}

fn row_with(control: AnyElement, description: Option<&'static str>) -> Row {
    Row {
        control: Some(control),
        description: description.map(Into::into),
        ..Row::default()
    }
}

/// Upstream \`ThemePreviewCanvas\`: a miniature window, drawn in the neutral theme.
fn theme_canvas(neutral: &Arc<Theme>, appearance: Appearance, width: f32) -> AnyElement {
    let theme = ResolvedTheme::new(neutral.clone(), appearance, width, Pointer::Fine);
    let t = theme.tokens().clone();
    let bar = |w: f32| {
        div()
            .h(px(4.))
            .w(gpui::relative(w))
            .rounded(px(999.))
            .bg(t.color.border_emphasized)
    };
    rustryx::theme::scope(
        theme,
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(t.spacing.s1_5)
            .p(t.spacing.s2)
            .bg(t.color.background_muted)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(t.spacing.s1)
                    .child(bar(0.66))
                    .child(bar(0.5)),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(t.spacing.s1)
                    .p(t.spacing.s2)
                    .bg(t.color.background_surface)
                    .children((0..3).map(|_| bar(0.5))),
            ),
    )
    .into_any_element()
}

/// Upstream \`ThemePreviewMock\`: light, dark, or both halves for System.
fn theme_mock(
    neutral: &Arc<Theme>,
    scheme: &str,
    width: f32,
    radius: gpui::AbsoluteLength,
) -> AnyElement {
    let inner =
        match scheme {
            "system" => div()
                .size_full()
                .flex()
                .child(div().flex_1().h_full().child(theme_canvas(
                    neutral,
                    Appearance::Light,
                    width,
                )))
                .child(div().flex_1().h_full().child(theme_canvas(
                    neutral,
                    Appearance::Dark,
                    width,
                )))
                .into_any_element(),
            "dark" => theme_canvas(neutral, Appearance::Dark, width),
            _ => theme_canvas(neutral, Appearance::Light, width),
        };
    AspectRatio::new(3. / 2.)
        .child(
            div()
                .size_full()
                .overflow_hidden()
                .rounded(radius)
                .child(inner),
        )
        .into_any_element()
}

impl SettingsDialog {
    /// Upstream \`SettingsPanelBody\`: the panel's cards.
    fn panel_body(
        &self,
        this: &Entity<Self>,
        stacked: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let s = &self.settings;
        let row = |title: &'static str, glyph: &'static str, parts: Row| {
            settings_row(title, glyph, parts, stacked)
        };
        let cards: Vec<AnyElement> = match self.panel {
            Panel::Profile => vec![
                settings_card(
                    Some("Identity"),
                    vec![
                        row(
                            "Display name",
                            outline::USER,
                            row_with(
                                field(
                                    "display-name",
                                    "Display name",
                                    &s.display_name,
                                    setter(this, |s, v| s.settings.display_name = v),
                                )
                                .into_any_element(),
                                Some("Shown on your posts, comments, and mentions."),
                            ),
                        ),
                        row(
                            "Job title",
                            outline::WORK,
                            row_with(
                                field(
                                    "job-title",
                                    "Job title",
                                    &s.job_title,
                                    setter(this, |s, v| s.settings.job_title = v),
                                )
                                .into_any_element(),
                                Some("Appears under your name on your profile card."),
                            ),
                        ),
                        row(
                            "Pronouns",
                            outline::TAG,
                            row_with(
                                select(
                                    "pronouns",
                                    "Pronouns",
                                    &s.pronouns,
                                    &[
                                        ("none", "Not specified"),
                                        ("they", "they/them"),
                                        ("she", "she/her"),
                                        ("he", "he/him"),
                                    ],
                                    setter(this, |s, v| s.settings.pronouns = v),
                                ),
                                None,
                            ),
                        ),
                    ],
                ),
                settings_card(
                    Some("Availability"),
                    vec![
                        row(
                            "Show my local time",
                            outline::CLOCK,
                            row_with(
                                switch(
                                    "local-time",
                                    "Show my local time",
                                    s.show_local_time,
                                    setter(this, |s, v| s.settings.show_local_time = v),
                                ),
                                Some("Helps people across time zones pick a sane hour."),
                            ),
                        ),
                        row(
                            "Presence",
                            outline::SIGNAL,
                            row_with(
                                select(
                                    "presence",
                                    "Presence",
                                    &s.presence,
                                    &[
                                        ("available", "Available"),
                                        ("busy", "Busy"),
                                        ("away", "Away"),
                                    ],
                                    setter(this, |s, v| s.settings.presence = v),
                                ),
                                None,
                            ),
                        ),
                    ],
                ),
            ],
            Panel::Security => vec![
                settings_card(
                    Some("Sign-in"),
                    vec![
                        row(
                            "Password",
                            outline::KEY,
                            row_with(
                                demo_button(
                                    "change-password",
                                    "Change",
                                    ButtonVariant::Secondary,
                                    "Demo: changing the password would start here",
                                ),
                                Some("Last changed 4 months ago."),
                            ),
                        ),
                        row(
                            "Two-factor authentication",
                            outline::SHIELD,
                            Row {
                                accessory: Some(token(
                                    "recommended",
                                    "Recommended",
                                    Some(TokenColor::Green),
                                )),
                                ..row_with(
                                    switch(
                                        "two-factor",
                                        "Two-factor authentication",
                                        s.two_factor,
                                        setter(this, |s, v| s.settings.two_factor = v),
                                    ),
                                    Some("Ask for a code from your authenticator app at sign-in."),
                                )
                            },
                        ),
                        row(
                            "Passkeys",
                            outline::FINGERPRINT,
                            row_with(
                                demo_button(
                                    "add-passkey",
                                    "Add passkey",
                                    ButtonVariant::Secondary,
                                    "Demo: adding a passkey would start here",
                                ),
                                Some("No passkeys yet."),
                            ),
                        ),
                    ],
                ),
                settings_card(
                    Some("Active sessions"),
                    vec![
                        row(
                            "MacBook Pro \u{b7} Chrome",
                            outline::DESKTOP,
                            Row {
                                accessory: Some(token("this-device", "This device", None)),
                                description: Some(
                                    "San Francisco, California \u{b7} Active now".into(),
                                ),
                                ..Row::default()
                            },
                        ),
                        row(
                            "iPhone 15 \u{b7} Safari",
                            outline::MOBILE,
                            row_with(
                                demo_button(
                                    "sign-out-iphone",
                                    "Sign out",
                                    ButtonVariant::Ghost,
                                    "Demo: iPhone 15 \u{b7} Safari would be signed out here",
                                ),
                                Some("San Francisco, California \u{b7} 2 hours ago"),
                            ),
                        ),
                        row(
                            "Windows \u{b7} Edge",
                            outline::DESKTOP,
                            row_with(
                                demo_button(
                                    "sign-out-windows",
                                    "Sign out",
                                    ButtonVariant::Ghost,
                                    "Demo: Windows \u{b7} Edge would be signed out here",
                                ),
                                Some("Austin, Texas \u{b7} March 30 at 19:31"),
                            ),
                        ),
                    ],
                ),
            ],
            Panel::Billing => vec![
                settings_card(
                    Some("Plan"),
                    vec![
                        row(
                            "Current plan",
                            outline::PACKAGE,
                            Row {
                                accessory: Some(token("plan", "Team", Some(TokenColor::Blue))),
                                ..row_with(
                                    demo_button(
                                        "upgrade",
                                        "Upgrade",
                                        ButtonVariant::Primary,
                                        "Demo: the plan upgrade would start here",
                                    ),
                                    Some("$12 per seat, per month. Renews on April 1."),
                                )
                            },
                        ),
                        row(
                            "Seats",
                            outline::USERS,
                            row_with(
                                demo_button(
                                    "manage-seats",
                                    "Manage seats",
                                    ButtonVariant::Secondary,
                                    "Demo: seat management would open here",
                                ),
                                Some("18 of 25 seats in use."),
                            ),
                        ),
                    ],
                ),
                settings_card(
                    Some("Invoices"),
                    vec![
                        row(
                            "Billing email",
                            outline::MAIL,
                            row_with(
                                field(
                                    "billing-email",
                                    "Billing email",
                                    &s.billing_email,
                                    setter(this, |s, v| s.settings.billing_email = v),
                                )
                                .input_type(InputType::Email)
                                .into_any_element(),
                                Some("Where receipts and payment failures are sent."),
                            ),
                        ),
                        row(
                            "Email invoices",
                            outline::DISCOUNT,
                            row_with(
                                switch(
                                    "email-invoices",
                                    "Email invoices",
                                    s.email_invoices,
                                    setter(this, |s, v| s.settings.email_invoices = v),
                                ),
                                Some("Send a PDF copy every time we charge the card."),
                            ),
                        ),
                        row(
                            "Payment method",
                            outline::CREDIT_CARD,
                            row_with(
                                demo_button(
                                    "update-payment",
                                    "Update",
                                    ButtonVariant::Secondary,
                                    "Demo: updating the payment method would start here",
                                ),
                                Some("Visa ending 4242 \u{b7} Expires 09/28"),
                            ),
                        ),
                    ],
                ),
            ],
            Panel::Appearance => self.appearance(this, stacked, window, cx),
            Panel::Notifications => vec![
                settings_card(
                    Some("Email"),
                    vec![
                        row(
                            "Mentions",
                            outline::MENTION,
                            row_with(
                                switch(
                                    "email-mentions",
                                    "Email me about mentions",
                                    s.email_mentions,
                                    setter(this, |s, v| s.settings.email_mentions = v),
                                ),
                                Some("Someone types your name."),
                            ),
                        ),
                        row(
                            "Comments",
                            outline::CONVERSATION,
                            row_with(
                                switch(
                                    "email-comments",
                                    "Email me about comments",
                                    s.email_comments,
                                    setter(this, |s, v| s.settings.email_comments = v),
                                ),
                                Some("Replies on threads you are part of."),
                            ),
                        ),
                        row(
                            "Weekly digest",
                            outline::MAIL,
                            row_with(
                                switch(
                                    "weekly-digest",
                                    "Send the weekly digest",
                                    s.weekly_digest,
                                    setter(this, |s, v| s.settings.weekly_digest = v),
                                ),
                                Some("One summary every Monday morning."),
                            ),
                        ),
                    ],
                ),
                settings_card(
                    Some("Desktop"),
                    vec![
                        row(
                            "Desktop notifications",
                            outline::DESKTOP,
                            row_with(
                                switch(
                                    "desktop-alerts",
                                    "Desktop notifications",
                                    s.desktop_alerts,
                                    setter(this, |s, v| s.settings.desktop_alerts = v),
                                ),
                                Some("Requires permission from your browser."),
                            ),
                        ),
                        row(
                            "Play a sound",
                            outline::AUDIO,
                            row_with(
                                switch(
                                    "sounds",
                                    "Play a sound",
                                    s.notification_sounds,
                                    setter(this, |s, v| s.settings.notification_sounds = v),
                                ),
                                None,
                            ),
                        ),
                        row(
                            "Quiet hours",
                            outline::CLOCK,
                            row_with(
                                select(
                                    "quiet-hours",
                                    "Quiet hours",
                                    &s.quiet_hours,
                                    &[
                                        ("none", "Off"),
                                        ("evening", "18:00 \u{2013} 09:00"),
                                        ("night", "22:00 \u{2013} 07:00"),
                                    ],
                                    setter(this, |s, v| s.settings.quiet_hours = v),
                                ),
                                Some("Hold notifications and deliver them in the morning."),
                            ),
                        ),
                    ],
                ),
            ],
            Panel::Shortcuts => vec![self.shortcuts(this, stacked, window, cx)],
            Panel::Language => vec![settings_card(
                Some("Language & region"),
                vec![
                    row(
                        "Language",
                        outline::LANGUAGE,
                        row_with(
                            select(
                                "language",
                                "Language",
                                &s.language,
                                &[
                                    ("en-US", "English (US)"),
                                    ("en-GB", "English (UK)"),
                                    ("fr", "Fran\u{e7}ais"),
                                    ("de", "Deutsch"),
                                    ("ja", "\u{65e5}\u{672c}\u{8a9e}"),
                                ],
                                setter(this, |s, v| s.settings.language = v),
                            ),
                            Some("Used across menus, buttons, and email."),
                        ),
                    ),
                    row(
                        "Region format",
                        outline::LOCATION,
                        row_with(
                            select(
                                "region",
                                "Region format",
                                &s.region,
                                &[
                                    ("US", "United States"),
                                    ("GB", "United Kingdom"),
                                    ("DE", "Germany"),
                                    ("JP", "Japan"),
                                ],
                                setter(this, |s, v| s.settings.region = v),
                            ),
                            Some("Dates, numbers, and currency."),
                        ),
                    ),
                    row(
                        "Time zone",
                        outline::GLOBE,
                        row_with(
                            select(
                                "timezone",
                                "Time zone",
                                &s.timezone,
                                &[
                                    ("PT", "Pacific (GMT-08:00)"),
                                    ("MT", "Mountain (GMT-07:00)"),
                                    ("CT", "Central (GMT-06:00)"),
                                    ("ET", "Eastern (GMT-05:00)"),
                                    ("UTC", "UTC (GMT+00:00)"),
                                ],
                                setter(this, |s, v| s.settings.timezone = v),
                            ),
                            Some("Used for scheduling and every timestamp you see."),
                        ),
                    ),
                    row(
                        "Start the week on",
                        outline::SCHEDULE,
                        row_with(
                            SegmentedControl::new(
                                cid("week-start"),
                                "Start the week on",
                                s.week_start.clone(),
                            )
                            .size(ElementSize::Sm)
                            .on_change(setter(this, |s, v| s.settings.week_start = v))
                            .item(SegmentedControlItem::new("sun", "Sunday"))
                            .item(SegmentedControlItem::new("mon", "Monday"))
                            .into_any_element(),
                            None,
                        ),
                    ),
                ],
            )],
            Panel::Privacy => {
                let confirm =
                    AlertDialogController::new("settings-dialog-delete-account", window, cx);
                let delete = {
                    let confirm = confirm.clone();
                    move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                        let hide = confirm.clone();
                        confirm.show(
                            AlertOptions::new(
                                "Delete your account?",
                                "This demo won't delete anything. In your app, this would permanently delete your account and the workspace with it.",
                                "Delete account",
                                move |window, cx| {
                                    hide.hide(window, cx);
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast("Demo: your account would be deleted here", "delete-account", window, cx);
                                },
                            ),
                            window,
                            cx,
                        )
                    }
                };
                vec![
                    settings_card(
                        Some("Visibility"),
                        vec![
                            row(
                                "Discoverable by email",
                                outline::SEARCH,
                                row_with(
                                    switch(
                                        "discoverable",
                                        "Discoverable by email",
                                        s.discoverable,
                                        setter(this, |s, v| s.settings.discoverable = v),
                                    ),
                                    Some("Let people find your profile by searching your address."),
                                ),
                            ),
                            row(
                                "Read receipts",
                                outline::EYE,
                                row_with(
                                    switch(
                                        "read-receipts",
                                        "Read receipts",
                                        s.read_receipts,
                                        setter(this, |s, v| s.settings.read_receipts = v),
                                    ),
                                    Some("Show people when you have read their message."),
                                ),
                            ),
                            row(
                                "Activity status",
                                outline::SIGNAL,
                                row_with(
                                    switch(
                                        "activity-status",
                                        "Activity status",
                                        s.activity_status,
                                        setter(this, |s, v| s.settings.activity_status = v),
                                    ),
                                    Some("Show a green dot while you are online."),
                                ),
                            ),
                        ],
                    ),
                    settings_card(
                        Some("Your data"),
                        vec![
                            row(
                                "Personalized suggestions",
                                outline::SPARKLES,
                                row_with(
                                    switch(
                                        "personalization",
                                        "Personalized suggestions",
                                        s.personalization,
                                        setter(this, |s, v| s.settings.personalization = v),
                                    ),
                                    Some("Use your activity to rank what you see first."),
                                ),
                            ),
                            row(
                                "Export my data",
                                outline::DOWNLOAD,
                                row_with(
                                    demo_button(
                                        "request-export",
                                        "Request export",
                                        ButtonVariant::Secondary,
                                        "Demo: a data export request would be sent here",
                                    ),
                                    Some("We will email a download link within 24 hours."),
                                ),
                            ),
                            row(
                                "Delete my account",
                                outline::DELETE,
                                row_with(
                                    Button::new(cid("delete-account"), "Delete")
                                        .variant(ButtonVariant::Destructive)
                                        .size(ElementSize::Sm)
                                        .on_click(delete)
                                        .into_any_element(),
                                    Some("Permanent, and it takes the workspace with it."),
                                ),
                            ),
                        ],
                    ),
                    confirm.element(cx),
                ]
            }
            Panel::Integrations => vec![settings_card(
                Some("Connected apps"),
                vec![
                    row(
                        "Calendar",
                        outline::SCHEDULE,
                        row_with(
                            demo_button(
                                "disconnect-calendar",
                                "Disconnect",
                                ButtonVariant::Ghost,
                                "Demo: Calendar would be disconnected here",
                            ),
                            Some("Connected as alex@example.com"),
                        ),
                    ),
                    row(
                        "File storage",
                        outline::FOLDER,
                        row_with(
                            demo_button(
                                "connect-file-storage",
                                "Connect",
                                ButtonVariant::Secondary,
                                "Demo: File storage would be connected here",
                            ),
                            Some("Attach files straight from your drive."),
                        ),
                    ),
                    row(
                        "Chat",
                        outline::CONVERSATION,
                        row_with(
                            demo_button(
                                "connect-chat",
                                "Connect",
                                ButtonVariant::Secondary,
                                "Demo: Chat would be connected here",
                            ),
                            Some("Post updates to a channel when work ships."),
                        ),
                    ),
                ],
            )],
            Panel::Developer => vec![
                settings_card(
                    Some("API"),
                    vec![
                        row(
                            "API access",
                            outline::CODE,
                            row_with(
                                switch(
                                    "api-access",
                                    "API access",
                                    s.api_access,
                                    setter(this, |s, v| s.settings.api_access = v),
                                ),
                                Some("Issue tokens that act on your behalf."),
                            ),
                        ),
                        row(
                            "Webhook URL",
                            outline::LINK,
                            row_with(
                                field(
                                    "webhook-url",
                                    "Webhook URL",
                                    &s.webhook_url,
                                    setter(this, |s, v| s.settings.webhook_url = v),
                                )
                                .placeholder("https://example.com/hooks")
                                .disabled(!s.api_access)
                                .into_any_element(),
                                Some("We POST an event here whenever something changes."),
                            ),
                        ),
                    ],
                ),
                settings_card(
                    Some("Pre-release"),
                    vec![
                        row(
                            "Early access features",
                            outline::EXPERIMENT,
                            Row {
                                accessory: Some(token("beta", "Beta", Some(TokenColor::Purple))),
                                ..row_with(
                                    switch(
                                        "early-access",
                                        "Early access features",
                                        s.early_access,
                                        setter(this, |s, v| s.settings.early_access = v),
                                    ),
                                    Some("Unfinished work, turned on for your account only."),
                                )
                            },
                        ),
                        row(
                            "Verbose logging",
                            outline::DOCUMENT_SEARCH,
                            row_with(
                                switch(
                                    "verbose-logging",
                                    "Verbose logging",
                                    s.verbose_logging,
                                    setter(this, |s, v| s.settings.verbose_logging = v),
                                ),
                                Some("Write a detailed trace to the browser console."),
                            ),
                        ),
                    ],
                ),
            ],
        };
        Stack::vertical()
            .gap(SpacingStep::S5)
            .children(cards)
            .into_any_element()
    }

    /// Upstream \`AppearancePanel\`.
    fn appearance(
        &self,
        this: &Entity<Self>,
        stacked: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let s = &self.settings;
        let width = f32::from(window.viewport_size().width);
        let row = |title: &'static str, glyph: &'static str, parts: Row| {
            settings_row(title, glyph, parts, stacked)
        };
        let cards = Grid::new(GridColumns::Responsive {
            min_width: px(96.),
            max: Some(3),
            repeat: GridRepeat::Fit,
        })
        .id("settings-dialog-theme-cards")
        .gap(SpacingStep::S2)
        .max_w(px(480.))
        .children(THEME_CHOICES.iter().map(|(value, label, glyph)| {
            let selected = s.theme == *value;
            let this = this.clone();
            SelectableCard::new(cid(&format!("theme-{value}")), *label, selected)
                .padding(SpacingStep::S2)
                .on_change(move |_, _, cx| {
                    if !selected {
                        this.update(cx, |s, cx| {
                            s.settings.theme = (*value).into();
                            cx.notify();
                        })
                    }
                })
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1_5)
                        .child(theme_mock(&self.neutral, value, width, t.radius.element))
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S1)
                                .v_align(StackAlign::Center)
                                .h_align(StackAlign::Center)
                                .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary))
                                .child(Text::new(*label).text_type(TextType::Supporting).weight(
                                    if selected {
                                        TextWeight::Semibold
                                    } else {
                                        TextWeight::Normal
                                    },
                                )),
                        ),
                )
        }));
        // Upstream \`FontPreview\`: the sample redefines the body family for its text.
        let stack: TokenValue = match s.font.as_ref() {
            "serif" => TokenValue::Families(FontStack(Cow::Borrowed(&[
                Cow::Borrowed("Georgia"),
                Cow::Borrowed("Times New Roman"),
                Cow::Borrowed("serif"),
            ]))),
            "mono" => TokenValue::Families(t.font.family.code.clone()),
            _ => TokenValue::Families(t.font.family.body.clone()),
        };
        let preview = Card::new()
            .padding(SpacingStep::S3)
            .w_full()
            .child(rustryx::theme::with_tokens(
            [("--font-family-body", stack)],
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(Text::new("Weekly digest").text_type(TextType::Label))
                .child(
                    Text::new(
                        "Eight threads moved while you were away, and three are waiting on you.",
                    )
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
                ),
            window,
            cx,
        ));
        vec![
            settings_card(
                None,
                vec![
                    row(
                        "Color theme",
                        outline::PAINT_BRUSH,
                        Row {
                            description: Some("Applies to this browser only.".into()),
                            detail: Some(
                                div()
                                    .id("settings-dialog-theme-group")
                                    .role(Role::RadioGroup)
                                    .aria_label("Color theme")
                                    .child(cards)
                                    .into_any_element(),
                            ),
                            ..Row::default()
                        },
                    ),
                    row(
                        "Accent color",
                        outline::SWATCH,
                        row_with(
                            select(
                                "accent",
                                "Accent color",
                                &s.accent,
                                &[
                                    ("blue", "Blue"),
                                    ("teal", "Teal"),
                                    ("purple", "Purple"),
                                    ("orange", "Orange"),
                                ],
                                setter(this, |s, v| s.settings.accent = v),
                            ),
                            Some("Used for links, selection, and primary buttons."),
                        ),
                    ),
                ],
            ),
            settings_card(
                Some("Typography"),
                vec![row(
                    "Interface font",
                    outline::DOCUMENT,
                    Row {
                        detail: Some(preview.into_any_element()),
                        ..row_with(
                            select(
                                "font",
                                "Interface font",
                                &s.font,
                                &INTERFACE_FONTS,
                                setter(this, |s, v| s.settings.font = v),
                            ),
                            Some("Menus, labels, and message text."),
                        )
                    },
                )],
            ),
            settings_card(
                Some("Layout"),
                vec![
                    row(
                        "Interface density",
                        outline::MENU,
                        row_with(
                            SegmentedControl::new(
                                cid("density"),
                                "Interface density",
                                s.density.clone(),
                            )
                            .size(ElementSize::Sm)
                            .on_change(setter(this, |s, v| s.settings.density = v))
                            .item(SegmentedControlItem::new("comfortable", "Comfortable"))
                            .item(SegmentedControlItem::new("compact", "Compact"))
                            .into_any_element(),
                            Some("How much breathing room rows and lists get."),
                        ),
                    ),
                    row(
                        "Reduce motion",
                        outline::RAISE_HAND,
                        row_with(
                            switch(
                                "reduce-motion",
                                "Reduce motion",
                                s.reduce_motion,
                                setter(this, |s, v| s.settings.reduce_motion = v),
                            ),
                            Some("Skip transitions and animated transforms."),
                        ),
                    ),
                ],
            ),
        ]
    }

    /// Upstream \`ShortcutsPanel\` and \`ShortcutRow\`: rebind with the recorder, switch off,
    /// reset one or all.
    fn shortcuts(
        &self,
        this: &Entity<Self>,
        stacked: bool,
        _window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let dir = rustryx::i18n::use_direction(cx);
        let rows: Vec<AnyElement> = SHORTCUTS
            .iter()
            .map(|(id, label, glyph, binding)| {
                let id: &'static str = id;
                let label: &'static str = label;
                let resolved = self
                    .overrides
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| Some(default_chord(*binding)));
                let enabled = resolved.is_some();
                let chord = resolved.clone().unwrap_or_else(|| default_chord(*binding));
                let custom = matches!(self.overrides.get(id), Some(Some(_)));
                let update = |f: Box<dyn Fn(&mut SettingsDialog)>| {
                    let this = this.clone();
                    move |window: &mut Window, cx: &mut App| {
                        let _ = window;
                        this.update(cx, |s, cx| {
                            f(s);
                            cx.notify();
                        })
                    }
                };
                let reset = update(Box::new(move |s| {
                    s.overrides.remove(id);
                }));
                let toggle = update(Box::new(move |s| {
                    if s.overrides.get(id).is_some_and(|o| o.is_none()) {
                        s.overrides.remove(id);
                    } else if enabled {
                        s.overrides.insert(id, None);
                    }
                }));
                let control = if self.recording == Some(id) {
                    // Upstream \`ShortcutRecorder\`: the next chord typed, or Escape and blur cancel.
                    let (capture, cancel) = (this.clone(), this.clone());
                    TextInput::new(cid(&format!("recorder-{id}")), "Type a shortcut", "")
                        .label_hidden(true)
                        .placeholder("Type it")
                        .size(ElementSize::Sm)
                        .width(px(RECORDER_WIDTH))
                        .auto_focus(true)
                        .on_key_down(move |event, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                            let k = &event.keystroke;
                            capture.update(cx, |s, cx| {
                                if k.key == "escape" {
                                    s.recording = None;
                                } else {
                                    let key = k
                                        .key_char
                                        .clone()
                                        .filter(|c| !c.is_empty())
                                        .unwrap_or_else(|| k.key.clone());
                                    s.overrides.insert(
                                        id,
                                        Some(Chord {
                                            modifier: k.modifiers.platform || k.modifiers.control,
                                            shift: k.modifiers.shift,
                                            alt: k.modifiers.alt,
                                            key: key.into(),
                                        }),
                                    );
                                    s.recording = None;
                                }
                                cx.notify();
                            })
                        })
                        .on_blur(move |_, cx| {
                            cancel.update(cx, |s, cx| {
                                s.recording = None;
                                cx.notify();
                            })
                        })
                        .into_any_element()
                } else {
                    let record = this.clone();
                    let mut button = Button::new(
                        cid(&format!("binding-{id}")),
                        if enabled {
                            chord_label(&chord)
                        } else {
                            "No shortcut".into()
                        },
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ElementSize::Sm)
                    .disabled(!enabled)
                    .tooltip(if enabled {
                        "Click to change"
                    } else {
                        "Switch it on to rebind it"
                    })
                    .on_click(move |_, _, cx| {
                        record.update(cx, |s, cx| {
                            s.recording = Some(id);
                            cx.notify();
                        })
                    });
                    if enabled {
                        button = button.child(Kbd::new(chord_keys(&chord)));
                    }
                    button.into_any_element()
                };
                let controls = Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .when(custom, |el| {
                        el.child(
                            IconButton::new(
                                cid(&format!("reset-{id}")),
                                format!("Reset {label} to its default"),
                                icon(outline::UNDO).size(IconSize::Sm).mirror_in_rtl(dir),
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .on_click(move |_, window, cx| reset(window, cx)),
                        )
                    })
                    .child(control)
                    .child(
                        Tooltip::new(
                            cid(&format!("toggle-tip-{id}")),
                            if enabled { "Disable" } else { "Enable" },
                        )
                        .child(
                            Switch::new(
                                cid(&format!("toggle-{id}")),
                                format!("{label} shortcut"),
                                enabled,
                            )
                            .label_hidden(true)
                            .size(rustryx::components::indicator::ChoiceSize::Sm)
                            .on_change(move |_, window, cx| toggle(window, cx)),
                        ),
                    );
                settings_row(
                    label,
                    glyph,
                    Row {
                        control: Some(controls.into_any_element()),
                        ..Row::default()
                    },
                    stacked,
                )
            })
            .collect();
        let mut rows = rows;
        if !self.overrides.is_empty() {
            let this = this.clone();
            rows.push(
                Stack::vertical()
                    .padding(ROW_PADDING)
                    .child(
                        Stack::horizontal().child(
                            Button::new(cid("reset-all"), "Reset all to defaults")
                                .variant(ButtonVariant::Ghost)
                                .size(ElementSize::Sm)
                                .icon(icon(outline::UNDO).size(IconSize::Sm).mirror_in_rtl(dir))
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.overrides.clear();
                                        cx.notify();
                                    })
                                }),
                        ),
                    )
                    .into_any_element(),
            );
        }
        settings_card(Some("Shortcuts"), rows)
    }

    /// Upstream \`SettingsPanelHeading\`.
    fn heading(&self) -> AnyElement {
        let (_, label, description, _) = panel_config(self.panel);
        Stack::vertical()
            .gap(SpacingStep::S0_5)
            .child(Heading::new(HeadingLevel::H2, *label))
            .child(
                Text::new(*description)
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            )
            .into_any_element()
    }

    fn close_button() -> IconButton {
        IconButton::new(cid("close"), "Close", Icon::new("close").size(IconSize::Sm))
            .variant(ButtonVariant::Ghost)
            .size(ElementSize::Sm)
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens().clone();
        let dir = rustryx::i18n::use_direction(cx);
        let narrow = max_width(640., cx);
        let (panel_width, probe) = container_width("settings-dialog-panel-width", window, cx);
        let stacked = panel_width.is_some_and(|w| w <= ROW_STACK);
        let searching = !rustryx::theme::authoring::js::js_trim(&self.query).is_empty();
        let select_panel = |panel: Panel| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = window;
                this.update(cx, |s, cx| {
                    s.select_panel(panel);
                    cx.notify();
                })
            }
        };
        let body = self.panel_body(&this, stacked, window, cx);
        let panel = div().relative().child(probe).child(
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Start)
                        .child(
                            StackItem::new()
                                .size(StackItemSize::Fill)
                                .child(self.heading()),
                        )
                        // Room for the pinned close button.
                        .child(div().w(px(32.)).flex_shrink_0()),
                )
                .child(body),
        );
        let shell: AnyElement = if narrow {
            // Upstream \`SettingsNarrowShell\`.
            Stack::vertical()
                .gap(SpacingStep::S0)
                .h_full()
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .padding_inline(SpacingStep::S3)
                        .padding_block(SpacingStep::S3)
                        .child(
                            StackItem::new().size(StackItemSize::Fill).child(
                                Text::new("Settings")
                                    .text_type(TextType::Label)
                                    .element(rustryx::components::text::TextElement::H1),
                            ),
                        )
                        .child(Self::close_button()),
                )
                .child(Divider::new())
                .child(
                    Stack::vertical()
                        .padding_inline(SpacingStep::S3)
                        .padding_block(SpacingStep::S2)
                        .child(self.search_input(&this)),
                )
                .child(if searching {
                    Stack::vertical()
                        .id("settings-dialog-narrow-results")
                        .padding_inline(SpacingStep::S3)
                        .scrollable(true)
                        .child(self.search_results(&this, dir))
                        .into_any_element()
                } else {
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .flex_1()
                        .min_h_0()
                        .child(
                            // Upstream \`SettingsPanelTabs\`.
                            div()
                                .id("settings-dialog-tabs")
                                .role(Role::Navigation)
                                .aria_label("Settings sections")
                                .flex()
                                .flex_shrink_0()
                                .gap(t.spacing.s1)
                                .overflow_x_scroll()
                                .px(t.spacing.s3)
                                .py(t.spacing.s2)
                                .children(panels().map(|(id, label, _, glyph)| {
                                    Button::new(cid(&format!("tab-{label}")), *label)
                                        .icon(icon(glyph).size(IconSize::Sm))
                                        .variant(if *id == self.panel {
                                            ButtonVariant::Secondary
                                        } else {
                                            ButtonVariant::Ghost
                                        })
                                        .size(ElementSize::Sm)
                                        .on_click({
                                            let go = select_panel(*id);
                                            move |_, window, cx| go(window, cx)
                                        })
                                })),
                        )
                        .child(Divider::new())
                        .child(
                            StackItem::new()
                                .id("settings-dialog-narrow-panel")
                                .size(StackItemSize::Fill)
                                .min_h_0()
                                .scrollable(true)
                                .child(Stack::vertical().padding(SpacingStep::S4).child(panel)),
                        )
                        .into_any_element()
                })
                .into_any_element()
        } else {
            // Upstream \`SettingsSideNav\` beside \`SettingsContentPane\`.
            let nav = SideNav::new("settings-dialog-nav")
                .flex_shrink_0()
                .header(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .padding_inline(SpacingStep::S2)
                        .min_h(px(32.))
                        .child(
                            Heading::new(HeadingLevel::H4, "Settings")
                                .accessibility_level(HeadingLevel::H1),
                        ),
                )
                .top_content(self.search_input(&this));
            let nav = if searching {
                nav.child(self.search_results(&this, dir))
            } else {
                PANEL_GROUPS.iter().fold(nav, |nav, (group, items)| {
                    nav.child(
                        SideNavSection::new(cid(&format!("group-{group}")), *group)
                            .py(t.spacing.s2)
                            .children(items.iter().map(|(id, label, _, glyph)| {
                                SideNavItem::new(cid(&format!("nav-{label}")), *label)
                                    .icon(NavItemIcon::from(
                                        icon(glyph)
                                            .size(IconSize::Sm)
                                            .color(IconColor::Primary)
                                            .into_any_element(),
                                    ))
                                    .selected(*id == self.panel)
                                    .on_click(select_panel(*id))
                            })),
                    )
                })
            };
            let content = LayoutContent::new("settings-dialog-content")
                .scrollable(true)
                .padding(SpacingStep::S4)
                // The close button pins to the top while the panel scrolls under it.
                .child(
                    div()
                        .sticky_top(px(0.))
                        .h(px(0.))
                        .w_full()
                        .flex()
                        .flex_row_logical(dir)
                        .justify_row_end()
                        .child(
                            div()
                                .flex()
                                .bg(t.color.background_surface)
                                .rounded(t.radius.element)
                                .child(Self::close_button()),
                        ),
                )
                .child(panel);
            Layout::new().start(nav).content(content).into_any_element()
        };
        Center::new().size_full().child(
            Dialog::new("settings-dialog", true)
                .inline(true)
                .on_open_change(|_, _, _| {})
                .purpose(DialogPurpose::Form)
                .width(px(1120.))
                .padding(SpacingStep::S0)
                .child(
                    div()
                        .id("settings-dialog-shell")
                        .role(Role::Main)
                        .flex()
                        .flex_col()
                        // Upstream \`min(800px, calc(100dvh - 2rem))\`.
                        .h(px(800f32.min(super::viewport_height(cx) - 32.)))
                        .child(shell),
                ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-settings-dialog", cx, |_, _| SettingsDialog {
            panel: Panel::Profile,
            settings: Settings::default(),
            query: SharedString::default(),
            active_index: 0,
            overrides: HashMap::new(),
            recording: None,
            neutral: Arc::new(rustryx::themes::neutral::theme()),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream's search, chord text and panel lookups.
    #[test]
    fn search_and_chords_match_upstream() {
        let q = |query: &str| -> Vec<&str> {
            SEARCHABLE_SETTINGS
                .iter()
                .filter(|s| matches(s, query))
                .map(|s| s.0)
                .collect()
        };
        assert_eq!(q("theme"), ["Color theme"]);
        assert_eq!(q("notif"), ["Email notifications", "Quiet hours"]);
        assert_eq!(
            q("security"),
            ["Two-factor authentication", "Active sessions"]
        );
        assert!(q("zzz").is_empty());
        let sidebar = default_chord(SHORTCUTS[4].3);
        assert_eq!(chord_keys(&sidebar), "mod+shift+b");
        assert_eq!(chord_label(&sidebar), "Mod + Shift + B");
        assert_eq!(chord_label(&default_chord(SHORTCUTS[5].3)), "Shift + ?");
        assert_eq!(panel_config(Panel::Developer).1, "Developer");
    }
}
