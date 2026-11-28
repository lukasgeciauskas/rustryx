//! Upstream template `product-detail` ("Product Detail"): a product page: a 4:5 hero
//! picture over six selectable thumbnails, beside the product's name, star rating, sale
//! price, description, glaze and finish choices, a quantity stepper, cart and checkout
//! buttons (demo toasts) and three collapsible details.

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Task, Window, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant, SelectionMode};
use rustryx::components::collapsible::{Collapsible, CollapsibleGroup};
use rustryx::components::containers::{CardVariant, SelectableCard};
use rustryx::components::icon::IconSize;
use rustryx::components::input::NumberInput;
use rustryx::components::layout::{
    AspectRatio, Center, Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent,
    LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextElement, TextType, TextWeight,
};
use rustryx::prelude::ElementSize;

use super::TemplateImage;
use super::icons::{icon, outline, solid24};

// IMAGES[0] is the fallback hero; IMAGES[1..] are the thumbnails (the first selected).
const IMAGES: [&str; 7] = [
    "light-product-1.png",
    "light-product-1.png",
    "light-product-2.png",
    "light-product-3.png",
    "light-product-4.png",
    "light-product-5.png",
    "light-product-3.png",
];

const NAME: &str = "Solstice Mug & Plate Set";
const PRICE: f64 = 89.0;
const ORIGINAL_PRICE: f64 = 119.0;
const DESCRIPTION: &str = "A hand-thrown mug and plate set that brings quiet warmth to every meal. The mug sits easy in the hand with a generous 12 oz capacity, while the 8-inch plate works for everything from toast to tapas. Each piece is kiln-fired at 2,300\u{b0}F for a finish that resists chips and stains. Subtle variations in the reactive glaze mean no two sets are exactly alike. Dishwasher and microwave safe.";
const COMPOSITION: &str = "High-fire stoneware clay, wheel-thrown and trimmed by hand. Reactive glaze applied by dipping \u{2014} color pools and breaks naturally over the clay body. Lead-free and food-safe. Unglazed foot ring reveals the raw clay underneath. Each piece is bisque-fired, glazed, then fired again to cone 10 in a gas reduction kiln.";
const DELIVERY_RETURNS: &str = "Free shipping on all ceramics orders over $75. Each piece is individually wrapped in recycled kraft paper and cushioned for transit. Returns accepted within 30 days \u{2014} items must be unused and in original packaging. Replacement pieces available individually.";
const DIMENSIONS: &str = "Mug height: 9.5 cm / 3.75 in. Mug diameter: 8.5 cm / 3.35 in. Capacity: 350 ml / 12 oz. Plate diameter: 20 cm / 8 in. Plate height: 2 cm / 0.75 in. Weight: 680 g / 1.5 lb (set).";

const COLORS: [(&str, &str); 3] = [("snow", "Snow"), ("sage", "Sage"), ("charcoal", "Charcoal")];
const FINISHES: [(&str, &str); 3] = [
    ("matte", "Matte"),
    ("satin", "Satin"),
    ("speckled", "Speckled"),
];

/// Upstream `fmt`: `$${n.toFixed(2)}`.
fn fmt(n: f64) -> String {
    format!("${n:.2}")
}

/// Upstream `StarRating`: rounded filled stars, empty stars, then the rating and count.
fn star_rating(rating: f64, count: u32) -> Stack {
    let filled = rating.round().clamp(0., 5.) as usize;
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .children((0..filled).map(|_| icon(solid24::STAR).size(IconSize::Sm)))
        .children((filled..5).map(|_| icon(outline::STAR).size(IconSize::Sm)))
        .child(
            Text::new(format!("{rating} ({count})"))
                .text_type(TextType::Body)
                .color(TextColor::Secondary),
        )
}

/// The page's state: the selected thumbnail, and upstream `ProductInfo`'s glaze, finish
/// and quantity.
pub struct ProductDetail {
    selected: usize,
    color: SharedString,
    finish: SharedString,
    quantity: Option<f64>,
}

