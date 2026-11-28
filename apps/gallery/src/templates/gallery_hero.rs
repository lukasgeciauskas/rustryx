//! Upstream template `gallery-hero` ("Gallery Hero"): a centered headline, blurb and two
//! call-to-action buttons above a responsive row of three 4:5 pictures.

use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Styled, Window, px};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    AspectRatio, Grid, GridColumns, GridRepeat, Layout, LayoutContent, SpacingStep, Stack,
    StackAlign,
};
use rustryx::components::text::{
    DisplayType, Heading, HeadingLevel, Justify, Text, TextColor, TextType, TextWrap,
};
use rustryx::i18n::{LogicalStyled, use_direction};

use super::TemplateImage;
use super::icons::{icon, solid20};

const IMAGES: [(&str, &str); 3] = [
    (
        "colorful-home-horizontal-1.png",
        "Colorful home interior with vibrant decor",
    ),
    (
        "colorful-lifestyle-horizontal-1.png",
        "Colorful lifestyle portrait with natural lighting",
    ),
    (
        "colorful-lifestyle-horizontal-2.png",
        "Colorful lifestyle scene with warm tones",
    ),
];

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let dir = use_direction(cx);
    let hero = Stack::vertical()
        .gap(SpacingStep::S6)
        .h_align(StackAlign::Center)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .h_align(StackAlign::Center)
                .child(
                    Heading::new(HeadingLevel::H1, "Little joys, everywhere you go")
                        .display_type(DisplayType::Display2)
                        .justify(Justify::Center)
                        .text_wrap(TextWrap::Balance),
                )
                .child(
                    Text::new(
                        "Sometimes all it takes is one small thing to turn your whole day around.",
                    )
                    .text_type(TextType::Body)
                    .color(TextColor::Secondary)
                    .justify(Justify::Center)
                    .text_wrap(TextWrap::Balance),
                ),
        )
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .child(
                    Button::new("gallery-hero-start", "Get started")
                        .variant(ButtonVariant::Primary)
                        .href("#")
                        .end_content(
                            icon(solid20::ARROW_RIGHT)
                                .size(IconSize::Sm)
                                .color(IconColor::Inherit)
                                .mirror_in_rtl(dir),
                        ),
                )
                .child(
                    Button::new("gallery-hero-learn", "Learn more")
                        .variant(ButtonVariant::Secondary)
                        .href("#"),
                ),
        );
    let grid = Grid::new(GridColumns::Responsive {
        min_width: px(200.),
        max: None,
        repeat: GridRepeat::Fit,
    })
    .gap(SpacingStep::S4)
    .children(IMAGES.iter().map(|(src, alt)| {
        // No radius prop on AspectRatio upstream either (#2582): the corners are styled.
        AspectRatio::new(4. / 5.)
            .rounded(t.radius.container)
            .overflow_hidden()
            .child(TemplateImage::new(src, *alt).rounded(t.radius.container))
    }));
    Layout::new()
        .content(
            LayoutContent::new("gallery-hero-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S10)
                        .child(hero)
                        .child(grid),
                ),
        )
        .into_any_element()
}
