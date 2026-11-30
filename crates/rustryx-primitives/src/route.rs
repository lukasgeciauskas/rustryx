//! App routes that follow the address bar, the generalization of the gallery's `?page=`.
//!
//! A [`Route`] is where the app is: path segments and query parameters, decoded. The
//! [`Router`] holds the current one as a GPUI global, so a view re-renders on a move by
//! observing it (`cx.observe_global::<Router>(|_, cx| cx.notify())`) and reads it with
//! [`route`]. [`navigate`] moves (a new history entry), [`replace`] rewrites the current
//! entry (a filter or a tab that shouldn't fill Back), and [`back`] / [`forward`] walk the
//! entries.
//!
//! - **In a browser** the address bar follows: a move is `history.pushState` (or
//!   `replaceState`), Back and Forward arrive as `popstate` and move the app, and the URL the
//!   page loaded with is the first route, so a reload or a pasted link lands on the same
//!   screen. [`RouteStyle::Hash`] writes `#/stats/FTMO-01?range=30d` and works on any static
//!   host; [`RouteStyle::Path`] writes real paths under a base and needs the server to answer
//!   every path with the app.
//! - **Natively** the route is a plain value with its own Back and Forward stacks (a mouse's
//!   back button or Alt+Left can call [`back`]).
//!
//! [`link_handler`] sends links' app hrefs (`/settings`, `#/settings`) through the router and
//! absolute URLs to the platform: install it with `set_link_handler` and every Link, SideNav
//! item and Button with an `href` navigates the app.

use std::fmt;

use gpui::{App, BorrowAppContext as _, Global, SharedString};

use crate::link::{LinkHandler, Navigation};

/// Where an app is: its path segments and query parameters, decoded.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Route {
    segments: Vec<String>,
    query: Vec<(String, String)>,
}

impl Route {
    /// The route at `path` (`"/stats/FTMO-01"`; the leading slash is optional), with no
    /// query. Segments split at `/` and are taken as written, not percent-decoded.
    pub fn new(path: &str) -> Self {
        Route {
            segments: path
                .split('/')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
            query: Vec::new(),
        }
    }

    /// The route of these segments, each taken whole (a segment may hold a `/`).
    pub fn from_segments(segments: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Route {
            segments: segments
                .into_iter()
                .map(Into::into)
                .filter(|s: &String| !s.is_empty())
                .collect(),
            query: Vec::new(),
        }
    }

    /// Reads an href as [`Route::href`] writes it: `/a/b%20c?x=1&y=two+words`. A leading
    /// `#` (a hash route) is dropped, as is any `#fragment` after the path; `+` in the query
    /// is a space.
    pub fn parse(href: &str) -> Self {
        let href = href.strip_prefix('#').unwrap_or(href);
        let href = href.split_once('#').map_or(href, |(before, _)| before);
        let (path, query) = href.split_once('?').unwrap_or((href, ""));
        Route {
            segments: path
                .split('/')
                .filter(|s| !s.is_empty())
                .map(|s| decode(s, false))
                .collect(),
            query: query
                .split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                    (decode(key, true), decode(value, true))
                })
                .collect(),
        }
    }

    /// The decoded path segments.
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// Segment `index`, if the path is that long.
    pub fn segment(&self, index: usize) -> Option<&str> {
        self.segments.get(index).map(String::as_str)
    }

    /// The decoded query parameters, in order.
    pub fn query_pairs(&self) -> &[(String, String)] {
        &self.query
    }

    /// The first value of query parameter `key`.
    pub fn query(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The route with segment `segment` added at the end.
    #[must_use]
    pub fn join(mut self, segment: impl Into<String>) -> Self {
        let segment = segment.into();
        if !segment.is_empty() {
            self.segments.push(segment);
        }
        self
    }

    /// The route with query parameter `key` set to `value` (replacing any it had).
    #[must_use]
    pub fn with_query(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        let (key, value) = (key.into(), value.into());
        match self.query.iter_mut().find(|(k, _)| *k == key) {
            Some(pair) => pair.1 = value,
            None => self.query.push((key, value)),
        }
        self
    }

    /// The route without query parameter `key`.
    #[must_use]
    pub fn without_query(mut self, key: &str) -> Self {
        self.query.retain(|(k, _)| k != key);
        self
    }

    /// Whether the path begins with these segments.
    pub fn starts_with(&self, segments: &[&str]) -> bool {
        segments.len() <= self.segments.len()
            && segments.iter().zip(&self.segments).all(|(a, b)| a == b)
    }

    /// The route as an href: `/` and the percent-encoded segments, then `?` and the
    /// encoded query when it has one.
    pub fn href(&self) -> String {
        let mut out = String::from("/");
        out.push_str(
            &self
                .segments
                .iter()
                .map(|s| encode(s, Part::Segment))
                .collect::<Vec<_>>()
                .join("/"),
        );
        if !self.query.is_empty() {
            out.push('?');
            out.push_str(
                &self
                    .query
                    .iter()
                    .map(|(k, v)| format!("{}={}", encode(k, Part::Query), encode(v, Part::Query)))
                    .collect::<Vec<_>>()
                    .join("&"),
            );
        }
        out
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.href())
    }
}