impl ProductDetail {
    fn gallery(&self, radius: gpui::AbsoluteLength, cx: &mut Context<Self>) -> Stack {
        let this = cx.entity();
        let hero = IMAGES.get(self.selected + 1).copied().unwrap_or(IMAGES[0]);
        let thumbs = IMAGES[1..].iter().enumerate().map(|(i, src)| {
            let this = this.clone();
            let label = format!("Product image {}", i + 1);
            AspectRatio::new(1.).child(
                SelectableCard::new(
                    ("product-detail-thumb", i),
                    label.clone(),
                    self.selected == i,
                )
                .on_change(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.selected = i;
                        cx.notify();
                    })
                })
                .variant(CardVariant::Transparent)
                .padding(SpacingStep::S0)
                .width(relative(1.))
                .height(relative(1.))
                .child(TemplateImage::new(src, label)),
            )
        });
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(AspectRatio::new(4. / 5.).child(TemplateImage::new(hero, NAME).rounded(radius)))
            .child(Grid::new(3).gap(SpacingStep::S2).children(thumbs))
    }

    fn info(&self, cx: &mut Context<Self>) -> Stack {
        let this = cx.entity();
        let quantity = self.quantity.unwrap_or(1.);
        let glaze = COLORS
            .iter()
            .find(|(value, _)| self.color == *value)
            .map_or(self.color.to_string(), |(_, label)| label.to_string());
        let step = |delta: f64| {
            let this = this.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| -> Task<()> {
                this.update(cx, |s, cx| {
                    let q = s.quantity.unwrap_or(1.) + delta;
                    s.quantity = Some(q.clamp(1., 10.));
                    cx.notify();
                });
                Task::ready(())
            }
        };
        let choice = |id: &'static str,
                      label: &'static str,
                      value: &SharedString,
                      options: &'static [(&'static str, &'static str)],
                      set: fn(&mut ProductDetail, SharedString)| {
            let this = this.clone();
            Stack::vertical()
                .gap(SpacingStep::S2)
                .child(Text::new(label).text_type(TextType::Label))
                .child(
                    Stack::vertical().h_align(StackAlign::Start).child(
                        SegmentedControl::new(id, label, value.clone())
                            .on_change(move |v, _, cx| {
                                this.update(cx, |s, cx| {
                                    set(s, v);
                                    cx.notify();
                                })
                            })
                            .items(
                                options
                                    .iter()
                                    .map(|(v, l)| SegmentedControlItem::new(*v, *l)),
                            ),
                    ),
                )
        };
        let quantity_label = format!("{quantity}");
        let detail = |value: &'static str, title: &'static str, body: &'static str| {
            Collapsible::new(
                ElementId::Name(format!("product-detail-{value}").into()),
                Heading::new(HeadingLevel::H3, title).accessibility_level(HeadingLevel::H2),
            )
            .value(value)
            .child(Text::new(body).text_type(TextType::Body))
        };
        Stack::vertical()
            .gap(SpacingStep::S5)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(Text::new(NAME).text_type(TextType::Display2).element(TextElement::H1))
                    .child(star_rating(4.3, 128))
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S2)
                            .v_align(StackAlign::Center)
                            .child(Text::new(fmt(PRICE)).text_type(TextType::Large).weight(TextWeight::Bold))
                            .child(
                                Text::new(fmt(ORIGINAL_PRICE))
                                    .text_type(TextType::Body)
                                    .color(TextColor::Secondary)
                                    .strikethrough(true),
                            )
                            .child(Badge::new("Sale").variant(BadgeVariant::Error)),
                    ),
            )
            .child(Text::new(DESCRIPTION).text_type(TextType::Large).weight(TextWeight::Normal))
            .child(choice("product-detail-glaze", "Glaze", &self.color, &COLORS, |s, v| s.color = v))
            .child(choice("product-detail-finish", "Finish", &self.finish, &FINISHES, |s, v| s.finish = v))
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(Text::new("Quantity").text_type(TextType::Label))
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .v_align(StackAlign::Center)
                            .child(
                                Button::new("product-detail-decrease", "Decrease quantity")
                                    .variant(ButtonVariant::Ghost)
                                    .icon(icon(outline::REMOVE).size(IconSize::Sm))
                                    .click_action(step(-1.))
                                    .disabled(quantity <= 1.)
                                    .icon_only(true),
                            )
                            .child(Center::new().width(px(100.)).child({
                                let this = this.clone();
                                NumberInput::new("product-detail-quantity", "Quantity", self.quantity)
                                    .label_hidden(true)
                                    .on_change(move |v, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.quantity = v;
                                            cx.notify();
                                        })
                                    })
                                    .min(1.)
                                    .max(10.)
                                    .integer_only(true)
                            }))
                            .child(
                                Button::new("product-detail-increase", "Increase quantity")
                                    .variant(ButtonVariant::Ghost)
                                    .icon(icon(outline::ADD).size(IconSize::Sm))
                                    .click_action(step(1.))
                                    .disabled(quantity >= 10.)
                                    .icon_only(true),
                            ),
                    ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(
                        Button::new("product-detail-add", "Add to Cart")
                            .variant(ButtonVariant::Primary)
                            .size(ElementSize::Lg)
                            .on_click(move |_, window, cx| {
                                // Demo only: replace this toast with the call that adds to the cart.
                                show_toast(
                                    ToastOptions::new(format!(
                                        "Demo: {quantity_label} \u{d7} {NAME} ({glaze}) would be added to the cart here"
                                    ))
                                    .unique_id("add-to-cart"),
                                    window,
                                    cx,
                                );
                            }),
                    )
                    .child(
                        Button::new("product-detail-buy", "Buy it now")
                            .size(ElementSize::Lg)
                            .on_click(|_, window, cx| {
                                // Demo only: replace this toast with the call that starts checkout.
                                show_toast(
                                    ToastOptions::new(format!("Demo: checkout for {NAME} would start here"))
                                        .unique_id("buy-now"),
                                    window,
                                    cx,
                                );
                            }),
                    ),
            )
            .child(Divider::new())
            .child(
                CollapsibleGroup::new("product-detail-details", SelectionMode::Multiple)
                    .dividers(true)
                    .default_value(["composition"])
                    .item(detail("composition", "Composition", COMPOSITION))
                    .item(detail("delivery", "Delivery & Returns", DELIVERY_RETURNS))
                    .item(detail("dimensions", "Dimensions", DIMENSIONS)),
            )
            .child(Divider::new())
    }
}

impl Render for ProductDetail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let radius = rustryx::theme::current(window, cx)
            .tokens()
            .radius
            .container;
        // Upstream keeps the info column in view with `position: sticky`, which GPUI lacks;
        // the column scrolls with the page.
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1200.))
            .content(
                LayoutContent::new("product-detail-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S6)
                    .child(
                        Grid::new(GridColumns::Responsive {
                            min_width: px(320.),
                            max: Some(2),
                            repeat: GridRepeat::Fit,
                        })
                        .gap(SpacingStep::S5)
                        .child(self.gallery(radius, cx))
                        .child(Stack::vertical().gap(SpacingStep::S0).child(self.info(cx))),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-product-detail", cx, |_, _| ProductDetail {
            selected: 0,
            color: "snow".into(),
            finish: "matte".into(),
            quantity: Some(1.),
        })
        .into_any_element()
}
