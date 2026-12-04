//! A LAM ASM-like trading desk built only from Rustryx: the proof that every part of LAM
//! ASM's UI (its React frontend's 22 apps, `frontend/src/apps`) has a Rustryx counterpart,
//! natively and in the browser.
//!
//! - **The shell** (`shell`): the sidebar of the apps in LAM ASM's groups, the top bar
//!   (breadcrumb, account switcher, command palette button, notifications, connection), the
//!   command palette and the keyboard shortcuts (`Ctrl+K`, `/`, `?`, `g` then a letter,
//!   `Alt+Left` and `Alt+Right`), with routes that follow the address bar on the web.
//! - **MT5 Account Stats** (`stats`): the fleet's sortable table and P/L tiles, an
//!   account's balance and equity, daily P/L bars, a candlestick trade chart and the
//!   profit calendar.
//! - **Scheduler** (`scheduler`): an account's timetable with day chips and time fields,
//!   and the week it makes as a week grid.
//! - **System Console** (`console`): the log stream with its filters.
//! - **Settings** (`settings`): forms with switches, selects, number, date and time fields,
//!   the ColorPicker and the save bar.
//! - **Accounts** (`safety`): LAM ASM's safety tiers (DESIGN.md section 7): an Undo toast,
//!   a confirm, a typed (password) confirmation and a press-and-hold.
//! - **AI Review** (`review`): a Markdown review with its export through `save_file`.
//! - **Sign in** (`sign_in`): email and password as credential fields a browser fills on
//!   the web, with Cloudflare Turnstile there; the device flow in the desktop app.
//!
//! The data is fake (`data`), generated from fixed seeds.

pub mod data;
/// The tray and the alerts, natively (`rustryx docs desktop`).
#[cfg(not(target_family = "wasm"))]
pub mod desktop;
/// Start switches for testing on real devices: a real Turnstile key, a Web Push test.
pub mod device_test;
pub mod fonts;
pub mod icons;
pub mod live;

mod console;
mod review;
mod safety;
mod scheduler;
mod settings;
mod shell;
mod sign_in;
#[cfg(feature = "split")]
mod split;
#[cfg(feature = "split")]
pub use split::prefetch_when_ready;
mod stats;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, WeakEntity, Window, div, px,
};
use rustryx::components::layout::SpacingStep;
use rustryx::components::overlay::ToastViewport;
use rustryx::primitives::route::{self, Route, RouteStyle, Router};
use rustryx::theme::{ThemeMode, ThemeStyled as _, TokenValue};

pub use icons::assets;

/// A group of the sidebar, in LAM ASM's order (DESIGN.md section 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Home,
    Monitor,
    Operations,
    Testing,
    System,
    Bottom,
}

impl Group {
    /// The sidebar's groups, in order.
    pub const LISTED: [Group; 4] = [
        Group::Monitor,
        Group::Operations,
        Group::Testing,
        Group::System,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::Home => "Home",
            Group::Monitor => "Monitor",
            Group::Operations => "Operations",
            Group::Testing => "Testing",
            Group::System => "System",
            Group::Bottom => "Settings",
        }
    }
}

/// An app in the registry: its route id, name, one-line description, group, icon and the
/// letter `g` then that letter opens it with.
#[derive(Clone, Copy, Debug)]
pub struct AppDef {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub group: Group,
    pub icon: &'static str,
    pub key: Option<&'static str>,
    /// Whether this example draws the app; the rest show what they would hold.
    pub built: bool,
}

const fn app(
    id: &'static str,
    name: &'static str,
    description: &'static str,
    group: Group,
    icon: &'static str,
    key: Option<&'static str>,
    built: bool,
) -> AppDef {
    AppDef {
        id,
        name,
        description,
        group,
        icon,
        key,
        built,
    }
}

