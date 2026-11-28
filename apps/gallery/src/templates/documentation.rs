//! Upstream template `documentation` ("Documentation Overview"): a docs landing page: a
//! gray hero card with a title, blurb and call to action, then the component catalog by
//! category, each component a clickable card with a preview, its name and a three-line
//! description.

use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, Role, Styled, Window, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Card, CardVariant, ClickableCard};
use rustryx::components::layout::{
    Grid, GridColumns, GridRepeat, Layout, LayoutContent, LayoutHeight, SpacingStep, Stack,
    StackAlign, StackItem, StackItemSize,
};
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::text::{
    Heading, HeadingLevel, Text, TextColor, TextElement, TextType, TextWeight,
};
use rustryx::prelude::ElementSize;

use super::max_width;

/// A component's key, name and description.
type Item = (&'static str, &'static str, &'static str);

/// Upstream `COMPONENT_CATEGORIES`.
const COMPONENT_CATEGORIES: [(&str, &[Item]); 4] = [
    (
        "Core",
        &[
            (
                "appshell",
                "AppShell",
                "AppShell provides a foundational page layout with header, sidebar, and content regions. Use it to establish consistent structure across your application.",
            ),
            (
                "avatar",
                "Avatar",
                "Avatars represent a person or entity with an image, initials, or icon. They are commonly used in user profiles, comments, and contact lists.",
            ),
            (
                "badge",
                "Badge",
                "Badges display small counts or status labels. They can be attached to icons, buttons, or list items to surface key information at a glance.",
            ),
            (
                "banner",
                "Banner",
                "Banners show important, non-modal messages at the top of a page or section. They communicate status, warnings, or promotional information.",
            ),
            (
                "button",
                "Button",
                "Buttons let people take action. They can be used in forms, dialogs, and toolbars, or as standalone links.",
            ),
            (
                "calendar",
                "Calendar",
                "Calendar provides a date-picking grid for selecting single dates or date ranges. It integrates with form fields for date input.",
            ),
            (
                "dialog",
                "Dialog",
                "Dialogs are modal overlays that require user attention or action before continuing. They are used for confirmations, forms, and critical decisions.",
            ),
            (
                "dropdownmenu",
                "DropdownMenu",
                "DropdownMenu presents a list of actions or options in a floating overlay. It is triggered by a button and supports nested submenus.",
            ),
            (
                "empty-state",
                "EmptyState",
                "EmptyState provides a placeholder when there is no content to display. It guides users with a message, illustration, and optional call-to-action.",
            ),
            (
                "hovercard",
                "HoverCard",
                "HoverCard shows a rich preview of content when users hover over a trigger element. It is ideal for previewing profiles, links, or details.",
            ),
            (
                "icon",
                "Icon",
                "Icons are small visual symbols that represent actions, objects, or concepts. They improve scannability and reinforce meaning alongside text.",
            ),
            (
                "kbd",
                "Kbd",
                "Kbd renders keyboard shortcut hints in a styled inline element. Use it to show users which key combinations perform specific actions.",
            ),
            (
                "link",
                "Link",
                "Links provide navigation between pages or to external resources. They follow accessible anchor semantics with visual affordance.",
            ),
            (
                "list",
                "List",
                "List displays a vertical set of related items. It supports selection, icons, and metadata for building menus, nav lists, and more.",
            ),
            (
                "popover",
                "Popover",
                "Popover displays rich content in a floating panel anchored to a trigger element. It is used for forms, filters, and contextual tools.",
            ),
            (
                "table",
                "Table",
                "Table displays structured data in rows and columns with support for sorting, selection, and custom cell rendering.",
            ),
            (
                "token",
                "Token",
                "Tokens display compact metadata labels such as tags, categories, or filters. They can be dismissible and support selection state.",
            ),
            (
                "tooltip",
                "Tooltip",
                "Tooltips show concise helper text when users hover over or focus an element. They clarify icons, truncated labels, and controls.",
            ),
        ],
    ),
    (
        "Layout",
        &[
            (
                "card",
                "Card",
                "Cards group related content and actions in a contained surface. They can include headers, media, body text, and action bars.",
            ),
            (
                "divider",
                "Divider",
                "Dividers separate content into distinct sections with a subtle or strong horizontal line. They can optionally include a label.",
            ),
            (
                "grid",
                "Grid",
                "Grid provides a CSS grid-based layout container with configurable columns, rows, and gap. It simplifies responsive multi-column designs.",
            ),
            (
                "stack",
                "Stack",
                "Stack arranges child elements in a row or column with consistent gap spacing. It is the primary tool for one-dimensional layout composition.",
            ),
        ],
    ),
    (
        "Navigation",
        &[
            (
                "breadcrumbs",
                "Breadcrumbs",
                "Breadcrumbs show the user's current location within a navigation hierarchy. They provide quick links back to parent pages.",
            ),
            (
                "sidenav",
                "SideNav",
                "SideNav renders a vertical navigation panel with links, sections, and collapsible groups. It is used as the primary nav in dashboard layouts.",
            ),
            (
                "tablist",
                "TabList",
                "TabList switches between content views using a horizontal row of tabs. Only one tab is active at a time, and content changes without a page reload.",
            ),
            (
                "topnav",
                "TopNav",
                "TopNav provides an app-level navigation bar across the top of the page. It holds branding, primary links, search, and user actions.",
            ),
        ],
    ),
    (
        "Form",
        &[
            (
                "checkboxinput",
                "CheckboxInput",
                "CheckboxInput renders a single checkbox with a label. It is used for boolean opt-in choices like terms acceptance or feature toggles.",
            ),
            (
                "selector",
                "Selector",
                "Selector lets users pick a single item from a dropdown list. It supports search, grouping, and custom option rendering.",
            ),
            (
                "switch",
                "Switch",
                "Switch toggles a setting between on and off states with immediate effect. It is used for preferences, feature flags, and real-time controls.",
            ),
            (
                "textinput",
                "TextInput",
                "TextInput is a single-line text field for short user input like names, emails, and search queries. It supports icons, prefixes, and validation.",
            ),
            (
                "typeahead",
                "Typeahead",
                "Typeahead provides an autocomplete search input that suggests results as the user types. It supports async data sources and custom rendering.",
            ),
        ],
    ),
];

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    // On a phone the spacer's gap squeezes the title until a word breaks, so a phone drops
    // the spacer and narrows the card inset.
    let narrow = max_width(640., cx);
    let hero = Card::new()
        .variant(CardVariant::Gray)
        .padding(if narrow { SpacingStep::S6 } else { SpacingStep::S10 })
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S8)
                .v_align(StackAlign::Center)
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(
                                Text::new("Web overview")
                                    .element(TextElement::H1)
                                    .text_type(TextType::Display1),
                            )
                            .child(
                                Text::new(
                                    "An open-source UI library to help developers quickly build beautiful, accessible products.",
                                )
                                .text_type(TextType::Large)
                                .weight(TextWeight::Normal)
                                .color(TextColor::Secondary),
                            )
                            .child(
                                Stack::horizontal().child(
                                    Button::new("documentation-start", "Get started")
                                        .variant(ButtonVariant::Primary)
                                        .size(ElementSize::Lg)
                                        .href("#"),
                                ),
                            ),
                    ),
                )
                .when_some((!narrow).then(|| StackItem::new().size(StackItemSize::Fill)), |el, spacer| {
                    el.child(spacer)
                }),
        );
    let radius = t.radius.element;
    let categories = COMPONENT_CATEGORIES.iter().map(|(label, items)| {
        Stack::vertical()
            .id(ElementId::Name(format!("documentation-{label}").into()))
            .gap(SpacingStep::S4)
            .child(Heading::new(HeadingLevel::H2, *label))
            .child(
                // The negative margin offsets each card's 8 px padding, so the content
                // stays aligned while every card keeps a padded press target.
                Grid::new(GridColumns::Responsive {
                    min_width: px(260.),
                    max: None,
                    repeat: GridRepeat::Fill,
                })
                .gap(SpacingStep::S2)
                .m(px(-8.))
                .children(items.iter().map(move |(key, name, desc)| {
                    ClickableCard::new(
                        ElementId::Name(format!("documentation-open-{key}").into()),
                        format!("Open {name}"),
                    )
                    .on_click(move |_, window, cx| {
                        // Demo only: replace this toast with the link to the section.
                        show_toast(
                            ToastOptions::new(format!("Demo: the {name} docs would open here"))
                                .unique_id(format!("open-{key}")),
                            window,
                            cx,
                        );
                    })
                    .variant(CardVariant::Transparent)
                    .padding(SpacingStep::S2)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S3)
                            .child(
                                Card::new()
                                    .variant(CardVariant::Muted)
                                    .padding(SpacingStep::S0)
                                    .min_height(px(160.))
                                    .rounded(radius),
                            )
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S0_5)
                                    .child(
                                        Text::new(*name)
                                            .text_type(TextType::Body)
                                            .weight(TextWeight::Bold),
                                    )
                                    .child(
                                        Text::new(*desc)
                                            .text_type(TextType::Body)
                                            .color(TextColor::Secondary)
                                            .max_lines(3),
                                    ),
                            ),
                    )
                })),
            )
    });
    Layout::new()
        .height(LayoutHeight::Fill)
        .content_width(px(1200.))
        .content(
            LayoutContent::new("documentation-content")
                .role(Role::Main)
                .padding(SpacingStep::S8)
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S10)
                        .child(hero)
                        .children(categories),
                ),
        )
        .into_any_element()
}
