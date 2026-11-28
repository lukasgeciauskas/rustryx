//! Upstream template `checkout-wizard` ("Checkout Wizard"): a four-step checkout (cart,
//! shipping, delivery, payment) under a clickable stepper whose steps carry icons and turn to
//! an error glyph when blocked, with per-step validation shown after a step is attempted,
//! promo codes, free-shipping and overnight rules, and an order summary beside the form (a
//! collapsed card above it when the host is 900 px or narrower) that ends in a confirmation.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{CheckboxInput, RadioList, RadioListItem};
use rustryx::components::collapsible::Collapsible;
use rustryx::components::containers::Card;
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::{
    FieldStatus, FieldStatusVariant, FormDirection, FormLayout, InputStatus, Optionality,
    StatusType,
};
use rustryx::components::icon::{Icon, IconColor, IconSize};
use rustryx::components::input::{NumberInput, TextArea, TextInput};
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeight, Orientation, SpacingStep, Stack, StackAlign,
    StackItem, StackItemSize, StackWrap,
};
use rustryx::components::media::Thumbnail;
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::stepper::{Step, StepIndicator, StepStatus, Stepper};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::theme::authoring::js::{is_js_whitespace, js_trim};

use super::container_width;
use super::icons::{icon, outline};
use super::kit::{selector_options, to_fixed};

/// Upstream `STEPS`: label and the indicator's icon.
const STEPS: [(&str, &str); 4] = [
    ("Cart", outline::CART),
    ("Shipping", outline::LOCATION),
    ("Delivery", outline::SHIPPING),
    ("Payment", outline::CREDIT_CARD),
];

/// Upstream `CART_ITEMS` entries (the photo's file in `template-assets`).
struct CartItem {
    id: &'static str,
    name: &'static str,
    variant: &'static str,
    price: f64,
    qty: u32,
    image: &'static str,
    limited: bool,
}

/// Upstream `CART_ITEMS`.
const CART_ITEMS: [CartItem; 3] = [
    CartItem {
        id: "mug",
        name: "Speckled Stoneware Mug",
        variant: "Hand-thrown · 12 oz",
        price: 78.,
        qty: 2,
        image: "light-product-1.png",
        limited: false,
    },
    CartItem {
        id: "plate",
        name: "Stoneware Dinner Plate",
        variant: "Reactive glaze · 10 in",
        price: 72.,
        qty: 1,
        image: "light-product-4.png",
        limited: false,
    },
    CartItem {
        id: "bowl",
        name: "Cereal Bowl",
        variant: "Speckled clay · 6 in",
        price: 80.,
        qty: 1,
        image: "light-product-5.png",
        limited: true,
    },
];

/// Upstream `COUNTRIES`.
const COUNTRIES: [(&str, &str); 3] = [
    ("us", "United States"),
    ("ca", "Canada"),
    ("uk", "United Kingdom"),
];

/// Upstream `US_STATES`.
const US_STATES: [&str; 7] = [
    "California",
    "Illinois",
    "Massachusetts",
    "New York",
    "Oregon",
    "Texas",
    "Washington",
];

/// Upstream `DELIVERY_OPTIONS`: value, label, window and price.
const DELIVERY_OPTIONS: [(&str, &str, &str, f64); 3] = [
    ("standard", "Standard", "3–7 business days", 4.95),
    ("expedited", "Expedited", "1–2 business days", 9.95),
    ("overnight", "Overnight", "Next business day by 5pm", 24.95),
];

/// Upstream `PROMOS`: code, label and rate.
const PROMOS: [(&str, &str, f64); 2] = [
    ("WELCOME10", "WELCOME10 \u{b7} 10% off", 0.1),
    ("CLAY20", "CLAY20 \u{b7} 20% off", 0.2),
];

/// Upstream `TAX_RATE`, `FREE_SHIPPING_THRESHOLD` and `NARROW_HOST_WIDTH`.
const TAX_RATE: f64 = 0.08;
const FREE_SHIPPING_THRESHOLD: f64 = 300.;
const NARROW_HOST_WIDTH: f32 = 900.;

/// Upstream `money`.
fn money(n: f64) -> String {
    format!("${}", to_fixed(n, 2))
}

/// Upstream `blockedMessage`.
fn blocked_message(count: usize) -> String {
    if count == 1 {
        "One problem above needs fixing first.".into()
    } else {
        format!("{count} problems above need fixing first.")
    }
}

fn digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// Upstream `EMAIL_PATTERN`, `/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/`.
fn is_email(s: &str) -> bool {
    if s.chars().any(is_js_whitespace) {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') {
        return false;
    }
    // A dot after at least one character, with at least two after it.
    let chars: Vec<char> = domain.chars().collect();
    chars
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, c)| **c == '.')
        .is_some_and(|(i, _)| chars.len() - i > 2)
}

/// Upstream's US `ZIP code` pattern, `/^\d{5}(?:-\d{4})?$/`.
fn is_us_zip(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let five = c.len() >= 5 && c[..5].iter().all(|c| digit(*c));
    five && (c.len() == 5 || (c.len() == 10 && c[5] == '-' && c[6..].iter().all(|c| digit(*c))))
}

