//! Upstream template `shell-top-nav` ("Top Nav Shell"): a storefront shell: a top nav
//! with a logo heading, two mega menus (Shop and Brands, each eight items and a featured
//! card), two links, and search, sign-in and checkout actions, over placeholder content
//! blocks.

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, px, relative};
use rustryx::components::app_shell::{AppShell, AppShellVariant};
use rustryx::components::button::{Button, ButtonVariant, IconButton};
use rustryx::components::containers::{Card, CardVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::layout::{Grid, GridColumns, GridRepeat, SpacingStep, Stack};
use rustryx::components::nav::NavIcon;
use rustryx::components::overlay::{ToastOptions, show_toast};
use rustryx::components::status::Badge;
use rustryx::components::top_nav::{
    TopNav, TopNavHeading, TopNavItem, TopNavMegaMenu, TopNavMegaMenuFeaturedCard,
    TopNavMegaMenuItem,
};

use super::icons::{icon, outline};

/// Upstream `MegaItem`: name, tagline and icon.
type MegaItem = (&'static str, &'static str, &'static str);

// Shop and Brands each hold eight items: the mega menu's two-column grid lays them out as
// two columns of four, beside a featured card.
const SHOP_ITEMS: [MegaItem; 8] = [
    ("New Arrivals", "The latest drops", outline::SPARKLES),
    ("Womenswear", "Dresses, knitwear & more", outline::SWATCH),
    ("Menswear", "Shirts, tailoring & more", outline::TAG),
    ("Home", "Bedding, lighting & d\u{e9}cor", outline::HOUSE),
    ("Beauty", "Skincare, fragrance & makeup", outline::EMOJI),
    (
        "Accessories",
        "Bags, hats & sunglasses",
        outline::SHOPPING_BAG,
    ),
    ("Sale", "Up to 50% off", outline::DISCOUNT),
    ("Gift Cards", "The perfect present", outline::GIFT),
];

const BRAND_ITEMS: [MegaItem; 8] = [
    ("Aether", "Performance essentials", outline::SPARKLES),
    ("Northwind", "Outdoor & technical", outline::CLOUD),
    ("Loomwell", "Everyday knitwear", outline::BOLT),
    ("Verdant", "Sustainable basics", outline::SUN),
    ("Studio Mara", "Modern tailoring", outline::STAR),
    ("Atelier Kos", "Limited ateliers", outline::FIRE),
    ("Rue & Co", "City streetwear", outline::GLOBE),
    ("Halden", "Minimal staples", outline::MOON),
];

const CATEGORY_TILES: [&str; 6] = [
    "New Arrivals",
    "Womenswear",
    "Menswear",
    "Home & Living",
    "Beauty",
    "Accessories",
];

/// Upstream `MegaItems`: the eight items in a fixed-width two-column grid, so both panels
/// are the same size and switching between them never resizes the panel.
fn mega_items(menu: &'static str, items: &'static [MegaItem]) -> impl IntoElement {
    Stack::vertical()
        .w(px(520.))
        .child(Grid::new(2).gap(SpacingStep::S2).children(items.iter().map(
            move |(name, tagline, glyph)| {
                TopNavMegaMenuItem::new(
                    gpui::ElementId::Name(format!("{menu}-{name}").into()),
                    *name,
                )
                .description(*tagline)
                .icon_element(
                    icon(glyph)
                        .size(rustryx::components::icon::IconSize::Md)
                        .color(IconColor::Secondary),
                )
                .href("#")
            },
        )))
}

/// Upstream `MegaFeatured`: the featured card pinned to 240 px.
fn mega_featured(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    image: &'static str,
    (image_alt, link_label, link_href): (&'static str, &'static str, &'static str),
) -> impl IntoElement {
    Stack::vertical().w(px(240.)).child(
        TopNavMegaMenuFeaturedCard::new(id, title)
            .description(description)
            .image(format!("template-assets/{image}"))
            .image_alt(image_alt)
            .link_label(link_label)
            .link_href(link_href),
    )
}

fn demo_toast(
    id: &'static str,
    body: &'static str,
) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) {
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        show_toast(ToastOptions::new(body).unique_id(id), window, cx);
    }
}

fn top_nav() -> TopNav {
    TopNav::new("shell-top-nav-nav")
        .label("Lumen storefront navigation")
        .heading(
            TopNavHeading::new("shell-top-nav-heading")
                .heading("Lumen")
                .logo(|| NavIcon::element(icon(outline::SHOPPING_BAG).size(IconSize::Sm)))
                .heading_href("#"),
        )
        .center_content(
            Stack::horizontal()
                .child(
                    TopNavMegaMenu::new("shell-top-nav-shop", "Shop")
                        .item(mega_items("shop", &SHOP_ITEMS))
                        .featured(mega_featured(
                            "shell-top-nav-autumn",
                            "The Autumn Edit",
                            "Layering staples in warm, earthy tones.",
                            "texture-beige-horizontal-1.png",
                            (
                                "Autumn collection lookbook",
                                "Shop the edit",
                                "#autumn-edit",
                            ),
                        )),
                )
                .child(
                    TopNavMegaMenu::new("shell-top-nav-brands", "Brands")
                        .item(mega_items("brands", &BRAND_ITEMS))
                        .featured(mega_featured(
                            "shell-top-nav-mara",
                            "Meet Studio Mara",
                            "Modern tailoring, made to last.",
                            "texture-beige-horizontal-2.png",
                            ("Studio Mara lookbook", "Discover the label", "#studio-mara"),
                        )),
                )
                .child(TopNavItem::new("shell-top-nav-sale", "Sale").href("#"))
                .child(TopNavItem::new("shell-top-nav-service", "Service").href("#")),
        )
        .end_content(
            Stack::horizontal()
                .child(
                    IconButton::new(
                        "shell-top-nav-search",
                        "Search products",
                        icon(outline::SEARCH).size(IconSize::Sm),
                    )
                    .tooltip("Search")
                    .variant(ButtonVariant::Ghost)
                    .on_click(demo_toast("search", "Demo: product search would open here")),
                )
                .child(
                    Button::new("shell-top-nav-sign-in", "Sign in")
                        .variant(ButtonVariant::Ghost)
                        .on_click(demo_toast("sign-in", "Demo: sign-in would open here")),
                )
                .child(
                    Button::new("shell-top-nav-checkout", "Checkout")
                        .variant(ButtonVariant::Primary)
                        .icon(icon(outline::CART).size(IconSize::Sm))
                        .end_content(Badge::new("3"))
                        .on_click(demo_toast("checkout", "Demo: checkout would open here")),
                ),
        )
}

fn muted(width: impl Into<gpui::Length>, height: f32) -> Card {
    Card::new()
        .variant(CardVariant::Muted)
        .padding(SpacingStep::S0)
        .width(width)
        .height(px(height))
}

/// The page.
pub fn page(_window: &mut Window, _cx: &mut App) -> AnyElement {
    let sections = (0usize..3).map(|section| {
        Stack::vertical()
            .id(("shell-top-nav-section", section))
            .gap(SpacingStep::S4)
            .child(muted(px(200.), 24.))
            .child(
                Grid::new(GridColumns::Responsive {
                    min_width: px(160.),
                    max: None,
                    repeat: GridRepeat::Fit,
                })
                .gap(SpacingStep::S4)
                .children(CATEGORY_TILES.iter().map(|_| {
                    Stack::vertical()
                        .gap(SpacingStep::S2)
                        .child(muted(relative(1.), 120.))
                        .child(muted(relative(0.6), 14.))
                })),
            )
    });
    AppShell::new("shell-top-nav")
        .variant(AppShellVariant::Surface)
        .content_padding(SpacingStep::S6)
        .top_nav(top_nav)
        .child(
            Stack::vertical()
                .gap(SpacingStep::S10)
                .max_w(px(1100.))
                .mx_auto()
                .w_full()
                .child(muted(relative(1.), 360.))
                .children(sections),
        )
        .into_any_element()
}