/// LAM ASM's apps (`frontend/src/apps/registry.tsx`).
pub const APPS: &[AppDef] = &[
    app(
        "",
        "Home",
        "The fleet at a glance: today's P/L and what needs you.",
        Group::Home,
        icons::HOME,
        Some("h"),
        true,
    ),
    app(
        "mt-stats",
        "MT5 Account Stats",
        "Live trading accounts, per-account analytics and export.",
        Group::Monitor,
        icons::STATS,
        Some("s"),
        true,
    ),
    app(
        "news",
        "Economic Calendar",
        "This week's high-impact economic events.",
        Group::Monitor,
        icons::NEWS,
        Some("n"),
        false,
    ),
    app(
        "accounts",
        "Accounts",
        "Every account's controls: Algo, trades and the danger zone.",
        Group::Operations,
        icons::ACCOUNTS,
        Some("a"),
        true,
    ),
    app(
        "ea-controller",
        "EA Controller",
        "Each terminal's charts and EAs and their switches.",
        Group::Operations,
        icons::EA_CONTROLLER,
        Some("e"),
        false,
    ),
    app(
        "scheduler",
        "Scheduler",
        "When each account's Algo Trading goes on and off.",
        Group::Operations,
        icons::SCHEDULER,
        Some("t"),
        true,
    ),
    app(
        "deployer",
        "EA Deployer",
        "Copy EAs and their files to the terminals.",
        Group::Operations,
        icons::DEPLOYER,
        Some("d"),
        false,
    ),
    app(
        "mmm",
        "Risk Management",
        "Equity guards and daily loss limits.",
        Group::Operations,
        icons::RISK,
        Some("m"),
        false,
    ),
    app(
        "trade-copy",
        "Trade Copying",
        "Copy trades from a master account to its slaves.",
        Group::Operations,
        icons::TRADE_COPY,
        Some("c"),
        false,
    ),
    app(
        "lab",
        "Strategy Lab",
        "Backtests and portfolio tests.",
        Group::Testing,
        icons::LAB,
        Some("b"),
        false,
    ),
    app(
        "id-gathering",
        "ID Gathering",
        "Collect the EA ids of a strategy's backtests.",
        Group::Testing,
        icons::ID_GATHERING,
        Some("i"),
        false,
    ),
    app(
        "ai-review",
        "AI Review",
        "A review of an account's trades, written by AI.",
        Group::Testing,
        icons::AI_REVIEW,
        Some("r"),
        true,
    ),
    app(
        "system",
        "System Functions",
        "Maintenance for this PC's terminals.",
        Group::System,
        icons::SYSTEM,
        None,
        false,
    ),
    app(
        "pcs",
        "PCs",
        "The PCs that report to this hub.",
        Group::System,
        icons::PCS,
        Some("p"),
        false,
    ),
    app(
        "remote",
        "Remote PCs",
        "Terminals on other PCs, through the tunnel.",
        Group::System,
        icons::REMOTE,
        None,
        false,
    ),
    app(
        "console",
        "System Console",
        "The hub's and the connectors' logs, live.",
        Group::System,
        icons::CONSOLE,
        None,
        true,
    ),
    app(
        "social",
        "Social Hub",
        "MQL5 signals and the community.",
        Group::System,
        icons::SOCIAL,
        None,
        false,
    ),
    app(
        "settings",
        "Settings",
        "This PC and this browser.",
        Group::Bottom,
        icons::SETTINGS,
        None,
        true,
    ),
];

/// The app a route is in.
pub fn app_of(route: &Route) -> &'static AppDef {
    let id = route.segment(0).unwrap_or("");
    APPS.iter().find(|a| a.id == id).unwrap_or(&APPS[0])
}

/// Named screens, for headless runs (`--scene stats`) and the snapshot tests: a name and
/// its route.
pub const SCENES: &[(&str, &str)] = &[
    ("home", "/"),
    ("stats", "/mt-stats"),
    ("account", "/mt-stats/FTMO-01"),
    ("trades", "/mt-stats/FTMO-01/trades"),
    ("history", "/mt-stats/FTMO-01/history"),
    ("calendar", "/mt-stats/FTMO-01/calendar"),
    ("live-account", "/mt-stats/IC-Live"),
    ("scheduler", "/scheduler"),
    ("console", "/console"),
    ("accounts", "/accounts"),
    ("review", "/ai-review"),
    ("settings", "/settings/general"),
    ("display", "/settings/display"),
    ("customize", "/settings/customize"),
    ("not-built", "/news"),
    ("sign-in", "/sign-in"),
];

