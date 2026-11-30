//! Credential fields on the web (fork patch R45).
//!
//! A text field that says what it holds (a user name, an email address, a password, a
//! one-time code) is reported each frame as a credential field
//! ([`Window::paint_credential_field`](gpui::Window::paint_credential_field)). On the web
//! GPUI lays a real `<input>` with that purpose's `type` and `autocomplete` over the field,
//! in a `<form>` per form name, so browsers and password managers fill it, offer to save it
//! and generate passwords for it. The field stays the editor: what the real input changes on
//! its own (autofill, a paste, a soft keyboard) comes back here as the user's edit. Natively
//! nothing is reported and nothing changes.

use gpui::{App, Entity, Focusable as _, IntoElement, SharedString, Styled, Window, canvas};

pub use gpui::{CredentialInput, CredentialPurpose};

use super::TextEditState;

/// The form a credential field joins unless it names another: a sign-in's user name and
/// password must share one for a password manager to fill and save them together.
pub const DEFAULT_CREDENTIAL_FORM: &str = "default";

/// What a credential field holds and the form it belongs to (fork patch R45).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    /// What it holds, which picks the real input's `type` and `autocomplete`.
    pub purpose: CredentialPurpose,
    /// The form it belongs to: fields with the same form share a `<form>`.
    pub form: SharedString,
}

impl Credential {
    /// A credential field of `purpose` in the [default form](DEFAULT_CREDENTIAL_FORM).
    pub fn new(purpose: CredentialPurpose) -> Self {
        Credential {
            purpose,
            form: DEFAULT_CREDENTIAL_FORM.into(),
        }
    }

    /// The form it belongs to.
    pub fn form(mut self, form: impl Into<SharedString>) -> Self {
        self.form = form.into();
        self
    }
}

/// The credential purpose an HTML `autocomplete` value names, or `None` for every other
/// value (`off`, `name`, `street-address`...), which no browser fills as a credential.
///
/// The value is a list of tokens (an optional `section-*` name, `shipping` or `billing`,
/// a contact kind such as `work`, the field name, `webauthn`); the field name picks the
/// purpose: `username` (`email_field`: a user name that is an email address, as HTML's
/// `<input type="email" autocomplete="username">`), `email`, `current-password`,
/// `new-password` or `one-time-code`.
pub fn purpose_for_autocomplete(value: &str, email_field: bool) -> Option<CredentialPurpose> {
    value.split_ascii_whitespace().find_map(|token| {
        Some(match token.to_ascii_lowercase().as_str() {
            "username" if email_field => CredentialPurpose::EmailUsername,
            "username" => CredentialPurpose::Username,
            "email" => CredentialPurpose::Email,
            "current-password" => CredentialPurpose::CurrentPassword,
            "new-password" => CredentialPurpose::NewPassword,
            "one-time-code" => CredentialPurpose::OneTimeCode,
            _ => return None,
        })
    })
}

/// An element filling its parent (absolutely placed, so put it in the field's editable
/// area, [`text_editor`](super::text_editor)) that reports `state`'s field as a credential
/// field each frame it paints, named `label` where no accessibility node names it. What the
/// real input changes on its own is applied to `state` as the user's edit (one undo step,
/// reported through its `on_change`), then its selection.
///
/// Where the platform shows no DOM overlays
/// ([`dom_overlays_supported`](crate::platform::dom_overlays_supported)) leave it out: it
/// would report nothing there.
#[must_use]
pub fn credential_probe(
    state: &Entity<TextEditState>,
    credential: Credential,
    label: SharedString,
    disabled: bool,
) -> impl IntoElement {
    let state = state.clone();
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let field = credential_field(&state, &credential, label.clone(), disabled, cx);
            window.paint_credential_field(bounds, field);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The credential field `state` is this frame: its text, its selection in UTF-16 code units
/// and its focus handle, with what the real input changes going back to `state`.
pub fn credential_field(
    state: &Entity<TextEditState>,
    credential: &Credential,
    label: SharedString,
    disabled: bool,
    cx: &App,
) -> gpui::CredentialField {
    let s = state.read(cx);
    let buffer = s.buffer();
    let selection = buffer.range_to_utf16(&buffer.selection());
    let focus = s.focus_handle(cx);
    let value = SharedString::from(buffer.text().to_string());
    let target = state.downgrade();
    gpui::CredentialField::new(
        credential.purpose,
        focus,
        value,
        move |input: &CredentialInput, window: &mut Window, cx: &mut App| {
            if let Some(state) = target.upgrade() {
                state.update(cx, |s, cx| s.apply_credential_input(input, window, cx));
            }
        },
    )
    .form(credential.form.clone())
    .selection(selection)
    .label(label)
    .disabled(disabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autocomplete_values_name_their_purpose() {
        use CredentialPurpose::*;
        for (value, email, purpose) in [
            ("username", false, Some(Username)),
            ("username", true, Some(EmailUsername)),
            ("section-login username webauthn", true, Some(EmailUsername)),
            ("email", false, Some(Email)),
            ("work email", false, Some(Email)),
            ("current-password", false, Some(CurrentPassword)),
            ("Current-Password", false, Some(CurrentPassword)),
            ("new-password", false, Some(NewPassword)),
            ("one-time-code", false, Some(OneTimeCode)),
            ("off", false, None),
            ("name", true, None),
            ("", false, None),
        ] {
            assert_eq!(purpose_for_autocomplete(value, email), purpose, "{value:?}");
        }
    }
}