/// Upstream's Canadian postal code pattern (case-insensitive).
fn is_ca_postal(s: &str) -> bool {
    let first =
        |c: char| "ABCEGHJKLMNPRSTVXY".contains(c.to_ascii_uppercase()) && c.is_ascii_alphabetic();
    let later = |c: char| {
        "ABCEGHJKLMNPRSTVWXYZ".contains(c.to_ascii_uppercase()) && c.is_ascii_alphabetic()
    };
    let c: Vec<char> = s.chars().collect();
    let tail = |r: &[char]| r.len() == 3 && digit(r[0]) && later(r[1]) && digit(r[2]);
    c.len() >= 6
        && first(c[0])
        && digit(c[1])
        && later(c[2])
        && (tail(&c[3..]) || ((c[3] == ' ' || c[3] == '-') && tail(&c[4..])))
}

/// Upstream's UK postcode pattern (case-insensitive),
/// `/^(?:GIR\s?0AA|[A-Z]{1,2}\d[A-Z\d]?\s*\d[A-Z]{2})$/i`.
fn is_uk_postal(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let letter = |c: char| c.is_ascii_alphabetic();
    let upper: String = c.iter().map(|c| c.to_ascii_uppercase()).collect();
    if upper == "GIR0AA"
        || (c.len() == 7
            && upper.starts_with("GIR")
            && upper.ends_with("0AA")
            && is_js_whitespace(c[3]))
    {
        return true;
    }
    // [A-Z]{1,2} \d [A-Z\d]? \s* \d [A-Z]{2}, trying each way the optional parts fit.
    let rest = |from: usize| -> bool {
        let mut i = from;
        while i < c.len() && is_js_whitespace(c[i]) {
            i += 1;
        }
        c.len() == i + 3 && digit(c[i]) && letter(c[i + 1]) && letter(c[i + 2])
    };
    (1..=2).any(|letters| {
        c.len() > letters
            && c[..letters].iter().all(|c| letter(*c))
            && digit(c[letters])
            && (rest(letters + 1)
                || (c.len() > letters + 1
                    && (letter(c[letters + 1]) || digit(c[letters + 1]))
                    && rest(letters + 2)))
    })
}

/// Upstream's expiry pattern, `/^\d{2}\s?\/\s?\d{2}$/`.
fn is_expiry(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    if c.len() < 5 || !digit(c[0]) || !digit(c[1]) {
        return false;
    }
    let mut i = 2;
    if is_js_whitespace(c[i]) {
        i += 1;
    }
    if c.get(i) != Some(&'/') {
        return false;
    }
    i += 1;
    if c.get(i).is_some_and(|c| is_js_whitespace(*c)) {
        i += 1;
    }
    c.len() == i + 2 && digit(c[i]) && digit(c[i + 1])
}

/// Upstream's CVC pattern, `/^\d{3,4}$/`.
fn is_cvc(s: &str) -> bool {
    (3..=4).contains(&s.chars().count()) && s.chars().all(digit)
}

/// `cardNumber.replace(/\s/g, '').length`, in UTF-16 units.
fn card_digits_len(s: &str) -> usize {
    s.chars()
        .filter(|c| !is_js_whitespace(*c))
        .map(char::len_utf16)
        .sum()
}

/// Upstream `POSTAL_CODE_RULES`: label, placeholder, test and error.
fn postal_rule(country: &str) -> (&'static str, &'static str, fn(&str) -> bool, &'static str) {
    match country {
        "ca" => (
            "Postal code",
            "K1A 0B1",
            is_ca_postal,
            "Enter a Canadian postal code, for example K1A 0B1.",
        ),
        "uk" => (
            "Postcode",
            "SW1A 1AA",
            is_uk_postal,
            "Enter a UK postcode, for example SW1A 1AA.",
        ),
        _ => (
            "ZIP code",
            "10001",
            is_us_zip,
            "Enter a 5-digit ZIP code, with an optional 4-digit suffix.",
        ),
    }
}

/// The checkout's state.
pub struct CheckoutWizard {
    step: usize,
    attempted: [bool; 4],
    complete: bool,
    quantities: [f64; 3],
    promo_input: SharedString,
    promo_was_checked: bool,
    applied_promo: Option<usize>,
    email: SharedString,
    first_name: SharedString,
    last_name: SharedString,
    address: SharedString,
    apartment: SharedString,
    city: SharedString,
    state: SharedString,
    postal_code: SharedString,
    country: SharedString,
    delivery: SharedString,
    delivery_note: SharedString,
    gift: bool,
    card_number: SharedString,
    card_name: SharedString,
    expiry: SharedString,
    cvc: SharedString,
    billing_matches: bool,
}

/// What the summary shows (upstream's derived totals).
struct Totals {
    subtotal: f64,
    discount: f64,
    shipping: f64,
    tax: f64,
    total: f64,
    item_count: u32,
}