/// The route a scene names: one of [`SCENES`], or a route itself (`/mt-stats/IC-Live`).
pub fn scene_route(scene: &str) -> Option<Route> {
    if scene.starts_with('/') || scene.starts_with('#') {
        return Some(Route::parse(scene));
    }
    SCENES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(scene))
        .map(|(_, route)| Route::parse(route))
}

/// The href of an app's page: `#/mt-stats` (the link handler routes it, natively too).
pub fn href(path: &str) -> SharedString {
    format!("#{}", Route::parse(path).href()).into()
}

/// Sets up the app: Rustryx, LAM ASM's typefaces ([`fonts`]), the neutral theme in them and
/// in dark mode (LAM ASM is dark), the router (hash routes, so any static host serves the
/// web build) and the link handler that sends app hrefs through it. Call once, before
/// opening the window; in a browser, register the page's fonts ([`fonts::add`]) before
/// the window too.
pub fn init(cx: &mut App) {
    fonts::declare();
    rustryx::init(cx);
    fonts::register(cx);
    rustryx::theme::set_theme(
        fonts::in_lam_asm_faces(rustryx::themes::neutral::theme()),
        cx,
    );
    rustryx::theme::set_mode(ThemeMode::Dark, cx);
    route::init_router(RouteStyle::Hash, Route::default(), cx);
    rustryx::primitives::set_link_handler(route::link_handler(), cx);
}

/// A handle the components' callbacks reach the app's state through.
#[derive(Clone)]
pub(crate) struct Handle(WeakEntity<LamAsm>);

impl Handle {
    /// Changes the app's state and redraws it.
    pub fn update(&self, cx: &mut App, f: impl FnOnce(&mut LamAsm, &mut Context<LamAsm>)) {
        self.0
            .update(cx, |this, cx| {
                f(this, cx);
                cx.notify();
            })
            .ok();
    }

    /// Reads the app's state.
    pub fn read<R>(&self, cx: &App, f: impl FnOnce(&LamAsm) -> R) -> Option<R> {
        self.0.upgrade().map(|entity| f(entity.read(cx)))
    }
}

/// The app: its route-driven screens inside the shell, and the state they share.
pub struct LamAsm {
    pub(crate) accounts: std::rc::Rc<[data::Account]>,
    /// The fleet as live data, when [`live::start`] made it so: the accounts above follow it.
    fleet: Option<rustryx::primitives::live::Live<Vec<std::rc::Rc<data::Account>>>>,
    /// The current account (DESIGN.md 5.5: one, shared across apps).
    pub(crate) current: usize,
    pub(crate) palette_open: bool,
    pub(crate) shortcuts_open: bool,
    /// When `g` was pressed, for `g` then a letter.
    pub(crate) go_pressed: Option<web_time::Instant>,
    pub(crate) scheduler: scheduler::State,
    pub(crate) console: console::State,
    pub(crate) settings: settings::State,
    pub(crate) safety: safety::State,
    pub(crate) review: review::State,
    pub(crate) sign_in: sign_in::State,
    /// The pages in modules of their own that were asked for (the `split` feature).
    #[cfg(feature = "split")]
    pub(crate) split: split::State,
    /// The shell's sidebar and top bar, kept between frames (`shell::shell`).
    pub(crate) nav: Entity<shell::Nav>,
    pub(crate) top: Entity<shell::Top>,
    _route: Subscription,
}

