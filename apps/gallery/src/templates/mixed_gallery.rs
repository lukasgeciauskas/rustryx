//! Upstream template `mixed-gallery` ("Mixed Gallery"): a centered headline above a
//! featured grid: a wide 3:1 hero beside one tile, over a row of three 3:2 tiles; at
//! 720 px and below (a container query) the grid stacks and the hero turns 3:2.

use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Styled, Window, px};
use rustryx::components::layout::{
    AspectRatio, Grid, GridSpan, Layout, LayoutContent, LayoutHeight, SpacingStep, Stack,
    StackAlign,
};
use rustryx::components::text::{Heading, HeadingLevel, Justify, Text, TextType};

use super::{TemplateImage, container_width};

/// Upstream `IMAGES`: source and title.
const IMAGES: [(&str, &str); 5] = [
    ("illustrative-horizontal-1.png", "Going places"),
    ("light-home-horizontal-1.png", "Making memories"),
    ("light-lifestyle-horizontal-1.png", "Being free"),
    ("light-working-horizontal-2.png", "Getting it done"),
    ("light-scene-horizontal-1.png", "Finding calm"),
];

/// Upstream `GalleryCard`.
fn gallery_card(
    image: (&'static str, &'static str),
    ratio: f32,
    radius: gpui::AbsoluteLength,
) -> AspectRatio {
    AspectRatio::new(ratio)
        .rounded(radius)
        .overflow_hidden()
        .child(TemplateImage::new(image.0, image.1).rounded(radius))
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let radius = t.radius.element;
    // `@container gallery (max-width: 720px)` on the page column.
    let (width, probe) = container_width("mixed-gallery-column", window, cx);
    let stacked = width.is_some_and(|w| w <= 720.);
    let hero = gallery_card(IMAGES[0], if stacked { 3. / 2. } else { 3. }, radius);
    let grid = if stacked {
        Grid::new(1).gap(SpacingStep::S3).child(hero)
    } else {
        Grid::new(3)
            .gap(SpacingStep::S3)
            .child(GridSpan::new().columns(2).child(hero))
    };
    let grid = grid
        .child(gallery_card(IMAGES[2], 3. / 2., radius))
        .child(gallery_card(IMAGES[3], 3. / 2., radius))
        .child(gallery_card(IMAGES[4], 3. / 2., radius))
        .child(gallery_card(IMAGES[1], 3. / 2., radius));
    Layout::new()
        .height(LayoutHeight::Fill)
        .content_width(px(1400.))
        .content(
            LayoutContent::new("mixed-gallery-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(
                    Stack::vertical()
                        .relative()
                        .gap(SpacingStep::S6)
                        .child(probe)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S2)
                                .h_align(StackAlign::Center)
                                .child(
                                    Heading::new(
                                        HeadingLevel::H1,
                                        "Make every day a little more delightful, one detail at a time.",
                                    )
                                    .justify(Justify::Center),
                                )
                                .child(
                                    Text::new(
                                        "We believe the smallest details are the ones that matter most. That\u{2019}s what turns an ordinary day into something worth remembering.",
                                    )
                                    .text_type(TextType::Body)
                                    .justify(Justify::Center),
                                ),
                        )
                        .child(grid),
                ),
        )
        .into_any_element()
}
