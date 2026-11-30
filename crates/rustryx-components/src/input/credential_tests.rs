//! TextInput's credential fields (upstream `autoComplete`, fork patch R45): GPUI's test
//! platform records DOM overlays as the web shows them.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, CredentialInput, DomOverlay, DomOverlayEvent, DomOverlayKind, IntoElement,
    ParentElement, Render, SharedString, Styled, TestAppContext, VisualTestContext, Window, div,
    px,
};

use super::*;

struct Host(Rc<dyn Fn() -> AnyElement>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .p(px(20.))
            .child((self.0)())
    }
}

/// The values two fields store, a sign-in's email and password.
#[derive(Clone, Default)]
struct SignIn {
    email: Rc<RefCell<SharedString>>,
    password: Rc<RefCell<SharedString>>,
    changes: Rc<RefCell<Vec<String>>>,
}

impl SignIn {
    fn store(
        &self,
        field: fn(&SignIn) -> &Rc<RefCell<SharedString>>,
    ) -> impl Fn(SharedString, &mut Window, &mut gpui::App) + 'static {
        let this = self.clone();
        move |next, window, _| {
            this.changes.borrow_mut().push(next.to_string());
            *field(&this).borrow_mut() = next;
            window.refresh();
        }
    }
}

fn host(
    cx: &mut TestAppContext,
    build: impl Fn() -> AnyElement + 'static,
) -> &mut VisualTestContext {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
        rustryx_primitives::editing::init(cx);
    });
    let build = Rc::new(build);
    let (_, cx) = cx.add_window_view(move |_, _| Host(build.clone()));
    cx.run_until_parked();
    cx
}

fn sign_in_form<'a>(cx: &'a mut TestAppContext, model: &SignIn) -> &'a mut VisualTestContext {
    let model = model.clone();
    host(cx, move || {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                TextInput::new("email", "Email", model.email.borrow().clone())
                    .input_type(InputType::Email)
                    .auto_complete("username")
                    .credential_form("sign-in")
                    .width(px(300.))
                    .on_change(model.store(|m| &m.email)),
            )
            .child(
                TextInput::new("password", "Password", model.password.borrow().clone())
                    .input_type(InputType::Password)
                    .credential(CredentialPurpose::CurrentPassword)
                    .credential_form("sign-in")
                    .width(px(300.))
                    .on_change(model.store(|m| &m.password)),
            )
            .into_any_element()
    })
}

fn credential(
    overlay: &DomOverlay,
) -> (
    CredentialPurpose,
    SharedString,
    SharedString,
    std::ops::Range<usize>,
    Option<SharedString>,
    bool,
) {
    match &overlay.kind {
        DomOverlayKind::Credential {
            purpose,
            form,
            value,
            selection,
            label,
            disabled,
        } => (
            *purpose,
            form.clone(),
            value.clone(),
            selection.clone(),
            label.clone(),
            *disabled,
        ),
        other => panic!("not a credential field: {other:?}"),
    }
}

fn overlay_named<'a>(overlays: &'a [DomOverlay], label: &str) -> &'a DomOverlay {
    overlays
        .iter()
        .find(|o| credential(o).4.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no credential field named {label}: {overlays:?}"))
}

// autoComplete and `credential`: a sign-in's email and password reach the platform as
// credential fields of one form, each over its field's text box, with its text, purpose
// and name.
#[gpui::test]
fn a_sign_in_reports_its_credential_fields(cx: &mut TestAppContext) {
    let model = SignIn::default();
    *model.email.borrow_mut() = "ada@example.com".into();
    *model.password.borrow_mut() = "hunter2".into();
    let cx = sign_in_form(cx, &model);
    let overlays = cx.dom_overlays();
    assert_eq!(overlays.len(), 2, "{overlays:?}");
    let email = overlay_named(&overlays, "Email");
    let (purpose, form, value, selection, _, disabled) = credential(email);
    assert_eq!(
        purpose,
        CredentialPurpose::EmailUsername,
        "username in an email field"
    );
    assert_eq!(form, "sign-in");
    assert_eq!(value, "ada@example.com");
    assert_eq!(selection, 15..15, "the caret after the text");
    assert!(!disabled);
    let password = overlay_named(&overlays, "Password");
    let (purpose, form, value, ..) = credential(password);
    assert_eq!(purpose, CredentialPurpose::CurrentPassword);
    assert_eq!(form, "sign-in");
    assert_eq!(value, "hunter2", "the real input holds the password itself");
    // Each lies over its field's text box, inside the 300 px control, one under the other.
    for overlay in [email, password] {
        assert!(overlay.bounds.size.width > px(200.) && overlay.bounds.size.width < px(300.));
        assert!(overlay.bounds.size.height > px(10.) && overlay.bounds.size.height < px(40.));
        assert_eq!(overlay.clip, overlay.bounds, "nothing clips it");
        assert!(overlay.covered.is_empty(), "nothing covers it");
    }
    assert!(password.bounds.origin.y > email.bounds.origin.y);
}