impl LamAsm {
    /// The app, following the router.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let accounts = data::accounts();
        // Read as LAM ASM reads its backend: polled through the shared cache, and this view
        // is redrawn when an answer differs from the last.
        let fleet = live::fleet(cx)
            .zip(live::feed(cx))
            .map(|(fleet, feed)| rustryx::primitives::live::subscribe(&fleet, feed.poll(), cx));
        let mut app = LamAsm {
            current: 0,
            palette_open: false,
            shortcuts_open: false,
            go_pressed: None,
            scheduler: scheduler::State::new(),
            console: console::State::new(),
            settings: settings::State::new(),
            safety: safety::State::default(),
            review: review::State::default(),
            sign_in: sign_in::State::default(),
            #[cfg(feature = "split")]
            split: split::State::default(),
            accounts,
            fleet,
            nav: cx.new(|_| shell::Nav::new()),
            top: cx.new(|_| shell::Top::new()),
            _route: cx.observe_global::<Router>(|this: &mut Self, cx| {
                this.follow_route(cx);
                cx.notify();
            }),
        };
        app.follow_route(cx);
        app
    }

    /// A route that names an account makes it the current one (DESIGN.md 5.5, URL first).
    fn follow_route(&mut self, cx: &mut Context<Self>) {
        let route = route::route(cx);
        if route.segment(0) == Some("mt-stats")
            && let Some(name) = route.segment(1)
            && let Some(index) = self.accounts.iter().position(|a| a.name == name)
        {
            self.current = index;
        }
    }

    pub(crate) fn account(&self) -> &data::Account {
        &self.accounts[self.current.min(self.accounts.len() - 1)]
    }

    pub(crate) fn handle(cx: &Context<Self>) -> Handle {
        Handle(cx.entity().downgrade())
    }

    /// Opens the app and draws it in a new entity: what a window's root view is.
    pub fn view(cx: &mut App) -> Entity<Self> {
        cx.new(LamAsm::new)
    }
}

