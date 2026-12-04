//! The app frame (DESIGN.md section 5): the sidebar of the apps in their groups, the top
//! bar (breadcrumb, account switcher, command palette button, notifications, connection),
//! the command palette, and the keyboard shortcuts with the dialog that lists them.

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, IntoElement, Keystroke, ParentElement, Render,
    SharedString, Styled, Window, div, prelude::*, px,
};
use rustryx::components::app_shell::AppShell;
use rustryx::components::breadcrumbs::{BreadcrumbItem, Breadcrumbs};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::containers::EmptyState;
use rustryx::components::content::Kbd;
use rustryx::components::icon::Icon;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::nav::NavIcon;
use rustryx::components::overlay::{
    CommandPalette, Dialog, DialogHeader, DialogPurpose, DropdownMenu, MenuItem,
};
use rustryx::components::search::{SearchItem, static_source};
use rustryx::components::side_nav::{SideNav, SideNavHeading, SideNavItem, SideNavSection};
use rustryx::components::status::{Badge, BadgeVariant, StatusDot, StatusDotVariant};
use rustryx::components::text::{Text, TextType};
use rustryx::components::top_nav::TopNav;
use rustryx::primitives::Hotkey;
use rustryx::primitives::route::{self, Route};

use crate::{APPS, AppDef, Group, Handle, LamAsm, app_of, href, icons};

/// The shell around a screen.
///
/// The sidebar and the top bar are views of their own, kept between frames (fork patch R68:
/// kept views laid out by their content): a frame that draws the page again, such as a
/// tick of live data, reuses them. Each is handed what it draws from, and drawn again in
/// the frame that changes it.
pub(crate) fn shell(
    app: &LamAsm,
    route: &Route,
    content: AnyElement,
    _window: &mut Window,
    cx: &mut gpui::Context<LamAsm>,
) -> AnyElement {
    // The saved accent reaches them through the theme's tokens (`LamAsm::render`).
    let accent = app.settings.saved.accent.to_hsla();
    let nav_stale = app
        .nav
        .update(cx, |nav, _| nav.hand(app_of(route).id, accent));
    let top_bar = TopBar {
        route: route.clone(),
        accounts: app
            .accounts
            .iter()
            .map(|a| (SharedString::from(a.name), a.live, a.server))
            .collect(),
        current: app.current,
        handle: LamAsm::handle(cx),
    };
    let top_stale = app.top.update(cx, |top, _| top.hand(top_bar, accent));
    let (nav, top) = (app.nav.clone(), app.top.clone());
    // A LIVE account's pages get the 3 px LIVE edge (DESIGN.md 5.2).
    let live_edge =
        app_of(route).id == "mt-stats" && route.segment(1).is_some() && app.account().live;
    let live = app.settings.saved.live.to_hsla();
    AppShell::new("lam-shell")
        .content_padding(SpacingStep::S0)
        .side_nav(move || nav.clone().kept().stale(nav_stale))
        .top_nav(move || top.clone().kept().stale(top_stale))
        .child(
            div()
                .id("lam-content")
                .size_full()
                .when(live_edge, |el| el.border_l(px(3.)).border_color(live))
                .child(content),
        )
        .into_any_element()
}

/// The sidebar as a kept view: the app it marks as current, and the accent it draws in.
pub(crate) struct Nav {
    app: &'static str,
    accent: Hsla,
}

impl Nav {
    pub(crate) fn new() -> Self {
        Self {
            app: "",
            accent: Hsla::default(),
        }
    }

    /// Hands it what it draws from: true when that changed, so it is drawn again.
    fn hand(&mut self, app: &'static str, accent: Hsla) -> bool {
        let changed = self.app != app || self.accent != accent;
        self.app = app;
        self.accent = accent;
        changed
    }
}

impl Render for Nav {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        sidebar(self.app)
    }
}

/// The top bar as a kept view.
pub(crate) struct Top {
    bar: Option<TopBar>,
    accent: Hsla,
}

