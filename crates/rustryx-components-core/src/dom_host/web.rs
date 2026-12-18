//! Turnstile in the page (wasm only): its script, loaded once, and each widget rendered into
//! an element registered as a DOM host (fork patch R46).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};

use super::turnstile::{Config, TurnstileEvent};

/// Turnstile's script, for widgets rendered from code (`render=explicit`).
const SCRIPT: &str = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";

/// The script's loading.
enum Loading {
    /// Not asked for, loaded, or failed (asked for again next time).
    Idle,
    /// Loading, with what waits for it.
    Waiting(Vec<Box<dyn FnOnce(bool)>>),
}

thread_local! {
    static LOADING: RefCell<Loading> = const { RefCell::new(Loading::Idle) };
}

/// The page's `turnstile` object, once the script is in.
fn api() -> Option<JsValue> {
    let window = web_sys::window()?;
    let api = js_sys::Reflect::get(&window, &JsValue::from_str("turnstile")).ok()?;
    (!api.is_undefined() && !api.is_null()).then_some(api)
}

/// Calls `f` with whether Turnstile's script is in the page, adding it first if needed.
fn when_loaded(f: impl FnOnce(bool) + 'static) {
    if api().is_some() {
        f(true);
        return;
    }
    let start = LOADING.with(|loading| {
        let mut loading = loading.borrow_mut();
        match &mut *loading {
            Loading::Waiting(waiting) => {
                waiting.push(Box::new(f));
                false
            }
            Loading::Idle => {
                *loading = Loading::Waiting(vec![Box::new(f)]);
                true
            }
        }
    });
    if start && !append_script() {
        loaded(false);
    }
}

/// Runs what waited for the script.
fn loaded(ok: bool) {
    let waiting = LOADING.with(|loading| {
        match std::mem::replace(&mut *loading.borrow_mut(), Loading::Idle) {
            Loading::Waiting(waiting) => waiting,
            Loading::Idle => Vec::new(),
        }
    });
    let ok = ok && api().is_some();
    for f in waiting {
        f(ok);
    }
}

/// Adds the script to the page's head.
fn append_script() -> bool {
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return false;
    };
    let Ok(script) = document.create_element("script") else {
        return false;
    };
    let script: web_sys::HtmlScriptElement = script.unchecked_into();
    script.set_src(SCRIPT);
    script.set_async(true);
    let on_load = Closure::once_into_js(move || loaded(true));
    let on_error = Closure::once_into_js(move || loaded(false));
    script.set_onload(Some(on_load.unchecked_ref()));
    script.set_onerror(Some(on_error.unchecked_ref()));
    let parent: Option<web_sys::Node> = document
        .head()
        .map(Into::into)
        .or_else(|| document.body().map(Into::into));
    parent.is_some_and(|parent| parent.append_child(&script).is_ok())
}

fn set(object: &js_sys::Object, key: &str, value: &JsValue) {
    js_sys::Reflect::set(object, &JsValue::from_str(key), value).ok();
}

fn call(api: &JsValue, method: &str, args: &[&JsValue]) -> Result<JsValue, JsValue> {
    let function: js_sys::Function =
        js_sys::Reflect::get(api, &JsValue::from_str(method))?.dyn_into()?;
    match args {
        [] => function.call0(api),
        [a] => function.call1(api, a),
        [a, b] => function.call2(api, a, b),
        _ => Err(JsValue::from_str("too many arguments")),
    }
}

