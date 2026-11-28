//! Upstream template `library` ("Library"): a searchable component library: a search
//! field, category toggle buttons (overflowing into a menu), a sort menu (A-Z, Z-A,
//! Newest) and the matching cards, grouped by category under "All".

use std::cmp::Ordering;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, px,
};
use rustryx::components::button::{ButtonVariant, SelectionMode, ToggleButton, ToggleButtonGroup};
use rustryx::components::containers::{Card, Section, SectionVariant};
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    AspectRatio, Center, Divider, Grid, GridColumns, GridRepeat, Layout, LayoutContent,
    LayoutHeader, SpacingStep, Stack, StackAlign, StackItem, StackItemSize,
};
use rustryx::components::overflow::{OverflowBehavior, OverflowList};
use rustryx::components::overlay::{DropdownMenu, MenuEntry, MenuItem};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextSize, TextType};
use rustryx::prelude::ElementSize;

use super::TemplateImage;
use super::icons::{icon, outline};

const CATEGORIES: [&str; 6] = ["All", "Layout", "Forms", "Navigation", "Feedback", "Data"];

/// Upstream `LibraryItem`: id, name, description, category and image. (The `type` field
/// is data the page never shows.)
type Item = (u32, &'static str, &'static str, &'static str, &'static str);

/// Upstream `ITEMS`.
const ITEMS: [Item; 30] = [
    (
        1,
        "Stack",
        "Vertical and horizontal stack layouts with configurable gap and alignment.",
        "Layout",
        "colorful-home-horizontal-1.png",
    ),
    (
        2,
        "Grid",
        "Responsive grid container with auto-fit columns and gap control.",
        "Layout",
        "illustrative-horizontal-3.png",
    ),
    (
        3,
        "Card",
        "Surface container with optional padding, border, and shadow variants.",
        "Layout",
        "light-working-horizontal-2.png",
    ),
    (
        4,
        "Center",
        "Centers its child both horizontally and vertically.",
        "Layout",
        "moody-scene-horizontal-1.png",
    ),
    (
        5,
        "Section",
        "Semantic page section with optional heading and divider.",
        "Layout",
        "colorful-lifestyle-horizontal-2.png",
    ),
    (
        6,
        "Collapsible",
        "Expandable region with animated height transition.",
        "Layout",
        "light-scene-horizontal-1.png",
    ),
    (
        7,
        "TextInput",
        "Single-line text field with label, placeholder, and validation states.",
        "Forms",
        "moody-working-horizontal-1.png",
    ),
    (
        8,
        "TextArea",
        "Multi-line text field with auto-resize and character count.",
        "Forms",
        "colorful-working-horizontal-3.png",
    ),
    (
        9,
        "CheckboxInput",
        "Checkbox with label, indeterminate state, and group support.",
        "Forms",
        "illustrative-horizontal-1.png",
    ),
    (
        10,
        "RadioList",
        "Group of radio buttons with accessible fieldset wrapper.",
        "Forms",
        "light-home-horizontal-1.png",
    ),
    (
        11,
        "Switch",
        "Toggle switch for binary on/off settings.",
        "Forms",
        "moody-home-horizontal-2.png",
    ),
    (
        12,
        "Selector",
        "Dropdown or inline option selector with single and multi-select modes.",
        "Forms",
        "colorful-product-1.png",
    ),
    (
        13,
        "TabList",
        "Horizontal tab navigation with underline indicator and keyboard support.",
        "Navigation",
        "illustrative-horizontal-5.png",
    ),
    (
        14,
        "TopNav",
        "Application top bar with logo, nav links, and action slots.",
        "Navigation",
        "light-working-horizontal-1.png",
    ),
    (
        15,
        "SideNav",
        "Vertical sidebar navigation with collapsible groups and active states.",
        "Navigation",
        "moody-lifestyle-horizontal-1.png",
    ),
    (
        16,
        "Breadcrumbs",
        "Path trail navigation with separator and truncation support.",
        "Navigation",
        "colorful-home-horizontal-2.png",
    ),
    (
        17,
        "Pagination",
        "Page navigation with prev/next controls and page count display.",
        "Navigation",
        "colorful-working-horizontal-1.png",
    ),
    (
        18,
        "MobileNav",
        "Slide-out navigation drawer for mobile viewports.",
        "Navigation",
        "light-working-horizontal-3.png",
    ),
    (
        19,
        "Badge",
        "Compact label for status, count, or category with semantic color variants.",
        "Feedback",
        "moody-working-horizontal-2.png",
    ),
    (
        20,
        "Banner",
        "Full-width alert bar for info, success, warning, and error messages.",
        "Feedback",
        "illustrative-horizontal-2.png",
    ),
    (
        21,
        "Spinner",
        "Animated loading indicator with size and color variants.",
        "Feedback",
        "colorful-lifestyle-horizontal-1.png",
    ),
    (
        22,
        "ProgressBar",
        "Horizontal bar indicating task completion percentage.",
        "Feedback",
        "light-lifestyle-horizontal-1.png",
    ),
    (
        23,
        "StatusDot",
        "Small dot indicator for presence, health, or pipeline status.",
        "Feedback",
        "moody-home-horizontal-1.png",
    ),
    (
        24,
        "Tooltip",
        "Contextual label that appears on hover with configurable placement.",
        "Feedback",
        "colorful-working-horizontal-2.png",
    ),
    (
        25,
        "Table",
        "Feature-rich data table with sorting, selection, and column resizing.",
        "Data",
        "illustrative-horizontal-4.png",
    ),
    (
        26,
        "Avatar",
        "User profile image with fallback initials and status dot support.",
        "Data",
        "light-working-horizontal-4.png",
    ),
    (
        27,
        "Skeleton",
        "Placeholder shimmer for loading states matching content shapes.",
        "Data",
        "moody-lifestyle-horizontal-2.png",
    ),
    (
        28,
        "HoverCard",
        "Rich popover that appears on hover with arbitrary content.",
        "Data",
        "moody-scene-horizontal-2.png",
    ),
    (
        29,
        "PowerSearch",
        "Command-palette style search with grouped results and keyboard nav.",
        "Data",
        "colorful-product-2.png",
    ),
    (
        30,
        "Typeahead",
        "Autocomplete input with async suggestion loading and selection.",
        "Data",
        "moody-working-horizontal-3.png",
    ),
];

