//! Pages as lazy chunks in a browser build (the `split` feature, which `cargo xtask web --app
//! lam-asm --release` turns on: `web/app.json`'s `"split": true`). Every page but the home
//! screen is in a module of its own, or shares one with other small pages ([`Part`]),
//! fetched the first time the app opens it, and before that in the background once the
//! first screen is drawn and the page is idle ([`prefetch_when_ready`]). So the first
//! download is the shell and the home screen.
//!
//! Each part is drawn through a [`LazyLoader`] (Dioxus's wasm-split): the splitter (`xtask
//! web`, `web_split`) moves the loader's function, and everything only it reaches, out of the
//! main module. GPUI renders synchronously, so a page whose part has not arrived draws the
//! app's loading state and starts the download in a task; the app draws again when it is
//! in, and from then on the page is a plain call. A part the background fetch brought in
//! draws at once. Natively the loaders are plain functions, already loaded: every page is
//! drawn at once, as without the feature.
//!
//! A part that does not arrive (offline, the server out of reach) is fetched again by the
//! parts' loader (`xtask/src/web_split.rs`) until it does, at once when the browser is back
//! online, so the page opens then with no reload; the loader answers the app only when the
//! part is in, since that answer is final. Meanwhile the page says it is waiting for the
//! connection (once the download has failed for a moment, not on a slow one) and offers a
//! reload. Only a part that cannot run (the files of a newer version) fails for good.
//!
//! What the app builds when it starts must not reach a page's code, or that code stays in
//! the main module: the scheduler's week view is made when its page first draws.
//!
//! The shell's overlays that are closed nearly always (the command palette, the keyboard
//! shortcuts dialog and the safety confirmations, with their `HoldButton`) are a part of
//! their own too ([`overlays`]): a key or a button that opens one starts its download,
//! and it opens when the part is in, at once when the background fetch brought it after
//! the pages.

use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, Window, div, px};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::EmptyState;
use rustryx::components::layout::{
    Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::status::{Spinner, SpinnerSize};
use rustryx::components::text::{Text, TextType};
use rustryx::primitives::Hotkey;
use rustryx::primitives::route::Route;
use rustryx::theme::ThemeStyled as _;
use wasm_split::LazyLoader;

use crate::{LamAsm, app_of, page_header};

/// The pages in parts of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Stats,
    Accounts,
    Console,
    Scheduler,
    Settings,
    Review,
    SignIn,
}

impl Page {
    /// The split page an app id (or `sign-in`) draws.
    fn of(id: &str) -> Option<Page> {
        Some(match id {
            "mt-stats" => Page::Stats,
            "accounts" => Page::Accounts,
            "console" => Page::Console,
            "scheduler" => Page::Scheduler,
            "settings" => Page::Settings,
            "ai-review" => Page::Review,
            "sign-in" => Page::SignIn,
            _ => return None,
        })
    }

    /// The part the page is in.
    fn part(self) -> Part {
        match self {
            Page::Stats => Part::Stats,
            Page::Accounts | Page::Console | Page::SignIn => Part::Small,
            Page::Scheduler => Part::Scheduler,
            Page::Settings => Part::Settings,
            Page::Review => Part::Review,
        }
    }
}

/// A module of the split build: one split point, one or more pages.
///
/// Measured (2026-12-03, brotli): a page alone was 13 KB (Accounts), 18 KB (Sign in) and
/// 39 KB (System Console), where a request costs a round trip (165 ms on Fast 4G, the time
/// of about 165 KB there): the three share `Small`. The large pages stay apart, though
/// Scheduler and Settings share 217 KB of code (and Stats and AI Review 102 KB), which each
/// of their modules holds (the splitter puts what split points share in each): together
/// they would cost a visitor to one page the other's 150 to 250 KB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Stats,
    Small,
    Scheduler,
    Settings,
    Review,
}

/// How many parts there are.
const PARTS: usize = 5;

/// What the background fetch brings: a page's part, or the shell's overlays.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fetch {
    Page(Part),
    Overlays,
}

#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
impl Fetch {
    /// Its split point's name.
    fn name(self) -> &'static str {
        match self {
            Fetch::Page(part) => part.name(),
            Fetch::Overlays => OVERLAYS_PART,
        }
    }

    /// Waits for its part: true when it is in.
    async fn load(self) -> bool {
        match self {
            Fetch::Page(part) => part.loader().load().await,
            Fetch::Overlays => OVERLAYS.load().await,
        }
    }
}

