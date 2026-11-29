//! Upstream template `theme-showcase` ("Theme Showcase"): a multi-surface comparison shell. Sample
//! product screens (a storefront with a sign-in dialog, checkout, chat, revenue activity
//! and an inventory table) drawn in the active theme on one responsive canvas.
//!
//! The gallery's section is also its theme showcase, as upstream's docsite `/themes`
//! page is: a picker of every shipped theme (each card painted in its own theme) and a
//! light and dark switch, over the store (upstream `ThemeShowcaseStore`) drawn in the
//! picked theme with that theme's own products and inventory
//! (`themeShowcaseContent.ts`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, ElementId, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, canvas, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use rustryx::components::app_shell::{AppShell, AppShellVariant};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::chat::{
    ChatComposer, ChatMessage, ChatMessageBubble, ChatMessageBubbleVariant, ChatMessageList,
    ChatMessageSender, ChatSystemMessage,
};
use rustryx::components::choice::{CheckboxInput, RadioList, RadioListItem};
use rustryx::components::containers::{Card, CardVariant, Section, SectionVariant, SelectableCard};
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::{InputType, NumberInput, TextInput};
use rustryx::components::item::Item;
use rustryx::components::layout::{
    AspectFit, AspectRatio, Center, CenterAxis, Divider, DividerVariant, Grid, GridColumns,
    GridRepeat, Layout, LayoutContent, LayoutFooter, LayoutHeader, LayoutHeight, SpacingStep,
    Stack, StackAlign, StackItem, StackItemSize, StackWrap, VisuallyHidden,
};
use rustryx::components::link::Link;
use rustryx::components::overlay::{
    AlertDialogController, AlertOptions, DialogController, DialogHeader, DialogPurpose, MenuEntry,
    MenuItem, MoreMenu,
};
use rustryx::components::scrollable_area::{ScrollAxis, ScrollableArea};
use rustryx::components::selector::{Selector, SelectorOptionData};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::table::{
    Table, TableColumn, TableColumnAlign, TableDensity, TableDividers, TableRecord, TableValue,
    pixel, proportional_min,
};
use rustryx::components::text::{
    DisplayType, Heading, HeadingLevel, Justify, Text, TextColor, TextDisplay, TextType, TextWeight,
};
use rustryx::components::top_nav::{TopNav, TopNavHeading, TopNavItem};
use rustryx::prelude::ElementSize;
use rustryx::theme::{Appearance, Pointer, ResolvedTheme, Theme};

use super::icons::{icon, lucide, outline};
use super::kit::{locale_int, toast};
use super::{TemplateImage, frame};

/// Upstream `ProductSpec`.
#[derive(Clone, Copy, Debug)]
struct Product {
    name: &'static str,
    description: &'static str,
    badge: &'static str,
    badge_variant: BadgeVariant,
}

/// Upstream `InventoryRow`.
#[derive(Clone, Debug)]
struct InventoryRow {
    id: &'static str,
    name: &'static str,
    meta: &'static str,
    available: i64,
    location: &'static str,
    category: Option<&'static str>,
    tags: &'static [(&'static str, BadgeVariant)],
    image_key: Option<&'static str>,
    thumbnail_fallback: &'static str,
    selected: bool,
}

impl TableRecord for InventoryRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "name" => self.name.into(),
            "available" => self.available.into(),
            "location" => self.location.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `ThemeShowcaseProps`: the photos by slot, the three hero products and the
/// inventory rows.
struct Content {
    images: &'static [(&'static str, &'static str)],
    products: [Product; 3],
    inventory: &'static [InventoryRow],
}

impl Content {
    /// `images[key]`.
    fn image(&self, key: &str) -> Option<&'static str> {
        self.images.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    /// The docsite's `getThemeShowcaseContent(slug)`, else the template's defaults.
    fn for_theme(slug: &str) -> &'static Content {
        match slug {
            "matcha" => &MATCHA_CONTENT,
            "butter" => &BUTTER_CONTENT,
            "stone" => &STONE_CONTENT,
            "y2k" => &Y2K_CONTENT,
            "gothic" => &GOTHIC_CONTENT,
            _ => &DEFAULT_CONTENT,
        }
    }
}

/// Upstream `PRODUCT_IMAGE_KEYS`.
const PRODUCT_IMAGE_KEYS: [&str; 3] = ["watch", "headphones", "backpack"];

/// upstream `DEFAULT_IMAGES`, `DEFAULT_PRODUCTS` and `DEFAULT_INVENTORY`.
static DEFAULT_CONTENT: Content = Content {
    images: &[
        ("watch", "Neutral-Watch.png"),
        ("headphones", "Neutral-Headphones.png"),
        ("backpack", "Neutral-Backpack.png"),
        ("wallet", "Neutral-Wallet.png"),
        ("tumbler", "Neutral-Tumbler.png"),
        ("throw_", "Neutral-Blanket.png"),
    ],
    products: [
        Product {
            name: "Minimalist Watch",
            description: "Clean design meets everyday durability.",
            badge: "New",
            badge_variant: BadgeVariant::Blue,
        },
        Product {
            name: "Wireless Headphones",
            description: "Immersive sound, all-day comfort.",
            badge: "Popular",
            badge_variant: BadgeVariant::Green,
        },
        Product {
            name: "Canvas Backpack",
            description: "Water-resistant canvas with a quiet, modern profile.",
            badge: "Limited",
            badge_variant: BadgeVariant::Yellow,
        },
    ],
    inventory: &[
        InventoryRow {
            id: "a",
            name: "Minimalist Watch",
            meta: "Stainless steel, sapphire crystal",
            available: 42,
            location: "Aisle 3",
            category: Some("Wearables"),
            tags: &[("New", BadgeVariant::Blue)],
            image_key: Some("watch"),
            thumbnail_fallback: "M",
            selected: false,
        },
        InventoryRow {
            id: "b",
            name: "Wireless Headphones",
            meta: "ANC, 30hr battery",
            available: 128,
            location: "Aisle 1",
            category: Some("Audio"),
            tags: &[("Popular", BadgeVariant::Green)],
            image_key: Some("headphones"),
            thumbnail_fallback: "W",
            selected: true,
        },
        InventoryRow {
            id: "c",
            name: "Canvas Backpack",
            meta: "Water-resistant, 25L",
            available: 63,
            location: "Aisle 2",
            category: Some("Bags"),
            tags: &[("Limited", BadgeVariant::Yellow)],
            image_key: Some("backpack"),
            thumbnail_fallback: "C",
            selected: false,
        },
        InventoryRow {
            id: "d",
            name: "Leather Wallet",
            meta: "Full-grain, RFID blocking",
            available: 15,
            location: "Aisle 4",
            category: Some("Wearables"),
            tags: &[("Leather", BadgeVariant::Yellow)],
            image_key: Some("wallet"),
            thumbnail_fallback: "L",
            selected: true,
        },
        InventoryRow {
            id: "e",
            name: "Travel Tumbler",
            meta: "Vacuum insulated, 16oz",
            available: 87,
            location: "Aisle 5",
            category: Some("Drinkware"),
            tags: &[("Drinkware", BadgeVariant::Green)],
            image_key: Some("tumbler"),
            thumbnail_fallback: "T",
            selected: false,
        },
        InventoryRow {
            id: "f",
            name: "Linen Throw",
            meta: "Heavyweight, oat",
            available: 24,
            location: "Aisle 6",
            category: Some("Home"),
            tags: &[("Home", BadgeVariant::Orange)],
            image_key: Some("throw_"),
            thumbnail_fallback: "L",
            selected: true,
        },
    ],
};

/// the docsite's `MATCHA_CONTENT` (`themeShowcaseContent.ts`).
static MATCHA_CONTENT: Content = Content {
    images: &[
        ("watch", "images/matcha/preview-watch.png"),
        ("headphones", "images/matcha/preview-headphones.png"),
        ("backpack", "images/matcha/preview-backpack.png"),
        ("wallet", "images/matcha/preview-wallet.png"),
        ("tumbler", "images/matcha/preview-tumbler.png"),
        ("throw_", "images/matcha/preview-throw.png"),
    ],
    products: [
        Product {
            name: "Matcha",
            description: "Stone-ground ceremonial matcha over cold milk.",
            badge: "Classic",
            badge_variant: BadgeVariant::Green,
        },
        Product {
            name: "Strawberry Matcha",
            description: "Fresh strawberry purée layered with bright matcha.",
            badge: "Seasonal",
            badge_variant: BadgeVariant::Orange,
        },
        Product {
            name: "Ube Matcha",
            description: "Creamy ube and matcha for a sweet, earthy swirl.",
            badge: "New",
            badge_variant: BadgeVariant::Blue,
        },
    ],
    inventory: &[
        InventoryRow {
            id: "a",
            name: "Matcha",
            meta: "Ceremonial grade, oat or whole",
            available: 64,
            location: "Bar 1",
            category: None,
            tags: &[("Classic", BadgeVariant::Green)],
            image_key: Some("watch"),
            thumbnail_fallback: "M",
            selected: false,
        },
        InventoryRow {
            id: "b",
            name: "Strawberry Matcha",
            meta: "Real fruit purée, no syrup",
            available: 38,
            location: "Bar 2",
            category: None,
            tags: &[("Seasonal", BadgeVariant::Orange)],
            image_key: Some("headphones"),
            thumbnail_fallback: "S",
            selected: true,
        },
        InventoryRow {
            id: "c",
            name: "Ube Matcha",
            meta: "Ube cream, double shot",
            available: 51,
            location: "Bar 2",
            category: None,
            tags: &[("New", BadgeVariant::Blue)],
            image_key: Some("backpack"),
            thumbnail_fallback: "U",
            selected: false,
        },
        InventoryRow {
            id: "d",
            name: "Vanilla Matcha",
            meta: "Madagascar vanilla bean",
            available: 12,
            location: "Bar 3",
            category: None,
            tags: &[("Smooth", BadgeVariant::Yellow)],
            image_key: Some("wallet"),
            thumbnail_fallback: "V",
            selected: true,
        },
        InventoryRow {
            id: "e",
            name: "Hazelnut Matcha",
            meta: "Toasted hazelnut, whipped top",
            available: 27,
            location: "Bar 3",
            category: None,
            tags: &[("Rich", BadgeVariant::Green)],
            image_key: Some("tumbler"),
            thumbnail_fallback: "H",
            selected: false,
        },
        InventoryRow {
            id: "f",
            name: "Matcha Mocha",
            meta: "Dark chocolate, single origin",
            available: 19,
            location: "Bar 4",
            category: None,
            tags: &[("Bold", BadgeVariant::Orange)],
            image_key: Some("throw_"),
            thumbnail_fallback: "M",
            selected: true,
        },
    ],
};