// Autofill: what the browser or a password manager fills reaches the field as the user's
// edit (`on_change`), and its selection (UTF-16) follows; a focus from the real input focuses
// the field.
#[gpui::test]
fn autofill_reaches_on_change(cx: &mut TestAppContext) {
    let model = SignIn::default();
    let cx = sign_in_form(cx, &model);
    let id = overlay_named(&cx.dom_overlays(), "Password").id;
    assert!(cx.simulate_dom_overlay_event(DomOverlayEvent::Input {
        id,
        input: CredentialInput {
            value: "correct horse 🐎".into(),
            selection: 16..16,
        },
    }));
    cx.run_until_parked();
    assert_eq!(model.password.borrow().as_ref(), "correct horse 🐎");
    assert_eq!(*model.changes.borrow(), ["correct horse 🐎"]);
    let (_, _, value, selection, ..) = credential(overlay_named(&cx.dom_overlays(), "Password"));
    assert_eq!(
        value.as_ref(),
        "correct horse 🐎",
        "the new text goes back to the input"
    );
    assert_eq!(
        selection,
        16..16,
        "the caret in UTF-16 code units, after the emoji's pair"
    );

    // A selection alone changes no text.
    assert!(cx.simulate_dom_overlay_event(DomOverlayEvent::Input {
        id,
        input: CredentialInput {
            value: "correct horse 🐎".into(),
            selection: 0..7,
        },
    }));
    cx.run_until_parked();
    assert_eq!(model.changes.borrow().len(), 1);
    assert_eq!(
        credential(overlay_named(&cx.dom_overlays(), "Password")).3,
        0..7
    );

    assert!(!overlay_named(&cx.dom_overlays(), "Password").focused);
    assert!(cx.simulate_dom_overlay_event(DomOverlayEvent::Focus(id)));
    cx.run_until_parked();
    assert!(overlay_named(&cx.dom_overlays(), "Password").focused);
    assert!(!overlay_named(&cx.dom_overlays(), "Email").focused);
}

// Typing in the field goes to the real input (the field stays the editor).
#[gpui::test]
fn typing_updates_the_real_input(cx: &mut TestAppContext) {
    let model = SignIn::default();
    let cx = sign_in_form(cx, &model);
    let id = overlay_named(&cx.dom_overlays(), "Email").id;
    assert!(cx.simulate_dom_overlay_event(DomOverlayEvent::Focus(id)));
    cx.run_until_parked();
    cx.simulate_input("ada");
    cx.run_until_parked();
    assert_eq!(model.email.borrow().as_ref(), "ada");
    let (_, _, value, selection, ..) = credential(overlay_named(&cx.dom_overlays(), "Email"));
    assert_eq!(value.as_ref(), "ada");
    assert_eq!(selection, 3..3);
}

// Every purpose: the HTML values a browser fills, and none for the rest.
#[gpui::test]
fn autocomplete_values_pick_the_purpose(cx: &mut TestAppContext) {
    let cx = host(cx, || {
        let field = |id: &'static str, kind: InputType, value: &'static str| {
            TextInput::new(id, id, "")
                .input_type(kind)
                .auto_complete(value)
                .width(px(200.))
        };
        div()
            .flex()
            .flex_col()
            .child(field("user", InputType::Text, "username"))
            .child(field("contact", InputType::Email, "email"))
            .child(field("new", InputType::Password, "new-password"))
            .child(field("code", InputType::Text, "one-time-code"))
            .child(field("off", InputType::Text, "off"))
            .child(field("name", InputType::Text, "name"))
            .child(TextInput::new("plain", "plain", "").width(px(200.)))
            .into_any_element()
    });
    let overlays = cx.dom_overlays();
    let purposes: Vec<(String, CredentialPurpose, SharedString)> = overlays
        .iter()
        .map(|o| {
            let (purpose, form, _, _, label, _) = credential(o);
            (label.unwrap_or_default().to_string(), purpose, form)
        })
        .collect();
    assert_eq!(
        purposes,
        [
            (
                "user".to_string(),
                CredentialPurpose::Username,
                "default".into()
            ),
            (
                "contact".to_string(),
                CredentialPurpose::Email,
                "default".into()
            ),
            (
                "new".to_string(),
                CredentialPurpose::NewPassword,
                "default".into()
            ),
            (
                "code".to_string(),
                CredentialPurpose::OneTimeCode,
                "default".into()
            ),
        ],
        "off, name and a field without autoComplete are no credential fields"
    );
}

// A disabled field is a disabled input, and takes no autofill.
#[gpui::test]
fn a_disabled_credential_field_takes_nothing(cx: &mut TestAppContext) {
    let model = SignIn::default();
    let cx = host(cx, {
        let model = model.clone();
        move || {
            TextInput::new("password", "Password", model.password.borrow().clone())
                .input_type(InputType::Password)
                .auto_complete("current-password")
                .disabled(true)
                .on_change(model.store(|m| &m.password))
                .into_any_element()
        }
    });
    let overlay = cx.dom_overlays()[0].clone();
    assert!(credential(&overlay).5, "disabled");
    assert!(cx.simulate_dom_overlay_event(DomOverlayEvent::Input {
        id: overlay.id,
        input: CredentialInput {
            value: "x".into(),
            selection: 1..1,
        },
    }));
    cx.run_until_parked();
    assert!(model.changes.borrow().is_empty());
}

// Natively (no DOM overlays) nothing is reported: the field draws as it always has.
#[gpui::test]
fn natively_nothing_is_reported(cx: &mut TestAppContext) {
    cx.update(|cx| rustryx_primitives::set_dom_overlays_supported(Some(false), cx));
    let model = SignIn::default();
    let cx = sign_in_form(cx, &model);
    assert!(cx.dom_overlays().is_empty());
}
