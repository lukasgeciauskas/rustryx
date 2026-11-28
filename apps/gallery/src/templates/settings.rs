//! Upstream template `settings` ("Settings Form"): a settings page with a title and a
//! settings search in the header, a section list in a start panel (a centered tab bar
//! on narrow screens), and three titled form sections (basic information, password,
//! advanced checkboxes), each with a save button that shows a demo toast.

use gpui::{
    AnyElement, App, ClickEvent, Context, IntoElement, ParentElement, Render, Role, SharedString,
    Window, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::CheckboxInput;
use rustryx::components::input::{InputType, TextInput};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeader, LayoutHeight,
    LayoutPanel, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::search::{SearchItem, static_source};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};
use rustryx::components::typeahead::Typeahead;

use super::icons::{icon, outline};
use super::max_width;

// This page is the Profile section; the other items stand for sections an app adds, so
// they show a demo toast instead of selecting an empty page.
const CURRENT_NAV: &str = "Profile";

const NAV_ITEMS: [&str; 6] = [
    "Profile", "Account", "Members", "Billing", "Invoices", "API",
];

const SETTINGS_ITEMS: [(&str, &str); 8] = [
    ("1", "Username"),
    ("2", "First name"),
    ("3", "Last name"),
    ("4", "Email address"),
    ("5", "Change password"),
    ("6", "Data Export Access"),
    ("7", "Allow Admin to Add Members"),
    ("8", "Two-Factor Authentication"),
];

/// Upstream `openNav`.
fn open_nav(item: &str, window: &mut Window, cx: &mut App) {
    if item == CURRENT_NAV {
        return;
    }
    // Demo only: replace this toast with navigation to the section's page.
    show_toast(
        ToastOptions::new(format!("Demo: {item} settings would open here"))
            .unique_id(format!("nav-{item}")),
        window,
        cx,
    );
}

fn save(id: &'static str, body: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        show_toast(ToastOptions::new(body).unique_id(id), window, cx);
    }
}

/// The page's state, upstream's `useState` fields.
pub struct Settings {
    username: SharedString,
    first_name: SharedString,
    last_name: SharedString,
    email: SharedString,
    current_pw: SharedString,
    new_pw: SharedString,
    confirm_pw: SharedString,
    data_export: bool,
    admin_members: bool,
    two_factor: bool,
    search_value: Option<SearchItem>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            username: "nicol43".into(),
            first_name: "Stephanie".into(),
            last_name: "Nicol".into(),
            email: "stephanie_nicol@mail.com".into(),
            current_pw: "password123".into(),
            new_pw: "password123".into(),
            confirm_pw: "password123".into(),
            data_export: false,
            admin_members: false,
            two_factor: false,
            search_value: None,
        }
    }
}

type TextSetter = fn(&mut Settings, SharedString);
type FlagSetter = fn(&mut Settings, bool);