impl CheckoutWizard {
    fn new() -> Self {
        CheckoutWizard {
            step: 0,
            attempted: [false; 4],
            complete: false,
            quantities: CART_ITEMS.map(|i| f64::from(i.qty)),
            promo_input: SharedString::default(),
            promo_was_checked: false,
            applied_promo: None,
            email: SharedString::default(),
            first_name: SharedString::default(),
            last_name: SharedString::default(),
            address: SharedString::default(),
            apartment: SharedString::default(),
            city: SharedString::default(),
            state: SharedString::default(),
            postal_code: SharedString::default(),
            country: "us".into(),
            delivery: "standard".into(),
            delivery_note: SharedString::default(),
            gift: false,
            card_number: SharedString::default(),
            card_name: SharedString::default(),
            expiry: SharedString::default(),
            cvc: SharedString::default(),
            billing_matches: true,
        }
    }

    /// The items still in the cart, with their quantities.
    fn items(&self) -> Vec<(&'static CartItem, f64)> {
        CART_ITEMS
            .iter()
            .zip(self.quantities)
            .filter(|(_, q)| *q > 0.)
            .collect()
    }

    fn delivery_option(&self) -> (&'static str, &'static str, &'static str, f64) {
        DELIVERY_OPTIONS
            .iter()
            .find(|o| o.0 == self.delivery.as_ref())
            .copied()
            .unwrap_or(DELIVERY_OPTIONS[0])
    }

    fn totals(&self) -> Totals {
        let items = self.items();
        let subtotal: f64 = items.iter().map(|(i, q)| i.price * q).sum();
        let discount = self.applied_promo.map_or(0., |p| subtotal * PROMOS[p].2);
        let shipping =
            if subtotal - discount >= FREE_SHIPPING_THRESHOLD && self.delivery == "standard" {
                0.
            } else {
                self.delivery_option().3
            };
        let tax = (subtotal - discount) * TAX_RATE;
        Totals {
            subtotal,
            discount,
            shipping,
            tax,
            total: subtotal - discount + shipping + tax,
            item_count: items.iter().map(|(_, q)| *q as u32).sum(),
        }
    }

    /// Upstream `errorsByStep`: each step's field errors, in field order.
    fn errors(&self, step: usize) -> Vec<(&'static str, &'static str)> {
        let mut e = Vec::new();
        match step {
            0 if self.items().is_empty() => e.push(("items", "Your cart is empty.")),
            1 => {
                if !is_email(&self.email) {
                    e.push(("email", "Enter an email address for order updates."));
                }
                for (key, value) in [
                    ("firstName", &self.first_name),
                    ("lastName", &self.last_name),
                    ("address", &self.address),
                    ("city", &self.city),
                ] {
                    if js_trim(value).is_empty() {
                        e.push((key, "Required"));
                    }
                }
                if self.country == "us" && self.state.is_empty() {
                    e.push(("state", "Required"));
                }
                let (_, _, test, error) = postal_rule(&self.country);
                if !test(js_trim(&self.postal_code)) {
                    e.push(("postalCode", error));
                }
            }
            2 if self.delivery == "overnight" && self.country != "us" => e.push((
                "delivery",
                "Overnight delivery is only available in the US.",
            )),
            3 => {
                if card_digits_len(&self.card_number) < 15 {
                    e.push(("cardNumber", "Enter the full card number."));
                }
                if js_trim(&self.card_name).is_empty() {
                    e.push(("cardName", "Enter the name printed on the card."));
                }
                if !is_expiry(js_trim(&self.expiry)) {
                    e.push(("expiry", "Use MM/YY."));
                }
                if !is_cvc(js_trim(&self.cvc)) {
                    e.push(("cvc", "3 or 4 digits."));
                }
            }
            _ => {}
        }
        e
    }

    /// Upstream `shownErrors`: a step's errors once it has been attempted.
    fn shown_errors(&self, step: usize) -> Vec<(&'static str, &'static str)> {
        if self.attempted[step] {
            self.errors(step)
        } else {
            Vec::new()
        }
    }

    fn error_status(&self, field: &str) -> Option<InputStatus> {
        self.shown_errors(self.step)
            .into_iter()
            .find(|(f, _)| *f == field)
            .map(|(_, m)| InputStatus::error(m))
    }

    /// Upstream `goNext`.
    fn go_next(&mut self) {
        self.attempted[self.step] = true;
        if !self.errors(self.step).is_empty() {
            return;
        }
        if self.step == STEPS.len() - 1 {
            self.complete = true;
        } else {
            self.step += 1;
        }
    }

    /// Upstream `goTo`: back freely; forward through every step between, stopping on the
    /// first that has errors.
    fn go_to(&mut self, index: usize) {
        if index <= self.step {
            self.step = index;
            return;
        }
        for candidate in self.step..index {
            self.attempted[candidate] = true;
            if !self.errors(candidate).is_empty() {
                self.step = candidate;
                return;
            }
        }
        self.step = index;
    }

    /// Upstream `applyPromo`.
    fn apply_promo(&mut self) {
        let code = js_trim(&self.promo_input).to_uppercase();
        self.promo_was_checked = !code.is_empty();
        self.applied_promo = PROMOS.iter().position(|p| p.0 == code);
    }