/// The order the background fetch takes: the pages a visitor opens most, first, then the
/// shell's overlays.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
const PREFETCH: [Fetch; PARTS + 1] = [
    Fetch::Page(Part::Stats),
    Fetch::Page(Part::Small),
    Fetch::Page(Part::Scheduler),
    Fetch::Page(Part::Settings),
    Fetch::Page(Part::Review),
    Fetch::Overlays,
];

impl Part {
    /// Its split point's name (`extern "…"` below), which names its module and its entry in
    /// the loader's `rustryxParts.waiting`.
    fn name(self) -> &'static str {
        match self {
            Part::Stats => "stats",
            Part::Small => "small",
            Part::Scheduler => "scheduler",
            Part::Settings => "settings",
            Part::Review => "review",
        }
    }

    fn loader(self) -> &'static LazyLoader<*mut PageCall, ()> {
        match self {
            Part::Stats => &STATS,
            Part::Small => &SMALL,
            Part::Scheduler => &SCHEDULER,
            Part::Settings => &SETTINGS,
            Part::Review => &REVIEW,
        }
    }
}

// The split points. The name in `extern "…"` names the part's module for the splitter.
static STATS: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "stats" fn stats_part(call: *mut PageCall));
static SMALL: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "small" fn small_part(call: *mut PageCall));
static SCHEDULER: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "scheduler" fn scheduler_part(call: *mut PageCall));
static SETTINGS: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "settings" fn settings_part(call: *mut PageCall));
static REVIEW: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "review" fn review_part(call: *mut PageCall));

/// What a split page is drawn with, and where it leaves the element. A loader's function has
/// one argument and is a static's type, which can name no lifetimes, so the page gets one
/// pointer to this; and the pointer is all that crosses, since natively the loader calls a
/// Rust function through a C function pointer, where only a pointer is passed the same way.
struct PageCall {
    page: Page,
    app: *mut LamAsm,
    route: *const Route,
    window: *mut Window,
    cx: *mut Context<'static, LamAsm>,
    element: Option<AnyElement>,
}

/// The references [`draw`] made a call from.
struct Parts<'a> {
    page: Page,
    element: &'a mut Option<AnyElement>,
    app: &'a mut LamAsm,
    route: &'a Route,
    window: &'a mut Window,
    cx: &'a mut Context<'a, LamAsm>,
}

impl PageCall {
    /// # Safety
    ///
    /// `call` is the one [`draw`] passed, during that call.
    unsafe fn parts<'a>(call: *mut PageCall) -> Parts<'a> {
        // SAFETY: the caller's promise: every pointer is a live, unaliased reference of
        // `draw`'s for the length of the call.
        unsafe {
            let call = &mut *call;
            Parts {
                page: call.page,
                element: &mut call.element,
                app: &mut *call.app,
                route: &*call.route,
                window: &mut *call.window,
                cx: &mut *call.cx.cast::<Context<'a, LamAsm>>(),
            }
        }
    }
}

// Each part's function draws only its own pages: what it calls is what its module holds.
// SAFETY (each): only `draw` calls the loaders, with a call of its own.

fn stats_part(call: *mut PageCall) {
    let p = unsafe { PageCall::parts(call) };
    *p.element = Some(crate::stats::page(p.app, p.route, p.window, p.cx));
}

fn small_part(call: *mut PageCall) {
    let p = unsafe { PageCall::parts(call) };
    *p.element = Some(match p.page {
        Page::Accounts => crate::safety::page(p.app, p.window, p.cx),
        Page::Console => crate::console::page(p.app, p.window, p.cx),
        _ => crate::sign_in::page(p.app, p.window, p.cx),
    });
}

fn scheduler_part(call: *mut PageCall) {
    let p = unsafe { PageCall::parts(call) };
    *p.element = Some(crate::scheduler::page(p.app, p.window, p.cx));
}

fn settings_part(call: *mut PageCall) {
    let p = unsafe { PageCall::parts(call) };
    *p.element = Some(crate::settings::page(p.app, p.route, p.window, p.cx));
}

fn review_part(call: *mut PageCall) {
    let p = unsafe { PageCall::parts(call) };
    *p.element = Some(crate::review::page(p.app, p.window, p.cx));
}