/// Renders a widget for `config` into `container`: its id.
fn render_widget(
    container: &web_sys::HtmlElement,
    config: &Config,
    events: Rc<dyn Fn(TurnstileEvent)>,
) -> Result<JsValue, JsValue> {
    let api = api().ok_or_else(|| JsValue::from_str("no turnstile"))?;
    let options = js_sys::Object::new();
    set(&options, "sitekey", &JsValue::from_str(&config.site_key));
    set(&options, "theme", &JsValue::from_str(config.theme.as_str()));
    set(&options, "size", &JsValue::from_str(config.size.as_str()));
    set(
        &options,
        "appearance",
        &JsValue::from_str(config.appearance.as_str()),
    );
    set(&options, "language", &JsValue::from_str(&config.language));
    if let Some(action) = &config.action {
        set(&options, "action", &JsValue::from_str(action));
    }
    if let Some(data) = &config.c_data {
        set(&options, "cData", &JsValue::from_str(data));
    }
    // The page keeps these as long as the widget may call them.
    let on_token = events.clone();
    let callback = Closure::<dyn FnMut(JsValue)>::new(move |token: JsValue| {
        on_token(TurnstileEvent::Token(
            token.as_string().unwrap_or_default().into(),
        ))
    });
    set(&options, "callback", &callback.into_js_value());
    let on_expired = events.clone();
    let expired = Closure::<dyn FnMut()>::new(move || on_expired(TurnstileEvent::Expired));
    set(&options, "expired-callback", &expired.into_js_value());
    let on_timeout = events.clone();
    let timeout = Closure::<dyn FnMut()>::new(move || on_timeout(TurnstileEvent::Timeout));
    set(&options, "timeout-callback", &timeout.into_js_value());
    let on_error = events;
    let error = Closure::<dyn FnMut(JsValue) -> JsValue>::new(move |code: JsValue| {
        let code = code
            .as_string()
            .or_else(|| code.as_f64().map(|n| n.to_string()))
            .unwrap_or_default();
        on_error(TurnstileEvent::Error(code.into()));
        // Handled: Turnstile logs no warning of its own.
        JsValue::TRUE
    });
    set(&options, "error-callback", &error.into_js_value());
    call(&api, "render", &[container.as_ref(), &options])
}

/// A widget's element in the page, registered as the DOM host it shows at.
pub(crate) struct Widget {
    name: String,
    container: web_sys::HtmlElement,
    /// The rendered widget's id.
    id: Rc<RefCell<Option<JsValue>>>,
    /// Counts renders; a load that finishes after a newer render (or the widget's end)
    /// renders nothing.
    generation: Rc<Cell<u64>>,
    _focus: Closure<dyn FnMut()>,
}

impl Widget {
    /// A container registered under `name`, before anything loads into it (moving an iframe
    /// into place would reload it).
    pub(crate) fn new(name: &str) -> Option<Widget> {
        let document = web_sys::window()?.document()?;
        let container: web_sys::HtmlElement =
            document.create_element("div").ok()?.dyn_into().ok()?;
        let style = container.style();
        style.set_property("width", "100%").ok();
        style.set_property("height", "100%").ok();
        // The host's focus goes on into the widget's frame.
        container.set_attribute("tabindex", "-1").ok();
        let target = container.clone();
        let focus = Closure::<dyn FnMut()>::new(move || {
            if let Ok(Some(frame)) = target.query_selector("iframe")
                && let Ok(frame) = frame.dyn_into::<web_sys::HtmlElement>()
            {
                frame.focus().ok();
            }
        });
        container
            .add_event_listener_with_callback("focus", focus.as_ref().unchecked_ref())
            .ok();
        gpui_web::dom_host::register(name, &container);
        Some(Widget {
            name: name.to_string(),
            container,
            id: Rc::default(),
            generation: Rc::default(),
            _focus: focus,
        })
    }

    /// Replaces the widget with one rendered for `config`, once the script is in.
    pub(crate) fn render(&self, config: &Config, events: Rc<dyn Fn(TurnstileEvent)>) {
        self.remove_widget();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let current = self.generation.clone();
        let container = self.container.clone();
        let id = self.id.clone();
        let config = config.clone();
        when_loaded(move |ok| {
            if current.get() != generation {
                return;
            }
            if !ok {
                events(TurnstileEvent::Unavailable);
                return;
            }
            match render_widget(&container, &config, events.clone()) {
                Ok(widget) => *id.borrow_mut() = Some(widget),
                Err(_) => events(TurnstileEvent::Error("render".into())),
            }
        });
    }

    fn remove_widget(&self) {
        let widget = self.id.borrow_mut().take();
        if let (Some(widget), Some(api)) = (widget, api()) {
            call(&api, "remove", &[&widget]).ok();
        }
    }
}

impl Drop for Widget {
    fn drop(&mut self) {
        self.generation.set(u64::MAX);
        self.remove_widget();
        gpui_web::dom_host::unregister(&self.name);
    }
}