/// One titled section: the heading and blurb beside its fields.
fn section(title: &'static str, blurb: &'static str, fields: Stack) -> Grid {
    Grid::new(GridColumns::Responsive {
        min_width: px(320.),
        max: Some(3),
        repeat: GridRepeat::Fill,
    })
    .gap(SpacingStep::S10)
    .child(
        Stack::vertical()
            .gap(SpacingStep::S1)
            .child(Heading::new(HeadingLevel::H3, title).accessibility_level(HeadingLevel::H2))
            .child(
                Text::new(blurb)
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            ),
    )
    .child(fields)
}

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let narrow = max_width(768., cx);
        let this = cx.entity();
        let text = |id: &'static str, label: &'static str, value: &SharedString, f: TextSetter| {
            let this = this.clone();
            TextInput::new(id, label, value.clone()).on_change(move |v, _, cx| {
                this.update(cx, |s, cx| {
                    f(s, v);
                    cx.notify();
                })
            })
        };
        let flag = |id: &'static str,
                    label: &'static str,
                    description: &'static str,
                    value: bool,
                    f: FlagSetter| {
            let this = this.clone();
            CheckboxInput::new(id, label, value)
                .description(description)
                .on_change(move |v, _, cx| {
                    this.update(cx, |s, cx| {
                        f(s, v);
                        cx.notify();
                    })
                })
        };
        let save_row = |id: &'static str, toast_id: &'static str, body: &'static str| {
            Stack::horizontal().child(
                Button::new(id, "Save")
                    .variant(ButtonVariant::Primary)
                    .on_click(save(toast_id, body)),
            )
        };
        let search = {
            let this = this.clone();
            Typeahead::new(
                "settings-search",
                "Search",
                static_source(
                    SETTINGS_ITEMS
                        .iter()
                        .map(|(id, label)| SearchItem::new(*id, *label)),
                ),
            )
            .label_hidden(true)
            .placeholder("Search settings...")
            .value(self.search_value.clone())
            .on_change(move |value, _, cx| {
                this.update(cx, |s, cx| {
                    s.search_value = value;
                    cx.notify();
                })
            })
            .entries_on_focus(true)
            .start_icon(icon(outline::SEARCH))
        };
        // On a narrow screen the search moves under the title instead of squeezing it.
        let header = LayoutHeader::new().has_divider(true).child(
            Stack::horizontal()
                .v_align(StackAlign::Center)
                .wrap(StackWrap::Wrap)
                .gap(SpacingStep::S2)
                .child(
                    StackItem::new()
                        .size(StackItemSize::Fill)
                        .child(Heading::new(HeadingLevel::H1, "Settings")),
                )
                .child(search),
        );
        let content = Stack::vertical()
            .gap(SpacingStep::S4)
            // On a narrow screen the side list becomes a centered tab bar above the content.
            .when(narrow, |el| {
                el.child(
                    Stack::vertical().h_align(StackAlign::Center).child(
                        TabList::new("settings-tabs", CURRENT_NAV)
                            .on_change(|value, window, cx| open_nav(&value, window, cx))
                            .tabs(NAV_ITEMS.iter().map(|item| Tab::new(*item, *item))),
                    ),
                )
            })
            .child(section(
                "Basic information",
                "View and update your personal details and account information.",
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(text(
                        "settings-username",
                        "Username",
                        &self.username,
                        |s, v| s.username = v,
                    ))
                    .child(text(
                        "settings-first",
                        "First name",
                        &self.first_name,
                        |s, v| s.first_name = v,
                    ))
                    .child(text(
                        "settings-last",
                        "Last name",
                        &self.last_name,
                        |s, v| s.last_name = v,
                    ))
                    .child(text(
                        "settings-email",
                        "Email address",
                        &self.email,
                        |s, v| s.email = v,
                    ))
                    .child(save_row(
                        "settings-save-basic",
                        "save-basic",
                        "Demo: your basic information would be saved here",
                    )),
            ))
            .child(Divider::new())
            .child(section(
                "Change password",
                "Update your password to keep your account secure.",
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        text(
                            "settings-current-pw",
                            "Verify current password",
                            &self.current_pw,
                            |s, v| s.current_pw = v,
                        )
                        .input_type(InputType::Password),
                    )
                    .child(
                        text("settings-new-pw", "New password", &self.new_pw, |s, v| {
                            s.new_pw = v
                        })
                        .input_type(InputType::Password),
                    )
                    .child(
                        text(
                            "settings-confirm-pw",
                            "Confirm password",
                            &self.confirm_pw,
                            |s, v| s.confirm_pw = v,
                        )
                        .input_type(InputType::Password),
                    )
                    .child(save_row(
                        "settings-save-password",
                        "save-password",
                        "Demo: your new password would be saved here",
                    )),
            ))
            .child(Divider::new())
            .child(section(
                "Advanced settings",
                "Configure detailed account preferences and security options.",
                Stack::vertical()
                    .gap(SpacingStep::S5)
                    .child(flag(
                        "settings-data-export",
                        "Data Export Access",
                        "Allow export of personal data and backups.",
                        self.data_export,
                        |s, v| s.data_export = v,
                    ))
                    .child(flag(
                        "settings-admin-members",
                        "Allow Admin to Add Members",
                        "Admins can invite and manage members.",
                        self.admin_members,
                        |s, v| s.admin_members = v,
                    ))
                    .child(flag(
                        "settings-two-factor",
                        "Enable Two-Factor Authentication",
                        "Require 2FA for added account security.",
                        self.two_factor,
                        |s, v| s.two_factor = v,
                    ))
                    .child(save_row(
                        "settings-save-advanced",
                        "save-advanced",
                        "Demo: your advanced settings would be saved here",
                    )),
            ));
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1440.))
            .header(header)
            .content(
                LayoutContent::new("settings-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S4)
                    .child(content),
            );
        if !narrow {
            layout = layout.start(
                LayoutPanel::new("settings-nav")
                    .has_divider(false)
                    .width(px(260.))
                    .padding(SpacingStep::S2)
                    .child(
                        List::new("settings-nav-list")
                            .density(ItemDensity::Balanced)
                            .children(NAV_ITEMS.iter().map(|item| {
                                ListItem::new(
                                    gpui::ElementId::Name(format!("settings-nav-{item}").into()),
                                    *item,
                                )
                                .selected(*item == CURRENT_NAV)
                                .on_click(move |_, window, cx| open_nav(item, window, cx))
                            })),
                    ),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-settings", cx, |_, _| Settings::default())
        .into_any_element()
}