/// Which parts were asked for and which could not load.
#[derive(Default)]
pub(crate) struct State {
    requested: [bool; PARTS],
    failed: [bool; PARTS],
    /// Whether the app draws again when a part starts or stops waiting for the connection.
    watching: bool,
    /// Whether the shell's overlays' part was asked for, and whether it cannot be used.
    overlays_requested: bool,
    overlays_failed: bool,
}

/// Where a page whose part is not in stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    /// Downloading.
    Loading,
    /// Its download failed and is tried again when the network allows.
    Connection,
    /// It cannot be used (gone, or the files of a newer version): a reload brings the
    /// right one.
    Failed,
}

/// Draws the split page `id` (an app's id, or `sign-in`): the page itself once its part is
/// in, else the app's loading state, starting the download the first time.
pub(crate) fn draw(
    id: &str,
    app: &mut LamAsm,
    route: &Route,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> AnyElement {
    let Some(page) = Page::of(id) else {
        return crate::shell::not_built(app_of(route), window, cx);
    };
    let part = page.part();
    let loader = part.loader();
    let mut call = PageCall {
        page,
        app: &raw mut *app,
        route: &raw const *route,
        window: &raw mut *window,
        cx: (&raw mut *cx).cast(),
        element: None,
    };
    if loader.call(&raw mut call).is_ok()
        && let Some(element) = call.element
    {
        return element;
    }
    // A signed-out visitor types in the page's own sign-in form (its HTML shell), which
    // holds the page over the app: the app's sign-in page is unseen until the shell is
    // done, and the app then goes where the visitor was headed. Nothing to fetch for it.
    let unseen = page == Page::SignIn && rustryx::primitives::web_start::shell_holds();
    let index = part as usize;
    if !unseen && !app.split.requested[index] {
        app.split.requested[index] = true;
        // A part the background fetch left waiting is tried again now that it is wanted.
        web::retry();
        watch(app, cx);
        cx.spawn(async move |this, cx| {
            let loaded = loader.load().await;
            this.update(cx, |app, cx| {
                app.split.failed[index] = !loaded;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    let wait = if app.split.failed[index] {
        Wait::Failed
    } else if web::waiting(part.name()) {
        Wait::Connection
    } else {
        Wait::Loading
    };
    loading(page, route, wait)
}

/// Draws the app again whenever a part starts or stops waiting for the connection, from
/// the first page that needed a part on: nothing happens while nothing fails.
fn watch(app: &mut LamAsm, cx: &mut Context<LamAsm>) {
    if std::mem::replace(&mut app.split.watching, true) {
        return;
    }
    #[cfg(target_family = "wasm")]
    cx.spawn(async move |this, cx| {
        let mut seen = web::generation();
        loop {
            seen = web::parts_changed(seen).await;
            if this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
        }
    })
    .detach();
    #[cfg(not(target_family = "wasm"))]
    let _ = cx;
}

/// The page's title over a spinner while its part downloads, or over why it waits.
fn loading(page: Page, route: &Route, wait: Wait) -> AnyElement {
    let def = app_of(route);
    let name = if page == Page::SignIn {
        "Sign in"
    } else {
        def.name
    };
    let reload = || Button::new("page-reload", "Reload the page").on_click(|_, _, _| web::reload());
    let body = match wait {
        Wait::Loading => Spinner::new("page-loading")
            .size(SpinnerSize::Lg)
            .label(format!("Loading {name}…"))
            .into_any_element(),
        // Still: nothing turns while there is nothing to do but wait.
        Wait::Connection => EmptyState::new("Waiting for the connection")
            .description(format!(
                "{name} opens as soon as the network is back: its part of the app is fetched again then."
            ))
            .actions(reload())
            .into_any_element(),
        Wait::Failed => EmptyState::new(format!("{name} could not load"))
            .description(
                "Its part of the app could not be used here; a newer version may be out. Reload the page.",
            )
            .actions(reload())
            .into_any_element(),
    };
    if page == Page::SignIn {
        // The signed-out pages have no frame: the card's place, in the middle.
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
            .into_any_element();
    }
    Layout::new()
        .height(LayoutHeight::Auto)
        .header(
            LayoutHeader::new()
                .px(px(24.))
                .pt(px(16.))
                .child(page_header(def.name, def.description, None)),
        )
        .content(
            LayoutContent::new("page-loading")
                .padding(SpacingStep::S6)
                .child(body),
        )
        .into_any_element()
}

// ---------------------------------------------------------------------------------------
// The shell's overlays.

/// An overlay of the shell that is closed nearly always, drawn from a part of its own
/// (`extern "overlays"`): fetched when one first opens, or in the background after the
/// pages. Until it is in, an open overlay is a notice where it will appear; from then on
/// every overlay is drawn on every frame, open or closed, exactly as without the feature.
///
/// A safety confirmation's action runs only from its dialog's own buttons, which are in
/// the part: until the dialog is drawn nothing can confirm, and cancelling the notice
/// closes the confirmation as the dialog's Cancel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Overlay {
    /// The command palette (Ctrl+K, `/`, the top bar's search button).
    Palette,
    /// The keyboard shortcuts dialog (`?`).
    Shortcuts,
    /// A safety tier's confirmation (T2, T3 and the typed step-up).
    Confirm,
}

impl Overlay {
    const ALL: [Overlay; 3] = [Overlay::Palette, Overlay::Shortcuts, Overlay::Confirm];

    fn is_open(self, app: &LamAsm) -> bool {
        match self {
            Overlay::Palette => app.palette_open,
            Overlay::Shortcuts => app.shortcuts_open,
            Overlay::Confirm => app.safety.open.is_some(),
        }
    }

    /// Closes it, as its own close does: nothing is left waiting to open.
    fn close(self, app: &mut LamAsm) {
        match self {
            Overlay::Palette => app.palette_open = false,
            Overlay::Shortcuts => app.shortcuts_open = false,
            Overlay::Confirm => app.safety.open = None,
        }
    }

    /// Its name at the start of a sentence.
    fn title(self) -> &'static str {
        match self {
            Overlay::Palette => "Search",
            Overlay::Shortcuts => "The keyboard shortcuts",
            Overlay::Confirm => "The confirmation",
        }
    }

    /// What the notice says while its part downloads.
    fn opening(self) -> &'static str {
        match self {
            Overlay::Palette => "Opening search…",
            Overlay::Shortcuts => "Opening the keyboard shortcuts…",
            Overlay::Confirm => "Opening the confirmation…",
        }
    }
}

/// The overlays' split point; the name names its module and its entry in the loader's
/// `rustryxParts.waiting`.
const OVERLAYS_PART: &str = "overlays";

static OVERLAYS: LazyLoader<*mut OverlayCall, ()> =
    wasm_split::lazy_loader!(extern "overlays" fn overlays_part(call: *mut OverlayCall));

/// What an overlay is drawn with, as [`PageCall`] is for a page.
struct OverlayCall {
    overlay: Overlay,
    app: *mut LamAsm,
    window: *mut Window,
    cx: *mut Context<'static, LamAsm>,
    element: Option<AnyElement>,
}

/// The references [`overlays`] made a call from.
struct OverlayParts<'a> {
    overlay: Overlay,
    element: &'a mut Option<AnyElement>,
    app: &'a mut LamAsm,
    window: &'a mut Window,
    cx: &'a mut Context<'a, LamAsm>,
}

impl OverlayCall {
    /// # Safety
    ///
    /// `call` is the one [`overlays`] passed, during that call.
    unsafe fn parts<'a>(call: *mut OverlayCall) -> OverlayParts<'a> {
        // SAFETY: the caller's promise: every pointer is a live, unaliased reference of
        // `overlays`'s for the length of the call.
        unsafe {
            let call = &mut *call;
            OverlayParts {
                overlay: call.overlay,
                element: &mut call.element,
                app: &mut *call.app,
                window: &mut *call.window,
                cx: &mut *call.cx.cast::<Context<'a, LamAsm>>(),
            }
        }
    }
}

// SAFETY: only `overlays` calls the loader, with a call of its own.
fn overlays_part(call: *mut OverlayCall) {
    let p = unsafe { OverlayCall::parts(call) };
    let handle = LamAsm::handle(p.cx);
    *p.element = Some(match p.overlay {
        Overlay::Palette => crate::shell::palette(p.app, &handle).into_any_element(),
        Overlay::Shortcuts => crate::shell::shortcuts_dialog(p.app, &handle).into_any_element(),
        Overlay::Confirm => crate::safety::dialogs(p.app, &handle, p.window, p.cx),
    });
}

/// The shell's overlays for this frame, and Escape for a notice that stands in for one.
pub(crate) struct Overlays {
    pub elements: Vec<AnyElement>,
    pub escape: Option<Hotkey>,
}

/// Draws the shell's overlays: each from the overlays' part once it is in. Before that,
/// nothing while they are closed, and for an open one a notice in its place (Escape or
/// Cancel closes it), the part's download started the first time.
pub(crate) fn overlays(
    app: &mut LamAsm,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> Overlays {
    let mut elements = Vec::with_capacity(Overlay::ALL.len());
    let mut pending = None;
    for overlay in Overlay::ALL {
        let mut call = OverlayCall {
            overlay,
            app: &raw mut *app,
            window: &raw mut *window,
            cx: (&raw mut *cx).cast(),
            element: None,
        };
        if OVERLAYS.call(&raw mut call).is_ok()
            && let Some(element) = call.element
        {
            elements.push(element);
        } else if pending.is_none() && overlay.is_open(app) {
            pending = Some(overlay);
        }
    }
    let Some(overlay) = pending else {
        return Overlays {
            elements,
            escape: None,
        };
    };
    if !std::mem::replace(&mut app.split.overlays_requested, true) {
        // A part the background fetch left waiting is tried again now that it is wanted.
        web::retry();
        watch(app, cx);
        cx.spawn(async move |this, cx| {
            let loaded = OVERLAYS.load().await;
            this.update(cx, |app, cx| {
                app.split.overlays_failed = !loaded;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
    let wait = if app.split.overlays_failed {
        Wait::Failed
    } else if web::waiting(OVERLAYS_PART) {
        Wait::Connection
    } else {
        Wait::Loading
    };
    elements.push(overlay_notice(overlay, wait, window, cx));
    let handle = LamAsm::handle(cx);
    let escape = Hotkey::new("escape", move |_, _, cx| {
        handle.update(cx, |app, _| overlay.close(app))
    })
    .allow_in_inputs(true);
    Overlays {
        elements,
        escape: Some(escape),
    }
}

/// A card at the top of the window where an overlay will open, while its part is not in:
/// a spinner while it downloads, why it waits otherwise, and Cancel.
fn overlay_notice(
    overlay: Overlay,
    wait: Wait,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let handle = LamAsm::handle(cx);
    let cancel = Button::new("overlay-cancel", "Cancel")
        .variant(ButtonVariant::Secondary)
        .on_click(move |_, _, cx| handle.update(cx, |app, _| overlay.close(app)));
    let reload =
        || Button::new("overlay-reload", "Reload the page").on_click(|_, _, _| web::reload());
    let title = overlay.title();
    let mut row = Stack::horizontal()
        .gap(SpacingStep::S3)
        .v_align(StackAlign::Center);
    row = match wait {
        Wait::Loading => row.child(Spinner::new("overlay-loading").label(overlay.opening())),
        // Still: nothing turns while there is nothing to do but wait.
        Wait::Connection => row
            .child(
                Text::new(format!("{title} will open as soon as the network is back."))
                    .text_type(TextType::Body),
            )
            .child(reload()),
        Wait::Failed => row
            .child(
                Text::new(format!(
                    "{title} could not load here; a newer version may be out."
                ))
                .text_type(TextType::Body),
            )
            .child(reload()),
    };
    div()
        .absolute()
        .top(px(16.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .p(t.spacing.s3)
                .rounded(t.radius.container)
                .bg(t.color.background_popover)
                .border_1()
                .border_color(t.color.border_emphasized)
                .shadow_token(&t.shadow.high)
                .child(row.child(cancel)),
        )
        .into_any_element()
}

/// Fetches the parts in the background, so a page or an overlay opened later draws at
/// once. Call it when the window's first frame is drawn and again when the fonts fetched
/// after it are in: on the second call it waits for a moment the browser is idle, then
/// brings the parts in one at a time (the pages, then the shell's overlays), each at a low fetch priority after another idle moment, without drawing
/// anything. Offline it waits for the network first. A part whose download fails is left
/// to the loader, which fetches it again, and the fetch goes on to the next; once through,
/// it waits for those, so each is in when its page opens. A failure poisons nothing: a
/// page opened later asks the loader again. Nothing when the visitor asked the browser to
/// save data (Save-Data), and natively, where every page is in the program.
pub fn prefetch_when_ready(cx: &mut App) {
    #[cfg(target_family = "wasm")]
    {
        use std::task::Poll;

        thread_local! {
            static CALLS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
        }
        let calls = CALLS.get() + 1;
        CALLS.set(calls);
        if calls != 2 || web::saves_data() {
            return;
        }
        cx.spawn(async move |_| {
            let mut waiting = Vec::new();
            for fetch in PREFETCH {
                web::idle().await;
                while web::offline() {
                    web::next_event("online").await;
                    web::idle().await;
                }
                // The first poll starts the download (the loader's JavaScript import): at a
                // low priority while the flag is up.
                web::low_priority(true);
                let mut load = std::pin::pin!(fetch.load());
                let first =
                    std::future::poll_fn(|task| Poll::Ready(load.as_mut().poll(task))).await;
                web::low_priority(false);
                if first.is_ready() {
                    continue;
                }
                // In (or failed for good), or its download failing: either way on to the
                // next part, while the loader keeps fetching a failed one.
                let mut failing = std::pin::pin!(web::until_waiting(fetch.name()));
                let arrived = std::future::poll_fn(|task| {
                    if load.as_mut().poll(task).is_ready() {
                        Poll::Ready(true)
                    } else if failing.as_mut().poll(task).is_ready() {
                        Poll::Ready(false)
                    } else {
                        Poll::Pending
                    }
                })
                .await;
                if !arrived {
                    waiting.push(fetch);
                }
                // `load` goes here: a part being fetched again is held by no one, so the
                // page that wants it is not kept behind this task.
            }
            // Those that failed, one at a time: each is in for its page when it arrives.
            for fetch in waiting {
                fetch.load().await;
            }
        })
        .detach();
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = cx;
}

/// Natively every part is in the program: nothing waits, and nothing reloads.
#[cfg(not(target_family = "wasm"))]
mod web {
    pub fn waiting(_name: &str) -> bool {
        false
    }

    pub fn retry() {}

    pub fn reload() {}
}

/// What the background fetch and the waiting pages ask the browser, and the parts' loader.
#[cfg(target_family = "wasm")]
mod web {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::task::{Poll, Waker};

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast as _, JsValue};

    fn global() -> JsValue {
        js_sys::global().into()
    }

    fn get(target: &JsValue, key: &str) -> Option<JsValue> {
        js_sys::Reflect::get(target, &key.into())
            .ok()
            .filter(|value| !value.is_undefined() && !value.is_null())
    }

    /// The browser's Save-Data (`navigator.connection.saveData`).
    pub fn saves_data() -> bool {
        get(&global(), "navigator")
            .and_then(|navigator| get(&navigator, "connection"))
            .and_then(|connection| get(&connection, "saveData"))
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    }

    /// The loader's `rustryxParts` (`xtask/src/web_split.rs`).
    fn parts() -> Option<JsValue> {
        get(&global(), "rustryxParts")
    }

    /// Whether the loader is fetching the part `name` again after its download failed for
    /// a moment.
    pub fn waiting(name: &str) -> bool {
        parts()
            .and_then(|parts| get(&parts, "waiting"))
            .and_then(|list| list.dyn_into::<js_sys::Array>().ok())
            .is_some_and(|list| {
                list.iter()
                    .any(|entry| entry.as_string().as_deref() == Some(name))
            })
    }

    /// Has the loader try every part it is fetching again now.
    pub fn retry() {
        if let Some(parts) = parts()
            && let Some(retry) =
                get(&parts, "retry").and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let _ = retry.call0(&parts);
        }
    }

    /// Reloads the page.
    pub fn reload() {
        if let Some(location) = get(&global(), "location")
            && let Some(reload) =
                get(&location, "reload").and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let _ = reload.call0(&location);
        }
    }

    thread_local! {
        /// How many times the loader's parts changed (`rustryx:parts`), the tasks waiting for
        /// the next change, and whether the listener is on.
        static CHANGES: RefCell<(u64, Vec<Waker>, bool)> = const { RefCell::new((0, Vec::new(), false)) };
    }

    /// Listens for the loader's `rustryx:parts` from now on (once).
    fn listen() {
        let start = CHANGES.with_borrow_mut(|changes| !std::mem::replace(&mut changes.2, true));
        if !start {
            return;
        }
        let listener = Closure::<dyn FnMut()>::new(|| {
            let wakers = CHANGES.with_borrow_mut(|changes| {
                changes.0 += 1;
                std::mem::take(&mut changes.1)
            });
            for waker in wakers {
                waker.wake();
            }
        });
        let global = global();
        if let Some(add) =
            get(&global, "addEventListener").and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let _ = add.call2(
                &global,
                &JsValue::from_str("rustryx:parts"),
                listener.as_ref(),
            );
        }
        // Kept for the page's life.
        listener.forget();
    }

    /// How many times the loader's parts have changed so far.
    pub fn generation() -> u64 {
        listen();
        CHANGES.with_borrow(|changes| changes.0)
    }

    /// Waits for the loader's parts to change after `seen` changes; resolves the count now.
    pub async fn parts_changed(seen: u64) -> u64 {
        listen();
        std::future::poll_fn(|task| {
            CHANGES.with_borrow_mut(|changes| {
                if changes.0 > seen {
                    return Poll::Ready(changes.0);
                }
                if !changes.1.iter().any(|waker| waker.will_wake(task.waker())) {
                    changes.1.push(task.waker().clone());
                }
                Poll::Pending
            })
        })
        .await
    }

    /// Waits until the loader says the part `name` is waiting for the connection.
    pub async fn until_waiting(name: &str) {
        loop {
            let seen = generation();
            if waiting(name) {
                return;
            }
            parts_changed(seen).await;
        }
    }

    /// Waits for the window's next `name` event (`online`).
    pub async fn next_event(name: &str) {
        let state = Rc::new(RefCell::new((false, None::<Waker>)));
        let fired = state.clone();
        let callback = Closure::once_into_js(move || {
            let mut fired = fired.borrow_mut();
            fired.0 = true;
            if let Some(waker) = fired.1.take() {
                waker.wake();
            }
        });
        let global = global();
        let Some(add) =
            get(&global, "addEventListener").and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        else {
            return;
        };
        let options = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&options, &"once".into(), &JsValue::TRUE);
        if add
            .call3(&global, &JsValue::from_str(name), &callback, &options)
            .is_err()
        {
            return;
        }
        std::future::poll_fn(|task| {
            let mut state = state.borrow_mut();
            if state.0 {
                Poll::Ready(())
            } else {
                state.1 = Some(task.waker().clone());
                Poll::Pending
            }
        })
        .await
    }

    /// `navigator.onLine` is false.
    pub fn offline() -> bool {
        get(&global(), "navigator")
            .and_then(|navigator| get(&navigator, "onLine"))
            .and_then(|value| value.as_bool())
            == Some(false)
    }

    /// The flag the parts' loader reads for its fetch's priority
    /// (`globalThis.rustryxPartPriority`, `xtask/src/web_split.rs`).
    pub fn low_priority(on: bool) {
        let global = global();
        let key = JsValue::from_str("rustryxPartPriority");
        if on {
            let _ = js_sys::Reflect::set(&global, &key, &JsValue::from_str("low"));
        } else if let Some(object) = global.dyn_ref::<js_sys::Object>() {
            let _ = js_sys::Reflect::delete_property(object, &key);
        }
    }

    /// Waits for a moment the browser has nothing else to do (`requestIdleCallback`, at most
    /// two seconds), or 200 ms where a browser has no such callback.
    pub async fn idle() {
        let state = Rc::new(RefCell::new((false, None::<Waker>)));
        let fired = state.clone();
        let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
            let mut fired = fired.borrow_mut();
            fired.0 = true;
            if let Some(waker) = fired.1.take() {
                waker.wake();
            }
        });
        let global = global();
        let function =
            |name: &str| get(&global, name).and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        let scheduled = if let Some(request) = function("requestIdleCallback") {
            let options = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&options, &"timeout".into(), &JsValue::from(2000));
            request.call2(&global, &callback, &options).is_ok()
        } else if let Some(timeout) = function("setTimeout") {
            timeout
                .call2(&global, &callback, &JsValue::from(200))
                .is_ok()
        } else {
            false
        };
        if !scheduled {
            return;
        }
        std::future::poll_fn(|task| {
            let mut state = state.borrow_mut();
            if state.0 {
                Poll::Ready(())
            } else {
                state.1 = Some(task.waker().clone());
                Poll::Pending
            }
        })
        .await
    }
}