/// `String.prototype.localeCompare` for these ASCII names: letters compare without case
/// first, and lowercase sorts before uppercase on a tie.
fn locale_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| b.cmp(a))
}

/// Upstream `LibraryCard`.
fn library_card(item: &Item) -> Card {
    let (id, name, description, _, image) = *item;
    Card::new()
        .padding(SpacingStep::S0)
        .child(
            AspectRatio::new(16. / 9.)
                .flex_none()
                .child(TemplateImage::new(image, name)),
        )
        .child(
            Section::new()
                .variant(SectionVariant::Transparent)
                .padding(SpacingStep::S4)
                .child(
                    Stack::vertical()
                        .id(("library-card", id as usize))
                        .gap(SpacingStep::S1)
                        .child(Heading::new(HeadingLevel::H3, name))
                        .child(
                            Text::new(description)
                                .text_type(TextType::Body)
                                .size(TextSize::Sm)
                                .color(TextColor::Secondary),
                        ),
                ),
        )
}

/// Upstream `LibrarySection`.
fn library_section(category: &str, items: &[&Item]) -> Stack {
    Stack::vertical()
        .gap(SpacingStep::S6)
        .child(Heading::new(HeadingLevel::H2, category.to_string()))
        .child(
            Grid::new(GridColumns::Responsive {
                min_width: px(320.),
                max: Some(6),
                repeat: GridRepeat::Fill,
            })
            .gap(SpacingStep::S4)
            .children(items.iter().map(|item| library_card(item))),
        )
}

/// The page's state: upstream's `activeTab`, `search` and `sortOrder`.
pub struct Library {
    active_tab: SharedString,
    search: SharedString,
    sort_order: SharedString,
}

impl Library {
    /// Upstream `filtered`.
    fn filtered(&self) -> Vec<&'static Item> {
        let query = self.search.trim();
        let q = self.search.to_lowercase();
        let mut items: Vec<&'static Item> = ITEMS
            .iter()
            .filter(|i| self.active_tab == "All" || self.active_tab == i.3)
            .filter(|i| {
                query.is_empty()
                    || i.1.to_lowercase().contains(&q)
                    || i.2.to_lowercase().contains(&q)
            })
            .collect();
        match self.sort_order.as_ref() {
            "A-Z" => items.sort_by(|a, b| locale_cmp(a.1, b.1)),
            "Z-A" => items.sort_by(|a, b| locale_cmp(b.1, a.1)),
            "Newest" => items.sort_by_key(|i| std::cmp::Reverse(i.0)),
            _ => {}
        }
        items
    }
}

