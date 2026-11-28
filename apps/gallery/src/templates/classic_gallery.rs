//! Upstream template `classic-gallery` ("Classic Gallery"): a centered headline and blurb
//! with category tabs (All, Lifestyle, Scenery, Home) that filter a responsive grid of
//! 3:2 pictures.

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, px,
};
use rustryx::components::containers::{Section, SectionVariant};
use rustryx::components::layout::{
    AspectRatio, Center, CenterAxis, Grid, GridColumns, GridRepeat, Layout, LayoutContent,
    LayoutHeight, SpacingStep, Stack, StackAlign,
};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType};

use super::TemplateImage;

/// Upstream `GALLERY_IMAGES`: source, alternative text and category.
const GALLERY_IMAGES: [(&str, &str, &str); 10] = [
    (
        "moody-scene-horizontal-1.png",
        "Moody scene landscape",
        "scene",
    ),
    (
        "moody-lifestyle-vertical-1.png",
        "Moody lifestyle portrait",
        "lifestyle",
    ),
    ("moody-home-vertical-1.png", "Moody home interior", "home"),
    ("moody-scene-horizontal-2.png", "Moody scene vista", "scene"),
    (
        "moody-lifestyle-vertical-2.png",
        "Moody lifestyle scene",
        "lifestyle",
    ),
    (
        "moody-lifestyle-horizontal-1.png",
        "Moody lifestyle horizontal",
        "lifestyle",
    ),
    (
        "moody-scene-vertical-1.png",
        "Moody scene vertical",
        "scene",
    ),
    ("moody-home-vertical-2.png", "Moody home vertical", "home"),
    (
        "moody-home-horizontal-1.png",
        "Moody home horizontal",
        "home",
    ),
    (
        "moody-scene-vertical-2.png",
        "Moody scene vertical",
        "scene",
    ),
];

/// The page's state: upstream's `filter`.
pub struct ClassicGallery {
    filter: SharedString,
}

impl Render for ClassicGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let this = cx.entity();
        let filter = self.filter.clone();
        let header = Center::new().axis(CenterAxis::Horizontal).child(
            Section::new()
                .variant(SectionVariant::Transparent)
                .max_width(px(680.))
                .padding(SpacingStep::S0)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .h_align(StackAlign::Center)
                        .text_center()
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S2)
                                .h_align(StackAlign::Center)
                                .child(Heading::new(
                                    HeadingLevel::H1,
                                    "Make every day a little more delightful, one detail at a time.",
                                ))
                                .child(
                                    Text::new(
                                        "We believe the smallest details are the ones that matter most. A little color, a thoughtful touch, a moment that catches your eye and makes you pause; that\u{2019}s what turns an ordinary day into something worth remembering.",
                                    )
                                    .text_type(TextType::Body)
                                    .color(TextColor::Secondary),
                                ),
                        )
                        .child(
                            TabList::new("classic-gallery-filter", filter.clone())
                                .on_change(move |value, _, cx| {
                                    this.update(cx, |s, cx| {
                                        s.filter = value;
                                        cx.notify();
                                    })
                                })
                                .tab(Tab::new("all", "All"))
                                .tab(Tab::new("lifestyle", "Lifestyle"))
                                .tab(Tab::new("scene", "Scenery"))
                                .tab(Tab::new("home", "Home")),
                        ),
                ),
        );
        let grid = Grid::new(GridColumns::Responsive {
            min_width: px(260.),
            max: None,
            repeat: GridRepeat::Fit,
        })
        .gap(SpacingStep::S4)
        .children(
            GALLERY_IMAGES
                .iter()
                .filter(|(_, _, category)| filter == "all" || filter == *category)
                .map(|(src, alt, _)| {
                    AspectRatio::new(3. / 2.)
                        .rounded(t.radius.container)
                        .overflow_hidden()
                        .child(TemplateImage::new(src, *alt).rounded(t.radius.container))
                }),
        );
        Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("classic-gallery-content")
                .role(Role::Main)
                .padding(SpacingStep::S0)
                .child(
                    Center::new().axis(CenterAxis::Horizontal).child(
                        Stack::vertical()
                            .gap(SpacingStep::S8)
                            .max_w(px(1200.))
                            .w_full()
                            .px(t.spacing.s6)
                            .py(t.spacing.s8)
                            .child(header)
                            .child(grid),
                    ),
                ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-classic-gallery", cx, |_, _| ClassicGallery {
            filter: "all".into(),
        })
        .into_any_element()
}
