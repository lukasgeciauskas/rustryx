//! Upstream template `settings-sidebar` ("Settings Panels"): account settings with a side
//! navigation (personal info, login and security, privacy, languages and currency, and
//! demo-only sections) beside the selected section: rows that expand into an inline editor
//! with save and cancel, login and shared-access tabs, device history, privacy switches and
//! info cards. At 768 px and below it is a drill-down: the menu, then a section with a back
//! button.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{LabelPosition, LabelSpacing, Switch};
use rustryx::components::containers::{Card, CardVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::TextInput;
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Center, Divider, Layout, LayoutContent, LayoutHeight, LayoutPanel, SpacingStep, Stack,
    StackAlign, StackItem, StackItemSize,
};
use rustryx::components::link::Link;
use rustryx::components::list::{List, ListItem};
use rustryx::components::selector::Selector;
use rustryx::components::status::Badge;
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextDisplay, TextType, TextWeight,
};
use rustryx::components::toolbar::Toolbar;
use rustryx::prelude::{ElementSize, LogicalStyled};

use super::icons::{icon, outline};
use super::kit::{selector_options, toast};
use super::max_width;

/// Upstream `NAV_ITEMS`: label and icon.
const NAV_ITEMS: [(&str, &str); 8] = [
    ("Personal information", outline::USER),
    ("Login & security", outline::LOCK),
    ("Privacy", outline::SHIELD),
    ("Notifications", outline::NOTIFICATION),
    ("Taxes", outline::DOCUMENT),
    ("Payments", outline::CREDIT_CARD),
    ("Languages & currency", outline::GLOBE),
    ("Travel for work", outline::WORK),
];

/// Upstream `SECTION_TITLES`: the sections this page has, by nav label.
fn section_title(nav: &str) -> Option<&'static str> {
    match nav {
        "Personal information" => Some("Personal info"),
        "Login & security" => Some("Login & security"),
        "Privacy" => Some("Privacy"),
        "Languages & currency" => Some("Languages & currency"),
        _ => None,
    }
}

/// Upstream `LANGUAGES`.
const LANGUAGES: [(&str, &str); 6] = [
    ("en-CA", "English (Canada)"),
    ("en-US", "English (US)"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("de", "German"),
    ("ja", "Japanese"),
];

/// Upstream `CURRENCIES`.
const CURRENCIES: [(&str, &str); 5] = [
    ("CAD", "Canadian dollar (CAD)"),
    ("USD", "US dollar (USD)"),
    ("EUR", "Euro (EUR)"),
    ("GBP", "British pound (GBP)"),
    ("JPY", "Japanese yen (JPY)"),
];

/// Upstream `TIMEZONES`.
const TIMEZONES: [(&str, &str); 6] = [
    ("ET", "(GMT-05:00) Eastern Time (US & Canada)"),
    ("CT", "(GMT-06:00) Central Time (US & Canada)"),
    ("MT", "(GMT-07:00) Mountain Time (US & Canada)"),
    ("PT", "(GMT-08:00) Pacific Time (US & Canada)"),
    ("UTC", "(GMT+00:00) UTC"),
    ("GMT+1", "(GMT+01:00) London"),
];

/// Upstream `DEVICE_ROWS`: label, badge, location and action.
const DEVICE_ROWS: [(&str, Option<&str>, &str, Option<&str>); 3] = [
    (
        "OS X 10.15.7 · Chrome",
        Some("CURRENT SESSION"),
        "McKinney, Texas · March 30, 2026 at 19:31",
        None,
    ),
    ("Session", None, "August 9, 2023 at 04:19", Some("Log out")),
    (
        "OS X 10.15.7 · unknown",
        None,
        "Sunnyvale, California · April 14, 2023 at 17:47",
        Some("Log out"),
    ),
];

/// The label a value has among options, else the value (upstream's
/// `OPTIONS.find(o => o.value === v)?.label ?? v`).
fn label_of(options: &[(&'static str, &'static str)], value: &SharedString) -> SharedString {
    options
        .iter()
        .find(|(v, _)| *v == value.as_ref())
        .map_or_else(|| value.clone(), |(_, l)| (*l).into())
}

/// Upstream `mobileView`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MobileView {
    Nav,
    Detail,
}

