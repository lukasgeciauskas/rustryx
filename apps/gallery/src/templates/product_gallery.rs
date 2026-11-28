//! Upstream template `product-gallery` ("Product Gallery"): a two-column header (headline,
//! blurb and call to action) above a responsive grid of six product cards, each a square
//! picture, name, two-line description and price.

use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Window, px};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::Card;
use rustryx::components::icon::IconColor;
use rustryx::components::layout::{
    AspectRatio, Grid, GridAlign, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeight,
    SpacingStep, Stack, StackAlign,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::i18n::{LogicalStyled, use_direction};

use super::TemplateImage;
use super::icons::{icon, outline};

/// Upstream `Product`.
struct Product {
    id: u32,
    name: &'static str,
    price: f64,
    image: &'static str,
}

const DESCRIPTION: &str = "Sometimes all it takes is one small thing to turn your whole day around. That's what good design is for.";

const PRODUCTS: [Product; 6] = [
    Product {
        id: 1,
        name: "Going places",
        price: 75.0,
        image: "illustrative-horizontal-1.png",
    },
    Product {
        id: 2,
        name: "Meeting people",
        price: 80.0,
        image: "illustrative-vertical-1.png",
    },
    Product {
        id: 3,
        name: "Seeing things",
        price: 75.0,
        image: "illustrative-horizontal-3.png",
    },
    Product {
        id: 4,
        name: "Sharing ideas",
        price: 75.0,
        image: "illustrative-horizontal-4.png",
    },
    Product {
        id: 5,
        name: "Making memories",
        price: 60.0,
        image: "illustrative-horizontal-5.png",
    },
    Product {
        id: 6,
        name: "Being free",
        price: 80.0,
        image: "illustrative-horizontal-2.png",
    },
];

/// Upstream `fmt`: `$${n.toFixed(2)}`.
fn fmt(n: f64) -> String {
    format!("${n:.2}")
}

/// Upstream `ProductCard`.
fn product_card(product: &Product) -> Stack {
    Stack::vertical()
        .id(("product-gallery-card", product.id as usize))
        .gap(SpacingStep::S3)
        .child(
            Card::new()
                .padding(SpacingStep::S0)
                .child(AspectRatio::new(1.).child(TemplateImage::new(product.image, product.name))),
        )
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(Heading::new(HeadingLevel::H2, product.name))
                .child(
                    Text::new(DESCRIPTION)
                        .text_type(TextType::Body)
                        .color(TextColor::Secondary)
                        .max_lines(2),
                )
                .child(
                    Text::new(fmt(product.price))
                        .text_type(TextType::Large)
                        .weight(TextWeight::Bold),
                ),
        )
}

/// The page.
pub fn page(_window: &mut Window, cx: &mut App) -> AnyElement {
    let dir = use_direction(cx);
    let header = Grid::new(GridColumns::Responsive {
        min_width: px(280.),
        max: Some(2),
        repeat: GridRepeat::Fill,
    })
    .gap(SpacingStep::S4)
    .align(GridAlign::Start)
    .child(Heading::new(
        HeadingLevel::H1,
        "Make every day a little more delightful, one small detail at a time.",
    ))
    .child(
        Stack::vertical()
            .gap(SpacingStep::S3)
            .h_align(StackAlign::Start)
            .child(
                Text::new(
                    "We believe the smallest details are the ones that matter most. A little color, a thoughtful touch, a moment that catches your eye and makes you pause; that\u{2019}s what turns an ordinary day into something worth remembering.",
                )
                .text_type(TextType::Body),
            )
            .child(
                Button::new("product-gallery-start", "Get started")
                    .variant(ButtonVariant::Primary)
                    .href("#")
                    .end_content(
                        icon(outline::ARROW_RIGHT)
                            .color(IconColor::Inherit)
                            .mirror_in_rtl(dir),
                    ),
            ),
    );
    // Reflows 3 → 2 → 1 columns as the width narrows.
    let products = Grid::new(GridColumns::Responsive {
        min_width: px(300.),
        max: Some(3),
        repeat: GridRepeat::Fill,
    })
    .gap(SpacingStep::S6)
    .children(PRODUCTS.iter().map(product_card));
    Layout::new()
        .height(LayoutHeight::Fill)
        .content_width(px(1200.))
        .content(
            LayoutContent::new("product-gallery-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S6)
                        .child(header)
                        .child(products),
                ),
        )
        .into_any_element()
}