/// the docsite's `BUTTER_CONTENT` (`themeShowcaseContent.ts`).
static BUTTER_CONTENT: Content = Content {
    images: &[
        ("watch", "images/butter/preview-watch.png"),
        ("headphones", "images/butter/preview-headphones.png"),
        ("backpack", "images/butter/preview-backpack.png"),
        ("wallet", "images/butter/preview-wallet.png"),
        ("tumbler", "images/butter/preview-tumbler.png"),
        ("throw_", "images/butter/preview-throw.png"),
    ],
    products: [
        Product {
            name: "Butter Croissant",
            description: "Flaky, laminated layers baked golden each morning.",
            badge: "Fresh",
            badge_variant: BadgeVariant::Yellow,
        },
        Product {
            name: "Pancakes",
            description: "Stacked tall with a melting pat of butter.",
            badge: "Popular",
            badge_variant: BadgeVariant::Orange,
        },
        Product {
            name: "Belgian Waffle",
            description: "Deep pockets made for syrup and butter.",
            badge: "New",
            badge_variant: BadgeVariant::Green,
        },
    ],
    inventory: &[
        InventoryRow {
            id: "a",
            name: "Butter Croissant",
            meta: "All-butter, 27 layers",
            available: 64,
            location: "Case 1",
            category: None,
            tags: &[("Fresh", BadgeVariant::Yellow)],
            image_key: Some("watch"),
            thumbnail_fallback: "C",
            selected: false,
        },
        InventoryRow {
            id: "b",
            name: "Pancakes",
            meta: "Stack of three",
            available: 38,
            location: "Griddle",
            category: None,
            tags: &[("Popular", BadgeVariant::Orange)],
            image_key: Some("headphones"),
            thumbnail_fallback: "P",
            selected: true,
        },
        InventoryRow {
            id: "c",
            name: "Belgian Waffle",
            meta: "Liège style, pearl sugar",
            available: 51,
            location: "Griddle",
            category: None,
            tags: &[("New", BadgeVariant::Green)],
            image_key: Some("backpack"),
            thumbnail_fallback: "W",
            selected: false,
        },
        InventoryRow {
            id: "d",
            name: "Buttered Toast",
            meta: "Sourdough, thick cut",
            available: 12,
            location: "Case 2",
            category: None,
            tags: &[("Classic", BadgeVariant::Yellow)],
            image_key: Some("wallet"),
            thumbnail_fallback: "T",
            selected: true,
        },
        InventoryRow {
            id: "e",
            name: "Cultured Butter",
            meta: "European style, salted",
            available: 27,
            location: "Cooler",
            category: None,
            tags: &[("Staple", BadgeVariant::Orange)],
            image_key: Some("tumbler"),
            thumbnail_fallback: "B",
            selected: false,
        },
        InventoryRow {
            id: "f",
            name: "Almond Croissant",
            meta: "Frangipane filled",
            available: 19,
            location: "Case 1",
            category: None,
            tags: &[("Limited", BadgeVariant::Green)],
            image_key: Some("throw_"),
            thumbnail_fallback: "A",
            selected: true,
        },
    ],
};

/// the docsite's `STONE_CONTENT` (`themeShowcaseContent.ts`).
static STONE_CONTENT: Content = Content {
    images: &[
        ("watch", "images/stone/preview-watch.png"),
        ("headphones", "images/stone/preview-headphones.png"),
        ("backpack", "images/stone/preview-backpack.png"),
        ("wallet", "images/stone/preview-wallet.png"),
        ("tumbler", "images/stone/preview-tumbler.png"),
        ("throw_", "images/stone/preview-throw.png"),
    ],
    products: [
        Product {
            name: "Speckled Bowl",
            description: "Hand-thrown stoneware with a raw clay foot.",
            badge: "New",
            badge_variant: BadgeVariant::Blue,
        },
        Product {
            name: "Ceramic Cup",
            description: "Everyday cup and saucer with a tactile finish.",
            badge: "Popular",
            badge_variant: BadgeVariant::Green,
        },
        Product {
            name: "Stoneware Plate",
            description: "Reactive matte glaze in a soft olive tone.",
            badge: "Limited",
            badge_variant: BadgeVariant::Yellow,
        },
    ],
    inventory: &[
        InventoryRow {
            id: "a",
            name: "Speckled Bowl",
            meta: "Stoneware, 16cm",
            available: 64,
            location: "Shelf 1",
            category: None,
            tags: &[("New", BadgeVariant::Blue)],
            image_key: Some("watch"),
            thumbnail_fallback: "B",
            selected: false,
        },
        InventoryRow {
            id: "b",
            name: "Ceramic Cup",
            meta: "Cup + saucer, 8oz",
            available: 38,
            location: "Shelf 2",
            category: None,
            tags: &[("Popular", BadgeVariant::Green)],
            image_key: Some("headphones"),
            thumbnail_fallback: "C",
            selected: true,
        },
        InventoryRow {
            id: "c",
            name: "Stoneware Plate",
            meta: "Reactive glaze, 22cm",
            available: 51,
            location: "Shelf 1",
            category: None,
            tags: &[("Limited", BadgeVariant::Yellow)],
            image_key: Some("backpack"),
            thumbnail_fallback: "P",
            selected: false,
        },
        InventoryRow {
            id: "d",
            name: "Serving Bowl",
            meta: "Two-tone, 24cm",
            available: 15,
            location: "Shelf 3",
            category: None,
            tags: &[("Tableware", BadgeVariant::Orange)],
            image_key: Some("wallet"),
            thumbnail_fallback: "S",
            selected: true,
        },
        InventoryRow {
            id: "e",
            name: "Stoneware Teapot",
            meta: "Matte clay, 700ml",
            available: 27,
            location: "Shelf 2",
            category: None,
            tags: &[("Kitchen", BadgeVariant::Green)],
            image_key: Some("tumbler"),
            thumbnail_fallback: "T",
            selected: false,
        },
        InventoryRow {
            id: "f",
            name: "Bud Vase",
            meta: "Olive glaze, 18cm",
            available: 19,
            location: "Shelf 1",
            category: None,
            tags: &[("Small batch", BadgeVariant::Orange)],
            image_key: Some("throw_"),
            thumbnail_fallback: "V",
            selected: true,
        },
    ],
};

/// the docsite's `Y2K_CONTENT` (`themeShowcaseContent.ts`).
static Y2K_CONTENT: Content = Content {
    images: &[
        ("watch", "images/y2k/preview-watch.png"),
        ("headphones", "images/y2k/preview-headphones.png"),
        ("backpack", "images/y2k/preview-backpack.png"),
        ("wallet", "images/y2k/preview-wallet.png"),
        ("tumbler", "images/y2k/preview-tumbler.png"),
        ("throw_", "images/y2k/preview-throw.png"),
    ],
    products: [
        Product {
            name: "Phone",
            description: "Iridescent clamshell with a rainbow screen.",
            badge: "Retro",
            badge_variant: BadgeVariant::Blue,
        },
        Product {
            name: "Glow Star Set",
            description: "Glow-in-the-dark stars, pack of three.",
            badge: "Popular",
            badge_variant: BadgeVariant::Green,
        },
        Product {
            name: "Butterfly",
            description: "Sparkly stick-on in pastel chrome.",
            badge: "New",
            badge_variant: BadgeVariant::Purple,
        },
    ],
    inventory: &[
        InventoryRow {
            id: "a",
            name: "Phone",
            meta: "Iridescent, rainbow LCD",
            available: 64,
            location: "Bin 1",
            category: None,
            tags: &[("Retro", BadgeVariant::Blue)],
            image_key: Some("watch"),
            thumbnail_fallback: "P",
            selected: false,
        },
        InventoryRow {
            id: "b",
            name: "Glow Star Set",
            meta: "Glow-in-the-dark, pack of 3",
            available: 38,
            location: "Bin 2",
            category: None,
            tags: &[("Popular", BadgeVariant::Green)],
            image_key: Some("headphones"),
            thumbnail_fallback: "S",
            selected: true,
        },
        InventoryRow {
            id: "c",
            name: "Butterfly",
            meta: "Stick-on, pastel chrome",
            available: 51,
            location: "Bin 2",
            category: None,
            tags: &[("New", BadgeVariant::Purple)],
            image_key: Some("backpack"),
            thumbnail_fallback: "B",
            selected: false,
        },
        InventoryRow {
            id: "d",
            name: "Puffy Heart Charm",
            meta: "Squishy, holo finish",
            available: 12,
            location: "Bin 3",
            category: None,
            tags: &[("Classic", BadgeVariant::Pink)],
            image_key: Some("wallet"),
            thumbnail_fallback: "H",
            selected: true,
        },
        InventoryRow {
            id: "e",
            name: "Daisy Charm",
            meta: "Holographic, clip-on",
            available: 27,
            location: "Bin 3",
            category: None,
            tags: &[("Cute", BadgeVariant::Pink)],
            image_key: Some("tumbler"),
            thumbnail_fallback: "D",
            selected: false,
        },
        InventoryRow {
            id: "f",
            name: "Inflatable Couch",
            meta: "Transparent pink, 2-seater",
            available: 19,
            location: "Bin 1",
            category: None,
            tags: &[("Limited", BadgeVariant::Pink)],
            image_key: Some("throw_"),
            thumbnail_fallback: "C",
            selected: true,
        },
    ],
};