    /// A text field bound to a state field.
    fn text(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        value: &SharedString,
        set: fn(&mut Self, SharedString),
        cx: &mut Context<Self>,
    ) -> TextInput {
        let this = cx.entity();
        TextInput::new(id, label, value.clone()).on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                set(s, v);
                cx.notify();
            })
        })
    }

    fn summary_body(&self, totals: &Totals) -> AnyElement {
        let promo = self.applied_promo.map(|p| PROMOS[p]);
        let line = |label: SharedString, value: String| {
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Center)
                .child(
                    Text::new(label)
                        .text_type(TextType::Body)
                        .color(TextColor::Secondary),
                )
                .child(Text::new(value).text_type(TextType::Body))
        };
        let net = totals.subtotal - totals.discount;
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .children(self.items().into_iter().map(|(item, qty)| {
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Start)
                            .child(
                                Thumbnail::new(ElementId::Name(
                                    format!("checkout-summary-thumb-{}", item.id).into(),
                                ))
                                .src(format!("template-assets/{}", item.image))
                                .alt(item.name),
                            )
                            .child(
                                StackItem::new().size(StackItemSize::Fill).child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S0_5)
                                        .child(
                                            Stack::horizontal()
                                                .gap(SpacingStep::S2)
                                                .h_align(StackAlign::Between)
                                                .v_align(StackAlign::Start)
                                                .child(
                                                    Text::new(item.name)
                                                        .text_type(TextType::Body)
                                                        .weight(TextWeight::Medium),
                                                )
                                                .child(
                                                    Text::new(money(item.price * qty))
                                                        .text_type(TextType::Body)
                                                        .weight(TextWeight::Bold),
                                                ),
                                        )
                                        .child(
                                            Text::new(format!(
                                                "{} \u{b7} Qty {}",
                                                item.variant, qty as u32
                                            ))
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary),
                                        ),
                                ),
                            )
                    })),
            )
            .child(Divider::new())
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(line("Subtotal".into(), money(totals.subtotal)))
                    .children(
                        promo.map(|p| {
                            line(p.1.into(), format!("\u{2212}{}", money(totals.discount)))
                        }),
                    )
                    .child(line(
                        format!("{} delivery", self.delivery_option().1).into(),
                        if totals.shipping == 0. {
                            "Free".into()
                        } else {
                            money(totals.shipping)
                        },
                    ))
                    .child(line("Estimated tax".into(), money(totals.tax)))
                    .child(Divider::new())
                    .child(
                        Stack::horizontal()
                            .h_align(StackAlign::Between)
                            .v_align(StackAlign::Center)
                            .child(
                                Text::new("Total")
                                    .text_type(TextType::Large)
                                    .weight(TextWeight::Bold),
                            )
                            .child(
                                Text::new(money(totals.total))
                                    .text_type(TextType::Large)
                                    .weight(TextWeight::Bold),
                            ),
                    ),
            )
            .when(net < FREE_SHIPPING_THRESHOLD, |el| {
                el.child(
                    Banner::new(
                        "checkout-free-shipping",
                        BannerStatus::Info,
                        format!(
                            "{} away from free standard shipping",
                            money(FREE_SHIPPING_THRESHOLD - net)
                        ),
                    )
                    .icon(icon(outline::SHIPPING).size(IconSize::Sm)),
                )
            })
            .into_any_element()
    }

    /// Upstream `summaryCard`: titled beside the form, a collapsed card above it.
    fn summary_card(&self, narrow: bool, totals: &Totals) -> AnyElement {
        let body = self.summary_body(totals);
        Card::new()
            .padding(SpacingStep::S5)
            .child(if narrow {
                Collapsible::new(
                    "checkout-summary",
                    format!("Order summary \u{b7} {}", money(totals.total)),
                )
                .default_open(false)
                .child(
                    Stack::vertical()
                        .padding_block_start(SpacingStep::S3)
                        .child(body),
                )
                .into_any_element()
            } else {
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .h_align(StackAlign::Between)
                            .child(Text::new("Order summary").text_type(TextType::Label))
                            .child(
                                Badge::new(format!(
                                    "{} {}",
                                    totals.item_count,
                                    if totals.item_count == 1 {
                                        "item"
                                    } else {
                                        "items"
                                    }
                                ))
                                .variant(BadgeVariant::Neutral),
                            ),
                    )
                    .child(body)
                    .into_any_element()
            })
            .into_any_element()
    }

    /// The cart step.
    fn cart_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let errors = self.shown_errors(0);
        let this = cx.entity();
        let promo_status = if let Some(p) = self.applied_promo {
            Some(InputStatus::success(format!("{} applied.", PROMOS[p].1)))
        } else if !js_trim(&self.promo_input).is_empty() {
            Some(InputStatus::warning(if self.promo_was_checked {
                "That promo code is not valid."
            } else {
                "Press Apply to check this code."
            }))
        } else {
            None
        };
        let mut promo = TextInput::new("checkout-promo", "Promo code", self.promo_input.clone())
            .placeholder("WELCOME10")
            .on_change({
                let this = this.clone();
                move |v, _, cx| {
                    this.update(cx, |s, cx| {
                        // Upstream `handlePromoInputChange`.
                        s.promo_input = v;
                        s.promo_was_checked = false;
                        s.applied_promo = None;
                        cx.notify();
                    })
                }
            });
        if let Some(status) = promo_status {
            promo = promo.status(status);
        }
        Stack::vertical()
            .gap(SpacingStep::S5)
            .child(Heading::new(HeadingLevel::H2, "Review your cart"))
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .children(self.items().into_iter().map(|(item, qty)| {
                        let index = CART_ITEMS.iter().position(|i| i.id == item.id).unwrap_or(0);
                        let (set, remove) = (this.clone(), this.clone());
                        Stack::vertical()
                            .gap(SpacingStep::S3)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S4)
                                    .v_align(StackAlign::Start)
                                    .wrap(StackWrap::Wrap)
                                    .child(
                                        Thumbnail::new(ElementId::Name(
                                            format!("checkout-cart-thumb-{}", item.id).into(),
                                        ))
                                        .src(format!("template-assets/{}", item.image))
                                        .alt(item.name),
                                    )
                                    .child(
                                        StackItem::new().size(StackItemSize::Fill).child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S1)
                                                .child(
                                                    Stack::horizontal()
                                                        .gap(SpacingStep::S2)
                                                        .h_align(StackAlign::Between)
                                                        .v_align(StackAlign::Start)
                                                        .child(
                                                            Stack::horizontal()
                                                                .gap(SpacingStep::S2)
                                                                .v_align(StackAlign::Center)
                                                                .wrap(StackWrap::Wrap)
                                                                .child(
                                                                    Text::new(item.name)
                                                                        .text_type(TextType::Body)
                                                                        .weight(TextWeight::Medium),
                                                                )
                                                                .when(item.limited, |el| {
                                                                    el.child(
                                                                        Badge::new("Limited")
                                                                            .variant(
                                                                                BadgeVariant::Green,
                                                                            ),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            Text::new(money(item.price * qty))
                                                                .text_type(TextType::Body)
                                                                .weight(TextWeight::Bold),
                                                        ),
                                                )
                                                .child(
                                                    Text::new(format!(
                                                        "{} \u{b7} {} each",
                                                        item.variant,
                                                        money(item.price)
                                                    ))
                                                    .text_type(TextType::Supporting)
                                                    .color(TextColor::Secondary),
                                                )
                                                .child(
                                                    Stack::horizontal()
                                                        .gap(SpacingStep::S2)
                                                        .v_align(StackAlign::Center)
                                                        // Steppers on: a quantity is adjusted far more often
                                                        // than typed; sized for two digits and the steppers.
                                                        .child(
                                                            NumberInput::new(
                                                                ElementId::Name(
                                                                    format!(
                                                                        "checkout-qty-{}",
                                                                        item.id
                                                                    )
                                                                    .into(),
                                                                ),
                                                                format!(
                                                                    "Quantity of {}",
                                                                    item.name
                                                                ),
                                                                Some(qty),
                                                            )
                                                            .label_hidden(true)
                                                            .on_change(move |v, _, cx| {
                                                                set.update(cx, |s, cx| {
                                                                    s.quantities[index] =
                                                                        v.unwrap_or(0.);
                                                                    cx.notify();
                                                                })
                                                            })
                                                            .min(0.)
                                                            .max(10.)
                                                            .integer_only(true)
                                                            .number_steppers(true)
                                                            .width(px(96.)),
                                                        )
                                                        .child(
                                                            Button::new(
                                                                ElementId::Name(
                                                                    format!(
                                                                        "checkout-remove-{}",
                                                                        item.id
                                                                    )
                                                                    .into(),
                                                                ),
                                                                "Remove",
                                                            )
                                                            .variant(ButtonVariant::Ghost)
                                                            .on_click(move |_, _, cx| {
                                                                remove.update(cx, |s, cx| {
                                                                    s.quantities[index] = 0.;
                                                                    cx.notify();
                                                                })
                                                            }),
                                                        ),
                                                ),
                                        ),
                                    ),
                            )
                            .child(Divider::new())
                    })),
            )
            .children(errors.iter().find(|(f, _)| *f == "items").map(|(_, m)| {
                FieldStatus::new("checkout-cart-error", StatusType::Error, *m)
                    .variant(FieldStatusVariant::Detached)
            }))
            // The button sits on the input's line, so the row does not step when the
            // status appears under the field.
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::End)
                    .child(StackItem::new().size(StackItemSize::Fill).child(promo))
                    .child(
                        StackItem::new().size(StackItemSize::Static).child(
                            Button::new("checkout-apply", "Apply")
                                .variant(ButtonVariant::Secondary)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.apply_promo();
                                        cx.notify();
                                    })
                                }),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// The shipping step.
    fn shipping_step(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let direction = if narrow {
            FormDirection::Vertical
        } else {
            FormDirection::Horizontal
        };
        let (postal_label, postal_placeholder, _, _) = postal_rule(&self.country);
        let with_status = |input: TextInput, field: &str| match self.error_status(field) {
            Some(s) => input.status(s),
            None => input,
        };
        let this = cx.entity();
        let mut state = Selector::new(
            "checkout-state",
            "State",
            US_STATES
                .iter()
                .map(|s| SelectorOptionData::from(*s))
                .collect::<Vec<_>>(),
        )
        .placeholder("Select state")
        .search(true)
        .value((!self.state.is_empty()).then(|| self.state.clone()))
        .on_change({
            let this = this.clone();
            move |v, _, cx| {
                this.update(cx, |s, cx| {
                    s.state = v.unwrap_or_default();
                    cx.notify();
                })
            }
        });
        if let Some(status) = self.error_status("state") {
            state = state.status(status);
        }
        Stack::vertical()
            .gap(SpacingStep::S5)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(Heading::new(HeadingLevel::H2, "Where should it go?"))
                    .child(
                        Text::new("Delivery options and tax are calculated from this address.")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    ),
            )
            // A checkout asks for everything, so the line you can skip is the one marked.
            .child(
                FormLayout::new("checkout-address")
                    .optionality(Optionality::Required)
                    .child(with_status(
                        self.text(
                            "checkout-email",
                            "Email",
                            &self.email,
                            |s, v| s.email = v,
                            cx,
                        )
                        .placeholder("you@example.com")
                        .description("Order confirmation and tracking go here."),
                        "email",
                    ))
                    .child(
                        FormLayout::new("checkout-name")
                            .direction(direction)
                            .optionality(Optionality::Required)
                            .child(with_status(
                                self.text(
                                    "checkout-first-name",
                                    "First name",
                                    &self.first_name,
                                    |s, v| s.first_name = v,
                                    cx,
                                ),
                                "firstName",
                            ))
                            .child(with_status(
                                self.text(
                                    "checkout-last-name",
                                    "Last name",
                                    &self.last_name,
                                    |s, v| s.last_name = v,
                                    cx,
                                ),
                                "lastName",
                            )),
                    )
                    .child(
                        Selector::new("checkout-country", "Country", selector_options(&COUNTRIES))
                            .value(Some(self.country.clone()))
                            .on_change(move |v, _, cx| {
                                if let Some(v) = v {
                                    this.update(cx, |s, cx| {
                                        s.country = v;
                                        cx.notify();
                                    })
                                }
                            }),
                    )
                    .child(with_status(
                        self.text(
                            "checkout-address-line",
                            "Street address",
                            &self.address,
                            |s, v| s.address = v,
                            cx,
                        )
                        .placeholder("123 Main Street"),
                        "address",
                    ))
                    .child(
                        self.text(
                            "checkout-apartment",
                            "Apartment, suite, etc.",
                            &self.apartment,
                            |s, v| s.apartment = v,
                            cx,
                        )
                        .optional(true),
                    )
                    .child(
                        FormLayout::new("checkout-city")
                            .direction(direction)
                            .optionality(Optionality::Required)
                            .child(with_status(
                                self.text(
                                    "checkout-city-line",
                                    "City",
                                    &self.city,
                                    |s, v| s.city = v,
                                    cx,
                                ),
                                "city",
                            ))
                            .when(self.country == "us", |el| el.child(state))
                            .child(with_status(
                                self.text(
                                    "checkout-postal",
                                    postal_label,
                                    &self.postal_code,
                                    |s, v| s.postal_code = v,
                                    cx,
                                )
                                .placeholder(postal_placeholder),
                                "postalCode",
                            )),
                    ),
            )
            .into_any_element()
    }

    /// The delivery step.
    fn delivery_step(&self, totals: &Totals, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let free = totals.subtotal - totals.discount >= FREE_SHIPPING_THRESHOLD;
        let mut delivery = RadioList::new(
            "checkout-delivery",
            "Delivery method",
            self.delivery.clone(),
        )
        .on_change({
            let this = this.clone();
            move |v, _, cx| {
                this.update(cx, |s, cx| {
                    s.delivery = v;
                    cx.notify();
                })
            }
        })
        .items(
            DELIVERY_OPTIONS
                .iter()
                .map(|(value, label, window, price)| {
                    let is_free = *value == "standard" && free;
                    RadioListItem::new(*value, *label)
                        .description(*window)
                        .end_content(
                            Text::new(if is_free {
                                "Free".into()
                            } else {
                                money(*price)
                            })
                            .text_type(TextType::Body)
                            .weight(TextWeight::Medium),
                        )
                }),
        );
        if let Some(status) = self.error_status("delivery") {
            delivery = delivery.status(status);
        }
        let gift = self.gift;
        Stack::vertical()
            .gap(SpacingStep::S5)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(Heading::new(HeadingLevel::H2, "How fast do you need it?"))
                    .child(
                        Text::new("Estimates run from the day the order ships, usually 1\u{2013}3 business days after you place it.")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    ),
            )
            .child(
                FormLayout::new("checkout-delivery-form")
                    .optionality(Optionality::Required)
                    .child(delivery)
                    .child(Divider::new())
                    .child({
                        let this = this.clone();
                        CheckboxInput::new("checkout-gift", "This is a gift", gift).on_change(move |v, _, cx| this.update(cx, |s, cx| {
                            s.gift = v;
                            cx.notify();
                        }))
                    })
                    .child(
                        TextArea::new("checkout-note", if gift { "Gift message" } else { "Delivery instructions" }, self.delivery_note.clone())
                            .optional(true)
                            .rows(3)
                            .max_length(240)
                            .placeholder(if gift {
                                "Happy birthday \u{2014} hope these get plenty of use."
                            } else {
                                "Leave with the neighbour at number 14."
                            })
                            .description(if gift {
                                "Printed on a card. Prices are left off the packing slip."
                            } else {
                                "Passed to the carrier where they support it."
                            })
                            .on_change(move |v, _, cx| this.update(cx, |s, cx| {
                                s.delivery_note = v;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// The payment step.
    fn payment_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let with_status = |input: TextInput, field: &str| match self.error_status(field) {
            Some(s) => input.status(s),
            None => input,
        };
        let this = cx.entity();
        Stack::vertical()
            .gap(SpacingStep::S5)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(Heading::new(HeadingLevel::H2, "Payment"))
                    .child(
                        Text::new("This template validates payment details and completes locally. No card is charged.")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    ),
            )
            .child(
                FormLayout::new("checkout-payment")
                    .optionality(Optionality::Required)
                    .child(with_status(
                        self.text("checkout-card", "Card number", &self.card_number, |s, v| s.card_number = v, cx)
                            .placeholder("4242 4242 4242 4242")
                            .start_icon(icon(outline::LOCK)),
                        "cardNumber",
                    ))
                    .child(with_status(self.text("checkout-card-name", "Name on card", &self.card_name, |s, v| s.card_name = v, cx), "cardName"))
                    // Short fixed-length values stay short: sized, not divided.
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S4)
                            .wrap(StackWrap::Wrap)
                            .child(with_status(self.text("checkout-expiry", "Expiry", &self.expiry, |s, v| s.expiry = v, cx).width(px(140.)).placeholder("MM/YY"), "expiry"))
                            .child(with_status(
                                self.text("checkout-cvc", "CVC", &self.cvc, |s, v| s.cvc = v, cx)
                                    .width(px(140.))
                                    .placeholder("123")
                                    .label_tooltip("Three digits on the back of the card, or four on the front for American Express."),
                                "cvc",
                            )),
                    )
                    .child(Divider::new())
                    .child(
                        CheckboxInput::new("checkout-billing", "Billing address matches the shipping address", self.billing_matches)
                            .on_change(move |v, _, cx| this.update(cx, |s, cx| {
                                s.billing_matches = v;
                                cx.notify();
                            })),
                    )
                    .when(!self.billing_matches, |el| {
                        el.child(
                            Banner::new("checkout-billing-note", BannerStatus::Info, "Connect a billing-address step")
                                .description("This local example does not collect a separate billing address or send payment. Add that flow with your payment provider."),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for CheckoutWizard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The host is measured, not the viewport: an embedded preview narrows too.
        let (width, probe) = container_width("checkout-wizard-host", window, cx);
        let narrow = width.is_some_and(|w| w <= NARROW_HOST_WIDTH);
        let totals = self.totals();
        let this = cx.entity();
        let last = self.step == STEPS.len() - 1;
        let current_errors = self.shown_errors(self.step).len();
        let progress = Stepper::new("checkout-progress", self.step)
            .orientation(Orientation::Horizontal)
            .label("Checkout progress")
            .on_step_click({
                let this = this.clone();
                move |index, _, cx| {
                    this.update(cx, |s, cx| {
                        s.go_to(index);
                        cx.notify();
                    })
                }
            })
            .steps(STEPS.iter().enumerate().map(|(i, (label, glyph))| {
                // The step's own icon, or the error glyph while it is blocked; left
                // uncolored so the status tints it.
                let error = !self.shown_errors(i).is_empty();
                let step = Step::new(*label).indicator(StepIndicator::Custom(
                    (if error {
                        Icon::new("error")
                    } else {
                        icon(glyph)
                    })
                    .size(IconSize::Sm)
                    .into_any_element(),
                ));
                if error {
                    step.status(StepStatus::Error)
                } else {
                    step
                }
            }));
        let actions = Stack::vertical()
            .gap(SpacingStep::S3)
            .h_align(StackAlign::Start)
            .when(current_errors > 0, |el| {
                el.child(
                    FieldStatus::new(
                        "checkout-blocked",
                        StatusType::Error,
                        blocked_message(current_errors),
                    )
                    .variant(FieldStatusVariant::Detached),
                )
            })
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .w_full()
                    .child(
                        Button::new(
                            "checkout-back",
                            if self.step == 0 {
                                "Continue shopping"
                            } else {
                                "Back"
                            },
                        )
                        .variant(ButtonVariant::Secondary)
                        .on_click({
                            let this = this.clone();
                            move |_, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.step = s.step.saturating_sub(1);
                                    cx.notify();
                                })
                            }
                        }),
                    )
                    .child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Button::new(
                                "checkout-next",
                                if last {
                                    format!("Pay {}", money(totals.total))
                                } else {
                                    "Continue".into()
                                },
                            )
                            .variant(ButtonVariant::Primary)
                            .width(relative(1.))
                            .on_click(move |_, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.go_next();
                                    cx.notify();
                                })
                            }),
                        ),
                    ),
            );
        let body = if self.complete {
            None
        } else {
            Some(match self.step {
                0 => self.cart_step(cx),
                1 => self.shipping_step(narrow, cx),
                2 => self.delivery_step(&totals, cx),
                _ => self.payment_step(cx),
            })
        };
        let form_column = StackItem::new()
            .size(StackItemSize::Fill)
            .when(!narrow, |el| el.flex_basis(px(0.)).min_w(px(480.)))
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S6)
                    .child(if self.complete {
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(Banner::new("checkout-confirmed", BannerStatus::Success, "Order confirmed").description(format!(
                                "This local example completed an order for {}. No payment was sent.",
                                money(totals.total)
                            )))
                            .child(Heading::new(HeadingLevel::H2, "Thanks for your order"))
                            .child(
                                Text::new("The completion is stored in this page's component state so the template ends in a real, reviewable outcome.")
                                    .text_type(TextType::Body)
                                    .color(TextColor::Secondary),
                            )
                            .into_any_element()
                    } else {
                        progress.into_any_element()
                    })
                    .children(body)
                    .when(!self.complete, |el| el.child(actions)),
            );
        let summary = self.summary_card(narrow, &totals);
        // Stacked, the summary comes first; beside the form it keeps 360 px (upstream's
        // `position: sticky` column scrolls with the page here).
        let columns = if narrow {
            Stack::vertical()
                .child(StackItem::new().child(summary))
                .child(form_column)
        } else {
            Stack::horizontal()
                .wrap(StackWrap::Wrap)
                .child(form_column)
                .child(
                    StackItem::new()
                        .w(px(360.))
                        .max_w(relative(1.))
                        .flex_none()
                        .self_start()
                        .child(summary),
                )
        }
        .gap(SpacingStep::S6)
        .v_align(StackAlign::Start);
        Layout::new()
            .height(LayoutHeight::Fill)
            .padding(SpacingStep::S6)
            .content_width(px(1000.))
            .content(
                LayoutContent::new("checkout-content")
                    .role(Role::Main)
                    .child(
                        gpui::div().relative().child(probe).child(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S3)
                                        .v_align(StackAlign::Center)
                                        .child(
                                            StackItem::new()
                                                .size(StackItemSize::Fill)
                                                .child(Heading::new(HeadingLevel::H1, "Checkout")),
                                        )
                                        .child(
                                            Stack::horizontal()
                                                .gap(SpacingStep::S1_5)
                                                .v_align(StackAlign::Center)
                                                .child(
                                                    icon(outline::LOCK)
                                                        .size(IconSize::Sm)
                                                        .color(IconColor::Secondary),
                                                )
                                                .child(
                                                    Text::new("Secure checkout")
                                                        .text_type(TextType::Supporting)
                                                        .color(TextColor::Secondary),
                                                ),
                                        ),
                                )
                                .child(columns),
                        ),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-checkout-wizard", cx, |_, _| CheckoutWizard::new())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A string, then the email, US, Canadian, UK, expiry and CVC tests and the card length.
    type PatternCase = (&'static str, bool, bool, bool, bool, bool, bool, usize);

    /// Upstream's patterns against JavaScript's own `RegExp` under Node
    /// (`fixtures/checkout_patterns.rs`: edge cases and 1,800 random strings).
    #[test]
    fn patterns_match_upstream_under_node() {
        let cases: &[PatternCase] = include!("fixtures/checkout_patterns.rs");
        for (s, email, us, ca, uk, expiry, cvc, len) in cases {
            let t = js_trim(s);
            assert_eq!(is_email(s), *email, "email {s:?}");
            assert_eq!(is_us_zip(t), *us, "us {s:?}");
            assert_eq!(is_ca_postal(t), *ca, "ca {s:?}");
            assert_eq!(is_uk_postal(t), *uk, "uk {s:?}");
            assert_eq!(is_expiry(t), *expiry, "expiry {s:?}");
            assert_eq!(is_cvc(t), *cvc, "cvc {s:?}");
            assert_eq!(card_digits_len(s), *len, "length {s:?}");
        }
    }

    /// Upstream's totals (under Node: $332.64, then $61.60 off and $271.06 with CLAY20): free
    /// standard shipping over $300 after the discount, tax on the discounted subtotal.
    #[test]
    fn totals_follow_upstream() {
        let mut w = CheckoutWizard::new();
        let t = w.totals();
        assert_eq!((t.subtotal, t.shipping), (308., 0.));
        assert_eq!(money(t.total), "$332.64");
        w.promo_input = "clay20".into();
        w.apply_promo();
        let t = w.totals();
        assert_eq!(money(t.discount), "$61.60");
        assert_eq!(t.shipping, 4.95);
        assert_eq!(money(t.total), "$271.06");
    }

    /// Upstream `goTo`: forward stops on the first step with errors and marks it attempted.
    #[test]
    fn going_forward_stops_at_the_first_blocked_step() {
        let mut w = CheckoutWizard::new();
        w.go_to(3);
        assert_eq!(w.step, 1);
        assert!(w.attempted[0] && w.attempted[1]);
        w.go_to(0);
        assert_eq!(w.step, 0);
    }
}
