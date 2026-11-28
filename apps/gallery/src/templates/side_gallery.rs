//! Upstream template `side-gallery` ("Side Gallery"): an eyebrow, headline, blurb, call to
//! action and three stats beside a three-by-three grid of square pictures, the two
//! columns stacking when the page is narrow.

use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Styled, Window, px};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::layout::{
    AspectRatio, Divider, Grid, GridAlign, GridColumns, GridRepeat, Layout, LayoutContent,
    LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};

use super::TemplateImage;

const IMAGES: [(&str, &str); 9] = [
    (
        "colorful-lifestyle-vertical-3.png",
        "Colorful lifestyle scene",
    ),
    (
        "colorful-lifestyle-horizontal-1.png",
        "Colorful lifestyle horizontal",
    ),
    (
        "colorful-lifestyle-vertical-1.png",
        "Colorful lifestyle vertical",
    ),
    ("colorful-home-vertical-2.png", "Colorful home interior"),
    ("colorful-home-vertical-3.png", "Colorful home scene"),
    ("colorful-home-vertical-1.png", "Colorful home vertical"),
    (
        "colorful-lifestyle-horizontal-2.png",
        "Colorful lifestyle wide",
    ),
    (
        "colorful-lifestyle-vertical-2.png",
        "Colorful lifestyle detail",
    ),
    (
        "colorful-lifestyle-vertical-4.png",
        "Colorful lifestyle portrait",
    ),
];

/// Upstream `StatBlock`.
fn stat_block(value: &'static str, label: &'static str) -> Stack {
    Stack::vertical()
        .gap(SpacingStep::S0)
        .child(
            Text::new(value)
                .text_type(TextType::Large)
                .weight(TextWeight::Bold),
        )
        .child(
            Text::new(label)
                .text_type(TextType::Supporting)
                .color(TextColor::Secondary),
        )
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let text = Stack::vertical()
        .gap(SpacingStep::S6)
        .v_align(StackAlign::Center)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(
                    Text::new("COLORFUL")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary)
                        .weight(TextWeight::Semibold),
                )
                .child(Heading::new(
                    HeadingLevel::H1,
                    "Make every day a little more delightful, one small detail at a time.",
                ))
                .child(
                    Text::new(
                        "The smallest details are the ones that matter most. A little color that catches your eye and makes you pause; that\u{2019}s what turns an ordinary day into something worth remembering.",
                    )
                    .text_type(TextType::Body)
                    .color(TextColor::Secondary),
                ),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(
                    Button::new("side-gallery-explore", "Explore")
                        .variant(ButtonVariant::Primary)
                        .href("#"),
                ),
        )
        .child(
            Stack::vertical().gap(SpacingStep::S4).child(Divider::new()).child(
                Stack::horizontal()
                    .gap(SpacingStep::S6)
                    .child(stat_block("12k+", "Photos"))
                    .child(stat_block("350+", "Projects"))
                    .child(stat_block("8yrs", "Experience")),
            ),
        );
    let images = Grid::new(3)
        .gap(SpacingStep::S3)
        .children(IMAGES.iter().map(|(src, alt)| {
            AspectRatio::new(1.)
                .rounded(t.radius.element)
                .overflow_hidden()
                .child(TemplateImage::new(src, *alt).rounded(t.radius.element))
        }));
    Layout::new()
        .height(LayoutHeight::Fill)
        .content_width(px(1400.))
        .content(
            LayoutContent::new("side-gallery-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(
                    Grid::new(GridColumns::Responsive {
                        min_width: px(360.),
                        max: Some(2),
                        repeat: GridRepeat::Fit,
                    })
                    .gap(SpacingStep::S8)
                    .align(GridAlign::Center)
                    .child(text)
                    .child(images),
                ),
        )
        .into_any_element()
}