/// the docsite's `GOTHIC_CONTENT` (`themeShowcaseContent.ts`).
static GOTHIC_CONTENT: Content = Content {
    images: &[
        ("watch", "images/gothic/preview-watch.png"),
        ("headphones", "images/gothic/preview-headphones.png"),
        ("backpack", "images/gothic/preview-backpack.png"),
        ("wallet", "images/gothic/preview-wallet.png"),
        ("tumbler", "images/gothic/preview-tumbler.png"),
        ("throw_", "images/gothic/preview-throw.png"),
    ],
    products: [
        Product {
            name: "Sea Holly",
            description: "A single preserved thistle stem with a steely bloom.",
            badge: "New",
            badge_variant: BadgeVariant::Blue,
        },
        Product {
            name: "Garden Rose",
            description: "One peach bloom, cut fresh each morning.",
            badge: "Popular",
            badge_variant: BadgeVariant::Red,
        },
        Product {
            name: "Ranunculus",
            description: "Layered petals in a soft mauve.",
            badge: "Limited",
            badge_variant: BadgeVariant::Purple,
        },
    ],
    inventory: &[
        InventoryRow {
            id: "a",
            name: "Sea Holly",
            meta: "Preserved, single stem",
            available: 64,
            location: "Cooler 1",
            category: None,
            tags: &[("New", BadgeVariant::Blue)],
            image_key: Some("watch"),
            thumbnail_fallback: "S",
            selected: false,
        },
        InventoryRow {
            id: "b",
            name: "Garden Rose",
            meta: "Fresh cut, peach",
            available: 38,
            location: "Cooler 2",
            category: None,
            tags: &[("Popular", BadgeVariant::Red)],
            image_key: Some("headphones"),
            thumbnail_fallback: "R",
            selected: true,
        },
        InventoryRow {
            id: "c",
            name: "Ranunculus",
            meta: "Fresh cut, mauve",
            available: 51,
            location: "Cooler 2",
            category: None,
            tags: &[("Limited", BadgeVariant::Purple)],
            image_key: Some("backpack"),
            thumbnail_fallback: "R",
            selected: false,
        },
        InventoryRow {
            id: "d",
            name: "Coral Poppy",
            meta: "Fresh cut, single stem",
            available: 15,
            location: "Cooler 3",
            category: None,
            tags: &[("Seasonal", BadgeVariant::Orange)],
            image_key: Some("wallet"),
            thumbnail_fallback: "P",
            selected: true,
        },
        InventoryRow {
            id: "e",
            name: "Pink Tulip",
            meta: "Fresh cut, single stem",
            available: 27,
            location: "Cooler 2",
            category: None,
            tags: &[("Spring", BadgeVariant::Pink)],
            image_key: Some("tumbler"),
            thumbnail_fallback: "T",
            selected: false,
        },
        InventoryRow {
            id: "f",
            name: "Dried Nigella Pods",
            meta: "Preserved, branch",
            available: 19,
            location: "Cooler 1",
            category: None,
            tags: &[("Small batch", BadgeVariant::Green)],
            image_key: Some("throw_"),
            thumbnail_fallback: "N",
            selected: true,
        },
    ],
};

/// Upstream `SUGGESTED_QUESTIONS`.
const SUGGESTED_QUESTIONS: [&str; 3] = [
    "Reschedule delivery",
    "Update shipping address",
    "Start a return",
];

/// Upstream `ACTIVITY`: label, detail, amount and whether it is a refund.
const ACTIVITY: [(&str, &str, i64, bool); 5] = [
    ("Order #1043", "Placed · 1:59 pm", 248, false),
    ("Order #1041", "Refunded · 12:40 pm", -89, true),
    ("Order #1040", "Placed · 10:30 am", 156, false),
    ("Order #1038", "Placed · 9:11 am", 412, false),
    ("Order #1037", "Placed · 8:42 am", 95, false),
];

/// Upstream `LOW_STOCK_THRESHOLD`.
const LOW_STOCK_THRESHOLD: i64 = 25;

/// Upstream `formatAmount`.
fn format_amount(amount: i64) -> String {
    let sign = if amount < 0 { '\u{2212}' } else { '+' };
    format!("{sign}${}", locale_int(amount.abs()))
}

/// Upstream `ProductCard`'s state: the quantity and whether it was added.
#[derive(Clone, Copy)]
struct ProductState {
    quantity: Option<f64>,
    added: bool,
}

impl Default for ProductState {
    fn default() -> Self {
        ProductState {
            quantity: Some(1.),
            added: false,
        }
    }
}

/// Upstream `CheckoutCard`'s state.
struct Checkout {
    email: SharedString,
    shipping: SharedString,
    payment: &'static str,
    card_number: SharedString,
    expiry: SharedString,
    cvc: SharedString,
    country: Option<SharedString>,
    save_information: bool,
    show_payment_preview: bool,
}

/// Upstream `InventoryCard`'s state, for one inventory.
struct Inventory {
    /// The inventory it belongs to (upstream keys the card by its row names).
    key: String,
    query: SharedString,
    category: Option<SharedString>,
    location: Option<SharedString>,
    tag: Option<SharedString>,
    selected: HashSet<&'static str>,
}

impl Inventory {
    fn new(rows: &'static [InventoryRow]) -> Self {
        Inventory {
            key: inventory_key(rows),
            query: SharedString::default(),
            category: None,
            location: None,
            tag: None,
            selected: rows.iter().filter(|r| r.selected).map(|r| r.id).collect(),
        }
    }
}

fn inventory_key(rows: &[InventoryRow]) -> String {
    rows.iter().map(|r| r.name).collect::<Vec<_>>().join("|")
}

/// The showcase's state: every card's, as upstream keeps it in each component.
pub struct Showcase {
    /// Whether this is the standalone page (an AppShell) or the embeddable store.
    standalone: bool,
    /// The products' state by product name (upstream keys each card by its name).
    products: HashMap<&'static str, ProductState>,
    checkout: Checkout,
    draft: SharedString,
    messages: Vec<(usize, SharedString)>,
    /// Upstream `useChatStreamScroll`'s lock: the conversation follows a sent message.
    follow: bool,
    chat_scroll: gpui::ScrollHandle,
    /// The page's own scroller.
    page_scroll: gpui::ScrollHandle,
    inventory: Option<Inventory>,
    sign_in_email: SharedString,
    sign_in_password: SharedString,
}

/// A state setter for a control's `on_change`.
fn set<V: 'static>(
    this: &Entity<Showcase>,
    f: impl Fn(&mut Showcase, V) + 'static,
) -> impl Fn(V, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |v, _, cx| {
        this.update(cx, |s, cx| {
            f(s, v);
            cx.notify();
        })
    }
}

/// A demo action's toast.
fn demo(
    body: &'static str,
    id: &'static str,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        toast(body, id, window, cx)
    }
}

/// An icon-only ghost button with its tooltip (upstream's toolbar buttons).
fn icon_button(
    id: impl Into<ElementId>,
    label: &'static str,
    glyph: &'static str,
    size: ElementSize,
    icon_size: IconSize,
) -> Button {
    Button::new(id, label)
        .variant(ButtonVariant::Ghost)
        .size(size)
        .icon_only(true)
        .tooltip(label)
        .icon(icon(glyph).size(icon_size))
}

impl Showcase {
    fn new(standalone: bool) -> Self {
        Showcase {
            standalone,
            products: HashMap::new(),
            checkout: Checkout {
                email: SharedString::default(),
                shipping: "economy".into(),
                payment: "card",
                card_number: SharedString::default(),
                expiry: SharedString::default(),
                cvc: SharedString::default(),
                country: Some("us".into()),
                save_information: true,
                show_payment_preview: false,
            },
            draft: SharedString::default(),
            messages: Vec::new(),
            follow: false,
            chat_scroll: gpui::ScrollHandle::new(),
            page_scroll: gpui::ScrollHandle::new(),
            inventory: None,
            sign_in_email: SharedString::default(),
            sign_in_password: SharedString::default(),
        }
    }

