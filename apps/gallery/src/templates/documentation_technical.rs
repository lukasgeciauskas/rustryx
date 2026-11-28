//! Upstream template `documentation-technical` ("Technical Documentation"): a getting-started
//! article: a title, an AI-assistance card (copy the prompt, or open it in an assistant),
//! four sections with lists and code blocks, and an "On this page" outline in the end
//! rail (above the article on narrow screens).

use gpui::{
    AnyElement, App, ClipboardItem, ElementId, IntoElement, ParentElement, Role, Styled, Window,
    prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::code_block::CodeBlock;
use rustryx::components::containers::Card;
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeight, LayoutPanel, SpacingStep, Stack, StackAlign,
    StackItem, StackItemSize, StackWrap,
};
use rustryx::components::list::{List, ListItem, ListStyle};
use rustryx::components::outline::{Outline, OutlineItem};
use rustryx::components::overlay::{DropdownMenu, MenuEntry, MenuItem, ToastOptions, show_toast};
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextElement, TextType, TextWeight,
};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::max_width;

/// Upstream `OUTLINE_ITEMS`: id and label, all level 2.
const OUTLINE_ITEMS: [(&str, &str); 4] = [
    ("prerequisites", "Prerequisites"),
    ("install-package", "Install the package"),
    ("configure-theming", "Configure theming"),
    ("next-steps", "Next steps"),
];

const PROMPT: &str = "Help me get set up with Product Name. Based on my project, do the following: 1. Install @astryxdesign/core and import its precompiled reset.css and astryx.css once at the app entry point. 2. Wrap my app in Theme with a theme package such as @astryxdesign/theme-neutral. 3. Replace one existing component with an Astryx equivalent. After setup, suggest relevant next steps based on my project.";

const STYLES_CODE: &str = "import '@astryxdesign/core/reset.css';

export default function App() {
  return <Button label=\"Hello Astryx\" variant=\"primary\" />;
}";

const THEME_CODE: &str = "import { Theme } from '@astryxdesign/core/theme';
import '@astryxdesign/theme-neutral/theme.css';

export default function App({ children }) {
  return <Theme theme={neutralTheme}>{children}</Theme>;
}";

/// Upstream's assistant links: label, toast id and toast body.
const ASSISTANTS: [(&str, &str, &str); 4] = [
    (
        "Open in v0",
        "open-v0",
        "Demo: this would open the prompt in v0 here",
    ),
    (
        "Open in Claude",
        "open-claude",
        "Demo: this would open the prompt in Claude here",
    ),
    (
        "Open in ChatGPT",
        "open-chatgpt",
        "Demo: this would open the prompt in ChatGPT here",
    ),
    (
        "Open in Cursor",
        "open-cursor",
        "Demo: this would open the prompt in Cursor here",
    ),
];

fn outline_nav(id: &'static str) -> Outline {
    Outline::new(
        id,
        OUTLINE_ITEMS
            .iter()
            .map(|(id, label)| OutlineItem::new(*id, *label, 2)),
    )
}

/// A list whose labels wrap on a narrow screen (a node label; a string truncates).
fn bullets(id: &'static str, items: &[&'static str]) -> List {
    List::new(id)
        .density(ItemDensity::Compact)
        .list_style(ListStyle::Disc)
        .children(items.iter().enumerate().map(|(i, label)| {
            ListItem::new_element(
                ElementId::Name(format!("{id}-{i}").into()),
                Text::new(*label),
            )
        }))
}

fn code(id: &'static str, code: &'static str, language: &'static str) -> CodeBlock {
    // Copy buttons need script upstream; GPUI always runs, so they always show.
    CodeBlock::new(id, code)
        .copy_button(true)
        .language(language)
        .width(relative(1.))
}

fn section(id: &'static str, title: &'static str) -> Stack {
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(Heading::new(HeadingLevel::H2, title).id(id))
}