/// A text field of the personal info section.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    LegalName,
    PreferredName,
    Email,
    Phone,
    Address,
    MailingAddress,
    EmergencyContact,
}

/// The page's state.
pub struct SettingsSidebar {
    mobile_view: MobileView,
    active_nav: &'static str,
    active_tab: SharedString,
    read_receipts: bool,
    search_engines: bool,
    show_city: bool,
    show_trip_type: bool,
    show_stay_length: bool,
    show_services: bool,
    ai_features: bool,
    expanded_row: Option<&'static str>,
    language: SharedString,
    currency: SharedString,
    timezone: SharedString,
    legal_name: SharedString,
    preferred_name: SharedString,
    email: SharedString,
    phone: SharedString,
    address: SharedString,
    mailing_address: SharedString,
    emergency_contact: SharedString,
}

/// Upstream's `rowPadding` around a row.
fn row(el: Stack, t: &rustryx::theme::Tokens) -> Stack {
    el.py(t.spacing.s4)
}

/// A row's label and value, upstream's two block Texts.
fn label_value(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Stack {
    Stack::vertical()
        .gap(SpacingStep::S0)
        .child(
            Text::new(label)
                .text_type(TextType::Body)
                .weight(TextWeight::Semibold)
                .display(TextDisplay::Block),
        )
        .child(
            Text::new(value)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary)
                .display(TextDisplay::Block),
        )
}

/// Upstream `InfoRowItem`: a label, its value and an action link, then a divider.
fn info_row(
    id: &'static str,
    label: &'static str,
    value: &'static str,
    action: &'static str,
    t: &rustryx::theme::Tokens,
) -> [AnyElement; 2] {
    [
        row(
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Start),
            t,
        )
        .child(label_value(label, value))
        .when(!action.is_empty(), |el| {
            el.child(Link::new(id, action).href("#"))
        })
        .into_any_element(),
        Divider::new().into_any_element(),
    ]
}

/// The 48 px icon tile of the info cards (upstream `iconBox`).
fn icon_box(glyph: &'static str, t: &rustryx::theme::Tokens) -> Center {
    Center::new()
        .width(px(48.))
        .height(px(48.))
        .rounded(t.radius.container)
        .bg(t.color.background_surface)
        .flex_none()
        .child(icon(glyph))
}

/// An icon tile beside a title and its explanation.
fn info_item(
    glyph: &'static str,
    title: &'static str,
    body: &'static str,
    t: &rustryx::theme::Tokens,
) -> Stack {
    Stack::horizontal()
        .gap(SpacingStep::S3)
        .v_align(StackAlign::Start)
        .child(icon_box(glyph, t))
        .child(
            Stack::vertical()
                .gap(SpacingStep::S0)
                .child(
                    Text::new(title)
                        .text_type(TextType::Body)
                        .weight(TextWeight::Semibold)
                        .display(TextDisplay::Block),
                )
                .child(
                    Text::new(body)
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary)
                        .display(TextDisplay::Block),
                ),
        )
}