    /// Upstream `ShowcaseNavigation`.
    fn navigation(this: Entity<Showcase>, is_mobile: bool, sign_in: DialogController) -> TopNav {
        let nav_item = |label: &'static str| {
            TopNavItem::new(
                ElementId::Name(format!("theme-showcase-nav-{label}").into()),
                label,
            )
            .href("#")
        };
        let mut nav = TopNav::new("theme-showcase-nav")
            .label("Theme preview navigation")
            .heading(TopNavHeading::new("theme-showcase-heading").heading("Studio"))
            .end_content(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S0_5)
                            .child(
                                icon_button(
                                    "theme-showcase-search",
                                    "Search",
                                    lucide::SEARCH,
                                    ElementSize::Md,
                                    IconSize::Md,
                                )
                                .href("#"),
                            )
                            .child(
                                icon_button(
                                    "theme-showcase-account",
                                    "Account",
                                    lucide::USER,
                                    ElementSize::Md,
                                    IconSize::Md,
                                )
                                .href("#"),
                            )
                            .child(
                                icon_button(
                                    "theme-showcase-cart",
                                    "Cart",
                                    lucide::SHOPPING_BAG,
                                    ElementSize::Md,
                                    IconSize::Md,
                                )
                                .href("#"),
                            ),
                    )
                    .child(
                        Button::new("theme-showcase-sign-in", "Sign in")
                            .variant(ButtonVariant::Primary)
                            .on_click(move |_, window, cx| {
                                // A reopened dialog starts with an empty form.
                                this.update(cx, |s, _| {
                                    s.sign_in_email = SharedString::default();
                                    s.sign_in_password = SharedString::default();
                                });
                                let form = sign_in_form(this.clone(), sign_in.clone());
                                sign_in.show(
                                    form,
                                    Some(Rc::new(|dialog| {
                                        dialog.purpose(DialogPurpose::Form).width(px(400.))
                                    })),
                                    window,
                                    cx,
                                );
                            }),
                    ),
            );
        if !is_mobile {
            nav = nav.center_content(
                Stack::horizontal()
                    .child(nav_item("Shop").selected(true))
                    .child(nav_item("New In"))
                    .child(nav_item("Stories"))
                    .child(nav_item("Help")),
            );
        }
        nav
    }

    /// Upstream `ShowcaseContent`.
    fn content(
        &mut self,
        content: &'static Content,
        heading_level: HeadingLevel,
        is_mobile: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stack {
        // Upstream wraps this in a `Layout` and a `LayoutContent`, both unpadded and not
        // scrolling: a plain column draws the same and keeps the tree shallow enough for a
        // debug build's main-thread stack.
        Stack::vertical()
            .gap(SpacingStep::S0)
            .child(self.store_preview(content, heading_level, cx))
            // Upstream's transparent Section: only its padding shows.
            .child(
                self.card_showcase(content, is_mobile, window, cx)
                    .padding(SpacingStep::S6),
            )
    }

    /// Upstream `StorePreview`.
    fn store_preview(
        &mut self,
        content: &'static Content,
        heading_level: HeadingLevel,
        cx: &mut Context<Self>,
    ) -> Section {
        let this = cx.entity();
        // Upstream centres on both axes; in a box as tall as its content only the
        // horizontal centring shows.
        Section::new()
            .padding(SpacingStep::S6)
            .variant(SectionVariant::Transparent)
            .child(
                Center::new().axis(CenterAxis::Horizontal).child(
                    Stack::vertical()
                        .gap(SpacingStep::S10)
                        .w_full()
                        .max_w(px(880.))
                        .child(
                            Center::new().axis(CenterAxis::Horizontal).child(
                                Stack::vertical()
                                    .gap(SpacingStep::S4)
                                    .h_align(StackAlign::Center)
                                    .max_w(px(560.))
                                    .child(
                                        Heading::new(
                                            HeadingLevel::H1,
                                            "Little joys,\neverywhere you go",
                                        )
                                        .accessibility_level(heading_level)
                                        .display_type(DisplayType::Display2)
                                        .color(TextColor::Accent)
                                        .justify(Justify::Center),
                                    )
                                    .child(
                                        Text::new(
                                            "We believe the smallest details are the ones that matter most. Turn an ordinary day into something worth remembering.",
                                        )
                                        .text_type(TextType::Body)
                                        .color(TextColor::Secondary)
                                        .justify(Justify::Center),
                                    ),
                            ),
                        )
                        .child(
                            Grid::new(GridColumns::Responsive {
                                min_width: px(200.),
                                max: Some(3),
                                repeat: GridRepeat::Fit,
                            })
                            .id("theme-showcase-products")
                            .gap(SpacingStep::S4)
                            .children(content.products.iter().enumerate().map(|(index, product)| {
                                let state = self.products.get(product.name).copied().unwrap_or_default();
                                product_card(
                                    &this,
                                    *product,
                                    state,
                                    content.image(PRODUCT_IMAGE_KEYS[index]),
                                )
                            })),
                        ),
                ),
            )
    }

    /// Upstream `CardShowcase`.
    fn card_showcase(
        &mut self,
        content: &'static Content,
        is_mobile: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stack {
        Stack::vertical()
            .gap(SpacingStep::S8)
            .child(
                Stack::horizontal()
                    .gap(SpacingStep::S4)
                    .wrap(StackWrap::Wrap)
                    // Upstream's StackItems' `flex: 1 1 300px` and `flex: 2 1 520px`, on the
                    // cards themselves.
                    .child(
                        self.checkout_card(is_mobile, cx)
                            .flex_basis(px(300.))
                            .flex_grow(1.)
                            .flex_shrink(1.)
                            .min_w_0(),
                    )
                    .child(
                        self.chat_card(cx)
                            .flex_basis(px(520.))
                            .flex_grow(2.)
                            .flex_shrink(1.)
                            .min_w_0(),
                    ),
            )
            .child(
                Stack::horizontal()
                    .gap(if is_mobile {
                        SpacingStep::S4
                    } else {
                        SpacingStep::S0
                    })
                    .wrap(if is_mobile {
                        StackWrap::Wrap
                    } else {
                        StackWrap::NoWrap
                    })
                    .child(self.inventory_card(content, window, cx).flex_1().min_w_0())
                    .child(
                        Stack::vertical()
                            .flex_shrink_0()
                            .when(is_mobile, |el| el.w_full())
                            .when(!is_mobile, |el| el.w(px(280.)))
                            .padding_inline_start(if is_mobile {
                                SpacingStep::S0
                            } else {
                                SpacingStep::S4
                            })
                            .child(latest_activity_card(is_mobile)),
                    ),
            )
    }

    /// Upstream `CheckoutCard`.
    fn checkout_card(&self, is_mobile: bool, cx: &mut Context<Self>) -> Card {
        let this = cx.entity();
        let c = &self.checkout;
        let shipping_item =
            |value: &'static str, label: &'static str, days: &'static str, price: &'static str| {
                RadioListItem::new(value, label)
                    .description(days)
                    .end_content(
                        Text::new(price)
                            .text_type(TextType::Body)
                            .weight(TextWeight::Bold),
                    )
            };
        let payment_card =
            |value: &'static str, label: &'static str, glyph: &'static str, name: &'static str| {
                let this = this.clone();
                SelectableCard::new(
                    ElementId::Name(format!("theme-showcase-pay-{value}").into()),
                    label,
                    c.payment == value,
                )
                .padding(SpacingStep::S3)
                .on_change(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.checkout.payment = value;
                        cx.notify();
                    })
                })
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S1)
                        .h_align(StackAlign::Center)
                        .child(icon(glyph).size(IconSize::Md))
                        .child(
                            Text::new(name)
                                .text_type(TextType::Supporting)
                                .weight(TextWeight::Bold)
                                .justify(Justify::Center),
                        ),
                )
            };
        let columns = |min: f32, max: u16| GridColumns::Responsive {
            min_width: px(min),
            max: Some(max),
            repeat: GridRepeat::Fit,
        };
        let mut card_number = TextInput::new(
            "theme-showcase-card-number",
            "Card number",
            c.card_number.clone(),
        )
        .placeholder("1234 1234 1234 1234")
        .size(ElementSize::Lg)
        .on_change(set(&this, |s, v| s.checkout.card_number = v));
        if !is_mobile {
            card_number = card_number.start_icon(icon(lucide::CREDIT_CARD).size(IconSize::Sm));
        }
        Card::new()
            .h_full()
            .padding(if is_mobile {
                SpacingStep::S4
            } else {
                SpacingStep::S5
            })
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(Heading::new(HeadingLevel::H2, "Checkout"))
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S3)
                            .child(
                                TextInput::new("theme-showcase-email", "Email", c.email.clone())
                                    .placeholder("you@studio.com")
                                    .size(ElementSize::Lg)
                                    .on_change(set(&this, |s, v| s.checkout.email = v)),
                            )
                            .child(
                                RadioList::new(
                                    "theme-showcase-shipping",
                                    "Shipping method",
                                    c.shipping.clone(),
                                )
                                .description(
                                    "Delivery time may vary based on location and availability.",
                                )
                                .on_change(set(&this, |s, v| s.checkout.shipping = v))
                                .item(shipping_item(
                                    "economy",
                                    "Economy Shipping",
                                    "Delivered in 5\u{2013}7 business days",
                                    "$12.00",
                                ))
                                .item(shipping_item(
                                    "standard",
                                    "Standard Shipping",
                                    "Delivered in 3\u{2013}5 business days",
                                    "$16.00",
                                ))
                                .item(shipping_item(
                                    "express",
                                    "Express Shipping",
                                    "Delivered in 1\u{2013}2 business days",
                                    "$24.00",
                                )),
                            )
                            .child(
                                Stack::vertical()
                                    .gap(SpacingStep::S2)
                                    .child(
                                        Text::new("Payment method")
                                            .text_type(TextType::Supporting)
                                            .weight(TextWeight::Bold),
                                    )
                                    .child(
                                        Grid::new(columns(80., if is_mobile { 1 } else { 3 }))
                                            .id("theme-showcase-payment")
                                            .gap(SpacingStep::S2)
                                            .child(payment_card(
                                                "card",
                                                "Pay with card",
                                                lucide::CREDIT_CARD,
                                                "Card",
                                            ))
                                            .child(payment_card(
                                                "apple",
                                                "Pay with Apple Pay",
                                                lucide::MOBILE,
                                                "Apple Pay",
                                            ))
                                            .child(payment_card(
                                                "google",
                                                "Pay with Google Pay",
                                                lucide::WALLET,
                                                "Google Pay",
                                            )),
                                    ),
                            )
                            .child(card_number)
                            .child(
                                Grid::new(columns(90., if is_mobile { 1 } else { 2 }))
                                    .id("theme-showcase-card-details")
                                    .gap(SpacingStep::S2)
                                    .child(
                                        TextInput::new(
                                            "theme-showcase-expiry",
                                            "Expiry",
                                            c.expiry.clone(),
                                        )
                                        .placeholder("MM / YY")
                                        .size(ElementSize::Lg)
                                        .on_change(set(&this, |s, v| s.checkout.expiry = v)),
                                    )
                                    .child(
                                        TextInput::new("theme-showcase-cvc", "CVC", c.cvc.clone())
                                            .placeholder("123")
                                            .size(ElementSize::Lg)
                                            .on_change(set(&this, |s, v| s.checkout.cvc = v)),
                                    ),
                            )
                            .child(
                                Selector::new(
                                    "theme-showcase-country",
                                    "Country",
                                    super::kit::selector_options(&[
                                        ("us", "United States"),
                                        ("ca", "Canada"),
                                        ("uk", "United Kingdom"),
                                        ("de", "Germany"),
                                        ("jp", "Japan"),
                                        ("au", "Australia"),
                                    ]),
                                )
                                .value(c.country.clone())
                                .size(ElementSize::Lg)
                                .on_change(set(&this, |s, v| s.checkout.country = v)),
                            ),
                    )
                    .child(
                        CheckboxInput::new(
                            "theme-showcase-save",
                            "Securely save my information for 1-click checkout",
                            c.save_information,
                        )
                        .description("Pay faster on Studio and everywhere Link is accepted.")
                        .on_change(set(&this, |s, v| s.checkout.save_information = v)),
                    )
                    .when(c.show_payment_preview, |el| {
                        el.child(
                            Banner::new(
                                "theme-showcase-payment-preview",
                                BannerStatus::Info,
                                "Payment preview only",
                            )
                            .description("No payment is submitted or saved."),
                        )
                    })
                    .child(
                        Button::new("theme-showcase-pay", "Pay now")
                            .variant(ButtonVariant::Primary)
                            .size(ElementSize::Lg)
                            .icon(icon(lucide::LOCK).size(IconSize::Sm))
                            .on_click(move |_, _, cx| {
                                this.update(cx, |s, cx| {
                                    s.checkout.show_payment_preview = true;
                                    cx.notify();
                                })
                            }),
                    ),
            )
    }

    /// Upstream `ChatCard`.
    fn chat_card(&self, cx: &mut Context<Self>) -> Card {
        let this = cx.entity();
        Card::new().padding(SpacingStep::S0).h_full().child(
            Layout::new()
                .height(LayoutHeight::Fill)
                .padding(SpacingStep::S4)
                .header(chat_header())
                .footer(self.chat_footer(&this))
                .content(
                    LayoutContent::new("theme-showcase-chat")
                        .padding(SpacingStep::S0)
                        .scrollable(false)
                        .label("Studio AI conversation")
                        .child(self.chat_viewport(&this)),
                ),
        )
    }

    /// The chat's suggestions and composer.
    fn chat_footer(&self, this: &Entity<Self>) -> AnyElement {
        let submit = {
            let this = this.clone();
            move |_: SharedString, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    let message = s.draft.trim().to_string();
                    if message.is_empty() {
                        return;
                    }
                    s.follow = true;
                    let id = s.messages.last().map_or(0, |(id, _)| *id) + 1;
                    s.messages.push((id, message.into()));
                    s.draft = SharedString::default();
                    cx.notify();
                })
            }
        };
        let suggestions = Stack::horizontal()
            .gap(SpacingStep::S1)
            .h_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .children(SUGGESTED_QUESTIONS.iter().map(|question| {
                let this = this.clone();
                Button::new(
                    ElementId::Name(format!("theme-showcase-suggest-{question}").into()),
                    *question,
                )
                .variant(ButtonVariant::Secondary)
                .size(ElementSize::Sm)
                .on_click(move |_, _, cx| {
                    this.update(cx, |s, cx| {
                        s.draft = (*question).into();
                        cx.notify();
                    })
                })
            }));
        let composer = ChatComposer::new("theme-showcase-composer", submit)
            .value(self.draft.clone())
            .on_change(set(this, |s, v| s.draft = v))
            .placeholder("Ask Studio AI\u{2026}")
            .footer_actions(
                icon_button(
                    "theme-showcase-attach",
                    "Attach",
                    lucide::ADD,
                    ElementSize::Md,
                    IconSize::Sm,
                )
                .on_click(demo("Demo: a file picker would open here", "attach")),
            )
            .send_actions(
                icon_button(
                    "theme-showcase-voice",
                    "Voice input",
                    lucide::MICROPHONE,
                    ElementSize::Md,
                    IconSize::Sm,
                )
                .on_click(demo("Demo: voice input would start here", "voice")),
            );
        LayoutFooter::new()
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S2)
                    .child(suggestions)
                    .child(composer),
            )
            .into_any_element()
    }

    /// The conversation's scroller, capped at 720 px.
    fn chat_viewport(&self, this: &Entity<Self>) -> AnyElement {
        let follow = self.follow;
        let scroll = self.chat_scroll.clone();
        // Upstream `useChatStreamScroll`'s lock: after a send, the conversation scrolls to
        // its end once the new message is laid out.
        let follower = canvas(
            {
                let this = this.clone();
                move |_, window, cx| {
                    if follow {
                        scroll.scroll_to_bottom();
                        this.update(cx, |s, _| s.follow = false);
                        window.refresh();
                    }
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        div()
            .id("theme-showcase-chat-viewport")
            .relative()
            .track_scroll(&self.chat_scroll)
            .overflow_y_scroll()
            .max_h(px(720.))
            .child(follower)
            .child(chat_messages(&self.messages))
            .into_any_element()
    }

    /// Upstream `InventoryCard`.
    fn inventory_card(
        &mut self,
        content: &'static Content,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Card {
        let this = cx.entity();
        let rows_all = content.inventory;
        // A new inventory mounts a new card, with its own filters and selection.
        if self.inventory.as_ref().map(|i| i.key.as_str()) != Some(inventory_key(rows_all).as_str())
        {
            self.inventory = Some(Inventory::new(rows_all));
        }
        let Some(inv) = self.inventory.as_ref() else {
            return Card::new();
        };
        let confirm = AlertDialogController::new("theme-showcase-row-delete", window, cx);
        let low_stock = rows_all
            .iter()
            .filter(|r| r.available < LOW_STOCK_THRESHOLD)
            .count();
        let unique = |values: Vec<&'static str>| {
            let mut out: Vec<&'static str> = Vec::new();
            for v in values {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
            out
        };
        let categories = unique(rows_all.iter().filter_map(|r| r.category).collect());
        let locations = unique(rows_all.iter().map(|r| r.location).collect());
        let tags = unique(
            rows_all
                .iter()
                .flat_map(|r| r.tags.iter().map(|(l, _)| *l))
                .collect(),
        );
        let query = inv.query.to_lowercase();
        let rows: Vec<InventoryRow> = rows_all
            .iter()
            .filter(|r| {
                (query.is_empty()
                    || format!("{} {}", r.name, r.meta)
                        .to_lowercase()
                        .contains(&query))
                    && inv
                        .category
                        .as_ref()
                        .is_none_or(|c| r.category == Some(c.as_ref()))
                    && inv
                        .location
                        .as_ref()
                        .is_none_or(|l| r.location == l.as_ref())
                    && inv
                        .tag
                        .as_ref()
                        .is_none_or(|t| r.tags.iter().any(|(label, _)| *label == t.as_ref()))
            })
            .cloned()
            .collect();
        let selected = inv.selected.clone();
        let filter = |id: &'static str,
                      label: &'static str,
                      glyph: &'static str,
                      value: Option<SharedString>,
                      options: &[&'static str],
                      apply: fn(&mut Inventory, Option<SharedString>)| {
            Selector::new(
                id,
                label,
                options
                    .iter()
                    .map(|o| SelectorOptionData::new(*o).label(*o))
                    .collect::<Vec<_>>(),
            )
            .label_hidden(true)
            .placeholder(label)
            .size(ElementSize::Sm)
            .start_icon(icon(glyph).size(IconSize::Sm))
            .value(value)
            .clear(true)
            .on_change(set(&this, move |s, v| {
                if let Some(inv) = s.inventory.as_mut() {
                    apply(inv, v)
                }
            }))
        };
        let select_cell = {
            let this = this.clone();
            move |row: &InventoryRow, _: &mut Window, _: &mut App| {
                let id = row.id;
                CheckboxInput::new(
                    ElementId::Name(format!("theme-showcase-select-{id}").into()),
                    format!("Select {}", row.name),
                    selected.contains(id),
                )
                .label_hidden(true)
                .on_change(set(&this, move |s, v: bool| {
                    if let Some(inv) = s.inventory.as_mut() {
                        if v {
                            inv.selected.insert(id);
                        } else {
                            inv.selected.remove(id);
                        }
                    }
                }))
                .into_any_element()
            }
        };
        let actions_cell = move |row: &InventoryRow, _: &mut Window, _: &mut App| {
            let confirm = confirm.clone();
            // Demo only: replace these toasts with the calls that perform each action.
            let toast_item =
                |key: &'static str, label: &'static str, body: &'static str, id: &'static str| {
                    MenuEntry::from(
                        MenuItem::new(key, label)
                            .on_click(move |window, cx| toast(body, id, window, cx)),
                    )
                };
            MoreMenu::new(
                ElementId::Name(format!("theme-showcase-row-actions-{}", row.id).into()),
                [
                    toast_item("edit", "Edit", "Demo: edit would happen here", "row-edit"),
                    toast_item(
                        "duplicate",
                        "Duplicate",
                        "Demo: duplicate would happen here",
                        "row-duplicate",
                    ),
                    toast_item(
                        "move",
                        "Move to\u{2026}",
                        "Demo: moving the item would happen here",
                        "row-move-to",
                    ),
                    MenuEntry::Divider,
                    MenuItem::new("delete", "Delete")
                        .on_click(move |window, cx| {
                            let hide = confirm.clone();
                            confirm.show(
                                AlertOptions::new(
                                    "Delete this item?",
                                    "This demo won't delete anything.",
                                    "Delete",
                                    move |window, cx| {
                                        hide.hide(window, cx);
                                        // Demo only: replace this toast with the call that performs the action.
                                        toast(
                                            "Demo: the item would be deleted here",
                                            "row-delete",
                                            window,
                                            cx,
                                        );
                                    },
                                ),
                                window,
                                cx,
                            )
                        })
                        .into(),
                ],
            )
            .label("Row actions")
            .size(ElementSize::Sm)
            .into_any_element()
        };
        let images = content.images;
        let columns = vec![
            TableColumn::new("select")
                .header_element(|_, _| VisuallyHidden::new().child("Select").into_any_element())
                .width(pixel(64.))
                .render_cell(select_cell),
            TableColumn::new("item")
                .header("Item")
                .width(proportional_min(3., 160.))
                .render_cell(move |row: &InventoryRow, _, _| item_cell(row, images)),
            TableColumn::new("available")
                .header("Available")
                .width(pixel(100.))
                .render_cell(|row: &InventoryRow, _, _| {
                    Text::new(row.available.to_string())
                        .text_type(TextType::Body)
                        .into_any_element()
                }),
            TableColumn::new("location")
                .header("Location")
                .width(pixel(100.))
                .render_cell(|row: &InventoryRow, _, _| {
                    Text::new(row.location)
                        .text_type(TextType::Body)
                        .into_any_element()
                }),
            TableColumn::new("tags")
                .header("Tags")
                .width(proportional_min(2., 80.))
                .align(TableColumnAlign::End)
                .render_cell(|row: &InventoryRow, _, _| {
                    Stack::horizontal()
                        .gap(SpacingStep::S1)
                        .wrap(StackWrap::Wrap)
                        .h_align(StackAlign::End)
                        .children(
                            row.tags
                                .iter()
                                .map(|(label, variant)| Badge::new(*label).variant(*variant)),
                        )
                        .into_any_element()
                }),
            TableColumn::new("actions")
                .header_element(|_, _| VisuallyHidden::new().child("Actions").into_any_element())
                .width(pixel(64.))
                .align(TableColumnAlign::End)
                .render_cell(actions_cell),
        ];
        Card::new().padding(SpacingStep::S0).child(
            Stack::vertical()
                .gap(SpacingStep::S0)
                .child(
                    Stack::horizontal()
                        .h_align(StackAlign::Between)
                        .v_align(StackAlign::Center)
                        .padding(SpacingStep::S6)
                        .child(Heading::new(HeadingLevel::H2, "Inventory"))
                        .child(
                            Button::new("theme-showcase-add-item", "Add item")
                                .variant(ButtonVariant::Primary)
                                .size(ElementSize::Sm)
                                .icon(icon(lucide::ADD).size(IconSize::Sm))
                                .on_click(demo(
                                    "Demo: a new item form would open here",
                                    "add-item",
                                )),
                        ),
                )
                .child(Divider::new().variant(DividerVariant::Subtle))
                .child(
                    ScrollableArea::new("theme-showcase-filters", "Inventory filters")
                        .axis(ScrollAxis::Inline)
                        .padding_block(SpacingStep::S4)
                        .padding_inline(SpacingStep::S6)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .h_align(StackAlign::Between)
                                .child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S2)
                                        .v_align(StackAlign::Center)
                                        .child(
                                            TextInput::new(
                                                "theme-showcase-inventory-search",
                                                "Search inventory",
                                                inv.query.clone(),
                                            )
                                            .label_hidden(true)
                                            .placeholder("Type and hit enter\u{2026}")
                                            .start_icon(icon(lucide::SEARCH).size(IconSize::Sm))
                                            .width(px(240.))
                                            .on_change(set(&this, |s, v| {
                                                if let Some(inv) = s.inventory.as_mut() {
                                                    inv.query = v
                                                }
                                            })),
                                        )
                                        .child(
                                            Stack::horizontal()
                                                .gap(SpacingStep::S2)
                                                .wrap(StackWrap::Wrap)
                                                .v_align(StackAlign::Center)
                                                .child(
                                                    filter(
                                                        "theme-showcase-categories",
                                                        "Categories",
                                                        lucide::FOLDER,
                                                        inv.category.clone(),
                                                        &categories,
                                                        |i, v| i.category = v,
                                                    )
                                                    .disabled(categories.is_empty()),
                                                )
                                                .child(filter(
                                                    "theme-showcase-locations",
                                                    "Locations",
                                                    lucide::LOCATION,
                                                    inv.location.clone(),
                                                    &locations,
                                                    |i, v| i.location = v,
                                                ))
                                                .child(filter(
                                                    "theme-showcase-tags",
                                                    "Tags",
                                                    lucide::TAG,
                                                    inv.tag.clone(),
                                                    &tags,
                                                    |i, v| i.tag = v,
                                                )),
                                        ),
                                )
                                .child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S1)
                                        .v_align(StackAlign::Center)
                                        .child(
                                            Button::new("theme-showcase-list-view", "List view")
                                                .variant(ButtonVariant::Ghost)
                                                .size(ElementSize::Sm)
                                                .icon_only(true)
                                                .tooltip("List view")
                                                .icon(
                                                    icon(lucide::LIST)
                                                        .size(IconSize::Md)
                                                        .w(px(18.))
                                                        .h(px(18.)),
                                                )
                                                .on_click(demo(
                                                    "Demo: the list view would show here",
                                                    "list-view",
                                                )),
                                        )
                                        .child(
                                            Button::new("theme-showcase-grid-view", "Grid view")
                                                .variant(ButtonVariant::Ghost)
                                                .size(ElementSize::Sm)
                                                .icon_only(true)
                                                .tooltip("Grid view")
                                                .icon(
                                                    icon(lucide::APPS)
                                                        .size(IconSize::Md)
                                                        .w(px(18.))
                                                        .h(px(18.)),
                                                )
                                                .on_click(demo(
                                                    "Demo: the grid view would show here",
                                                    "grid-view",
                                                )),
                                        ),
                                ),
                        ),
                )
                .when(low_stock > 0, |el| {
                    el.child(
                        Stack::vertical()
                            .padding_inline(SpacingStep::S6)
                            .padding_block_end(SpacingStep::S4)
                            .child(Banner::new(
                                "theme-showcase-low-stock",
                                BannerStatus::Warning,
                                format!("{low_stock} items are running low"),
                            )),
                    )
                })
                .child(
                    Stack::vertical()
                        .padding_inline(SpacingStep::S6)
                        .padding_block_end(SpacingStep::S2)
                        .child(
                            Table::new("theme-showcase-inventory")
                                .data(rows)
                                .columns(columns)
                                .id_key("id")
                                .density(TableDensity::Spacious)
                                .dividers(TableDividers::Rows)
                                .hover(true),
                        ),
                ),
        )
    }
}

