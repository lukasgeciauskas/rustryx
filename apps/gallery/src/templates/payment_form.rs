//! Upstream template `payment-form` ("Checkout Form"): a one-page checkout: sign-in, contact,
//! shipping and delivery, express and card payment with an optional billing address, a promo
//! code and gift message, the trust bar and Place Order (which validates every required
//! field), beside a collapsible order summary with quantities, removal behind a
//! confirmation, and the running total. Below 768 px the summary moves above the form.

use gpui::{
    AnyElement, App, ClickEvent, Context, ElementId, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Window, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::choice::{CheckboxInput, RadioList, RadioListItem};
use rustryx::components::collapsible::Collapsible;
use rustryx::components::containers::{Card, Section, SectionVariant};
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::field::InputStatus;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::{NumberInput, TextArea, TextInput};
use rustryx::components::layout::{
    Center, CenterAxis, Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent,
    LayoutHeight, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::link::Link;
use rustryx::components::media::Thumbnail;
use rustryx::components::overlay::{AlertDialogController, AlertOptions};
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::text::{Text, TextColor, TextElement, TextType, TextWeight};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::kit::{to_fixed, toast};
use super::max_width;

/// Upstream `MONTHS`.
const MONTHS: [&str; 12] = [
    "01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12",
];

/// Upstream `YEARS`: 2025 to 2036.
fn years() -> Vec<SelectorOptionData> {
    (0..12)
        .map(|i| SelectorOptionData::from((2025 + i).to_string()))
        .collect()
}

/// Upstream `US_STATES`.
const US_STATES: [&str; 50] = [
    "Alabama",
    "Alaska",
    "Arizona",
    "Arkansas",
    "California",
    "Colorado",
    "Connecticut",
    "Delaware",
    "Florida",
    "Georgia",
    "Hawaii",
    "Idaho",
    "Illinois",
    "Indiana",
    "Iowa",
    "Kansas",
    "Kentucky",
    "Louisiana",
    "Maine",
    "Maryland",
    "Massachusetts",
    "Michigan",
    "Minnesota",
    "Mississippi",
    "Missouri",
    "Montana",
    "Nebraska",
    "Nevada",
    "New Hampshire",
    "New Jersey",
    "New Mexico",
    "New York",
    "North Carolina",
    "North Dakota",
    "Ohio",
    "Oklahoma",
    "Oregon",
    "Pennsylvania",
    "Rhode Island",
    "South Carolina",
    "South Dakota",
    "Tennessee",
    "Texas",
    "Utah",
    "Vermont",
    "Virginia",
    "Washington",
    "West Virginia",
    "Wisconsin",
    "Wyoming",
];

/// Upstream `ORDER_ITEMS` entries, with their photo (upstream `ITEM_IMAGES`).
struct OrderItem {
    name: &'static str,
    variant: &'static str,
    price: f64,
    qty: u32,
    limited: bool,
    image: &'static str,
}

/// Upstream `ORDER_ITEMS`.
const ORDER_ITEMS: [OrderItem; 3] = [
    OrderItem {
        name: "Speckled Stoneware Mug",
        variant: "Hand-thrown · 12 oz",
        price: 78.,
        qty: 1,
        limited: false,
        image: "light-product-1.png",
    },
    OrderItem {
        name: "Stoneware Dinner Plate",
        variant: "Reactive glaze · 10 in",
        price: 72.,
        qty: 1,
        limited: false,
        image: "light-product-4.png",
    },
    OrderItem {
        name: "Cereal Bowl",
        variant: "Speckled clay · 6 in",
        price: 80.,
        qty: 1,
        limited: true,
        image: "light-product-5.png",
    },
];

/// Upstream `SUBTOTAL` and `TAX`.
const SUBTOTAL: f64 = 230.;
const TAX: f64 = 18.4;

/// Upstream `fmt`: `$${n.toFixed(2)}`.
fn fmt(n: f64) -> String {
    format!("${}", to_fixed(n, 2))
}

/// The form's text fields.
#[derive(Clone, Copy, PartialEq, Eq)]
enum F {
    FirstName,
    LastName,
    Address,
    City,
    Zip,
    State,
    Phone,
    Email,
    CardNumber,
    Expiry,
    ExpYear,
    BillingAddress,
    BillingCity,
    BillingZip,
    BillingState,
    GiftTo,
    GiftFrom,
    GiftMessage,
    Cvc,
    CardName,
    Promo,
}

const FIELD_COUNT: usize = 21;

/// The checkout's state.
pub struct PaymentForm {
    fields: [SharedString; FIELD_COUNT],
    save_info: bool,
    email_offers: bool,
    delivery_method: SharedString,
    /// Upstream `paymentMethod`: always the card here, as upstream never changes it.
    payment_method: &'static str,
    billing_matches_shipping: bool,
    add_gift_message: bool,
    quantities: [Option<f64>; 3],
    submitted: bool,
}

impl PaymentForm {
    fn new() -> Self {
        PaymentForm {
            fields: Default::default(),
            save_info: false,
            email_offers: false,
            delivery_method: "standard".into(),
            payment_method: "card",
            billing_matches_shipping: true,
            add_gift_message: false,
            quantities: [Some(1.), Some(1.), Some(1.)],
            submitted: false,
        }
    }

    fn get(&self, f: F) -> &SharedString {
        &self.fields[f as usize]
    }

    /// Upstream `problems`: what is missing, checked on every render.
    fn problem(&self, f: F) -> bool {
        let blank = |f: F| self.get(f).trim().is_empty();
        let billing = !self.billing_matches_shipping;
        let card = self.payment_method == "card";
        match f {
            F::FirstName
            | F::LastName
            | F::Address
            | F::City
            | F::Zip
            | F::Email
            | F::Phone
            | F::Cvc => blank(f),
            F::State | F::Expiry | F::ExpYear => self.get(f).is_empty(),
            F::CardNumber | F::CardName => card && blank(f),
            F::BillingAddress | F::BillingCity | F::BillingZip => billing && blank(f),
            F::BillingState => billing && self.get(f).is_empty(),
            _ => false,
        }
    }

    fn any_problem(&self) -> bool {
        use F::*;
        [
            FirstName,
            LastName,
            Address,
            City,
            Zip,
            State,
            Email,
            Phone,
            Expiry,
            ExpYear,
            Cvc,
            CardNumber,
            CardName,
            BillingAddress,
            BillingCity,
            BillingZip,
            BillingState,
        ]
        .into_iter()
        .any(|f| self.problem(f))
    }

    /// The field's error, shown only after Place Order.
    fn status(&self, f: F) -> Option<InputStatus> {
        (self.submitted && self.problem(f)).then(|| InputStatus::error("Required"))
    }

    fn shipping(&self) -> f64 {
        if self.delivery_method == "expedited" {
            9.95
        } else {
            4.95
        }
    }

    /// A large text input bound to a field.
    fn input(
        &self,
        f: F,
        label: &'static str,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> TextInput {
        let this = cx.entity();
        let mut input = TextInput::new(
            ElementId::Name(format!("payment-form-{}", f as usize).into()),
            label,
            self.get(f).clone(),
        )
        .size(ElementSize::Lg)
        .placeholder(placeholder)
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.fields[f as usize] = v;
                cx.notify();
            })
        });
        if let Some(status) = self.status(f) {
            input = input.status(status);
        }
        input
    }

    /// A large selector bound to a field.
    fn select(
        &self,
        f: F,
        label: &'static str,
        placeholder: &'static str,
        options: Vec<SelectorOptionData>,
        cx: &mut Context<Self>,
    ) -> Selector {
        let this = cx.entity();
        let value = self.get(f).clone();
        let mut selector = Selector::new(
            ElementId::Name(format!("payment-form-{}", f as usize).into()),
            label,
            options,
        )
        .size(ElementSize::Lg)
        .placeholder(placeholder)
        .value((!value.is_empty()).then_some(value))
        .on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                s.fields[f as usize] = v.unwrap_or_default();
                cx.notify();
            })
        });
        if let Some(status) = self.status(f) {
            selector = selector.status(status);
        }
        selector
    }

    /// A checkbox bound to a flag.
    fn checkbox(
        &self,
        id: &'static str,
        label: &'static str,
        value: bool,
        set: fn(&mut Self, bool),
        cx: &mut Context<Self>,
    ) -> CheckboxInput {
        let this = cx.entity();
        CheckboxInput::new(id, label, value).on_change(move |v, _, cx| {
            this.update(cx, |s, cx| {
                set(s, v);
                cx.notify();
            })
        })
    }

    fn states() -> Vec<SelectorOptionData> {
        US_STATES
            .iter()
            .map(|s| SelectorOptionData::from(*s))
            .collect()
    }

    /// The checkout form (upstream's form column).
    fn form(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let section_title = |text: &'static str| {
            Text::new(text)
                .text_type(TextType::Large)
                .weight(TextWeight::Bold)
        };
        let demo = |body: &'static str, id: &'static str| {
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| toast(body, id, window, cx)
        };
        let trust = |glyph: &'static str, text: &'static str| {
            Stack::horizontal()
                .gap(SpacingStep::S1)
                .v_align(StackAlign::Center)
                .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary))
                .child(
                    Text::new(text)
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
        };
        let place_order = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let ok = this.update(cx, |s, cx| {
                s.submitted = true;
                cx.notify();
                !s.any_problem()
            });
            if ok {
                // Demo only: replace this toast with the call that performs the action.
                toast(
                    "Demo: your order would be placed here",
                    "place-order",
                    window,
                    cx,
                );
            }
        };
        Stack::vertical()
            .gap(SpacingStep::S8)
            // Sign in.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .h_align(StackAlign::Between)
                            .v_align(StackAlign::Center)
                            .child(section_title("Sign in to check out"))
                            .child(
                                Button::new("payment-form-sign-in", "Sign In")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ElementSize::Sm)
                                    // Demo only: replace this toast with the call that signs the shopper in.
                                    .on_click(demo("Demo: sign-in would start here", "sign-in")),
                            ),
                    )
                    .child(
                        Text::new("Sign in to track your order and save your information for faster checkout.")
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    ),
            )
            // Contact information.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(section_title("Contact Information"))
                    .child(self.input(F::Email, "Email", "you@example.com", cx))
                    .child(self.checkbox("payment-form-offers", "Email me with news and offers", self.email_offers, |s, v| s.email_offers = v, cx)),
            )
            // Shipping information.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(section_title("Shipping Information"))
                    .child(
                        Grid::new(2)
                            .id("payment-form-name")
                            .gap(SpacingStep::S3)
                            .child(self.input(F::FirstName, "First Name", "John", cx))
                            .child(self.input(F::LastName, "Last Name", "Doe", cx)),
                    )
                    .child(self.input(F::Address, "Address", "123 Main Street", cx))
                    .child(
                        Grid::new(2)
                            .id("payment-form-city")
                            .gap(SpacingStep::S3)
                            .child(self.input(F::City, "City", "New York", cx))
                            .child(self.input(F::Zip, "ZIP Code", "10001", cx)),
                    )
                    .child(self.select(F::State, "State", "Select state", Self::states(), cx))
                    .child(
                        self.input(F::Phone, "Phone Number", "+1 (555) 123-4567", cx)
                            .label_tooltip("We use your phone number to provide shipping updates and contact you about your delivery if needed."),
                    )
                    .child(self.checkbox("payment-form-save", "Save my information for a faster checkout", self.save_info, |s, v| s.save_info = v, cx)),
            )
            // Delivery.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(section_title("Delivery"))
                            .child(
                                Text::new("Please allow 1\u{2013}3 business days processing time before your order ships.")
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    )
                    .child({
                        let this = cx.entity();
                        RadioList::new("payment-form-delivery", "Delivery method", self.delivery_method.clone())
                            .on_change(move |v, _, cx| this.update(cx, |s, cx| {
                                s.delivery_method = v;
                                cx.notify();
                            }))
                            .item(
                                RadioListItem::new("standard", "Standard (3\u{2013}7 business days)")
                                    .end_content(Text::new("$4.95").text_type(TextType::Body).weight(TextWeight::Medium)),
                            )
                            .item(
                                RadioListItem::new("expedited", "Expedited (1\u{2013}2 business days)")
                                    .end_content(Text::new("$9.95").text_type(TextType::Body).weight(TextWeight::Medium)),
                            )
                    }),
            )
            // Payment method.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(section_title("Payment Method"))
                            .child(Text::new("All transactions are secure and encrypted.").text_type(TextType::Supporting).color(TextColor::Secondary)),
                    )
                    .child(
                        Grid::new(GridColumns::Responsive { min_width: px(140.), max: Some(2), repeat: GridRepeat::Fill })
                            .id("payment-form-express")
                            .gap(SpacingStep::S3)
                            .child(
                                Button::new("payment-form-paypal", "PayPal")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ElementSize::Lg)
                                    .icon(icon(outline::WALLET))
                                    // Demo only: replace this toast with the call that starts PayPal.
                                    .on_click(demo("Demo: PayPal checkout would start here", "paypal")),
                            )
                            .child(
                                Button::new("payment-form-google-pay", "Google Pay")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ElementSize::Lg)
                                    .icon(icon(outline::MOBILE))
                                    // Demo only: replace this toast with the call that starts Google Pay.
                                    .on_click(demo("Demo: Google Pay checkout would start here", "google-pay")),
                            ),
                    )
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .child(StackItem::new().size(StackItemSize::Fill).child(Divider::new()))
                            .child(Text::new("OR").text_type(TextType::Supporting).color(TextColor::Secondary))
                            .child(StackItem::new().size(StackItemSize::Fill).child(Divider::new())),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S3)
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S1_5)
                                    .v_align(StackAlign::Center)
                                    .wrap(StackWrap::Wrap)
                                    .child(icon(outline::CREDIT_CARD).color(IconColor::Secondary))
                                    .child(Badge::new("Visa"))
                                    .child(Badge::new("Mastercard"))
                                    .child(Badge::new("Amex")),
                            )
                            .child(self.input(F::CardNumber, "Card Number", "1234 5678 9012 3456", cx))
                            .child(
                                Grid::new(3)
                                    .id("payment-form-expiry")
                                    .gap(SpacingStep::S3)
                                    .child(self.select(F::Expiry, "Expiry Month", "MM", MONTHS.iter().map(|m| SelectorOptionData::from(*m)).collect(), cx))
                                    .child(self.select(F::ExpYear, "Expiry Year", "YY", years(), cx))
                                    .child(
                                        self.input(F::Cvc, "CVC", "123", cx)
                                            .label_tooltip("3-digit security code usually found on the back of your card. American Express cards have a 4-digit code located on the front."),
                                    ),
                            )
                            .child(self.input(F::CardName, "Name on Card", "John Doe", cx))
                            .child(self.checkbox(
                                "payment-form-billing-same",
                                "Use shipping address as billing address",
                                self.billing_matches_shipping,
                                |s, v| s.billing_matches_shipping = v,
                                cx,
                            ))
                            .when(!self.billing_matches_shipping, |el| {
                                el.child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S3)
                                        .child(self.input(F::BillingAddress, "Address", "123 Main Street", cx))
                                        .child(
                                            Grid::new(2)
                                                .id("payment-form-billing-city")
                                                .gap(SpacingStep::S3)
                                                .child(self.input(F::BillingCity, "City", "New York", cx))
                                                .child(self.input(F::BillingZip, "ZIP Code", "10001", cx)),
                                        )
                                        .child(self.select(F::BillingState, "State", "Select state", Self::states(), cx)),
                                )
                            }),
                    ),
            )
            // Promo code.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(section_title("Promo Code"))
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(
                                StackItem::new().size(StackItemSize::Fill).child(
                                    self.input(F::Promo, "Promo code", "Enter promo code", cx)
                                        .label_hidden(true)
                                        .w_full(),
                                ),
                            )
                            .child(
                                StackItem::new().child(
                                    Button::new("payment-form-apply", "Apply")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ElementSize::Lg)
                                        // Demo only: replace this toast with the call that applies the promo code.
                                        .on_click(demo("Demo: the promo code would be applied here", "apply-promo")),
                                ),
                            ),
                    ),
            )
            // Gift options.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(section_title("Gift Options"))
                    .child(self.checkbox("payment-form-gift", "Add a gift message", self.add_gift_message, |s, v| s.add_gift_message = v, cx))
                    .when(self.add_gift_message, |el| {
                        let this = cx.entity();
                        el.child(
                            Stack::vertical()
                                .gap(SpacingStep::S3)
                                .child(
                                    Grid::new(2)
                                        .id("payment-form-gift-names")
                                        .gap(SpacingStep::S3)
                                        .child(self.input(F::GiftTo, "To", "To", cx).label_hidden(true))
                                        .child(self.input(F::GiftFrom, "From", "From", cx).label_hidden(true)),
                                )
                                .child(
                                    TextArea::new("payment-form-gift-message", "Gift message", self.get(F::GiftMessage).clone())
                                        .label_hidden(true)
                                        .placeholder("Write something here")
                                        .on_change(move |v, _, cx| this.update(cx, |s, cx| {
                                            s.fields[F::GiftMessage as usize] = v;
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            )
            // The trust bar, the calls to action and the policies.
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S5)
                            .h_align(StackAlign::Center)
                            .wrap(StackWrap::Wrap)
                            .child(trust(outline::SHIELD, "Secure Payment"))
                            .child(trust(outline::LOCK, "SSL Encrypted"))
                            .child(trust(outline::SUCCESS, "Free Returns")),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S2)
                            .child(
                                Button::new("payment-form-place-order", "Place Order")
                                    .variant(ButtonVariant::Primary)
                                    .size(ElementSize::Lg)
                                    .width(relative(1.))
                                    .on_click(place_order),
                            )
                            .child(
                                Button::new("payment-form-continue", "Continue Shopping")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ElementSize::Lg)
                                    .width(relative(1.))
                                    // Demo only: replace this toast with the call that performs the action.
                                    .on_click(demo("Demo: the store would open here", "continue-shopping")),
                            ),
                    )
                    .child(Divider::new())
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S4)
                            .v_align(StackAlign::Center)
                            .children(["Refund policy", "Privacy policy", "Terms of service", "Cancellations"].into_iter().enumerate().map(|(i, label)| {
                                Link::new(("payment-form-policy", i), label).href("#").text_type(TextType::Supporting)
                            })),
                    ),
            )
            .into_any_element()
    }

    /// The order summary card.
    fn summary(&self, confirm: &AlertDialogController, cx: &mut Context<Self>) -> AnyElement {
        let rows = ORDER_ITEMS.iter().enumerate().map(|(i, item)| {
            let this = cx.entity();
            let confirm = confirm.clone();
            let name = item.name;
            let remove = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let hide = confirm.clone();
                confirm.show(
                    AlertOptions::new(
                        format!("Remove {name} from your cart?"),
                        "This demo won't change your cart.",
                        "Remove",
                        move |window, cx| {
                            hide.hide(window, cx);
                            // Demo only: replace this toast with the call that performs the action.
                            toast(format!("Demo: {name} would be removed from your cart here"), "remove-item", window, cx);
                        },
                    ),
                    window,
                    cx,
                );
            };
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Start)
                        .child(
                            Thumbnail::new(("payment-form-thumb", i))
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
                                            .wrap(StackWrap::Wrap)
                                            .child(
                                                // The name and badge grow into the row so the price
                                                // stays beside them while they fit.
                                                Stack::horizontal()
                                                    .gap(SpacingStep::S2)
                                                    .v_align(StackAlign::Center)
                                                    .wrap(StackWrap::Wrap)
                                                    .max_w(relative(1.))
                                                    .flex_basis(px(0.))
                                                    .flex_grow(1.)
                                                    .child(Text::new(item.name).text_type(TextType::Body).weight(TextWeight::Medium))
                                                    .when(item.limited, |el| el.child(Badge::new("LIMITED EDITION").variant(BadgeVariant::Green))),
                                            )
                                            .child(div_end(Text::new(fmt(item.price)).text_type(TextType::Body).weight(TextWeight::Bold))),
                                    )
                                    .child(Text::new(item.variant).text_type(TextType::Supporting).color(TextColor::Secondary))
                                    .child(
                                        Stack::horizontal()
                                            .gap(SpacingStep::S2)
                                            .v_align(StackAlign::Center)
                                            // A browser sizes the input by its own width; this one takes
                                            // a fixed share of the row.
                                            .child(gpui::div().w(px(100.)).flex_none().child(
                                                NumberInput::new(("payment-form-qty", i), "Qty", self.quantities[i].or(Some(f64::from(item.qty))))
                                                    .label_hidden(true)
                                                    .on_change(move |v, _, cx| this.update(cx, |s, cx| {
                                                        s.quantities[i] = v;
                                                        cx.notify();
                                                    }))
                                                    .min(1.)
                                                    .max(10.)
                                                    .integer_only(true),
                                            ))
                                            .child(Link::new(("payment-form-remove", i), "Remove").text_type(TextType::Supporting).on_click(remove))
                                            .child(
                                                Link::new(("payment-form-save-later", i), "Save")
                                                    .text_type(TextType::Supporting)
                                                    .on_click(|_, window, cx| {
                                                        // Demo only: replace this toast with the call that performs the action.
                                                        toast("Demo: this item would be saved for later here", "save-for-later", window, cx)
                                                    }),
                                            ),
                                    ),
                            ),
                        ),
                )
                .child(Divider::new())
                .into_any_element()
        });
        let shipping = self.shipping();
        let line = |label: &'static str, value: String| {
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
        Card::new()
            .padding(SpacingStep::S5)
            .child(
                Stack::vertical().gap(SpacingStep::S4).child(
                    Collapsible::new("payment-form-summary", "Order Summary")
                        .default_open(true)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S4)
                                .padding_block_start(SpacingStep::S2)
                                .children(rows)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S3)
                                        .child(
                                            Text::new("Order Total")
                                                .text_type(TextType::Large)
                                                .weight(TextWeight::Bold),
                                        )
                                        .child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S2)
                                                .child(line("Subtotal", fmt(SUBTOTAL)))
                                                .child(line("Shipping", fmt(shipping)))
                                                .child(line("Tax", fmt(TAX))),
                                        )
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
                                                    Text::new(fmt(SUBTOTAL + shipping + TAX))
                                                        .text_type(TextType::Large)
                                                        .weight(TextWeight::Bold),
                                                ),
                                        )
                                        .child(
                                            Banner::new(
                                                "payment-form-free-shipping",
                                                BannerStatus::Info,
                                                "Free shipping on orders over $300",
                                            )
                                            .icon(icon(outline::SHIPPING).size(IconSize::Sm)),
                                        ),
                                ),
                        ),
                ),
            )
            .into_any_element()
    }
}