impl Top {
    pub(crate) fn new() -> Self {
        Self {
            bar: None,
            accent: Hsla::default(),
        }
    }

    /// Hands it what it draws from: true when that changed, so it is drawn again.
    fn hand(&mut self, bar: TopBar, accent: Hsla) -> bool {
        let changed = self.bar.as_ref() != Some(&bar) || self.accent != accent;
        self.bar = Some(bar);
        self.accent = accent;
        changed
    }
}

impl Render for Top {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.bar
            .as_ref()
            .expect("handed before it is drawn")
            .render()
    }
}

/// The sidebar: Home, then Monitor, Operations, Testing and System, then Settings and the
/// version (DESIGN.md 5.1).
fn sidebar(current: &str) -> SideNav {
    let item = |a: &AppDef| {
        SideNavItem::new(
            ElementId::Name(format!("nav-{}", if a.id.is_empty() { "home" } else { a.id }).into()),
            a.name,
        )
        .icon(icons::source(a.icon))
        .href(href(&format!("/{}", a.id)))
        .selected(a.id == current)
    };
    let mut nav = SideNav::new("lam-nav")
        .collapsible(true)
        .header(
            SideNavHeading::new("lam-brand", "LAM ASM")
                .icon(NavIcon::new(icons::source(icons::BOLT)))
                .heading_href(href("/")),
        )
        .child(
            SideNavSection::new("nav-section-home", "Home")
                .header_hidden(true)
                .child(item(&APPS[0])),
        );
    for group in Group::LISTED {
        nav = nav.child(
            SideNavSection::new(
                ElementId::Name(format!("nav-section-{}", group.title()).into()),
                group.title(),
            )
            .children(APPS.iter().filter(|a| a.group == group).map(item)),
        );
    }
    let settings = APPS
        .iter()
        .find(|a| a.group == Group::Bottom)
        .expect("Settings");
    nav.footer(
        SideNavSection::new("nav-section-bottom", "Settings")
            .header_hidden(true)
            .child(item(settings))
            .child(
                div()
                    .px(px(12.))
                    .child(Text::new("v2.2 · built with Rustryx").text_type(TextType::Supporting)),
            ),
    )
}