/// The chat's header: its title and two actions.
fn chat_header() -> AnyElement {
    LayoutHeader::new()
        .has_divider(true)
        .child(
            Stack::horizontal()
                .h_align(StackAlign::Between)
                .v_align(StackAlign::Center)
                .gap(SpacingStep::S3)
                .child(Heading::new(HeadingLevel::H2, "Studio AI"))
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S1)
                        .v_align(StackAlign::Center)
                        .child(
                            icon_button(
                                "theme-showcase-export",
                                "Export conversation",
                                lucide::DOWNLOAD,
                                ElementSize::Sm,
                                IconSize::Sm,
                            )
                            .on_click(demo(
                                "Demo: the conversation would export here",
                                "export-chat",
                            )),
                        )
                        .child(
                            icon_button(
                                "theme-showcase-close-chat",
                                "Close chat",
                                lucide::CLOSE,
                                ElementSize::Sm,
                                IconSize::Sm,
                            )
                            .on_click(demo("Demo: the chat would close here", "close-chat")),
                        ),
                ),
        )
        .into_any_element()
}

/// A user's message in a filled bubble.
fn user_message(id: impl Into<ElementId>, text: impl Into<SharedString>) -> AnyElement {
    ChatMessage::new(id, ChatMessageSender::User)
        .child(
            ChatMessageBubble::new()
                .variant(ChatMessageBubbleVariant::Filled)
                .child(text.into()),
        )
        .into_any_element()
}

