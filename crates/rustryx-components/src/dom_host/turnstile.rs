//! Turnstile: Cloudflare's bot check in a [`DomHost`], a Rustryx extension.

use std::rc::Rc;

use gpui::{
    App, ElementId, Entity, IntoElement, RenderOnce, SharedString, StyleRefinement, Styled, Window,
    div, prelude::*, px, relative,
};
use rustryx_theme::{Appearance, current};

use super::DomHost;

/// Cloudflare's test site key whose widget always passes (visible): for examples and tests,
/// never production (`developers.cloudflare.com/turnstile/troubleshooting/testing`).
pub const TURNSTILE_TEST_SITE_KEY: &str = "1x00000000000000000000AA";

/// The widget's colors (Turnstile's `theme`). Unset, it follows the app's light or dark
/// appearance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnstileTheme {
    /// The visitor's system preference.
    Auto,
    /// Light.
    Light,
    /// Dark.
    Dark,
}

impl TurnstileTheme {
    /// Turnstile's name for it.
    pub fn as_str(self) -> &'static str {
        match self {
            TurnstileTheme::Auto => "auto",
            TurnstileTheme::Light => "light",
            TurnstileTheme::Dark => "dark",
        }
    }
}

/// The widget's size (Turnstile's `size`), which the box takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TurnstileSize {
    /// 300 by 65 px. The default.
    #[default]
    Normal,
    /// The container's width, at least 300 px, by 65 px.
    Flexible,
    /// 150 by 140 px, for narrow spaces.
    Compact,
}

impl TurnstileSize {
    /// Turnstile's name for it.
    pub fn as_str(self) -> &'static str {
        match self {
            TurnstileSize::Normal => "normal",
            TurnstileSize::Flexible => "flexible",
            TurnstileSize::Compact => "compact",
        }
    }
}

/// When the widget shows (Turnstile's `appearance`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TurnstileAppearance {
    /// Always. The default.
    #[default]
    Always,
    /// Once the challenge runs.
    Execute,
    /// Only when the visitor must act.
    InteractionOnly,
}

impl TurnstileAppearance {
    /// Turnstile's name for it.
    pub fn as_str(self) -> &'static str {
        match self {
            TurnstileAppearance::Always => "always",
            TurnstileAppearance::Execute => "execute",
            TurnstileAppearance::InteractionOnly => "interaction-only",
        }
    }
}

/// What the widget reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TurnstileEvent {
    /// The challenge passed: the token to send with the form, for the server to check with
    /// Siteverify. It is good for one check and five minutes.
    Token(SharedString),
    /// The token expired before it was used.
    Expired,
    /// An interactive challenge wasn't solved in time.
    Timeout,
    /// The challenge failed, with Turnstile's error code.
    Error(SharedString),
    /// Turnstile's script didn't load (offline, or blocked).
    Unavailable,
}

type TokenFn = Rc<dyn Fn(Option<SharedString>, &mut Window, &mut App)>;
type ErrorFn = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// What a widget is rendered with: a change renders a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Config {
    pub site_key: SharedString,
    pub theme: TurnstileTheme,
    pub size: TurnstileSize,
    pub appearance: TurnstileAppearance,
    pub action: Option<SharedString>,
    pub c_data: Option<SharedString>,
    pub language: SharedString,
    pub reset_key: u64,
}

/// A Turnstile's state between frames.
#[derive(Default)]
pub(crate) struct State {
    /// What the current widget was rendered with.
    pub config: Option<Config>,
    /// How many widgets were rendered: a new one for each change of [`Config`].
    pub renders: u32,
    /// The current widget's token.
    pub token: Option<SharedString>,
    on_token: Option<TokenFn>,
    on_error: Option<ErrorFn>,
    /// The widget in the page.
    #[cfg(target_family = "wasm")]
    widget: Option<super::web::Widget>,
}

