//! Web Push from Rust, for an app's web build (a PWA): ask for permission to show
//! notifications, then subscribe through the page's service worker's `PushManager` with the
//! server's VAPID public key, and hand the subscription to the app to send to its server,
//! which pushes to its endpoint. The service worker (the host page template's `sw.js`,
//! `tools/web-template`) shows each push as a notification and focuses the app on a click.
//!
//! The web only: natively each call answers [`PushError::Unsupported`] (desktop apps notify
//! through the system, `rustryx_primitives::notify` or the platform's own). Call the async
//! functions from GPUI's foreground executor (`cx.spawn`), which on the web is the page's
//! event loop:
//!
//! ```ignore
//! cx.spawn(async move |cx| {
//!     match rustryx_primitives::web_push::subscribe(VAPID_PUBLIC_KEY).await {
//!         Ok(subscription) => { /* POST subscription.json to the server */ }
//!         Err(error) => { /* tell the person, or offer it again later */ }
//!     }
//! })
//! .detach();
//! ```

use std::fmt;

/// Whether the page may show notifications (`Notification.permission`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Allowed.
    Granted,
    /// Refused: the browser won't ask again; the person must change it in its settings.
    Denied,
    /// Not decided yet: [`request_permission`] asks.
    Default,
}

/// A push subscription, for the app's server: where to push, and the keys it encrypts
/// with (`PushSubscription.toJSON()`).
#[derive(Clone, Debug, PartialEq)]
pub struct PushSubscription {
    /// The push service's URL for this browser and app.
    pub endpoint: String,
    /// When the subscription ends (milliseconds since the epoch), if the browser says.
    pub expiration_time: Option<f64>,
    /// The browser's P-256 public key, base64url.
    pub p256dh: String,
    /// The authentication secret, base64url.
    pub auth: String,
    /// The whole subscription as JSON, as a web app sends it to its server.
    pub json: String,
}

/// Why push couldn't be set up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushError {
    /// Not in a browser, or the browser has no service workers, Push API or notifications.
    Unsupported,
    /// The person didn't allow notifications (or dismissed the question).
    Denied,
    /// The VAPID key isn't the base64url of an uncompressed P-256 public key (65 bytes).
    InvalidKey,
    /// The browser refused, with its message.
    Failed(String),
}

impl fmt::Display for PushError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PushError::Unsupported => f.write_str("push notifications aren't supported here"),
            PushError::Denied => f.write_str("notifications weren't allowed"),
            PushError::InvalidKey => f.write_str("the VAPID public key isn't valid"),
            PushError::Failed(message) => write!(f, "push subscription failed: {message}"),
        }
    }
}

impl std::error::Error for PushError {}

/// Decodes a VAPID public key: base64url (padding optional) of an uncompressed P-256
/// point, 65 bytes starting with 4, as `web-push` libraries print it.
pub fn decode_vapid_key(key: &str) -> Result<Vec<u8>, PushError> {
    let bytes = decode_base64url(key.trim()).ok_or(PushError::InvalidKey)?;
    if bytes.len() != 65 || bytes[0] != 4 {
        return Err(PushError::InvalidKey);
    }
    Ok(bytes)
}