/// An assistant's message of paragraphs and, optionally, a card after them.
fn assistant_message(
    id: &'static str,
    paragraphs: &[&'static str],
    card: Option<AnyElement>,
) -> AnyElement {
    ChatMessage::new(id, ChatMessageSender::Assistant)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .children(
                    paragraphs
                        .iter()
                        .map(|p| Text::new(*p).text_type(TextType::Body)),
                )
                .children(card),
        )
        .into_any_element()
}

/// The order card in the assistant's second answer.
fn order_card() -> AnyElement {
    let bold = |text: &'static str| {
        Text::new(text)
            .text_type(TextType::Body)
            .weight(TextWeight::Bold)
            .into_any_element()
    };
    let row = |label: &'static str, description: &'static str, end: AnyElement| {
        Item::new(
            ElementId::Name(format!("theme-showcase-order-{label}").into()),
            Text::new(label),
        )
        .description(Text::new(description))
        .end_content(end)
    };
    Card::new()
        .padding(SpacingStep::S3)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S1)
                .child(row(
                    "Items",
                    "Minimalist Watch \u{b7} Linen Throw",
                    bold("$248"),
                ))
                .child(row("Shipping", "UPS Ground", bold("$12")))
                .child(row(
                    "Estimated arrival",
                    "Tomorrow by 8pm",
                    Badge::new("On time")
                        .variant(BadgeVariant::Green)
                        .into_any_element(),
                ))
                .child(row(
                    "Tracking",
                    "UPS 1Z 999 AA1 0123 4567 84",
                    Link::new("theme-showcase-track", "Track")
                        .href("#")
                        .into_any_element(),
                )),
        )
        .into_any_element()
}

/// The conversation: upstream's four messages, then the ones sent here.
fn chat_messages(sent: &[(usize, SharedString)]) -> AnyElement {
    ChatMessageList::new("theme-showcase-messages")
        .child(ChatSystemMessage::new("Today"))
        .child(user_message("theme-showcase-m1", "Where\u{2019}s my order?"))
        .child(assistant_message(
            "theme-showcase-m2",
            &[
                "Your order #1043 \u{2014} the Minimalist Watch and Linen Throw \u{2014} shipped this morning from the Aisle 3 warehouse and is currently in transit with UPS. It\u{2019}s on track to arrive at your address by end of day tomorrow.",
                "Let me know if you\u{2019}d like to reschedule the delivery, redirect it to a pickup point, or start a return once it arrives.",
            ],
            None,
        ))
        .child(user_message(
            "theme-showcase-m3",
            "Can you show me the full details?",
        ))
        .child(assistant_message(
            "theme-showcase-m4",
            &["Here\u{2019}s everything I have on order #1043:"],
            Some(order_card()),
        ))
        .children(sent.iter().map(|(id, text)| {
            user_message(
                ElementId::Name(format!("theme-showcase-sent-{id}").into()),
                text.clone(),
            )
        }))
        .into_any_element()
}

