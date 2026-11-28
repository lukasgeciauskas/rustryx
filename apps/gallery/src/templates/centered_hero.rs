//! Upstream template `centered-hero` ("Centered Hero"): a centered stack (headline, short
//! blurb, two call-to-action buttons) above one wide 16:9 picture.

use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Styled, Window, px};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Section, SectionVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{
    AspectRatio, Layout, LayoutContent, SpacingStep, Stack, StackAlign,
};
use rustryx::components::text::{
    DisplayType, Heading, HeadingLevel, Justify, Text, TextColor, TextType, TextWrap,
};
use rustryx::i18n::{LogicalStyled, use_direction};

use super::TemplateImage;
use super::icons::{icon, solid20};

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let dir = use_direction(cx);
    Layout::new()
        .content(
            LayoutContent::new("centered-hero-content")
                .role(Role::Main)
                .padding(SpacingStep::S6)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S10)
                        .child(
                            Stack::vertical()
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
                                            Button::new("centered-hero-start", "Get started")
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
                                            Button::new("centered-hero-learn", "Learn more")
                                                .variant(ButtonVariant::Secondary)
                                                .href("#"),
                                        ),
                                ),
                        )
                        .child(
                            Section::new()
                                .variant(SectionVariant::Transparent)
                                .padding(SpacingStep::S0)
                                .child(
                                    AspectRatio::new(16. / 9.)
                                        .w_full()
                                        .max_w(px(1200.))
                                        .mx_auto()
                                        .rounded(t.radius.page)
                                        .overflow_hidden()
                                        .child(TemplateImage::new(
                                            "light-scene-horizontal-1.png",
                                            "A bright, colorful lifestyle scene",
                                        ).rounded(t.radius.page)),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