impl From<&str> for Route {
    fn from(href: &str) -> Self {
        Route::parse(href)
    }
}

/// Which part of a URL a text is encoded for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Segment,
    Query,
}

/// Percent-encodes `text` as UTF-8, keeping RFC 3986's unreserved characters and the
/// delimiters that mean nothing in that part (`:` `@` and the sub-delimiters in a path;
/// `:` `@` `/` `?` and a few sub-delimiters in a query, but not `&` `=` or `+`).
fn encode(text: &str, part: Part) -> String {
    let keep = |b: u8| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'.'
                    | b'_'
                    | b'~'
                    | b'!'
                    | b'$'
                    | b'\''
                    | b'('
                    | b')'
                    | b'*'
                    | b','
                    | b';'
                    | b':'
                    | b'@'
            )
            || match part {
                Part::Segment => matches!(b, b'&' | b'=' | b'+'),
                Part::Query => matches!(b, b'/' | b'?'),
            }
    };
    let mut out = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        if keep(b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Percent-decodes `text` (and `+` as a space in a query); a `%` not followed by two hex
/// digits stays as written, and bytes that aren't UTF-8 become U+FFFD.
fn decode(text: &str, query: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        match bytes[i] {
            b'%' => match (
                bytes.get(i + 1).and_then(|&b| hex(b)),
                bytes.get(i + 2).and_then(|&b| hex(b)),
            ) {
                (Some(hi), Some(lo)) => {
                    out.push(hi * 16 + lo);
                    i += 3;
                    continue;
                }
                _ => out.push(b'%'),
            },
            b'+' if query => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// How a route is written into the browser's address bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RouteStyle {
    /// After a `#`: `/app/#/stats?range=30d`. Works on any static host, and keeps the
    /// page's own path and query (`?backend=webgl`).
    #[default]
    Hash,
    /// As the URL's path and query under `base` (`/app` or empty): `/app/stats?range=30d`.
    /// The server must answer every path under the base with the app.
    Path {
        /// The path the app is served under, without a trailing slash.
        base: SharedString,
    },
}

impl RouteStyle {
    /// What `history.pushState` is given for `route`: a URL relative to the page.
    pub fn address(&self, route: &Route) -> String {
        match self {
            RouteStyle::Hash => format!("#{}", route.href()),
            RouteStyle::Path { base } => format!("{}{}", base.trim_end_matches('/'), route.href()),
        }
    }

    /// The route a location names (its `pathname`, `search` and `hash`), or `None` when it
    /// names none: an empty hash, or a path outside the base.
    pub fn read(&self, pathname: &str, search: &str, hash: &str) -> Option<Route> {
        match self {
            RouteStyle::Hash => {
                let hash = hash.strip_prefix('#').unwrap_or(hash);
                (!hash.is_empty()).then(|| Route::parse(hash))
            }
            RouteStyle::Path { base } => {
                let base = base.trim_end_matches('/');
                let rest = pathname.strip_prefix(base)?;
                if !(rest.is_empty() || rest.starts_with('/')) {
                    return None;
                }
                Some(Route::parse(&format!("{rest}{search}")))
            }
        }
    }
}

/// The app's route and its history: a GPUI global. Observe it to re-render on a move.
#[derive(Clone, Debug, Default)]
pub struct Router {
    route: Route,
    style: RouteStyle,
    /// Native history: the routes behind and ahead of the current one.
    back: Vec<Route>,
    forward: Vec<Route>,
}

impl Global for Router {}

impl Router {
    /// The current route.
    pub fn route(&self) -> &Route {
        &self.route
    }

    /// How routes are written into the address bar.
    pub fn style(&self) -> &RouteStyle {
        &self.style
    }

    /// Whether [`back`] has somewhere to go (natively; a browser keeps its own list).
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Whether [`forward`] has somewhere to go (natively).
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

/// Sets up the router: in a browser the route is the page's URL (else `initial`, which the
/// address bar then shows) and Back and Forward move the app; natively it is `initial`.
/// Call once at start, after `rustryx::init`.
pub fn init_router(style: RouteStyle, initial: Route, cx: &mut App) {
    #[cfg(target_family = "wasm")]
    let route = match web::location_route(&style) {
        Some(route) => route,
        None => {
            web::write_address(&style, &initial, false);
            initial
        }
    };
    #[cfg(not(target_family = "wasm"))]
    let route = initial;
    cx.set_global(Router {
        route,
        style,
        back: Vec::new(),
        forward: Vec::new(),
    });
    #[cfg(target_family = "wasm")]
    web::listen(cx);
}

/// The current route ("/" before [`init_router`]). Read it during render.
pub fn route(cx: &App) -> Route {
    cx.try_global::<Router>()
        .map(|router| router.route.clone())
        .unwrap_or_default()
}

/// Moves to `route` as a new history entry (`history.pushState` in a browser). Moving to
/// the route the app is on does nothing.
pub fn navigate(route: impl Into<Route>, cx: &mut App) {
    let route = route.into();
    if cx.try_global::<Router>().is_some_and(|r| r.route == route) {
        return;
    }
    if cx.try_global::<Router>().is_none() {
        cx.set_global(Router::default());
    }
    cx.update_global::<Router, _>(|router, _| {
        #[cfg(target_family = "wasm")]
        web::write_address(&router.style, &route, true);
        let previous = std::mem::replace(&mut router.route, route);
        router.back.push(previous);
        router.forward.clear();
    });
}

/// Rewrites the current entry as `route` (`history.replaceState`): a move that Back should
/// skip, such as a filter or a sort.
pub fn replace(route: impl Into<Route>, cx: &mut App) {
    let route = route.into();
    if cx.try_global::<Router>().is_some_and(|r| r.route == route) {
        return;
    }
    if cx.try_global::<Router>().is_none() {
        cx.set_global(Router::default());
    }
    cx.update_global::<Router, _>(|router, _| {
        #[cfg(target_family = "wasm")]
        web::write_address(&router.style, &route, false);
        router.route = route;
    });
}

/// Goes back one entry: the browser's own Back in a browser (the app follows its
/// `popstate`), the native history otherwise. Returns whether there was one to go to
/// natively; in a browser, `true`.
pub fn back(cx: &mut App) -> bool {
    #[cfg(target_family = "wasm")]
    {
        let _ = cx;
        web::history_step(-1);
        true
    }
    #[cfg(not(target_family = "wasm"))]
    {
        if !cx.try_global::<Router>().is_some_and(Router::can_go_back) {
            return false;
        }
        cx.update_global::<Router, _>(|router, _| {
            if let Some(previous) = router.back.pop() {
                let current = std::mem::replace(&mut router.route, previous);
                router.forward.push(current);
            }
        });
        true
    }
}

/// Goes forward one entry, as [`back`] goes back.
pub fn forward(cx: &mut App) -> bool {
    #[cfg(target_family = "wasm")]
    {
        let _ = cx;
        web::history_step(1);
        true
    }
    #[cfg(not(target_family = "wasm"))]
    {
        if !cx
            .try_global::<Router>()
            .is_some_and(Router::can_go_forward)
        {
            return false;
        }
        cx.update_global::<Router, _>(|router, _| {
            if let Some(next) = router.forward.pop() {
                let current = std::mem::replace(&mut router.route, next);
                router.back.push(current);
            }
        });
        true
    }
}

/// A link handler that routes app hrefs (`/settings`, `#/settings`, `?tab=2`) through the
/// router and opens absolute URLs (`https:`, `mailto:`) with the platform. Install it with
/// [`crate::set_link_handler`].
pub fn link_handler() -> LinkHandler {
    LinkHandler::new(|navigation: &Navigation, _, cx| {
        if navigation.is_absolute() {
            cx.open_url(&navigation.href);
            return;
        }
        let href = navigation.href.as_ref();
        let next = if let Some(query) = href.strip_prefix('?') {
            // A query alone keeps the path.
            let mut next = Route::from_segments(route(cx).segments().iter().cloned());
            for (key, value) in Route::parse(&format!("?{query}")).query_pairs() {
                next = next.with_query(key.clone(), value.clone());
            }
            next
        } else {
            Route::parse(href)
        };
        navigate(next, cx);
    })
}

/// Moves the app to the location's route after the browser moved (`popstate`), with no new
/// entry of its own.
#[cfg(target_family = "wasm")]
fn follow_location(cx: &mut App) {
    let Some(router) = cx.try_global::<Router>() else {
        return;
    };
    let Some(next) = web::location_route(&router.style) else {
        return;
    };
    if router.route == next {
        return;
    }
    cx.update_global::<Router, _>(|router, _| router.route = next);
}

#[cfg(target_family = "wasm")]
mod web {
    use gpui::App;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;

    use super::{Route, RouteStyle};

    /// The route the page's URL names.
    pub(super) fn location_route(style: &RouteStyle) -> Option<Route> {
        let location = web_sys::window()?.location();
        style.read(
            &location.pathname().ok()?,
            &location.search().unwrap_or_default(),
            &location.hash().unwrap_or_default(),
        )
    }

    /// Writes `route` into the address bar, as a new entry (`push`) or over the current one.
    pub(super) fn write_address(style: &RouteStyle, route: &Route, push: bool) {
        let Some(history) = web_sys::window().and_then(|w| w.history().ok()) else {
            return;
        };
        let url = style.address(route);
        let state = wasm_bindgen::JsValue::NULL;
        let _ = if push {
            history.push_state_with_url(&state, "", Some(&url))
        } else {
            history.replace_state_with_url(&state, "", Some(&url))
        };
    }

    /// The browser's Back (`-1`) or Forward (`1`).
    pub(super) fn history_step(delta: i32) {
        if let Some(history) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = history.go_with_delta(delta);
        }
    }

    /// Follows `popstate`: Back, Forward, or an edited hash.
    pub(super) fn listen(cx: &mut App) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let app = cx.to_async();
        let listener = Closure::<dyn FnMut()>::new(move || {
            let app = app.clone();
            app.foreground_executor()
                .spawn({
                    let app = app.clone();
                    async move { app.update(super::follow_location) }
                })
                .detach();
        });
        let _ =
            window.add_event_listener_with_callback("popstate", listener.as_ref().unchecked_ref());
        // The page's listener lives as long as the page.
        listener.forget();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn routes_read_and_write_their_hrefs() {
        let route = Route::parse("/mt-stats/FTMO%2001/historical?range=30d&q=two+words&empty");
        assert_eq!(route.segments(), ["mt-stats", "FTMO 01", "historical"]);
        assert_eq!(route.query("range"), Some("30d"));
        assert_eq!(route.query("q"), Some("two words"));
        assert_eq!(route.query("empty"), Some(""));
        assert_eq!(route.query("missing"), None);
        assert_eq!(
            route.href(),
            "/mt-stats/FTMO%2001/historical?range=30d&q=two%20words&empty="
        );
        assert_eq!(Route::parse(&route.href()), route, "a round trip");
        assert_eq!(Route::parse("").href(), "/");
        assert_eq!(
            Route::parse("#/settings#customize").segments(),
            ["settings"]
        );
    }

    #[test]
    fn delimiters_and_unicode_survive_the_round_trip() {
        let route = Route::from_segments(["a/b", "c?d", "é 🙂", "50%"])
            .with_query("q", "x&y=z+1")
            .with_query("path", "/a/b?c");
        let href = route.href();
        assert_eq!(
            href,
            "/a%2Fb/c%3Fd/%C3%A9%20%F0%9F%99%82/50%25?q=x%26y%3Dz%2B1&path=/a/b?c"
        );
        assert_eq!(Route::parse(&href), route);
        // A stray % stays as written.
        assert_eq!(Route::parse("/100%").segment(0), Some("100%"));
        assert_eq!(Route::parse("/%zz").segment(0), Some("%zz"));
    }

    #[test]
    fn queries_set_replace_and_drop() {
        let route = Route::new("stats")
            .with_query("range", "7d")
            .with_query("tab", "a");
        let route = route.with_query("range", "30d").without_query("tab");
        assert_eq!(route.href(), "/stats?range=30d");
        assert!(route.starts_with(&["stats"]));
        assert!(!route.starts_with(&["stats", "x"]));
        assert_eq!(Route::new("/a//b/").join("c").href(), "/a/b/c");
    }

    #[test]
    fn styles_write_and_read_the_address() {
        let route = Route::new("stats/FTMO-01").with_query("range", "30d");
        assert_eq!(
            RouteStyle::Hash.address(&route),
            "#/stats/FTMO-01?range=30d"
        );
        assert_eq!(
            RouteStyle::Hash.read("/app/", "?backend=webgl", "#/stats/FTMO-01?range=30d"),
            Some(route.clone())
        );
        assert_eq!(
            RouteStyle::Hash.read("/", "", ""),
            None,
            "no hash, no route"
        );
        assert_eq!(RouteStyle::Hash.read("/", "", "#"), None);
        assert_eq!(RouteStyle::Hash.read("/", "", "#/"), Some(Route::default()));
        let path = RouteStyle::Path {
            base: "/app".into(),
        };
        assert_eq!(path.address(&route), "/app/stats/FTMO-01?range=30d");
        assert_eq!(
            path.read("/app/stats/FTMO-01", "?range=30d", ""),
            Some(route)
        );
        assert_eq!(path.read("/app", "", ""), Some(Route::default()));
        assert_eq!(path.read("/application", "", ""), None, "outside the base");
        assert_eq!(path.read("/other", "", ""), None);
        // The gallery's start state is a query at the root.
        let root = RouteStyle::Path { base: "".into() };
        let gallery = root.read("/", "?page=Rich%20text&mode=dark", "").unwrap();
        assert_eq!(gallery.query("page"), Some("Rich text"));
        assert_eq!(root.address(&gallery), "/?page=Rich%20text&mode=dark");
    }

    #[gpui::test]
    fn navigation_keeps_a_native_history(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| init_router(RouteStyle::Hash, Route::new("home"), cx));
        let moves = Rc::new(Cell::new(0));
        let _watch = cx.update(|cx| {
            let moves = moves.clone();
            cx.observe_global::<Router>(move |_| moves.set(moves.get() + 1))
        });
        cx.update(|cx| {
            assert_eq!(route(cx), Route::new("home"));
            assert!(!back(cx), "nothing behind the first route");
            navigate("/stats", cx);
            navigate(Route::new("stats").join("FTMO-01"), cx);
            navigate("/stats/FTMO-01", cx); // the same route: nothing
            assert_eq!(route(cx).href(), "/stats/FTMO-01");
            replace(Route::new("stats/FTMO-01").with_query("range", "30d"), cx);
            assert!(back(cx));
            assert_eq!(route(cx).href(), "/stats", "replace made no entry");
            assert!(back(cx));
            assert_eq!(route(cx), Route::new("home"));
            assert!(forward(cx));
            assert!(forward(cx));
            assert_eq!(route(cx).href(), "/stats/FTMO-01?range=30d");
            assert!(!forward(cx));
            back(cx);
            navigate("/settings", cx);
            assert!(
                !cx.global::<Router>().can_go_forward(),
                "a new move drops what was ahead"
            );
        });
        cx.run_until_parked();
        let before = moves.get();
        assert!(before >= 1, "the moves told the observers");
        cx.update(|cx| navigate("/accounts", cx));
        cx.update(|cx| replace("/accounts/FTMO-01", cx));
        cx.run_until_parked();
        assert_eq!(moves.get(), before + 2, "one notice per update");
        cx.update(|cx| navigate("/accounts/FTMO-01", cx));
        cx.run_until_parked();
        assert_eq!(moves.get(), before + 2, "staying put is no move");
    }

    #[gpui::test]
    fn the_link_handler_routes_app_hrefs(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| init_router(RouteStyle::Hash, Route::new("home"), cx));
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            let links = link_handler();
            links.open("/settings/customize", None, window, cx);
            assert_eq!(route(cx).href(), "/settings/customize");
            links.open("#/mt-stats?range=7d", None, window, cx);
            assert_eq!(route(cx).href(), "/mt-stats?range=7d");
            links.open("?range=30d", None, window, cx);
            assert_eq!(
                route(cx).href(),
                "/mt-stats?range=30d",
                "a query alone keeps the path"
            );
        });
    }
}