impl Render for Library {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let filtered = self.filtered();
        let set_tab = {
            let this = this.clone();
            move |tab: SharedString, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.active_tab = tab;
                    cx.notify();
                })
            }
        };
        let mut overflow = OverflowList::new("library-categories")
            .gap(SpacingStep::S1)
            .behavior(OverflowBehavior::ObserveParent)
            .overflow_renderer({
                let set_tab = set_tab.clone();
                move |items, _, _| {
                    DropdownMenu::new("library-categories-more")
                        .button_label(format!("+{}", items.len()))
                        .button_variant(ButtonVariant::Ghost)
                        .button_size(ElementSize::Lg)
                        .items(items.iter().filter_map(|item| {
                            let category = *CATEGORIES.get(item.index)?;
                            let set_tab = set_tab.clone();
                            Some(MenuEntry::from(
                                MenuItem::new(category, category)
                                    .on_click(move |_, cx| set_tab(category.into(), cx)),
                            ))
                        }))
                        .into_any_element()
                }
            });
        for category in CATEGORIES {
            overflow = overflow.keyed_item(category, move |_, _| {
                ToggleButton::new(
                    ElementId::Name(format!("library-tab-{category}").into()),
                    category,
                )
                .value(category)
                .size(ElementSize::Lg)
                .into_any_element()
            });
        }
        let sort_entries = ["A-Z", "Z-A", "Newest"].map(|order| {
            let this = this.clone();
            MenuEntry::from(MenuItem::new(order, order).on_click(move |_, cx| {
                this.update(cx, |s, cx| {
                    s.sort_order = order.into();
                    cx.notify();
                })
            }))
        });
        let controls = Stack::vertical()
            .gap(SpacingStep::S4)
            .child({
                let this = this.clone();
                TextInput::new("library-search", "Search", self.search.clone())
                    .label_hidden(true)
                    .placeholder("Search...")
                    .on_change(move |v, _, cx| {
                        this.update(cx, |s, cx| {
                            s.search = v;
                            cx.notify();
                        })
                    })
                    .start_icon(icon(outline::SEARCH))
                    .size(ElementSize::Lg)
            })
            .child(
                Stack::horizontal()
                    .v_align(StackAlign::Center)
                    .gap(SpacingStep::S4)
                    .child(
                        StackItem::new().size(StackItemSize::Fill).child(
                            Stack::vertical().child(
                                ToggleButtonGroup::new(
                                    "library-filter",
                                    "Filter by category",
                                    SelectionMode::Single,
                                )
                                .value([self.active_tab.clone()])
                                .on_change(move |v, _, cx| {
                                    set_tab(v.first().cloned().unwrap_or_else(|| "All".into()), cx)
                                })
                                .child(overflow),
                            ),
                        ),
                    )
                    .child(
                        DropdownMenu::new("library-sort")
                            .button_label(self.sort_order.clone())
                            .button_size(ElementSize::Lg)
                            .items(sort_entries),
                    ),
            );
        let results = if filtered.is_empty() {
            Center::new()
                .child(
                    Text::new("No results found.")
                        .text_type(TextType::Supporting)
                        .color(TextColor::Secondary),
                )
                .into_any_element()
        } else {
            // Upstream `groupedSections`: under "All", one section per category in order.
            let sections: Vec<(SharedString, Vec<&Item>)> = if self.active_tab == "All" {
                CATEGORIES[1..]
                    .iter()
                    .map(|category| {
                        let items: Vec<&Item> = filtered
                            .iter()
                            .copied()
                            .filter(|i| i.3 == *category)
                            .collect();
                        (SharedString::from(*category), items)
                    })
                    .filter(|(_, items)| !items.is_empty())
                    .collect()
            } else {
                vec![(self.active_tab.clone(), filtered.clone())]
            };
            Stack::vertical()
                .gap(SpacingStep::S6)
                .children(sections.into_iter().flat_map(|(category, items)| {
                    [
                        Divider::new().into_any_element(),
                        library_section(&category, &items).into_any_element(),
                    ]
                }))
                .into_any_element()
        };
        Layout::new()
            .header(
                LayoutHeader::new()
                    .has_divider(true)
                    .padding(SpacingStep::S6)
                    .child(Heading::new(HeadingLevel::H1, "Library")),
            )
            .content(
                LayoutContent::new("library-content")
                    .role(Role::Main)
                    .padding(SpacingStep::S6)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S6)
                            .child(controls)
                            .child(results),
                    ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-library", cx, |_, _| Library {
            active_tab: "All".into(),
            search: SharedString::default(),
            sort_order: "A-Z".into(),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_as_locale_compare() {
        let mut names = [
            "TabList",
            "Table",
            "TextInput",
            "TextArea",
            "Tooltip",
            "TopNav",
        ];
        names.sort_by(|a, b| locale_cmp(a, b));
        assert_eq!(
            names,
            [
                "Table",
                "TabList",
                "TextArea",
                "TextInput",
                "Tooltip",
                "TopNav"
            ]
        );
    }
}
