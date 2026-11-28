//! Upstream template `documentation-design` ("Design Documentation"): a component's design
//! doc (upstream renders Button's): the title, a preview, usage, a best-practices table,
//! and example cards with Description and Code tabs, beside an "On this page" outline.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Window, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::code_block::CodeBlock;
use rustryx::components::containers::{Card, CardVariant, Section, SectionSide, SectionVariant};
use rustryx::components::layout::{
    Center, Divider, Layout, LayoutContent, LayoutHeight, LayoutPanel, SpacingStep, Stack,
    StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::outline::{Outline, OutlineItem};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    Table, TableColumn, TableDensity, TableDividers, TableRecord, TableValue, pixel,
};
use rustryx::components::tabs::{Tab, TabList};
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextElement, TextType, TextWeight, TextWrap,
};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::max_width;

/// The component the page documents; upstream's page renders Button.
const NAME: &str = "Button";

/// Upstream `COMPONENT_OUTLINE_ITEMS`: id, label and level.
const OUTLINE_ITEMS: [(&str, &str, u8); 3] = [
    ("usage", "Usage", 2),
    ("best-practices", "Best practices", 3),
    ("examples", "Examples", 2),
];

/// Upstream `COMPONENT_DOCS.button.usage`.
const USAGE: &str = "Buttons provide visual cues for actions and events. These fundamental components allow users to commit actions and navigate a page flow. Use a Button when a user needs to submit a form, start a new task or action, or trigger a new UI element to appear on the page.";

/// A best practice: whether it is a do, and its text.
#[derive(Clone)]
pub struct Practice {
    is_do: bool,
    text: &'static str,
}

impl TableRecord for Practice {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "type" => (if self.is_do { "do" } else { "dont" }).into(),
            "text" => self.text.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `COMPONENT_DOCS.button.bestPractices`.
fn best_practices() -> Vec<Practice> {
    vec![
        Practice {
            is_do: true,
            text: "Convey clear action hierarchy: Each surface should only have 1 primary button. A majority of buttons should be in default or flat style.",
        },
        Practice {
            is_do: true,
            text: "Promote clarity: Consider labels alongside icons where appropriate.",
        },
        Practice {
            is_do: false,
            text: "Overuse primary or special buttons: Overusing colored buttons will result in a page with less intentionality, create visual confusion and a lack of page hierarchy.",
        },
    ]
}

/// Upstream `COMPONENT_DOCS.button.examples`: title, description and code.
const EXAMPLES: [(&str, &str, &str); 2] = [
    (
        "Semantics",
        "We have four semantic buttons types: flat, default, primary, and destructive. Flat buttons are used to limit visual prominence, whereas primary emphasizes a single action. Use destructive for deletions that trigger dialog confirmations.",
        "<Button label=\"Flat\" variant=\"ghost\" />\n<Button label=\"Default\" variant=\"secondary\" />\n<Button label=\"Primary\" variant=\"primary\" />\n<Button label=\"Destructive\" variant=\"destructive\" />",
    ),
    (
        "Default button with badge",
        "Buttons can include a badge to highlight new or updated actions.",
        "<Button\n  label=\"Button\"\n  variant=\"default\"\n/>",
    ),
];

fn outline_nav(id: &'static str) -> Outline {
    Outline::new(
        id,
        OUTLINE_ITEMS
            .iter()
            .map(|(id, label, level)| OutlineItem::new(*id, *label, *level)),
    )
}

fn demo(body: &'static str) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| {
        show_toast(ToastOptions::new(body), window, cx);
    }
}

/// Upstream `EXAMPLE_PREVIEWS.button`.
fn example_preview(i: usize) -> AnyElement {
    match i {
        0 => Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .h_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .child(Button::new("documentation-design-flat", "Flat").variant(ButtonVariant::Ghost))
            .child(
                Button::new("documentation-design-default", "Default")
                    .variant(ButtonVariant::Secondary),
            )
            .child(
                Button::new("documentation-design-primary", "Primary")
                    .variant(ButtonVariant::Primary),
            )
            .child(
                Button::new("documentation-design-destructive", "Destructive")
                    .variant(ButtonVariant::Destructive),
            )
            .into_any_element(),
        1 => Button::new("documentation-design-badge", "Button")
            .variant(ButtonVariant::Secondary)
            .into_any_element(),
        _ => Text::new("Preview coming soon")
            .text_type(TextType::Supporting)
            .color(TextColor::Secondary)
            .into_any_element(),
    }
}

/// Upstream `ComponentDetailView`'s state: each example card's tab.
#[derive(Default)]
pub struct DocumentationDesign {
    example_tabs: HashMap<usize, SharedString>,
}