/// A privacy switch: label at the start, spread.
fn setting_switch(
    id: &'static str,
    label: &'static str,
    description: Option<&'static str>,
    value: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Switch {
    let mut switch = Switch::new(id, label, value)
        .on_change(on_change)
        .label_position(LabelPosition::Start)
        .label_spacing(LabelSpacing::Spread);
    if let Some(description) = description {
        switch = switch.description(description);
    }
    switch
}

impl SettingsSidebar {
    fn new() -> Self {
        SettingsSidebar {
            mobile_view: MobileView::Nav,
            active_nav: "Personal information",
            active_tab: "login".into(),
            read_receipts: true,
            search_engines: true,
            show_city: true,
            show_trip_type: true,
            show_stay_length: true,
            show_services: true,
            ai_features: true,
            expanded_row: None,
            language: "en-CA".into(),
            currency: "CAD".into(),
            timezone: "ET".into(),
            legal_name: "Alex Johnson".into(),
            preferred_name: "".into(),
            email: "a***n@example.com".into(),
            phone: "+1 ***-***-0123".into(),
            address: "".into(),
            mailing_address: "".into(),
            emergency_contact: "Provided".into(),
        }
    }

    fn field(&self, field: Field) -> &SharedString {
        match field {
            Field::LegalName => &self.legal_name,
            Field::PreferredName => &self.preferred_name,
            Field::Email => &self.email,
            Field::Phone => &self.phone,
            Field::Address => &self.address,
            Field::MailingAddress => &self.mailing_address,
            Field::EmergencyContact => &self.emergency_contact,
        }
    }

    fn field_mut(&mut self, field: Field) -> &mut SharedString {
        match field {
            Field::LegalName => &mut self.legal_name,
            Field::PreferredName => &mut self.preferred_name,
            Field::Email => &mut self.email,
            Field::Phone => &mut self.phone,
            Field::Address => &mut self.address,
            Field::MailingAddress => &mut self.mailing_address,
            Field::EmergencyContact => &mut self.emergency_contact,
        }
    }

    /// A setter for a state field, as a change handler.
    fn set<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self, T) + 'static,
    ) -> impl Fn(T, &mut Window, &mut App) + 'static {
        let this = cx.entity();
        move |v, _, cx| {
            this.update(cx, |s, cx| {
                f(s, v);
                cx.notify();
            })
        }
    }

    /// Upstream `selectNav`: an item with a section opens it (and drills in on a phone);
    /// one without demos instead.
    fn select_nav(&mut self, label: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if section_title(label).is_none() {
            // Demo only: replace this toast with navigation to the section.
            toast(
                format!("Demo: {label} settings would open here"),
                format!("nav-{label}"),
                window,
                cx,
            );
            return;
        }
        self.active_nav = label;
        self.mobile_view = MobileView::Detail;
        cx.notify();
    }

    /// Upstream `ExpandableRow`: the label and value with an Edit link, or the editor with
    /// save and cancel.
    fn expandable_row(
        &self,
        key: &'static str,
        label: &'static str,
        value: SharedString,
        editor: AnyElement,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let this = cx.entity();
        let collapse = move |this: &gpui::Entity<Self>| {
            let this = this.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.expanded_row = None;
                    cx.notify();
                })
            }
        };
        let body = if self.expanded_row == Some(key) {
            row(Stack::vertical().gap(SpacingStep::S4), t)
                .child(
                    Text::new(label)
                        .text_type(TextType::Body)
                        .weight(TextWeight::Semibold)
                        .display(TextDisplay::Block),
                )
                .child(editor)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .child(
                            Button::new(
                                ElementId::Name(format!("settings-sidebar-save-{key}").into()),
                                "Save",
                            )
                            .variant(ButtonVariant::Primary)
                            .on_click(collapse(&this)),
                        )
                        .child(
                            Button::new(
                                ElementId::Name(format!("settings-sidebar-cancel-{key}").into()),
                                "Cancel",
                            )
                            .variant(ButtonVariant::Ghost)
                            .on_click(collapse(&this)),
                        ),
                )
                .into_any_element()
        } else {
            row(
                Stack::horizontal()
                    .h_align(StackAlign::Between)
                    .v_align(StackAlign::Start),
                t,
            )
            .child(label_value(label, value))
            .child(
                Link::new(
                    ElementId::Name(format!("settings-sidebar-edit-{key}").into()),
                    "Edit",
                )
                .href("#")
                .on_click(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.expanded_row = Some(key);
                        cx.notify();
                    })
                }),
            )
            .into_any_element()
        };
        [body, Divider::new().into_any_element()]
    }

    /// A personal info row editing a text field.
    fn text_row(
        &self,
        key: &'static str,
        label: &'static str,
        field: Field,
        empty: Option<&'static str>,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let value = self.field(field).clone();
        let shown = match empty {
            Some(empty) if value.is_empty() => empty.into(),
            _ => value.clone(),
        };
        let editor = TextInput::new(
            ElementId::Name(format!("settings-sidebar-input-{key}").into()),
            label,
            value,
        )
        .label_hidden(true)
        .on_change(self.set(cx, move |s, v: SharedString| *s.field_mut(field) = v))
        .into_any_element();
        self.expandable_row(key, label, shown, editor, t, cx)
    }

    /// A languages and currency row choosing among options.
    fn choice_row(
        &self,
        key: &'static str,
        (label, selector_label): (&'static str, &'static str),
        options: &'static [(&'static str, &'static str)],
        (value, set): (SharedString, fn(&mut Self, SharedString)),
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let editor = Selector::new(
            ElementId::Name(format!("settings-sidebar-select-{key}").into()),
            selector_label,
            selector_options(options),
        )
        .label_hidden(true)
        .size(ElementSize::Lg)
        .value(Some(value.clone()))
        .on_change(self.set(cx, move |s, v: Option<SharedString>| {
            if let Some(v) = v {
                set(s, v)
            }
        }))
        .into_any_element();
        self.expandable_row(key, label, label_of(options, &value), editor, t, cx)
    }

    /// Upstream's `navList`.
    fn nav_list(
        &self,
        narrow: bool,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dir = rustryx::i18n::use_direction(cx);
        let this = cx.entity();
        Stack::vertical()
            .gap(SpacingStep::S4)
            .py(t.spacing.s4)
            .px(t.spacing.s3)
            .child(
                Heading::new(HeadingLevel::H2, "Account settings")
                    .accessibility_level(HeadingLevel::H1)
                    .mx(t.spacing.s4),
            )
            .child(
                List::new("settings-sidebar-nav")
                    .density(ItemDensity::Spacious)
                    .children(NAV_ITEMS.iter().map(|(label, glyph)| {
                        let this = this.clone();
                        let label = *label;
                        ListItem::new(
                            ElementId::Name(format!("settings-sidebar-nav-{label}").into()),
                            label,
                        )
                        .start_content(icon(glyph))
                        .when(narrow, |item| {
                            item.end_content(
                                icon(outline::CHEVRON_RIGHT)
                                    .size(IconSize::Sm)
                                    .color(IconColor::Secondary)
                                    .mirror_in_rtl(dir),
                            )
                        })
                        .selected(!narrow && self.active_nav == label)
                        .on_click(move |_, window, cx| {
                            this.update(cx, |s, cx| s.select_nav(label, window, cx))
                        })
                    })),
            )
            .child(Divider::new())
            .child(
                List::new("settings-sidebar-tools")
                    .density(ItemDensity::Spacious)
                    .child(
                        ListItem::new(
                            "settings-sidebar-hosting-tools",
                            "Professional hosting tools",
                        )
                        .start_content(icon(outline::WRENCH))
                        .on_click(|_, window, cx| {
                            // Demo only: replace this toast with the call that performs the action.
                            toast(
                                "Demo: professional hosting tools would open here",
                                "hosting-tools",
                                window,
                                cx,
                            )
                        }),
                    ),
            )
            .into_any_element()
    }

    /// A section's level-3 heading, level 2 on a phone (its title is the page's).
    fn section_heading(text: &'static str, narrow: bool) -> Heading {
        Heading::new(HeadingLevel::H3, text).accessibility_level(if narrow {
            HeadingLevel::H2
        } else {
            HeadingLevel::H3
        })
    }

    fn login_security(
        &self,
        narrow: bool,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let login = self.active_tab == "login";
        let tabs = TabList::new("settings-sidebar-tabs", self.active_tab.clone())
            .on_change(self.set(cx, |s, v: SharedString| s.active_tab = v))
            .divider(true)
            .tab(Tab::new("login", "Login"))
            .tab(Tab::new("shared", "Shared access"));
        let body = if login {
            Stack::vertical()
                .gap(SpacingStep::S8)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Self::section_heading("Login", narrow))
                        .child(Divider::new())
                        .children(info_row(
                            "settings-sidebar-password",
                            "Password",
                            "Not created",
                            "Create",
                            t,
                        )),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Self::section_heading("Social accounts", narrow))
                        .child(Divider::new())
                        .children(info_row(
                            "settings-sidebar-google",
                            "Google",
                            "Connected",
                            "Disconnect",
                            t,
                        )),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Self::section_heading("Device history", narrow))
                        .child(Divider::new())
                        .children(DEVICE_ROWS.iter().enumerate().map(
                            |(i, (label, badge, location, action))| {
                                row(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S3)
                                        .v_align(StackAlign::Start),
                                    t,
                                )
                                .child(icon(outline::DESKTOP))
                                .child(
                                    StackItem::new().size(StackItemSize::Fill).child(
                                        Stack::vertical()
                                            .gap(SpacingStep::S0)
                                            .child(
                                                Stack::horizontal()
                                                    .gap(SpacingStep::S2)
                                                    .v_align(StackAlign::Center)
                                                    .child(
                                                        Text::new(*label)
                                                            .text_type(TextType::Body)
                                                            .weight(TextWeight::Semibold),
                                                    )
                                                    .children(badge.map(Badge::new)),
                                            )
                                            .child(
                                                Text::new(*location)
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary)
                                                    .display(TextDisplay::Block),
                                            ),
                                    ),
                                )
                                .children(action.map(|a| {
                                    Link::new(("settings-sidebar-device", i), a).href("#")
                                }))
                            },
                        ))
                        .child(Divider::new()),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(Self::section_heading("Account", narrow))
                        .child(Divider::new())
                        .child(
                            row(
                                Stack::horizontal()
                                    .h_align(StackAlign::Between)
                                    .v_align(StackAlign::Start),
                                t,
                            )
                            .child(label_value(
                                "Deactivate your account",
                                "This action cannot be undone",
                            ))
                            .child(
                                Link::new("settings-sidebar-deactivate", "Deactivate").href("#"),
                            ),
                        )
                        .child(Divider::new()),
                )
                .into_any_element()
        } else {
            Stack::vertical()
                .gap(SpacingStep::S8)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(Self::section_heading("Shared access", narrow))
                        .child(Divider::new())
                        .child(
                            Text::new("Review each request carefully before approving access. We'll email your employee or co-worker a 4-digit code that lets them log into your account with their trusted device.")
                                .text_type(TextType::Body)
                                .color(TextColor::Secondary),
                        ),
                )
                .child(
                    Card::new().variant(CardVariant::Muted).child(
                        Stack::horizontal()
                            .gap(SpacingStep::S4)
                            .v_align(StackAlign::Start)
                            .child(icon_box(outline::LOCK, t))
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S1)
                                    .child(
                                        Text::new("Adding devices from people you trust")
                                            .text_type(TextType::Body)
                                            .weight(TextWeight::Bold),
                                    )
                                    .child(
                                        Text::new("When you approve a request, you grant someone full access to your account. They'll be able to change reservations and send messages on your behalf.")
                                            .text_type(TextType::Body)
                                            .color(TextColor::Secondary),
                                    ),
                            ),
                    ),
                )
                .into_any_element()
        };
        Stack::vertical()
            .gap(SpacingStep::S6)
            .when(!narrow, |el| {
                el.child(Heading::new(HeadingLevel::H2, "Login & security"))
            })
            .child(tabs)
            .child(body)
            .into_any_element()
    }

    fn languages_currency(
        &self,
        narrow: bool,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        Stack::vertical()
            .gap(SpacingStep::S6)
            .when(!narrow, |el| {
                el.child(Heading::new(HeadingLevel::H2, "Languages & currency"))
            })
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .children(self.choice_row(
                        "language",
                        ("Preferred language", "Language"),
                        &LANGUAGES,
                        (self.language.clone(), |s, v| s.language = v),
                        t,
                        cx,
                    ))
                    .children(self.choice_row(
                        "currency",
                        ("Preferred currency", "Currency"),
                        &CURRENCIES,
                        (self.currency.clone(), |s, v| s.currency = v),
                        t,
                        cx,
                    ))
                    .children(self.choice_row(
                        "timezone",
                        ("Time zone", "Time zone"),
                        &TIMEZONES,
                        (self.timezone.clone(), |s, v| s.timezone = v),
                        t,
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn personal_info(
        &self,
        narrow: bool,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        Stack::vertical()
            .gap(SpacingStep::S6)
            .when(!narrow, |el| el.child(Heading::new(HeadingLevel::H2, "Personal info")))
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .children(self.text_row("legalName", "Legal name", Field::LegalName, None, t, cx))
                    .children(self.text_row("preferredName", "Preferred first name", Field::PreferredName, Some("Not provided"), t, cx))
                    .children(self.text_row("email", "Email address", Field::Email, None, t, cx))
                    .children(self.text_row("phone", "Phone number", Field::Phone, None, t, cx))
                    .children(info_row("settings-sidebar-identity", "Identity verification", "Verified", "", t))
                    .children(self.text_row("address", "Residential address", Field::Address, Some("Not provided"), t, cx))
                    .children(self.text_row("mailingAddress", "Mailing address", Field::MailingAddress, Some("Not provided"), t, cx))
                    .children(self.text_row("emergencyContact", "Emergency contact", Field::EmergencyContact, None, t, cx)),
            )
            .child(
                Card::new().padding(SpacingStep::S4).child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .child(info_item(outline::LOCK, "Why isn't my info shown here?", "We're hiding some account details to protect your identity.", t))
                        .child(Divider::new())
                        .child(info_item(outline::COMPOSE, "Which details can be edited?", "Contact info and personal details can be edited. If this info was used to verify your identity, you'll need to get verified again the next time you book\u{2014}or to continue hosting.", t))
                        .child(Divider::new())
                        .child(info_item(outline::SHARE, "What info is shared with others?", "We only release contact information after a reservation is confirmed.", t)),
                ),
            )
            .into_any_element()
    }

    fn privacy(
        &self,
        narrow: bool,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let link_row = |id: &'static str, text: &'static str, action: &'static str| {
            Card::new().child(
                Stack::horizontal()
                    .h_align(StackAlign::Between)
                    .v_align(StackAlign::Center)
                    .child(Text::new(text).text_type(TextType::Body))
                    .child(Link::new(id, action).href("#")),
            )
        };
        let review = |id: &'static str,
                      label: &'static str,
                      description: &'static str,
                      value: bool,
                      set: fn(&mut Self, bool),
                      cx: &mut Context<Self>| {
            setting_switch(id, label, Some(description), value, self.set(cx, set))
        };
        Stack::vertical()
            .gap(SpacingStep::S6)
            .when(!narrow, |el| el.child(Heading::new(HeadingLevel::H2, "Privacy")))
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S8)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0)
                            .child(Self::section_heading("Messages", narrow))
                            .child(row(Stack::vertical(), t).child(setting_switch(
                                "settings-sidebar-read-receipts",
                                "Show people when I've read their messages.",
                                None,
                                self.read_receipts,
                                self.set(cx, |s, v| s.read_receipts = v),
                            )))
                            .child(
                                row(Stack::horizontal().h_align(StackAlign::Between).v_align(StackAlign::Center), t)
                                    .child(Text::new("Blocked people").text_type(TextType::Body).weight(TextWeight::Semibold))
                                    .child(Link::new("settings-sidebar-blocked", "View").href("#")),
                            )
                            .child(Divider::new()),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0)
                            .child(Self::section_heading("Listings", narrow))
                            .child(row(Stack::vertical(), t).child(setting_switch(
                                "settings-sidebar-search-engines",
                                "Include my listing(s) in search engines",
                                Some("Turning this on means search engines, like Google, will display your listing page(s) in search results."),
                                self.search_engines,
                                self.set(cx, |s, v| s.search_engines = v),
                            )))
                            .child(Divider::new()),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(Self::section_heading("Reviews", narrow))
                            .child(
                                Text::new("Choose what's shared when you write a review. ")
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary)
                                    .child(Link::new("settings-sidebar-learn-more", "Learn more").href("#").text_type(TextType::Supporting)),
                            )
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S4)
                                    .child(review("settings-sidebar-city", "Show my home city and country", "Ex: City and country", self.show_city, |s, v| s.show_city = v, cx))
                                    .child(review("settings-sidebar-trip", "Show my trip type", "Ex: Stayed with kids or pets", self.show_trip_type, |s, v| s.show_trip_type = v, cx))
                                    .child(review("settings-sidebar-stay", "Show my length of stay", "Ex: A few nights, about a week, etc.", self.show_stay_length, |s, v| s.show_stay_length = v, cx))
                                    .child(review("settings-sidebar-services", "Show my booked services", "Ex: Gourmet brunch or tasting menu", self.show_services, |s, v| s.show_services = v, cx)),
                            )
                            .child(Divider::new()),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(Self::section_heading("Data privacy", narrow))
                            .child(link_row("settings-sidebar-request", "Request my personal data", "Request"))
                            .child(setting_switch(
                                "settings-sidebar-ai",
                                "Help improve AI-powered features",
                                Some("When this is on, we use your data to develop and improve AI models."),
                                self.ai_features,
                                self.set(cx, |s, v| s.ai_features = v),
                            ))
                            .child(link_row("settings-sidebar-delete", "Delete my account", "Delete"))
                            .child(
                                Card::new().variant(CardVariant::Muted).child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S4)
                                        .v_align(StackAlign::Start)
                                        .child(icon_box(outline::SHIELD, t))
                                        .child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S1)
                                                .child(Text::new("Committed to privacy").text_type(TextType::Body).weight(TextWeight::Bold))
                                                .child(
                                                    Text::new("We're committed to keeping your data protected. See details in our ")
                                                        .text_type(TextType::Supporting)
                                                        .color(TextColor::Secondary)
                                                        .child(Link::new("settings-sidebar-policy", "Privacy Policy").href("#").text_type(TextType::Supporting))
                                                        .child("."),
                                                ),
                                        ),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for SettingsSidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let narrow = max_width(768., cx);
        let dir = rustryx::i18n::use_direction(cx);
        let nav = self.nav_list(narrow, t, cx);
        // A phone shows only the menu until a section is picked.
        if narrow && self.mobile_view == MobileView::Nav {
            return Layout::new()
                .height(LayoutHeight::Fill)
                .content(
                    LayoutContent::new("settings-sidebar-content")
                        .role(Role::Main)
                        .padding(SpacingStep::S2)
                        .child(nav),
                )
                .into_any_element();
        }
        let title = section_title(self.active_nav).unwrap_or_default();
        let this = cx.entity();
        let back = narrow.then(|| {
            Toolbar::new(
                "settings-sidebar-back-bar",
                format!("Back to Account settings \u{2014} {title}"),
            )
            .gap(SpacingStep::S2)
            .start_content(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Button::new("settings-sidebar-back", "Back to Account settings")
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .icon_only(true)
                            .icon(
                                icon(outline::ARROW_LEFT)
                                    .size(IconSize::Sm)
                                    .mirror_in_rtl(dir),
                            )
                            .on_click(move |_, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.mobile_view = MobileView::Nav;
                                    cx.notify();
                                })
                            }),
                    )
                    // The phone's detail view is titled by the section: the nav that
                    // carries the page title is not shown.
                    .child(
                        Heading::new(HeadingLevel::H2, title).accessibility_level(HeadingLevel::H1),
                    ),
            )
        });
        let section = match self.active_nav {
            "Login & security" => Some(self.login_security(narrow, t, cx)),
            "Languages & currency" => Some(self.languages_currency(narrow, t, cx)),
            "Personal information" => Some(self.personal_info(narrow, t, cx)),
            "Privacy" => Some(self.privacy(narrow, t, cx)),
            _ => None,
        };
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1200.))
            .content(
                LayoutContent::new("settings-sidebar-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S4)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0)
                            .children(back)
                            .children(section),
                    ),
            );
        if !narrow {
            layout = layout.start(
                LayoutPanel::new("settings-sidebar-panel")
                    .has_divider(true)
                    .padding(SpacingStep::S0)
                    .child(nav),
            );
        }
        layout.into_any_element()
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-settings-sidebar", cx, |_, _| {
            SettingsSidebar::new()
        })
        .into_any_element()
}