/// A price kept to the row's end, under the other prices when it wraps.
fn div_end(el: impl IntoElement) -> AnyElement {
    gpui::div().ml_auto().child(el).into_any_element()
}

impl Render for PaymentForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mobile = max_width(767., cx);
        let confirm = AlertDialogController::new("payment-form-remove-confirm", window, cx);
        let form = self.form(cx);
        let summary = self.summary(&confirm, cx);
        // On a phone the summary comes first; beside the form it shares the width evenly
        // (upstream's `position: sticky` summary scrolls with the page here).
        let form_column = StackItem::new()
            .size(StackItemSize::Fill)
            .when(!mobile, |el| el.flex_basis(px(0.)).min_w(px(320.)))
            .child(form);
        let summary_column = StackItem::new()
            .size(StackItemSize::Fill)
            .when(!mobile, |el| {
                el.flex_basis(px(0.)).min_w(px(300.)).self_start()
            })
            .child(summary);
        let columns = if mobile {
            Stack::vertical()
                .wrap(StackWrap::NoWrap)
                .child(summary_column)
                .child(form_column)
        } else {
            Stack::horizontal()
                .wrap(StackWrap::Wrap)
                .child(form_column)
                .child(summary_column)
        }
        .gap(SpacingStep::S8)
        .v_align(StackAlign::Start);
        Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("payment-form-content").role(Role::Main).padding(SpacingStep::S0).child(
                Center::new().axis(CenterAxis::Horizontal).child(
                    Section::new()
                        .variant(SectionVariant::Transparent)
                        .max_width(px(1100.))
                        .width(relative(1.))
                        .padding(SpacingStep::S6)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S5)
                                .child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S6)
                                        .child(
                                            Stack::vertical()
                                                .gap(SpacingStep::S2)
                                                .child(Text::new("Payment Request").text_type(TextType::Display1).element(TextElement::H1))
                                                .child(
                                                    Text::new("Review your order and complete your purchase. All transactions are secured with 256-bit SSL encryption.")
                                                        .text_type(TextType::Body)
                                                        .color(TextColor::Secondary),
                                                ),
                                        )
                                        .child(Divider::new()),
                                )
                                .child(columns)
                                .child(confirm.element(cx)),
                        ),
                ),
            ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-payment-form", cx, |_, _| PaymentForm::new())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream's totals (`fmt` under Node: $253.35 standard, $258.35 expedited).
    #[test]
    fn totals_match_upstream() {
        assert_eq!(fmt(SUBTOTAL + 4.95 + TAX), "$253.35");
        assert_eq!(fmt(SUBTOTAL + 9.95 + TAX), "$258.35");
        assert_eq!(fmt(TAX), "$18.40");
    }

    /// Upstream `problems`: the billing and card fields count only when they show.
    #[test]
    fn problems_follow_the_form() {
        let mut form = PaymentForm::new();
        assert!(form.problem(F::Email) && form.problem(F::CardNumber));
        assert!(!form.problem(F::BillingAddress));
        form.billing_matches_shipping = false;
        assert!(form.problem(F::BillingAddress));
        assert!(
            form.status(F::Email).is_none(),
            "errors wait for Place Order"
        );
        form.submitted = true;
        assert!(form.status(F::Email).is_some());
    }
}