/// base64url (or standard base64), padding optional.
fn decode_base64url(text: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32)
    }
    let text = text.trim_end_matches('=');
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        buffer = (buffer << 6) | value(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Whether the page can subscribe to pushes: a browser with service workers, the Push API
/// and notifications. False natively.
pub fn is_supported() -> bool {
    imp::is_supported()
}

/// Whether the page may show notifications now; `Denied` natively.
pub fn permission() -> Permission {
    imp::permission()
}

/// Asks the person to allow notifications (once: a browser answers later calls itself).
/// Ask in answer to something they did (a "Turn on alerts" button): browsers ignore or
/// quiet a question asked unprompted.
pub async fn request_permission() -> Permission {
    imp::request_permission().await
}

/// Subscribes this browser to pushes signed with the server's VAPID key, asking for
/// permission first if needed: the subscription to send to the server. Waits for the page's
/// service worker to be ready (the host page registers it); an existing subscription made
/// with the same key is returned as it is.
pub async fn subscribe(vapid_public_key: &str) -> Result<PushSubscription, PushError> {
    let key = decode_vapid_key(vapid_public_key)?;
    imp::subscribe(key).await
}

/// This browser's current subscription, if it has one.
pub async fn subscription() -> Result<Option<PushSubscription>, PushError> {
    imp::subscription().await
}

/// Ends this browser's subscription: whether there was one. Tell the server too.
pub async fn unsubscribe() -> Result<bool, PushError> {
    imp::unsubscribe().await
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use super::{Permission, PushError, PushSubscription};

    pub fn is_supported() -> bool {
        false
    }

    pub fn permission() -> Permission {
        Permission::Denied
    }

    pub async fn request_permission() -> Permission {
        Permission::Denied
    }

    pub async fn subscribe(_key: Vec<u8>) -> Result<PushSubscription, PushError> {
        Err(PushError::Unsupported)
    }

    pub async fn subscription() -> Result<Option<PushSubscription>, PushError> {
        Err(PushError::Unsupported)
    }

    pub async fn unsubscribe() -> Result<bool, PushError> {
        Err(PushError::Unsupported)
    }
}

#[cfg(target_family = "wasm")]
mod imp {
    use std::cell::RefCell;
    use std::rc::Rc;

    use futures::channel::oneshot;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};

    use super::{Permission, PushError, PushSubscription};

    /// A promise's outcome, on the page's event loop (what `await` does in JavaScript).
    async fn settle(promise: js_sys::Promise) -> Result<JsValue, JsValue> {
        let (sender, receiver) = oneshot::channel();
        let sender = Rc::new(RefCell::new(Some(sender)));
        let resolved = sender.clone();
        let on_resolve = Closure::once(move |value: JsValue| {
            if let Some(sender) = resolved.borrow_mut().take() {
                sender.send(Ok(value)).ok();
            }
        });
        let on_reject = Closure::once(move |error: JsValue| {
            if let Some(sender) = sender.borrow_mut().take() {
                sender.send(Err(error)).ok();
            }
        });
        let _ = promise.then2(&on_resolve, &on_reject);
        let outcome = receiver
            .await
            .unwrap_or_else(|_| Err(JsValue::from_str("the promise was dropped")));
        drop((on_resolve, on_reject));
        outcome
    }

    fn message(error: JsValue) -> String {
        js_sys::Reflect::get(&error, &JsValue::from_str("message"))
            .ok()
            .and_then(|m| m.as_string())
            .or_else(|| error.as_string())
            .unwrap_or_else(|| "unknown error".into())
    }

    fn has(object: &JsValue, name: &str) -> bool {
        js_sys::Reflect::has(object, &JsValue::from_str(name)).unwrap_or(false)
    }

    pub fn is_supported() -> bool {
        let Some(window) = web_sys::window() else {
            return false;
        };
        has(&window, "Notification")
            && has(&window, "PushManager")
            && has(&window.navigator(), "serviceWorker")
    }

    fn from(permission: web_sys::NotificationPermission) -> Permission {
        match permission {
            web_sys::NotificationPermission::Granted => Permission::Granted,
            web_sys::NotificationPermission::Denied => Permission::Denied,
            _ => Permission::Default,
        }
    }

    pub fn permission() -> Permission {
        if !is_supported() {
            return Permission::Denied;
        }
        from(web_sys::Notification::permission())
    }

    pub async fn request_permission() -> Permission {
        if !is_supported() {
            return Permission::Denied;
        }
        let Ok(promise) = web_sys::Notification::request_permission() else {
            return permission();
        };
        match settle(promise).await {
            Ok(answer) => match answer.as_string().as_deref() {
                Some("granted") => Permission::Granted,
                Some("denied") => Permission::Denied,
                _ => Permission::Default,
            },
            Err(_) => permission(),
        }
    }

    /// The page's service worker registration, once it is active.
    async fn registration() -> Result<web_sys::ServiceWorkerRegistration, PushError> {
        if !is_supported() {
            return Err(PushError::Unsupported);
        }
        let window = web_sys::window().ok_or(PushError::Unsupported)?;
        let container = window.navigator().service_worker();
        let ready = container
            .ready()
            .map_err(|e| PushError::Failed(message(e)))?;
        let registration = settle(ready)
            .await
            .map_err(|e| PushError::Failed(message(e)))?;
        registration
            .dyn_into::<web_sys::ServiceWorkerRegistration>()
            .map_err(|_| PushError::Failed("no service worker registration".into()))
    }

    fn read(subscription: &web_sys::PushSubscription) -> Result<PushSubscription, PushError> {
        let json = subscription
            .to_json()
            .map_err(|e| PushError::Failed(message(e)))?;
        let keys = json.get_keys();
        let expiration_time = js_sys::Reflect::get(&json, &JsValue::from_str("expirationTime"))
            .ok()
            .and_then(|t| t.as_f64());
        let text = js_sys::JSON::stringify(&json)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_default();
        Ok(PushSubscription {
            endpoint: subscription.endpoint(),
            expiration_time,
            p256dh: keys
                .as_ref()
                .and_then(|k| k.get_p256dh())
                .unwrap_or_default(),
            auth: keys.as_ref().and_then(|k| k.get_auth()).unwrap_or_default(),
            json: text,
        })
    }

    async fn current(
        manager: &web_sys::PushManager,
    ) -> Result<Option<web_sys::PushSubscription>, PushError> {
        let promise = manager
            .get_subscription()
            .map_err(|e| PushError::Failed(message(e)))?;
        let found = settle(promise)
            .await
            .map_err(|e| PushError::Failed(message(e)))?;
        if found.is_null() || found.is_undefined() {
            return Ok(None);
        }
        Ok(found.dyn_into::<web_sys::PushSubscription>().ok())
    }

    pub async fn subscribe(key: Vec<u8>) -> Result<PushSubscription, PushError> {
        if !is_supported() {
            return Err(PushError::Unsupported);
        }
        match permission() {
            Permission::Granted => {}
            Permission::Denied => return Err(PushError::Denied),
            Permission::Default => {
                if request_permission().await != Permission::Granted {
                    return Err(PushError::Denied);
                }
            }
        }
        let registration = registration().await?;
        let manager = registration
            .push_manager()
            .map_err(|e| PushError::Failed(message(e)))?;
        let options = web_sys::PushSubscriptionOptionsInit::new();
        options.set_user_visible_only(true);
        let key_array = js_sys::Uint8Array::from(key.as_slice());
        options.set_application_server_key(&key_array);
        let promise = manager
            .subscribe_with_options(&options)
            .map_err(|e| PushError::Failed(message(e)))?;
        match settle(promise).await {
            Ok(subscription) => {
                let subscription = subscription
                    .dyn_into::<web_sys::PushSubscription>()
                    .map_err(|_| PushError::Failed("not a subscription".into()))?;
                read(&subscription)
            }
            Err(error) => {
                let name = js_sys::Reflect::get(&error, &JsValue::from_str("name"))
                    .ok()
                    .and_then(|n| n.as_string());
                Err(match name.as_deref() {
                    Some("NotAllowedError") => PushError::Denied,
                    Some("InvalidAccessError") => PushError::InvalidKey,
                    _ => PushError::Failed(message(error)),
                })
            }
        }
    }

    pub async fn subscription() -> Result<Option<PushSubscription>, PushError> {
        let registration = registration().await?;
        let manager = registration
            .push_manager()
            .map_err(|e| PushError::Failed(message(e)))?;
        match current(&manager).await? {
            Some(subscription) => read(&subscription).map(Some),
            None => Ok(None),
        }
    }

    pub async fn unsubscribe() -> Result<bool, PushError> {
        let registration = registration().await?;
        let manager = registration
            .push_manager()
            .map_err(|e| PushError::Failed(message(e)))?;
        let Some(subscription) = current(&manager).await? else {
            return Ok(false);
        };
        let promise = subscription
            .unsubscribe()
            .map_err(|e| PushError::Failed(message(e)))?;
        let done = settle(promise)
            .await
            .map_err(|e| PushError::Failed(message(e)))?;
        Ok(done.as_bool().unwrap_or(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A VAPID public key as `web-push generate-vapid-keys` prints one.
    const KEY: &str =
        "BEl62iUYgUivxIkv69yViEuiBIa-Ib9-SkvMeAtA3LFgDzkrxZJjSgSnfckjBJuBkr3qBUYIHBQFLXYp5Nksh8U";

    #[test]
    fn vapid_keys_decode_to_a_p256_point() {
        let bytes = decode_vapid_key(KEY).expect("a valid key");
        assert_eq!(bytes.len(), 65);
        assert_eq!(bytes[0], 4, "uncompressed");
        assert_eq!(&bytes[1..4], &[0x49, 0x7a, 0xda]);
        // Padding, standard base64's alphabet and spaces around it are taken too.
        let padded = format!(" {}= ", KEY.replace('-', "+").replace('_', "/"));
        assert_eq!(decode_vapid_key(&padded), Ok(bytes));
    }

    #[test]
    fn bad_vapid_keys_are_refused() {
        for key in ["", "not base64!", "AAAA", &KEY[..40], &format!("{KEY}AA")] {
            assert_eq!(decode_vapid_key(key), Err(PushError::InvalidKey), "{key:?}");
        }
    }

    #[test]
    fn base64url_round_numbers() {
        assert_eq!(decode_base64url("TWFu").as_deref(), Some(&b"Man"[..]));
        assert_eq!(decode_base64url("TWE").as_deref(), Some(&b"Ma"[..]));
        assert_eq!(decode_base64url("TQ==").as_deref(), Some(&b"M"[..]));
        assert_eq!(decode_base64url("T"), None, "one character is no byte");
    }

    #[test]
    fn natively_push_is_unsupported() {
        assert!(!is_supported());
        assert_eq!(permission(), Permission::Denied);
        let subscribed = futures::executor::block_on(subscribe(KEY));
        assert_eq!(subscribed, Err(PushError::Unsupported));
        assert_eq!(
            futures::executor::block_on(subscribe("bad")),
            Err(PushError::InvalidKey),
            "the key is checked first"
        );
        assert_eq!(
            futures::executor::block_on(request_permission()),
            Permission::Denied
        );
        assert_eq!(
            futures::executor::block_on(unsubscribe()),
            Err(PushError::Unsupported)
        );
    }
}