/// Upstream `SignInForm`: the dialog's form, read from the showcase's state each frame.
fn sign_in_form(
    this: Entity<Showcase>,
    dialog: DialogController,
) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |_, cx| {
        let s = this.read(cx);
        let close = {
            let dialog = dialog.clone();
            move |window: &mut Window, cx: &mut App| dialog.hide(window, cx)
        };
        let (cancel, submit, header_close) = (close.clone(), close.clone(), close);
        Layout::new()
            .header(
                DialogHeader::new("Sign in")
                    .on_open_change(move |_, window, cx| header_close(window, cx)),
            )
            .content(
                LayoutContent::new("theme-showcase-sign-in-body").child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .child(
                            TextInput::new(
                                "theme-showcase-sign-in-email",
                                "Email",
                                s.sign_in_email.clone(),
                            )
                            .placeholder("you@studio.com")
                            .on_change(set(&this, |s, v| s.sign_in_email = v)),
                        )
                        .child(
                            TextInput::new(
                                "theme-showcase-sign-in-password",
                                "Password",
                                s.sign_in_password.clone(),
                            )
                            .input_type(InputType::Password)
                            .on_change(set(&this, |s, v| s.sign_in_password = v)),
                        ),
                ),
            )
            .footer(
                LayoutFooter::new().child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .h_align(StackAlign::End)
                        .child(
                            Button::new("theme-showcase-sign-in-cancel", "Cancel")
                                .variant(ButtonVariant::Secondary)
                                .on_click(move |_, window, cx| cancel(window, cx)),
                        )
                        .child(
                            Button::new("theme-showcase-sign-in-submit", "Sign in")
                                .variant(ButtonVariant::Primary)
                                .on_click(move |_, window, cx| submit(window, cx)),
                        ),
                ),
            )
            .into_any_element()
    }
}

/// Upstream `ProductCard`. Upstream sizes the card to its grid row (`height: 100%`); the
/// grid's stretch does that here, as a percentage of an auto row resolves to nothing.
fn product_card(
    this: &Entity<Showcase>,
    product: Product,
    state: ProductState,
    image: Option<&'static str>,
) -> Card {
    let name = product.name;
    let update = |f: fn(&mut ProductState, Option<f64>)| {
        let this = this.clone();
        move |v: Option<f64>, _: &mut Window, cx: &mut App| {
            this.update(cx, |s, cx| {
                f(s.products.entry(name).or_default(), v);
                cx.notify();
            })
        }
    };
    let quantity = update(|p, v| {
        p.quantity = v;
        p.added = false;
    });
    let add = update(|p, _| p.added = true);
    Card::new().padding(SpacingStep::S0).child(
        Stack::vertical()
            .gap(SpacingStep::S0)
            .child(
                AspectRatio::new(1.)
                    .fit(AspectFit::Cover)
                    .child(TemplateImage::new(image.unwrap_or(""), name)),
            )
            // Upstream's `StackItem size="fill"`s: grown (not `flex: 1 1 0`), since the card's
            // height comes from its content and the grid row.
            .child(
                div().flex().flex_col().flex_grow(1.).child(
                    Stack::vertical()
                        .flex_grow(1.)
                        .padding(SpacingStep::S4)
                        .gap(SpacingStep::S2)
                        .h_align(StackAlign::Center)
                        .child(Badge::new(product.badge).variant(product.badge_variant))
                        .child(Heading::new(HeadingLevel::H2, name).justify(Justify::Center))
                        .child(
                            div().flex_grow(1.).child(
                                Text::new(product.description)
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary)
                                    .justify(Justify::Center)
                                    .display(TextDisplay::Block),
                            ),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .v_align(StackAlign::Center)
                                .h_align(StackAlign::Center)
                                .wrap(StackWrap::Wrap)
                                .w_full()
                                .child(
                                    NumberInput::new(
                                        ElementId::Name(
                                            format!("theme-showcase-qty-{name}").into(),
                                        ),
                                        "Quantity",
                                        state.quantity,
                                    )
                                    .label_hidden(true)
                                    .min(1.)
                                    .max(99.)
                                    .size(ElementSize::Sm)
                                    .width(px(72.))
                                    .on_change(quantity),
                                )
                                .child(
                                    Button::new(
                                        ElementId::Name(
                                            format!("theme-showcase-add-{name}").into(),
                                        ),
                                        if state.added {
                                            "Added to cart"
                                        } else {
                                            "Add to cart"
                                        },
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ElementSize::Sm)
                                    .on_click(move |_, window, cx| add(None, window, cx)),
                                ),
                        ),
                ),
            ),
    )
}

/// Upstream `LatestActivityCard`.
fn latest_activity_card(is_mobile: bool) -> Card {
    let stat = |value: &'static str, label: &'static str| {
        Stack::vertical()
            .gap(SpacingStep::S0)
            .child(
                Text::new(value)
                    .text_type(TextType::Large)
                    .weight(TextWeight::Bold)
                    .tabular_numbers(true),
            )
            .child(
                Text::new(label)
                    .text_type(TextType::Supporting)
                    .color(TextColor::Secondary),
            )
    };
    Card::new().h_full().padding(SpacingStep::S5).child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .h_full()
            .child(Heading::new(HeadingLevel::H2, "Revenue"))
            .child(
                Grid::new(GridColumns::Responsive {
                    min_width: px(80.),
                    max: Some(if is_mobile { 1 } else { 2 }),
                    repeat: GridRepeat::Fit,
                })
                .id("theme-showcase-revenue")
                .gap(SpacingStep::S3)
                .child(stat("18K", "Monthly revenue"))
                .child(stat("+12%", "Order growth")),
            )
            .child(Divider::new().variant(DividerVariant::Subtle))
            .child(
                Stack::horizontal()
                    .h_align(StackAlign::Between)
                    .v_align(StackAlign::Center)
                    .child(Heading::new(HeadingLevel::H3, "Activity"))
                    .child(Link::new("theme-showcase-see-all", "See all").href("#")),
            )
            .child(
                StackItem::new().size(StackItemSize::Fill).child(
                    ScrollableArea::new("theme-showcase-activity", "Recent order activity")
                        .h_full()
                        .child(Stack::vertical().gap(SpacingStep::S1).children(
                            ACTIVITY.iter().map(|(label, detail, amount, refund)| {
                                Item::new(
                                    ElementId::Name(
                                        format!("theme-showcase-activity-{label}").into(),
                                    ),
                                    Text::new(*label),
                                )
                                .start_content(
                                    Center::new().width(px(32.)).height(px(32.)).child(
                                        icon(if *refund {
                                            lucide::MONEY
                                        } else {
                                            lucide::SHOPPING_BAG
                                        })
                                        .size(IconSize::Sm)
                                        .color(IconColor::Secondary),
                                    ),
                                )
                                .description(Text::new(*detail))
                                .end_content(
                                    Text::new(format_amount(*amount))
                                        .text_type(TextType::Body)
                                        .weight(TextWeight::Bold)
                                        .color(if *amount < 0 {
                                            TextColor::Secondary
                                        } else {
                                            TextColor::Primary
                                        }),
                                )
                                .href("#")
                            }),
                        )),
                ),
            ),
    )
}

/// Upstream `ItemCell`.
fn item_cell(row: &InventoryRow, images: &'static [(&'static str, &'static str)]) -> AnyElement {
    let src = row
        .image_key
        .and_then(|key| images.iter().find(|(k, _)| *k == key).map(|(_, v)| *v));
    Stack::horizontal()
        .gap(SpacingStep::S3)
        .v_align(StackAlign::Center)
        .wrap(StackWrap::Wrap)
        .child(
            StackItem::new().child(
                Stack::vertical().width(px(40.)).child(match src {
                    Some(src) => AspectRatio::new(1.)
                        .fit(AspectFit::Cover)
                        .child(TemplateImage::new(src, ""))
                        .into_any_element(),
                    None => Center::new()
                        .width(px(40.))
                        .height(px(40.))
                        .child(
                            Text::new(row.thumbnail_fallback)
                                .text_type(TextType::Supporting)
                                .weight(TextWeight::Bold),
                        )
                        .into_any_element(),
                }),
            ),
        )
        // The basis holds the longest product word, so in a narrow column the name
        // moves under the thumbnail instead of breaking inside a word.
        .child(
            StackItem::new()
                .size(StackItemSize::Fill)
                .flex_basis(gpui::rems(7.))
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .child(
                            Text::new(row.name)
                                .text_type(TextType::Body)
                                .weight(TextWeight::Bold),
                        )
                        .child(
                            Text::new(row.meta)
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary),
                        ),
                ),
        )
        .into_any_element()
}

impl Render for Showcase {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let content = if self.standalone {
            &DEFAULT_CONTENT
        } else {
            Content::for_theme(&theme.theme.name)
        };
        // AppShell's own rule (FR8): below the theme's `md` width point. The store has no
        // shell, so it reads the desktop layout, as upstream's docsite preview does.
        let is_mobile = self.standalone
            && theme
                .theme
                .width_breakpoints
                .get("md")
                .is_some_and(|w| window.viewport_size().width < px(w));
        let sign_in = DialogController::new("theme-showcase-sign-in", window, cx);
        let this = cx.entity();
        let page = if self.standalone {
            let body = self.content(content, HeadingLevel::H1, is_mobile, window, cx);
            AppShell::new("theme-showcase-shell")
                .height(LayoutHeight::Auto)
                .variant(AppShellVariant::Surface)
                .content_padding(SpacingStep::S0)
                .flex_shrink_0()
                .top_nav({
                    let sign_in = sign_in.clone();
                    move || Showcase::navigation(this.clone(), is_mobile, sign_in.clone())
                })
                .child(body)
                .into_any_element()
        } else {
            let body = self.content(content, HeadingLevel::H2, false, window, cx);
            let t = theme.tokens();
            // Upstream `ThemeShowcaseStore`: a gap-less column on the body background.
            div()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .bg(t.color.background_body)
                .child(Showcase::navigation(this, false, sign_in.clone()))
                .child(body)
                .into_any_element()
        };
        // The page is as tall as its content (`height="auto"`), scrolled as a browser
        // scrolls a document.
        div()
            .id("theme-showcase-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.page_scroll)
            .child(page)
            .child(sign_in.element(window, cx))
    }
}