/// The page.
pub fn page(_window: &mut Window, cx: &mut App) -> AnyElement {
    // Mobile first: one column with the section links on top; wide screens move the links
    // to the rail.
    let mobile = max_width(768., cx);
    let assistant = Card::new().child(
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(
                Stack::horizontal()
                    .wrap(StackWrap::Wrap)
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .child(
                                    icon(outline::SPARKLES)
                                        .size(IconSize::Sm)
                                        .color(IconColor::Secondary),
                                )
                                .child(
                                    Text::new("AI Assistance")
                                        .text_type(TextType::Body)
                                        .weight(TextWeight::Semibold),
                                ),
                        ),
                    )
                    .child(
                        Button::new("documentation-technical-copy", "Copy prompt")
                            .variant(ButtonVariant::Ghost)
                            .size(ElementSize::Sm)
                            .icon(icon(outline::CLIPBOARD))
                            .on_click(|_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(PROMPT.into()))
                            }),
                    )
                    .child(
                        DropdownMenu::new("documentation-technical-more")
                            .button_label("More options")
                            .button_variant(ButtonVariant::Ghost)
                            .button_size(ElementSize::Sm)
                            .icon_only(true)
                            .button_icon(icon(outline::CHEVRON_DOWN))
                            .items(ASSISTANTS.iter().map(|(label, id, body)| {
                                MenuEntry::from(MenuItem::new(*id, *label).on_click(
                                    move |window, cx| {
                                        // Demo only: replace this toast with the link that
                                        // opens the prompt.
                                        show_toast(
                                            ToastOptions::new(*body).unique_id(*id),
                                            window,
                                            cx,
                                        );
                                    },
                                ))
                            })),
                    ),
            )
            .child(
                Text::new(
                    "Help me get set up with Product Name. Based on my project, do the following: 1. Install @astryxdesign/core and import its precompiled reset.css and astryx.css once at the app entry point. 2. Wrap my app in Theme with a theme package such as @astryxdesign/theme-neutral. 3. Replace one existing component with an Astryx equivalent.",
                )
                .text_type(TextType::Body)
                .color(TextColor::Secondary),
            ),
    );
    let article = Stack::vertical()
        .gap(SpacingStep::S8)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S2)
                .child(
                    Text::new("Getting started with Product Name")
                        .element(TextElement::H1)
                        .text_type(TextType::Display1),
                )
                .child(
                    Text::new("Last updated March 30, 2026")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .when(mobile, |el| el.child(outline_nav("documentation-technical-outline-top"))),
        )
        .child(assistant)
        .child(section("prerequisites", "Prerequisites").child(bullets(
            "documentation-technical-prerequisites",
            &[
                "Node.js 18+",
                "React 19 or later",
                "A package manager (npm, yarn, or pnpm)",
            ],
        )))
        .child(Divider::new())
        .child(
            section("install-package", "Install the package")
                .child(
                    Text::new(
                        "Every project starts with installing the core package. This gives you access to all components, tokens, and utilities.",
                    )
                    .text_type(TextType::Body),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(
                            Text::new("Step 1: Install the core package")
                                .text_type(TextType::Body)
                                .weight(TextWeight::Bold),
                        )
                        .child(code(
                            "documentation-technical-install",
                            "npm install @astryxdesign/core",
                            "bash",
                        )),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(
                            Text::new("Step 2: Import the precompiled styles")
                                .text_type(TextType::Body)
                                .weight(TextWeight::Bold),
                        )
                        .child(
                            Text::new(
                                "Astryx ships precompiled CSS, so there is no build plugin to configure. Import the reset and component stylesheets once at your app entry point.",
                            )
                            .text_type(TextType::Body)
                            .color(TextColor::Secondary),
                        )
                        .child(code("documentation-technical-styles", STYLES_CODE, "tsx")),
                ),
        )
        .child(Divider::new())
        .child(
            section("configure-theming", "Configure theming")
                .child(
                    Text::new(
                        "Astryx ships with a default theme that works out of the box. To customize colors, typography, and spacing, install a theme package, import its stylesheet, and wrap your app in Theme.",
                    )
                    .text_type(TextType::Body),
                )
                .child(code("documentation-technical-theme", THEME_CODE, "tsx"))
                .child(
                    Text::new("See the theming guide for the full list of customizable tokens.")
                        .text_type(TextType::Body)
                        .color(TextColor::Secondary),
                ),
        )
        .child(Divider::new())
        .child(section("next-steps", "Next steps").child(bullets(
            "documentation-technical-next",
            &[
                "Fundamental concepts \u{2014} How theming, layout, and composition work",
                "Component API reference \u{2014} Props, variants, and examples for every component",
                "Accessibility \u{2014} Built-in a11y features and ARIA patterns",
                "CLI tools \u{2014} Scaffold projects and manage templates",
                "Design tokens \u{2014} Colors, spacing, typography, and sizing",
            ],
        )));
    let mut layout = Layout::new()
        .height(LayoutHeight::Auto)
        .content_width(px(960.))
        .content(
            LayoutContent::new("documentation-technical-content")
                .role(Role::Main)
                .scrollable(false)
                .padding(SpacingStep::S8)
                .child(article),
        );
    if !mobile {
        // Upstream pins the rail with `position: sticky`; GPUI has no sticky positioning,
        // so the outline sits at the top of the rail.
        layout = layout.end(
            LayoutPanel::new("documentation-technical-rail")
                .scrollable(false)
                .label("On this page")
                .role(Role::Complementary)
                .pt(px(120.))
                .child(outline_nav("documentation-technical-outline")),
        );
    }
    layout.into_any_element()
}
