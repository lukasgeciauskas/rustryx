//! Pages as lazy chunks in a browser build (the `split` feature, which `cargo xtask web --app
//! lam-asm --release --split` turns on): Scheduler, Settings and AI Review are each a module of
//! their own, fetched the first time the page opens, so the first screen's download leaves
//! them out.
//!
//! Each page is drawn through a [`LazyLoader`] (Dioxus's wasm-split): the splitter (`xtask
//! web --split`) moves the loader's function, and everything only it reaches, out of the main
//! module. GPUI renders synchronously, so a page whose module has not arrived draws the app's
//! loading state and starts the download in a task; the app draws again when it is in, and
//! from then on the page is a plain call. Natively the loaders are plain functions, already
//! loaded: the page is drawn at once, as without the feature.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, px};
use rustryx::components::containers::EmptyState;
use rustryx::components::layout::{Layout, LayoutContent, LayoutHeader, LayoutHeight, SpacingStep};
use rustryx::components::status::{Spinner, SpinnerSize};
use rustryx::primitives::route::Route;
use wasm_split::LazyLoader;

use crate::{AppDef, LamAsm, app_of, page_header};

/// The pages in modules of their own.
#[derive(Clone, Copy)]
enum Page {
    Scheduler,
    Settings,
    Review,
}

impl Page {
    /// The page an app id draws, when it is split.
    fn of(id: &str) -> Option<Page> {
        match id {
            "scheduler" => Some(Page::Scheduler),
            "settings" => Some(Page::Settings),
            "ai-review" => Some(Page::Review),
            _ => None,
        }
    }

    fn loader(self) -> &'static LazyLoader<*mut PageCall, ()> {
        match self {
            Page::Scheduler => &SCHEDULER,
            Page::Settings => &SETTINGS,
            Page::Review => &REVIEW,
        }
    }
}

// The split points. The name in `extern "…"` names the page's module for the splitter.
static SCHEDULER: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "scheduler" fn scheduler_page(call: *mut PageCall));
static SETTINGS: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "settings" fn settings_page(call: *mut PageCall));
static REVIEW: LazyLoader<*mut PageCall, ()> =
    wasm_split::lazy_loader!(extern "review" fn review_page(call: *mut PageCall));

/// What a split page is drawn with, and where it leaves the element. A loader's function has
/// one argument and is a static's type, which can name no lifetimes, so the page gets one
/// pointer to this; and the pointer is all that crosses, since natively the loader calls a
/// Rust function through a C function pointer, where only a pointer is passed the same way.
struct PageCall {
    app: *mut LamAsm,
    route: *const Route,
    window: *mut Window,
    cx: *mut Context<'static, LamAsm>,
    element: Option<AnyElement>,
}

impl PageCall {
    /// The references [`draw`] made the call from.
    ///
    /// # Safety
    ///
    /// `call` is the one [`draw`] passed, during that call.
    #[allow(clippy::type_complexity)]
    unsafe fn parts<'a>(
        call: *mut PageCall,
    ) -> (
        &'a mut Option<AnyElement>,
        &'a mut LamAsm,
        &'a Route,
        &'a mut Window,
        &'a mut Context<'a, LamAsm>,
    ) {
        // SAFETY: the caller's promise: every pointer is a live, unaliased reference of
        // `draw`'s for the length of the call.
        unsafe {
            let call = &mut *call;
            (
                &mut call.element,
                &mut *call.app,
                &*call.route,
                &mut *call.window,
                &mut *call.cx.cast::<Context<'a, LamAsm>>(),
            )
        }
    }
}

fn scheduler_page(call: *mut PageCall) {
    // SAFETY: only `draw` calls the loaders, with a call of its own.
    let (element, app, _, window, cx) = unsafe { PageCall::parts(call) };
    *element = Some(crate::scheduler::page(app, window, cx));
}

fn settings_page(call: *mut PageCall) {
    // SAFETY: as above.
    let (element, app, route, window, cx) = unsafe { PageCall::parts(call) };
    *element = Some(crate::settings::page(app, route, window, cx));
}

fn review_page(call: *mut PageCall) {
    // SAFETY: as above.
    let (element, app, _, window, cx) = unsafe { PageCall::parts(call) };
    *element = Some(crate::review::page(app, window, cx));
}

/// Which split pages were asked for and which could not load.
#[derive(Default)]
pub(crate) struct State {
    requested: [bool; 3],
    failed: [bool; 3],
}

/// Draws the split page of `route`: the page itself once its module is in, else the app's
/// loading state, starting the download the first time.
pub(crate) fn draw(
    app: &mut LamAsm,
    route: &Route,
    window: &mut Window,
    cx: &mut Context<LamAsm>,
) -> AnyElement {
    let def = app_of(route);
    let Some(page) = Page::of(def.id) else {
        return crate::shell::not_built(def, window, cx);
    };
    let loader = page.loader();
    let mut call = PageCall {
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
    let index = page as usize;
    if !app.split.requested[index] {
        app.split.requested[index] = true;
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
    loading(def, app.split.failed[index])
}

/// The page's title over a spinner while its module downloads, or over what went wrong.
fn loading(def: &AppDef, failed: bool) -> AnyElement {
    let body = if failed {
        EmptyState::new(format!("{} could not load", def.name))
            .description(
                "Its part of the app did not arrive. Check the connection and reload the page.",
            )
            .into_any_element()
    } else {
        Spinner::new("page-loading")
            .size(SpinnerSize::Lg)
            .label(format!("Loading {}…", def.name))
            .into_any_element()
    };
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