impl Render for DocumentationDesign {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        // Mobile first: one column with the section links on top; wide screens move the links
        // to the rail.
        let mobile = max_width(768., cx);
        let preview = Card::new()
            .variant(CardVariant::Muted)
            .padding(SpacingStep::S0)
            .child(
                Center::new().height(px(360.)).child(
                    // Upstream `COMPONENT_PREVIEWS.button`.
                    Button::new("documentation-design-preview", "Button")
                        .variant(ButtonVariant::Secondary)
                        .icon(icon(outline::ADD))
                        .end_content(Badge::new("New").variant(BadgeVariant::Info)),
                ),
            );
        let table = Table::new("documentation-design-practices")
            .data(best_practices())
            .dividers(TableDividers::None)
            .columns(vec![
                TableColumn::new("type")
                    .header("Guidance")
                    .width(pixel(125.))
                    .render_cell(|p: &Practice, _, _| {
                        Badge::new(if p.is_do { "Do" } else { "Dont" })
                            .variant(if p.is_do {
                                BadgeVariant::Success
                            } else {
                                BadgeVariant::Error
                            })
                            .into_any_element()
                    }),
                TableColumn::new("text")
                    .header("Practices")
                    .render_cell(|p: &Practice, _, _| {
                        Text::new(p.text)
                            .text_type(TextType::Body)
                            .text_wrap(TextWrap::Wrap)
                            .into_any_element()
                    }),
            ])
            .density(TableDensity::Spacious);
        let examples = EXAMPLES.iter().enumerate().map(|(i, (title, description, code))| {
            let active = self.example_tabs.get(&i).cloned().unwrap_or_else(|| "description".into());
            let this = this.clone();
            Card::new().padding(SpacingStep::S0)
                .child(
                    Section::new().padding(SpacingStep::S3).variant(SectionVariant::Transparent).child(
                        // On a narrow screen the actions move under the title.
                        Stack::horizontal()
                            .gap(SpacingStep::S3)
                            .v_align(StackAlign::Center)
                            .wrap(StackWrap::Wrap)
                            .child(StackItem::new().size(StackItemSize::Fill).child(Text::new(*title).text_type(TextType::Body).weight(TextWeight::Medium)))
                            .child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S1)
                                    .v_align(StackAlign::Center)
                                    .wrap(StackWrap::Wrap)
                                    .child(
                                        Button::new(("documentation-design-craft", i), "Open in Craft")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ElementSize::Sm)
                                            .icon(icon(outline::EXTERNAL_LINK))
                                            .on_click(demo("Demo: this example would open in Craft here")),
                                    )
                                    .child(
                                        Button::new(("documentation-design-cli", i), "Send to CLI")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ElementSize::Sm)
                                            .on_click(demo("Demo: this example would be sent to the CLI here")),
                                    )
                                    .child(
                                        IconButton::new(("documentation-design-full", i), "Fullscreen", icon(outline::EXPAND))
                                            .variant(ButtonVariant::Ghost)
                                            .size(ElementSize::Sm)
                                            .on_click(demo("Demo: this example would open full screen here")),
                                    ),
                            ),
                    ),
                )
                .child(Center::new().height(px(280.)).child(example_preview(i)))
                .child(
                    Section::new().variant(SectionVariant::Muted).padding(SpacingStep::S3).dividers([SectionSide::Top]).child(
                        Stack::vertical()
                            .gap(SpacingStep::S3)
                            .child(
                                TabList::new(("documentation-design-tabs", i), active.clone())
                                    .label(format!("{title} details"))
                                    .on_change(move |value, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.example_tabs.insert(i, value);
                                            cx.notify();
                                        })
                                    })
                                    .size(ElementSize::Sm)
                                    .ml(px(-12.))
                                    .tab(Tab::new("description", "Description"))
                                    .tab(Tab::new("code", "Code")),
                            )
                            .child(if active == "description" {
                                Text::new(*description).text_type(TextType::Body).into_any_element()
                            } else {
                                CodeBlock::new(("documentation-design-code", i), *code).language("tsx").width(relative(1.)).into_any_element()
                            }),
                    ),
                )
        });
        let article = Stack::vertical()
            .gap(SpacingStep::S8)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(Text::new(NAME).element(TextElement::H1).text_type(TextType::Display1))
                    .child(Text::new("March 30, 2026 \u{b7} Updated 5:40 p.m. PST").text_type(TextType::Supporting).color(TextColor::Secondary))
                    .when(mobile, |el| el.child(outline_nav("documentation-design-outline-top"))),
            )
            .child(preview)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(Heading::new(HeadingLevel::H2, "Usage").id("usage"))
                    .child(Text::new(USAGE).text_type(TextType::Large).weight(TextWeight::Normal))
                    .child(Heading::new(HeadingLevel::H3, "Best practices").id("best-practices"))
                    .child(table),
            )
            .child(Divider::new())
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(Heading::new(HeadingLevel::H2, "Examples").id("examples"))
                    .child(
                        Text::new("Explore common configurations, variations, and states for this component.")
                            .text_type(TextType::Large)
                            .weight(TextWeight::Normal),
                    ),
            )
            .child(Stack::vertical().gap(SpacingStep::S8).children(examples));
        let mut layout = Layout::new()
            .height(LayoutHeight::Auto)
            .content_width(px(960.))
            .content(
                LayoutContent::new("documentation-design-content")
                    .role(Role::Main)
                    .scrollable(false)
                    .padding(SpacingStep::S8)
                    .child(article),
            );
        if !mobile {
            // Upstream pins the rail with `position: sticky`, which GPUI lacks.
            layout = layout.end(
                LayoutPanel::new("documentation-design-rail")
                    .scrollable(false)
                    .label("On this page")
                    .role(Role::Complementary)
                    .pt(px(120.))
                    .child(outline_nav("documentation-design-outline")),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-documentation-design", cx, |_, _| {
            DocumentationDesign::default()
        })
        .into_any_element()
}