/// Applies what the widget reported: the token, and the callbacks.
#[cfg_attr(not(any(test, target_family = "wasm")), allow(dead_code))]
pub(crate) fn handle(
    state: &Entity<State>,
    event: TurnstileEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let (changed, token, on_token, on_error) = state.update(cx, |s, _| {
        let before = s.token.clone();
        s.token = match &event {
            TurnstileEvent::Token(token) => Some(token.clone()),
            _ => None,
        };
        (
            before != s.token,
            s.token.clone(),
            s.on_token.clone(),
            s.on_error.clone(),
        )
    });
    if changed && let Some(f) = on_token {
        f(token, window, cx);
    }
    let error = match event {
        TurnstileEvent::Error(code) => Some(code),
        TurnstileEvent::Unavailable => Some("unavailable".into()),
        _ => None,
    };
    if let (Some(code), Some(f)) = (error, on_error) {
        f(code, window, cx);
    }
    window.refresh();
}

#[cfg(test)]
thread_local! {
    /// Each rendered Turnstile's state by host name, for tests to read and to report events.
    pub(crate) static STATES: std::cell::RefCell<std::collections::HashMap<String, gpui::WeakEntity<State>>> =
        std::cell::RefCell::default();
}

/// Cloudflare Turnstile, the bot check on a sign-in, sign-up or password reset, a Rustryx
/// extension over [`DomHost`] (fork patch R46).
///
/// On the web the page loads Turnstile's script (`challenges.cloudflare.com/turnstile/v0/
/// api.js`) once, renders the widget for `site_key` into an element hosted at this box, and
/// calls [`on_token`](Self::on_token) with the token when the challenge passes (send it with
/// the form; the server checks it with Siteverify) and with `None` when it expires, fails or
/// a new widget replaces it. A change of theme (the app's light or dark appearance, unless
/// [`theme`](Self::theme) sets one), size, language, action or
/// [`reset_key`](Self::reset_key) renders a new widget: bump the key after a failed attempt,
/// since a token is good for one check.
///
/// Natively ([`Turnstile::is_supported`] is false) it renders nothing: take another path
/// there, as LAM ASM's desktop sign-in proves the device instead.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Turnstile {
    id: ElementId,
    site_key: SharedString,
    on_token: Option<TokenFn>,
    on_error: Option<ErrorFn>,
    theme: Option<TurnstileTheme>,
    size: TurnstileSize,
    appearance: TurnstileAppearance,
    action: Option<SharedString>,
    c_data: Option<SharedString>,
    language: Option<SharedString>,
    reset_key: u64,
    label: SharedString,
    style: StyleRefinement,
}

impl Turnstile {
    /// A widget for `site_key` (Cloudflare's dashboard gives it; [`TURNSTILE_TEST_SITE_KEY`]
    /// always passes). `id` names its host: unique on the page.
    pub fn new(id: impl Into<ElementId>, site_key: impl Into<SharedString>) -> Self {
        Turnstile {
            id: id.into(),
            site_key: site_key.into(),
            on_token: None,
            on_error: None,
            theme: None,
            size: TurnstileSize::Normal,
            appearance: TurnstileAppearance::Always,
            action: None,
            c_data: None,
            language: None,
            reset_key: 0,
            label: "Bot check".into(),
            style: StyleRefinement::default(),
        }
    }

    /// The name of the group the widget sits in, for screen readers ("Bot check" unless
    /// set); the widget names its own parts.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    /// Whether the widget can show here: on the web, not natively.
    pub fn is_supported(window: &Window, cx: &App) -> bool {
        DomHost::is_supported(window, cx)
    }

    /// The host's name: the DOM element the widget renders into is registered under it.
    pub fn host_name(id: &ElementId) -> SharedString {
        format!("rustryx-turnstile-{id}").into()
    }