impl Render for LamAsm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(rows) = self.fleet.as_ref().and_then(|fleet| fleet.data(cx)) {
            self.accounts = rows.iter().map(|row| (**row).clone()).collect();
        }
        let route = route::route(cx);
        let handle = LamAsm::handle(cx);
        // Signed out: the sign-in pages, without the app's frame or its shortcuts.
        let signed_out = route.segment(0) == Some("sign-in");
        // In a browser the page's shell is the sign-in form for a visitor who is not
        // signed in, and the app's frame for one who is (`web/shell.html` reads this).
        #[cfg(target_family = "wasm")]
        {
            thread_local! {
                static REMEMBERED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
            }
            let holds = rustryx::primitives::web_start::shell_holds();
            if !holds && REMEMBERED.replace(Some(signed_out)) != Some(signed_out) {
                rustryx::primitives::storage::write(
                    cx,
                    "lam-asm:signed-in",
                    if signed_out { "" } else { "1" },
                );
            }
        }
        let content = match app_of(&route).id {
            // Every page but the home screen in a part of its own (`split`): nothing here
            // may call those pages directly, or they stay in the main module.
            #[cfg(feature = "split")]
            _ if signed_out => split::draw("sign-in", self, &route, window, cx),
            #[cfg(not(feature = "split"))]
            _ if signed_out => sign_in::page(self, window, cx),
            "" => stats::home(self, window, cx),
            #[cfg(feature = "split")]
            id @ ("mt-stats" | "accounts" | "scheduler" | "console" | "ai-review" | "settings") => {
                split::draw(id, self, &route, window, cx)
            }
            #[cfg(not(feature = "split"))]
            "mt-stats" => stats::page(self, &route, window, cx),
            #[cfg(not(feature = "split"))]
            "accounts" => safety::page(self, window, cx),
            #[cfg(not(feature = "split"))]
            "scheduler" => scheduler::page(self, window, cx),
            #[cfg(not(feature = "split"))]
            "console" => console::page(self, window, cx),
            #[cfg(not(feature = "split"))]
            "ai-review" => review::page(self, window, cx),
            #[cfg(not(feature = "split"))]
            "settings" => settings::page(self, &route, window, cx),
            _ => shell::not_built(app_of(&route), window, cx),
        };
        // A form's save bar floats at the bottom of the window while it has unsaved edits
        // (DESIGN.md section 6), above whatever the page has scrolled to.
        let save_bar = match app_of(&route).id {
            "scheduler" => scheduler::save_bar(self, cx),
            "settings" => settings::page_save_bar(self, cx),
            _ => None,
        };
        let shell = if signed_out {
            content
        } else {
            shell::shell(self, &route, content, window, cx)
        };
        // The saved accent colors the whole app: the counterpart of LAM ASM's --accent.
        let accent = self.settings.saved.accent;
        let on_accent = if accent.prefers_dark_text() {
            gpui::black()
        } else {
            gpui::white()
        };
        // The page's text can be selected and copied, as on the React dashboard: drag over
        // it, double click a number, Ctrl+C or a right click's Copy. Inside the tokens, so
        // what is selected has the saved accent behind it.
        let shell = rustryx::components::selectable::SelectableText::new("lam-text")
            .size_full()
            .child(shell);
        let themed = rustryx::theme::with_tokens(
            [
                ("--color-accent", TokenValue::Color(accent.to_hsla())),
                ("--color-on-accent", TokenValue::Color(on_accent)),
            ],
            shell,
            window,
            cx,
        );
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        // The palette, the shortcuts dialog and the safety confirmations: in a part of their
        // own in a split build (`split::overlays`), whose notice an Escape closes while the
        // part is not in.
        #[cfg(feature = "split")]
        let split::Overlays {
            elements: overlays,
            escape,
        } = split::overlays(self, window, cx);
        #[cfg(not(feature = "split"))]
        let (overlays, escape): (Vec<AnyElement>, Option<rustryx::primitives::Hotkey>) = (
            vec![
                shell::palette(self, &handle).into_any_element(),
                shell::shortcuts_dialog(self, &handle).into_any_element(),
                safety::dialogs(self, &handle, window, cx),
            ],
            None,
        );
        let mut shortcuts = if signed_out {
            Vec::new()
        } else {
            shell::shortcuts(&handle, self)
        };
        shortcuts.extend(escape);
        // The page's own text: the body style in the primary color and the theme's font,
        // what a browser's `body` gives LAM ASM's React app.
        rustryx::primitives::hotkeys(
            shortcuts,
            div()
                .size_full()
                .bg(t.color.background_body)
                .text_color(t.color.text_primary)
                .font_stack(&t.font.family.body)
                .text_style(&t.text.body)
                .relative()
                .child(themed)
                .children(save_bar.map(|bar| {
                    div()
                        .absolute()
                        .bottom(px(24.))
                        .right(px(24.))
                        .w(px(440.))
                        .p(t.spacing.s3)
                        .rounded(t.radius.container)
                        .bg(t.color.background_popover)
                        .border_1()
                        .border_color(t.color.border_emphasized)
                        .shadow_token(&t.shadow.high)
                        .child(bar)
                }))
                .children(overlays)
                .child(ToastViewport::new()),
        )
    }
}

/// A page's title row: the title, its one-line status and the page's actions at the end.
pub(crate) fn page_header(
    title: impl Into<SharedString>,
    status: impl Into<SharedString>,
    actions: Option<AnyElement>,
) -> AnyElement {
    use rustryx::components::layout::{Stack, StackAlign};
    use rustryx::components::text::{Heading, HeadingLevel, Text, TextType};
    Stack::horizontal()
        .gap(SpacingStep::S4)
        .v_align(StackAlign::Center)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .flex_1()
                .child(Heading::new(HeadingLevel::H1, title))
                .child(Text::new(status).text_type(TextType::Supporting)),
        )
        .children(actions)
        .into_any_element()
}

/// The content column's width for forms and reading (DESIGN.md 5.3).
pub(crate) const FORM_WIDTH: f32 = 960.;

pub(crate) fn content_width(form: bool) -> gpui::Length {
    if form {
        px(FORM_WIDTH).into()
    } else {
        gpui::relative(1.).into()
    }
}