/// What the top bar shows.
struct TopBar {
    route: Route,
    accounts: Vec<(SharedString, bool, &'static str)>,
    current: usize,
    handle: Handle,
}

impl PartialEq for TopBar {
    /// The same bar: the handle is always the app's.
    fn eq(&self, other: &Self) -> bool {
        self.route == other.route
            && self.accounts == other.accounts
            && self.current == other.current
    }
}

impl TopBar {
    fn render(&self) -> TopNav {
        let app = app_of(&self.route);
        let handle = self.handle.clone();
        let mut crumbs = Breadcrumbs::new("lam-crumbs").item(
            BreadcrumbItem::new(app.name)
                .on_click(move |_, _, cx| route::navigate(Route::new(app.id), cx)),
        );
        if let Some(section) = self.route.segment(1) {
            crumbs = crumbs.item(BreadcrumbItem::new(SharedString::from(section.to_string())));
        }
        let per_account = matches!(app.id, "mt-stats" | "scheduler" | "accounts" | "ai-review");
        let switcher = per_account.then(|| {
            let (name, live, _) = self.accounts[self.current].clone();
            let mut menu = DropdownMenu::new("account-switcher")
                .button_label(name)
                .button_variant(ButtonVariant::Secondary)
                .label("Switch account");
            for (i, (account, live, server)) in self.accounts.iter().cloned().enumerate() {
                let handle = handle.clone();
                let route = self.route.clone();
                let name = account.clone();
                menu = menu.entry(
                    MenuItem::new(
                        format!("account-{i}"),
                        format!("{account} · {}", if live { "LIVE" } else { "Demo" }),
                    )
                    .description(server)
                    .on_click(move |_, cx| {
                        handle.update(cx, |this, _| this.current = i);
                        // Keep the tab when switching account (registry.tsx's routeFor).
                        if route.segment(0) == Some("mt-stats") && route.segment(1).is_some() {
                            let mut next = Route::from_segments(["mt-stats", name.as_ref()]);
                            if let Some(tab) = route.segment(2) {
                                next = next.join(tab);
                            }
                            route::navigate(next, cx);
                        }
                    }),
                );
            }
            Stack::horizontal()
                .gap(SpacingStep::S2)
                .v_align(StackAlign::Center)
                .child(menu)
                .child(if live {
                    Badge::new("LIVE").variant(BadgeVariant::Purple)
                } else {
                    Badge::new("Demo").variant(BadgeVariant::Neutral)
                })
        });
        let open_palette = handle.clone();
        TopNav::new("lam-top")
            .label("Top bar")
            .start_content(crumbs)
            .end_content(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .children(switcher)
                    .child(
                        Button::new("open-palette", "Search or jump to…")
                            .variant(ButtonVariant::Secondary)
                            .icon(Icon::new(icons::source(icons::SEARCH)))
                            .end_content(Kbd::new("mod+k"))
                            .on_click(move |_, _, cx| {
                                open_palette.update(cx, |this, _| this.palette_open = true)
                            }),
                    )
                    .child(
                        IconButton::new(
                            "notifications",
                            "Notifications",
                            Icon::new(icons::source(icons::BELL)),
                        )
                        .variant(ButtonVariant::Ghost),
                    )
                    .child(
                        StatusDot::new("hub-status", StatusDotVariant::Success, "Hub connected")
                            .tooltip("Hub connected · tunnel up · 2 remote PCs"),
                    ),
            )
    }
}

/// What the command palette offers: every app and its sections, every account, and the
/// settings (DESIGN.md 5.4).
fn palette_items(app: &LamAsm) -> Vec<SearchItem> {
    let mut items: Vec<SearchItem> = APPS
        .iter()
        .map(|a| {
            SearchItem::new(format!("/{}", a.id), a.name)
                .group("Apps")
                .keywords([a.description])
        })
        .collect();
    for (tab, label) in [
        ("overview", "Overview"),
        ("trades", "Trades"),
        ("calendar", "Profit calendar"),
    ] {
        let account = app.account().name;
        items.push(
            SearchItem::new(
                format!("/mt-stats/{account}/{tab}"),
                format!("{account}: {label}"),
            )
            .group("MT5 Account Stats"),
        );
    }
    for account in app.accounts.iter() {
        items.push(
            SearchItem::new(
                format!("/mt-stats/{}", account.name),
                format!("Open MT5 Account Stats for {}", account.name),
            )
            .group("Accounts")
            .keywords([account.server, if account.live { "live" } else { "demo" }]),
        );
    }
    for (section, label) in [
        ("general", "General"),
        ("display", "Display and notifications"),
        ("customize", "Customize: accent and LIVE colors"),
    ] {
        items.push(
            SearchItem::new(format!("/settings/{section}"), format!("Settings: {label}"))
                .group("Settings"),
        );
    }
    items.push(
        SearchItem::new("/sign-in", "Sign out")
            .group("Account")
            .keywords(["log out", "sign in"]),
    );
    items
}

/// The command palette: picking an item goes to its route.
pub(crate) fn palette(app: &LamAsm, handle: &Handle) -> impl IntoElement {
    let close = handle.clone();
    let picked = handle.clone();
    CommandPalette::new(
        "lam-palette",
        app.palette_open,
        static_source(palette_items(app)).with_item_keywords(),
    )
    .label("Search or jump to")
    .on_open_change(move |open, _, cx| close.update(cx, |this, _| this.palette_open = open))
    .on_value_change(move |id, _, cx| {
        picked.update(cx, |this, _| this.palette_open = false);
        route::navigate(Route::parse(&id), cx);
    })
}

/// The shortcuts (DESIGN.md 5.4); none of them acts on an account.
pub(crate) fn shortcuts(handle: &Handle, _app: &LamAsm) -> Vec<Hotkey> {
    let open = |handle: &Handle| {
        let handle = handle.clone();
        move |_: &Keystroke, _: &mut Window, cx: &mut App| {
            handle.update(cx, |this, _| this.palette_open = true)
        }
    };
    let mut keys = vec![
        Hotkey::new("mod+k", open(handle)).allow_in_inputs(true),
        Hotkey::new("/", open(handle)),
        Hotkey::new("?", {
            let handle = handle.clone();
            move |_, _, cx| handle.update(cx, |this, _| this.shortcuts_open = true)
        }),
        Hotkey::new("alt+left", |_, _, cx| {
            route::back(cx);
        }),
        Hotkey::new("alt+right", |_, _, cx| {
            route::forward(cx);
        }),
        Hotkey::new("g", {
            let handle = handle.clone();
            move |_, _, cx| {
                let now = cx.background_executor().now();
                handle.update(cx, |this, _| this.go_pressed = Some(now));
            }
        }),
    ];
    // `g` then an app's letter opens it, within a second and a half.
    for app in APPS.iter().filter(|a| a.key.is_some()) {
        let handle = handle.clone();
        let id = app.id;
        keys.push(Hotkey::new(app.key.unwrap_or_default(), move |_, _, cx| {
            let now = cx.background_executor().now();
            let armed = handle
                .read(cx, |this| this.go_pressed)
                .flatten()
                .is_some_and(|at| now.duration_since(at).as_secs_f32() < 1.5);
            if armed {
                handle.update(cx, |this, _| this.go_pressed = None);
                route::navigate(Route::new(id), cx);
            }
        }));
    }
    keys
}

/// The shortcuts, listed under `?`.
pub(crate) fn shortcuts_dialog(app: &LamAsm, handle: &Handle) -> impl IntoElement {
    let close = handle.clone();
    let row = |keys: &'static [&'static str], what: &'static str| {
        Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .child(
                div().w(px(140.)).child(
                    Stack::horizontal()
                        .gap(SpacingStep::S1)
                        .children(keys.iter().map(|k| Kbd::new(*k))),
                ),
            )
            .child(Text::new(what).text_type(TextType::Body))
    };
    let mut list = Stack::vertical()
        .gap(SpacingStep::S2)
        .child(row(&["mod+k"], "Search or jump to"))
        .child(row(&["/"], "Search, when no field has focus"))
        .child(row(&["?"], "These shortcuts"))
        .child(row(&["alt+left", "alt+right"], "Back and forward"));
    for app in APPS.iter().filter(|a| a.key.is_some() && a.built) {
        let key: &'static str = app.key.unwrap_or_default();
        list = list.child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(
                    div().w(px(140.)).child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .child(Kbd::new("g"))
                            .child(Kbd::new(key)),
                    ),
                )
                .child(Text::new(format!("Open {}", app.name)).text_type(TextType::Body)),
        );
    }
    Dialog::new("shortcuts", app.shortcuts_open)
        .purpose(DialogPurpose::Info)
        .on_open_change(move |open, _, cx| close.update(cx, |this, _| this.shortcuts_open = open))
        .child(
            Layout::new()
                .header(
                    DialogHeader::new("Keyboard shortcuts")
                        .subtitle("They only move you around; none acts on an account."),
                )
                .content(LayoutContent::new("shortcuts-body").child(list)),
        )
}

/// An app this example doesn't draw: what it would hold.
pub(crate) fn not_built(
    app: &AppDef,
    _window: &mut Window,
    _cx: &mut gpui::Context<LamAsm>,
) -> AnyElement {
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(LayoutHeader::new().px(gpui::px(24.)).pt(gpui::px(16.)).child(crate::page_header(app.name, app.description, None)))
        .content(
            LayoutContent::new("not-built").padding(SpacingStep::S6).child(
                EmptyState::new(format!("{} isn't in this example", app.name))
                    .description("Its screens use the same parts as the apps that are: the shell, tables, forms, charts and the safety tiers."),
            ),
        )
        .into_any_element()
}