    /// Called with the token when the challenge passes, and with `None` when it expires,
    /// fails, times out or a new widget replaces it.
    pub fn on_token(
        mut self,
        f: impl Fn(Option<SharedString>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_token = Some(Rc::new(f));
        self
    }

    /// Called with Turnstile's error code when the challenge fails, or `unavailable` when
    /// its script didn't load.
    pub fn on_error(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_error = Some(Rc::new(f));
        self
    }

    /// The widget's colors; unset, the app's light or dark appearance.
    pub fn theme(mut self, theme: TurnstileTheme) -> Self {
        self.theme = Some(theme);
        self
    }

    /// Turnstile's `action`: a label for this widget's use (`sign-in`), returned by
    /// Siteverify.
    pub fn action(mut self, action: impl Into<SharedString>) -> Self {
        self.action = Some(action.into());
        self
    }

    /// Turnstile's `cData`: data for the server, returned by Siteverify.
    pub fn c_data(mut self, data: impl Into<SharedString>) -> Self {
        self.c_data = Some(data.into());
        self
    }

    /// The widget's language (`de`, `pt-BR`, `auto`); unset, the app's locale.
    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// A key whose change renders a new widget: bump it after a failed attempt.
    pub fn reset_key(mut self, key: u64) -> Self {
        self.reset_key = key;
        self
    }

    rustryx_primitives::setters! {
        /// The widget's size, which the box takes.
        size: TurnstileSize,
        /// When the widget shows.
        appearance: TurnstileAppearance,
    }

    pub(crate) fn config(&self, window: &Window, cx: &App) -> Config {
        let theme = self.theme.unwrap_or(match current(window, cx).appearance {
            Appearance::Light => TurnstileTheme::Light,
            Appearance::Dark => TurnstileTheme::Dark,
        });
        Config {
            site_key: self.site_key.clone(),
            theme,
            size: self.size,
            appearance: self.appearance,
            action: self.action.clone(),
            c_data: self.c_data.clone(),
            language: self
                .language
                .clone()
                .unwrap_or_else(|| rustryx_i18n::current(cx).locale().clone()),
            reset_key: self.reset_key,
        }
    }
}

impl Styled for Turnstile {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Turnstile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !Turnstile::is_supported(window, cx) {
            return div().into_any_element();
        }
        let name = Turnstile::host_name(&self.id);
        let config = self.config(window, cx);
        let state = window.use_keyed_state(
            ElementId::Name(format!("{name}-state").into()),
            cx,
            |_, _| State::default(),
        );
        state.update(cx, |s, _| {
            s.on_token = self.on_token.clone();
            s.on_error = self.on_error.clone();
        });
        #[cfg(test)]
        STATES.with(|states| {
            states
                .borrow_mut()
                .insert(name.to_string(), state.downgrade());
        });
        if state.read(cx).config.as_ref() != Some(&config) {
            // A new widget: the old one's token goes with it.
            let lost = state.update(cx, |s, _| {
                s.config = Some(config.clone());
                s.renders += 1;
                s.token.take().is_some()
            });
            if lost && let Some(f) = self.on_token.clone() {
                window.defer(cx, move |window, cx| f(None, window, cx));
            }
            #[cfg(target_family = "wasm")]
            {
                let events = deliver(&state, window, cx);
                let host = name.clone();
                state.update(cx, |s, _| {
                    if s.widget.is_none() {
                        s.widget = super::web::Widget::new(&host);
                    }
                    if let Some(widget) = &s.widget {
                        widget.render(&config, events);
                    }
                });
            }
        }
        let mut host = DomHost::new(name).label(self.label.clone());
        host = match self.size {
            TurnstileSize::Normal => host.w(px(300.)).h(px(65.)),
            TurnstileSize::Flexible => host.w(relative(1.)).min_w(px(300.)).h(px(65.)),
            TurnstileSize::Compact => host.w(px(150.)).h(px(140.)),
        };
        host = host.flex_none();
        host.style().refine(&self.style);
        host.into_any_element()
    }
}

/// What the page's callbacks call: each event reaches the state on GPUI's executor, outside
/// whatever the page was doing.
#[cfg(target_family = "wasm")]
fn deliver(state: &Entity<State>, window: &Window, cx: &App) -> Rc<dyn Fn(TurnstileEvent)> {
    let async_cx = window.to_async(cx);
    let state = state.downgrade();
    Rc::new(move |event: TurnstileEvent| {
        let state = state.clone();
        async_cx
            .spawn(async move |cx| {
                cx.update(|window, cx| {
                    if let Some(state) = state.upgrade() {
                        handle(&state, event, window, cx);
                    }
                })
                .ok();
            })
            .detach();
    })
}