/// The page: upstream's default export, the showcase in an application shell with the
/// template's own products. The gallery shows the embeddable store instead ([`section`]),
/// as upstream's `/themes` page does; in a debug build the shell's extra depth over the
/// chat card overflows the gallery's 1 MB main-thread stack on Windows.
#[cfg_attr(not(test), allow(dead_code))]
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-theme-showcase", cx, |_, _| Showcase::new(true))
        .into_any_element()
}

/// Upstream's theme picker order (`THEME_ORDER`), from most restrained to most
/// expressive; a theme it does not name follows, alphabetically.
const THEME_ORDER: [&str; 6] = ["neutral", "stone", "gothic", "matcha", "y2k", "butter"];

/// The docsite theme explorer's state: the shipped themes, the one picked and the
/// preview's own mode (it follows the gallery's until switched).
struct Explorer {
    /// Every shipped theme in picker order; empty until they are built.
    themes: Vec<Arc<Theme>>,
    loading: bool,
    /// Each card's theme in light mode, resolved for `cards_width`.
    cards: Vec<ResolvedTheme>,
    cards_width: f32,
    /// The preview's theme and what it was resolved for (theme, mode, width).
    preview: Option<((usize, Appearance, f32), ResolvedTheme)>,
    picked: Option<usize>,
    mode: Option<Appearance>,
}

/// Every shipped theme, in upstream's picker order.
fn shipped_themes() -> Vec<Arc<Theme>> {
    let mut themes: Vec<Arc<Theme>> = rustryx::themes::all().into_iter().map(Arc::new).collect();
    themes.sort_by(|a, b| {
        let rank = |name: &str| {
            THEME_ORDER
                .iter()
                .position(|n| *n == name)
                .unwrap_or(THEME_ORDER.len())
        };
        rank(&a.name)
            .cmp(&rank(&b.name))
            .then_with(|| a.name.cmp(&b.name))
    });
    themes
}

/// Upstream `themeLabel`: the theme package's display name without " Theme" (`Y2K`
/// for `y2k`), its wordmark.
fn theme_label(name: &str) -> String {
    if name == "y2k" {
        return "Y2K".into();
    }
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// A picker card: the theme's wordmark on a surface painted in that theme.
fn picker_card(
    explorer: &Entity<Explorer>,
    index: usize,
    theme: &ResolvedTheme,
    selected: bool,
) -> SelectableCard {
    let name = theme.theme.name.clone();
    let label = theme_label(&name);
    let t = theme.tokens();
    // Upstream paints each card with its theme's picker artwork, which the gallery does
    // not bundle; the theme's accent fading into its surface stands in for it. The six
    // themes with artwork set the wordmark in their accent.
    let has_artwork = THEME_ORDER.contains(&name.as_ref());
    let surface = div()
        .h(px(120.))
        .p(t.spacing.s4)
        .rounded(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .bg(linear_gradient(
            135.,
            linear_color_stop(t.color.accent_muted, 0.),
            linear_color_stop(t.color.background_surface, 1.),
        ))
        .child(
            Text::new(label.clone())
                .text_type(TextType::Display3)
                .weight(TextWeight::Bold)
                .max_lines(1)
                .text_size(px(24.))
                .line_height(relative(1.2))
                .text_color(if has_artwork {
                    t.color.accent
                } else {
                    t.color.text_primary
                }),
        );
    let explorer = explorer.clone();
    SelectableCard::new(
        ElementId::Name(format!("theme-showcase-pick-{name}").into()),
        format!("Preview {label} theme"),
        selected,
    )
    .padding(SpacingStep::S0)
    .variant(CardVariant::Transparent)
    .on_change(move |_, _, cx| {
        explorer.update(cx, |e, cx| {
            e.picked = Some(index);
            cx.notify();
        })
    })
    .child(rustryx::theme::scope(theme.clone(), surface))
}

/// The gallery's section: every shipped theme's picker card, a light and dark switch,
/// and the store drawn in the picked theme, as upstream's `/themes` page shows it.
pub fn section(window: &mut Window, cx: &mut App) -> AnyElement {
    let explorer = window.use_keyed_state("theme-showcase-explorer", cx, |_, _| Explorer {
        themes: Vec::new(),
        loading: false,
        cards: Vec::new(),
        cards_width: 0.,
        preview: None,
        picked: None,
        mode: None,
    });
    // The themes are built once, off the render path: each holds both appearances'
    // tokens, too large to build this deep in a frame's stack.
    if explorer.read(cx).themes.is_empty() && !explorer.read(cx).loading {
        explorer.update(cx, |e, _| e.loading = true);
        let explorer = explorer.clone();
        window
            .spawn(cx, async move |cx| {
                cx.update(|window, cx| {
                    let themes = shipped_themes();
                    for theme in &themes {
                        rustryx::theme::register_fonts(theme, cx);
                    }
                    explorer.update(cx, |e, _| e.themes = themes);
                    window.refresh();
                })
                .ok();
            })
            .detach();
    }
    let gallery = rustryx::theme::current(window, cx);
    let width = f32::from(window.viewport_size().width);
    let text_size = gallery.text_size_category();
    let resolve = move |theme: &Arc<Theme>, appearance: Appearance| {
        ResolvedTheme::at_text_size(theme.clone(), appearance, width, Pointer::Fine, text_size)
    };
    let (picked, mode) = explorer.update(cx, |e, _| {
        // Until a card is picked, the preview shows the gallery's own theme.
        let picked = e
            .picked
            .or_else(|| e.themes.iter().position(|t| t.name == gallery.theme.name));
        let mode = e.mode.unwrap_or(gallery.appearance);
        if e.cards_width != width || e.cards.len() != e.themes.len() {
            e.cards = e
                .themes
                .iter()
                .map(|t| resolve(t, Appearance::Light))
                .collect();
            e.cards_width = width;
        }
        if let Some(index) = picked
            && e.preview.as_ref().map(|(key, _)| *key) != Some((index, mode, width))
        {
            e.preview = Some(((index, mode, width), resolve(&e.themes[index], mode)));
        }
        (picked, mode)
    });
    let (cards, preview_theme) = {
        let e = explorer.read(cx);
        (
            e.cards
                .iter()
                .enumerate()
                .map(|(index, theme)| picker_card(&explorer, index, theme, Some(index) == picked))
                .collect::<Vec<_>>(),
            picked.and(e.preview.as_ref().map(|(_, theme)| theme.clone())),
        )
    };
    let toggle_label = if mode == Appearance::Light {
        "Switch preview to dark mode"
    } else {
        "Switch preview to light mode"
    };
    let toggle = {
        let explorer = explorer.clone();
        Button::new("theme-showcase-mode", toggle_label)
            .variant(ButtonVariant::Secondary)
            .icon_only(true)
            .tooltip(toggle_label)
            .icon(
                icon(if mode == Appearance::Light {
                    outline::MOON
                } else {
                    outline::SUN
                })
                .size(IconSize::Sm),
            )
            .on_click(move |_, _, cx| {
                explorer.update(cx, |e, cx| {
                    e.mode = Some(if mode == Appearance::Light {
                        Appearance::Dark
                    } else {
                        Appearance::Light
                    });
                    cx.notify();
                })
            })
    };
    let shown = window
        .use_keyed_state("template-theme-showcase-store", cx, |_, _| {
            Showcase::new(false)
        })
        .into_any_element();
    let framed = match preview_theme {
        Some(theme) => rustryx::theme::scope(theme, ThemedFrame(shown)).into_any_element(),
        None => ThemedFrame(shown).into_any_element(),
    };
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Grid::new(GridColumns::Responsive {
                            min_width: px(150.),
                            max: None,
                            repeat: GridRepeat::Fit,
                        })
                        .id("theme-showcase-picker")
                        .gap(SpacingStep::S3)
                        .children(cards),
                    ),
                )
                .child(toggle),
        )
        .child(framed)
        .into_any_element()
}

/// The template frame inside the picked theme's scope, so the frame reads that theme.
#[derive(IntoElement)]
struct ThemedFrame(AnyElement);

impl gpui::RenderOnce for ThemedFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        frame("theme-showcase", self.0, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct PageView;

    impl Render for PageView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(page(window, cx))
        }
    }

    /// The default export (the showcase in its application shell) renders without
    /// panicking.
    #[gpui::test]
    fn the_page_renders(cx: &mut gpui::TestAppContext) {
        cx.update(rustryx::init);
        let (_, cx) = cx.add_window_view(|_, _| PageView);
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    #[test]
    fn amounts_read_as_upstream_formats_them() {
        assert_eq!(format_amount(248), "+$248");
        assert_eq!(format_amount(-89), "\u{2212}$89");
        assert_eq!(format_amount(1250), "+$1,250");
    }

    #[test]
    fn every_bespoke_theme_has_its_content() {
        for slug in ["matcha", "butter", "stone", "y2k", "gothic"] {
            assert!(
                !std::ptr::eq(Content::for_theme(slug), &DEFAULT_CONTENT),
                "{slug}"
            );
        }
        assert!(std::ptr::eq(
            Content::for_theme("neutral"),
            &DEFAULT_CONTENT
        ));
        assert_eq!(theme_label("y2k"), "Y2K");
        assert_eq!(theme_label("neutral"), "Neutral");
    }
}
