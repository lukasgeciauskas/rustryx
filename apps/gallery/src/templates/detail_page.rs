//! Upstream template `detail-page` ("Order Detail"): an order page: a header (back link,
//! the order number, wrapping metadata, actions, tabs with a More menu and a side-panel
//! toggle), the items, the invoice with a refund confirmation, the activity timeline,
//! and a side panel of collapsible notes, customer and fraud analysis that follows the
//! main column at 1024 px and below.

use gpui::{
    AnyElement, App, ClickEvent, Context, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, prelude::*, px,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::collapsible::Collapsible;
use rustryx::components::containers::{Card, CardVariant, Section};
use rustryx::components::feedback::{ProgressBar, ProgressVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeader, LayoutHeight, LayoutPanel, SpacingStep, Stack,
    StackAlign, StackItem, StackItemSize, StackWrap,
};
use rustryx::components::link::Link;
use rustryx::components::list::{List, ListItem};
use rustryx::components::media::Thumbnail;
use rustryx::components::metadata::{MetadataList, MetadataListItem};
use rustryx::components::overlay::{AlertDialogController, AlertOptions, ToastOptions, show_toast};
use rustryx::components::people::{Avatar, AvatarSize};
use rustryx::components::status::{Badge, BadgeVariant};
use rustryx::components::tabs::{Tab, TabList, TabMenu, TabMenuOption};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::i18n::{LogicalStyled, use_direction};
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::max_width;

/// Upstream `PRODUCTS`: name, detail lines, price, quantity and image.
const PRODUCTS: [(&str, &str, f64, u32, &str); 5] = [
    ("Solstice Mug", "Glaze: Snow\nFinish: Matte", 89.0, 1, "P"),
    ("Ember Bowl", "Glaze: Sage\nSize: 6 in", 42.0, 2, "R"),
    ("Terra Cup", "Glaze: Oat\nSize: 14 in", 65.0, 1, "O"),
    (
        "Dawn Plate Set",
        "Glaze: Charcoal\nCapacity: 3 oz",
        34.0,
        3,
        "D",
    ),
    ("Kiln Salad Bowl", "Glaze: Snow\nHeight: 8 in", 78.0, 1, "U"),
];

const DISCOUNT: f64 = 15.0;
const SHIPPING: f64 = 0.0;
const TAX_RATE: f64 = 0.0825;

/// Upstream `SUBTOTAL`.
fn subtotal() -> f64 {
    PRODUCTS.iter().fold(0., |sum, p| sum + p.2 * p.3 as f64)
}

/// Upstream `TAX`: `Math.round((SUBTOTAL - DISCOUNT) * TAX_RATE * 100) / 100`.
fn tax() -> f64 {
    // `Math.round` rounds half up; for these positive values `f64::round` agrees.
    ((subtotal() - DISCOUNT) * TAX_RATE * 100.).round() / 100.
}

/// Upstream `TOTAL`.
fn total() -> f64 {
    subtotal() - DISCOUNT + SHIPPING + tax()
}

/// Upstream `fmt`.
fn fmt(n: f64) -> String {
    format!("${n:.2}")
}

/// An activity entry: user, text, reactions, time and changes.
type Activity = (
    &'static str,
    &'static str,
    Option<u32>,
    &'static str,
    &'static [&'static str],
);

/// Upstream `ACTIVITY`.
const ACTIVITY: [Activity; 4] = [
    (
        "Jane Doe",
        "placed order #1001",
        Some(2),
        "Feb 23 at 9:12 AM",
        &[],
    ),
    (
        "Alex Rivera",
        "Customer requested gift wrapping for the mug & plate set. I've added a note to the packing slip \u{2014} warehouse team should wrap in recycled kraft paper.",
        Some(3),
        "Feb 23 at 10:45 AM",
        &[],
    ),
    (
        "System",
        "has several information changes",
        None,
        "Feb 23 at 11:30 AM",
        &[
            "Payment verified via Visa ...7482",
            "Fraud check passed \u{2014} low risk",
        ],
    ),
    (
        "Alex Rivera",
        "marked order as ready for fulfillment",
        Some(1),
        "Feb 23 at 2:15 PM",
        &[],
    ),
];

/// Upstream `Bullet`.
fn bullet() -> Text {
    Text::new("\u{30fb}")
        .text_type(TextType::Supporting)
        .color(TextColor::Secondary)
}

fn demo(
    body: impl Into<SharedString>,
    id: &'static str,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) {
    let body = body.into();
    move |_, window, cx| {
        // Demo only: replace this toast with the call that performs the action.
        show_toast(ToastOptions::new(body.clone()).unique_id(id), window, cx);
    }
}

/// A row of the invoice: its note and amount.
fn amount_row(note: impl Into<SharedString>, amount: impl Into<SharedString>, bold: bool) -> Stack {
    let amount = Text::new(amount).text_type(TextType::Body);
    Stack::horizontal()
        .child(
            StackItem::new()
                .size(StackItemSize::Fill)
                .child(Text::new(note).text_type(TextType::Body)),
        )
        .child(if bold {
            amount.weight(TextWeight::Bold)
        } else {
            amount
        })
}

/// Upstream `PanelContent`: notes, customer and fraud analysis.
fn panel_content(level: HeadingLevel) -> Stack {
    let n = level as usize;
    let trigger =
        |title: &'static str| Heading::new(HeadingLevel::H4, title).accessibility_level(level);
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(
            Collapsible::new(("detail-page-notes", n), trigger("Notes")).child(
                Text::new(
                    "Customer is a repeat buyer \u{2014} 3rd order this quarter. Prefers snow and oat glazes. Requested gift wrapping for the mug set. Ships to a residential address in CA. ",
                )
                .text_type(TextType::Body)
                .child(Link::new(("detail-page-more", n), "Show more").href("#").color(TextColor::Secondary)),
            ),
        )
        .child(
            Collapsible::new(("detail-page-customer", n), trigger("Customer")).child(
                MetadataList::new(("detail-page-customer-list", n))
                    .child(MetadataListItem::new("Name", Text::new("Jane Doe")))
                    .child(MetadataListItem::new("Address", Text::new("321 Smith Road, CA 38238")))
                    .child(MetadataListItem::new("Phone", Text::new("234-")))
                    .child(MetadataListItem::new("Email", Text::new("janedoe@email.com")))
                    .child(MetadataListItem::new("Billing Address", Text::new("Same as shipping address"))),
            ),
        )
        .child(
            Collapsible::new(("detail-page-fraud", n), trigger("Fraud Analysis")).child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        ProgressBar::new(("detail-page-risk", n), "Risk level")
                            .value(15.)
                            .variant(ProgressVariant::Success)
                            .label_hidden(true),
                    )
                    .child(Text::new("Recommendation: Fulfill order").text_type(TextType::Body))
                    .child(
                        Text::new("There is a low chance that you will receive a chargeback on this order.")
                            .text_type(TextType::Body),
                    ),
            ),
        )
}

fn meta(child: AnyElement) -> Stack {
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .child(bullet())
        .child(child)
}

fn icon_text(glyph: &'static str, text: &'static str) -> AnyElement {
    Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center)
        .child(icon(glyph).size(IconSize::Sm).color(IconColor::Secondary))
        .child(Text::new(text).text_type(TextType::Body).max_lines(1))
        .into_any_element()
}

/// A boxed click handler.
type ClickFn = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The page's state: upstream's `activeTab` and `showSidePanel`.
pub struct DetailPage {
    active_tab: SharedString,
    show_side_panel: bool,
}

impl DetailPage {
    /// Upstream `PageHeader`.
    fn header(&self, narrow: bool, cx: &mut Context<Self>) -> LayoutHeader {
        let dir = use_direction(cx);
        let restock = || {
            demo(
                "Demo: a restock would be requested for order #1001 here",
                "restock",
            )
        };
        let edit = || demo("Demo: the order editor would open here", "edit");
        let this = cx.entity();
        let metadata = Stack::horizontal()
            .gap(SpacingStep::S1)
            .v_align(StackAlign::Center)
            .wrap(StackWrap::Wrap)
            .child(
                Text::new(format!("{} ordered items", PRODUCTS.len()))
                    .text_type(TextType::Body)
                    .max_lines(1),
            )
            .child(meta(
                Stack::horizontal()
                    .gap(SpacingStep::S1)
                    .v_align(StackAlign::Center)
                    .child(
                        Avatar::new("detail-page-customer-avatar")
                            .name("Jane Doe")
                            .size(AvatarSize::Sm),
                    )
                    .child(Text::new("Jane Doe").text_type(TextType::Body).max_lines(1))
                    .into_any_element(),
            ))
            .child(meta(
                Badge::new("Unfulfilled")
                    .variant(BadgeVariant::Warning)
                    .into_any_element(),
            ))
            .child(meta(icon_text(outline::CALENDAR, "02/23/2026")))
            .child(meta(icon_text(outline::FLAG, "Needs attention")))
            .child(meta(
                Link::new("detail-page-see-all", "See all")
                    .href("#")
                    .color(TextColor::Secondary)
                    .into_any_element(),
            ));
        let title = Stack::vertical()
            .gap(SpacingStep::S0)
            .child(
                Link::new("detail-page-back", "All orders")
                    .href("#")
                    .color(TextColor::Secondary)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S1)
                            .v_align(StackAlign::Center)
                            .child(
                                icon(outline::ARROW_LEFT)
                                    .size(IconSize::Sm)
                                    .color(IconColor::Inherit)
                                    .mirror_in_rtl(dir),
                            )
                            .child("All orders"),
                    ),
            )
            // The metadata wraps on narrow screens rather than collapsing behind "+N more".
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .child(Heading::new(HeadingLevel::H1, "#1001").max_lines(1))
                    .child(metadata),
            );
        let wide_button = |id: &'static str, label: &'static str, f: ClickFn| {
            StackItem::new().size(StackItemSize::Fill).child(
                Stack::vertical().h_align(StackAlign::Stretch).child(
                    Button::new(id, label)
                        .variant(ButtonVariant::Secondary)
                        .on_click(f),
                ),
            )
        };
        LayoutHeader::new()
            .has_divider(true)
            .padding(SpacingStep::S4)
            .padding_block_end(SpacingStep::S0)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Stack::horizontal()
                            .gap(SpacingStep::S4)
                            .v_align(StackAlign::Start)
                            .child(StackItem::new().size(StackItemSize::Fill).child(title))
                            .when(!narrow, |el| {
                                el.child(
                                    Stack::horizontal()
                                        .gap(SpacingStep::S2)
                                        .child(
                                            Button::new("detail-page-restock", "Restock")
                                                .variant(ButtonVariant::Secondary)
                                                .on_click(restock()),
                                        )
                                        .child(
                                            Button::new("detail-page-edit", "Edit")
                                                .variant(ButtonVariant::Secondary)
                                                .on_click(edit()),
                                        ),
                                )
                            }),
                    )
                    // Narrow: the actions drop below the metadata as a full-width row.
                    .when(narrow, |el| {
                        el.child(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .child(wide_button(
                                    "detail-page-restock-wide",
                                    "Restock",
                                    Box::new(restock()),
                                ))
                                .child(wide_button(
                                    "detail-page-edit-wide",
                                    "Edit",
                                    Box::new(edit()),
                                )),
                        )
                    })
                    .child(
                        Stack::horizontal()
                            .v_align(StackAlign::Center)
                            .child(
                                StackItem::new().size(StackItemSize::Fill).child(
                                    TabList::new("detail-page-tabs", self.active_tab.clone())
                                        .on_change(move |v, _, cx| {
                                            this.update(cx, |s, cx| {
                                                s.active_tab = v;
                                                cx.notify();
                                            })
                                        })
                                        .size(ElementSize::Lg)
                                        .full_bleed(true)
                                        .tab(Tab::new("details", "Details"))
                                        .tab(Tab::new("invoices", "Invoices"))
                                        .tab(Tab::new("timeline", "Timeline"))
                                        .menu(TabMenu::new(
                                            "More",
                                            [
                                                TabMenuOption::new("customer", "Customer"),
                                                TabMenuOption::new("analysis", "Analysis"),
                                            ],
                                        )),
                                ),
                            )
                            .when(!narrow, |el| {
                                el.child(
                                    Button::new(
                                        "detail-page-panel",
                                        if self.show_side_panel {
                                            "Hide panel"
                                        } else {
                                            "Show panel"
                                        },
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ElementSize::Md)
                                    .icon(icon(outline::VIEW_COLUMNS).size(IconSize::Sm))
                                    .icon_only(true)
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.show_side_panel = !this.show_side_panel;
                                            cx.notify();
                                        },
                                    )),
                                )
                            }),
                    ),
            )
    }
}

fn section_header(title: &'static str, badge: Badge, actions: Stack) -> Stack {
    Stack::horizontal()
        .v_align(StackAlign::Center)
        .gap(SpacingStep::S2)
        .wrap(StackWrap::Wrap)
        .child(
            StackItem::new().size(StackItemSize::Fill).child(
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .v_align(StackAlign::Center)
                    .child(Heading::new(HeadingLevel::H2, title))
                    .child(badge),
            ),
        )
        .child(actions)
}

/// Upstream `ItemsCard`.
fn items_card() -> Section {
    let rows = PRODUCTS
        .iter()
        .enumerate()
        .map(|(i, (name, details, price, qty, image))| {
            ListItem::new(("detail-page-item", i), *name)
                .description_element(Stack::vertical().gap(SpacingStep::S0).children(
                    details.split('\n').map(|line| {
                        Text::new(line.to_string())
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary)
                    }),
                ))
                .on_click(move |_, window, cx| {
                    // Demo only: replace this toast with the link to the product.
                    show_toast(
                        ToastOptions::new(format!("Demo: {name} would open here"))
                            .unique_id(format!("product-{i}")),
                        window,
                        cx,
                    );
                })
                .start_content(
                    Thumbnail::new(("detail-page-thumb", i))
                        .src(format!("template-assets/{image}"))
                        .alt(*name)
                        .label(*name),
                )
                .end_content(
                    Stack::vertical()
                        .gap(SpacingStep::S0)
                        .h_align(StackAlign::End)
                        .child(
                            Text::new(fmt(price * *qty as f64))
                                .text_type(TextType::Body)
                                .weight(TextWeight::Bold)
                                .max_lines(1),
                        )
                        .child(
                            Text::new(format!("{} \u{d7} {qty}", fmt(*price)))
                                .text_type(TextType::Supporting)
                                .color(TextColor::Secondary)
                                .max_lines(1),
                        ),
                )
        });
    Section::new().child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header(
                "Items",
                Badge::new("Unfulfilled").variant(BadgeVariant::Warning),
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .child(
                        Button::new("detail-page-fulfill", "Fulfill item")
                            .variant(ButtonVariant::Ghost)
                            .on_click(demo(
                                format!(
                                    "Demo: fulfillment would start for {} items here",
                                    PRODUCTS.len()
                                ),
                                "fulfill",
                            )),
                    )
                    .child(
                        Button::new("detail-page-label", "Create label")
                            .variant(ButtonVariant::Secondary)
                            .on_click(demo(
                                "Demo: a shipping label would be created for order #1001 here",
                                "label",
                            )),
                    ),
            ))
            // The negative margin aligns the rows' content with the heading (#2626).
            .child(
                List::new("detail-page-items")
                    .density(ItemDensity::Spacious)
                    .mx(px(-8.))
                    .children(rows),
            ),
    )
}

/// Upstream `InvoiceCard`.
fn invoice_card(window: &mut Window, cx: &mut App) -> Section {
    let confirm = AlertDialogController::new("detail-page-refund", window, cx);
    let refund = {
        let confirm = confirm.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let hide = confirm.clone();
            confirm.show(
                AlertOptions::new(
                    "Refund this order?",
                    "This demo won't refund anything.",
                    "Refund",
                    move |window, cx| {
                        hide.hide(window, cx);
                        // Demo only: replace this toast with the call that performs the action.
                        show_toast(
                            ToastOptions::new("Demo: the refund would be issued here")
                                .unique_id("refund"),
                            window,
                            cx,
                        );
                    },
                ),
                window,
                cx,
            );
        }
    };
    Section::new().child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(section_header(
                "Invoice",
                Badge::new("Paid").variant(BadgeVariant::Success),
                Stack::horizontal()
                    .gap(SpacingStep::S2)
                    .child(
                        Button::new("detail-page-refund-button", "Refund")
                            .variant(ButtonVariant::Ghost)
                            .on_click(refund),
                    )
                    .child(
                        Button::new("detail-page-send", "Send Invoice")
                            .variant(ButtonVariant::Secondary)
                            .on_click(demo(
                                "Demo: the invoice would be sent to janedoe@email.com here",
                                "invoice",
                            )),
                    ),
            ))
            .child(
                MetadataList::new("detail-page-invoice")
                    .child(MetadataListItem::new(
                        "Subtotal",
                        amount_row(format!("{} items", PRODUCTS.len()), fmt(subtotal()), false),
                    ))
                    .child(MetadataListItem::new(
                        "Discount",
                        amount_row(
                            "New customer code: NEW15",
                            format!("\u{2212}\u{a0}{}", fmt(DISCOUNT)),
                            false,
                        ),
                    ))
                    .child(MetadataListItem::new(
                        "Shipping",
                        amount_row("Free shipping (0.0lbs) USPS", fmt(SHIPPING), false),
                    ))
                    .child(MetadataListItem::new(
                        "Tax",
                        amount_row("Sales tax (8.25%)", fmt(tax()), false),
                    ))
                    .child(MetadataListItem::new(
                        "Total",
                        amount_row("", fmt(total()), true),
                    )),
            )
            .child(Divider::new())
            .child(
                MetadataList::new("detail-page-paid").child(MetadataListItem::new(
                    "Paid by customer",
                    amount_row("Visa ...7482", fmt(total()), false),
                )),
            )
            .child(confirm.element(cx)),
    )
}

fn supporting(text: impl Into<SharedString>) -> Text {
    Text::new(text)
        .text_type(TextType::Supporting)
        .color(TextColor::Secondary)
}

/// One entry of upstream `TimelineSection`.
fn activity(i: usize, (user, text, reactions, time, changes): &Activity) -> Stack {
    let card =
        Card::new()
            .variant(CardVariant::Muted)
            .padding(SpacingStep::S3)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(
                        Text::new(*user)
                            .text_type(TextType::Body)
                            .weight(TextWeight::Bold),
                    )
                    .child(Text::new(*text).text_type(TextType::Body))
                    .when(!changes.is_empty(), |el| {
                        el.child(Stack::vertical().gap(SpacingStep::S1).children(
                            changes.iter().map(|change| {
                                Stack::horizontal()
                                    .gap(SpacingStep::S2)
                                    .v_align(StackAlign::Center)
                                    .child(
                                        icon(outline::COMPOSE)
                                            .size(IconSize::Sm)
                                            .color(IconColor::Secondary),
                                    )
                                    .child(supporting(*change))
                            }),
                        ))
                    }),
            );
    let footer = Stack::horizontal()
        .gap(SpacingStep::S3)
        .v_align(StackAlign::Center)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S1)
                .v_align(StackAlign::Center)
                .child(
                    icon(outline::THUMBS_UP)
                        .size(IconSize::Xsm)
                        .color(IconColor::Secondary),
                )
                .child(
                    icon(outline::HEART)
                        .size(IconSize::Xsm)
                        .color(IconColor::Secondary),
                )
                // An update has no reactions; React renders nothing for it.
                .child(supporting(
                    reactions.map(|n| n.to_string()).unwrap_or_default(),
                )),
        )
        .child(supporting("Like"))
        .child(bullet())
        .child(supporting("Reply"))
        .child(bullet())
        .child(supporting(*time));
    Stack::vertical()
        .id(("detail-page-activity", i))
        .gap(SpacingStep::S2)
        .child(
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Start)
                .child(
                    Avatar::new(("detail-page-activity-avatar", i))
                        .name(*user)
                        .size(AvatarSize::Md),
                )
                .child(
                    StackItem::new().size(StackItemSize::Fill).child(
                        Stack::vertical()
                            .gap(SpacingStep::S2)
                            .child(card)
                            .child(footer),
                    ),
                ),
        )
}

/// Upstream `TimelineSection`.
fn timeline_section() -> Section {
    Section::new().child(
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(
                Stack::horizontal()
                    .v_align(StackAlign::Center)
                    .child(
                        StackItem::new()
                            .size(StackItemSize::Fill)
                            .child(Heading::new(HeadingLevel::H2, "Timeline")),
                    )
                    .child(
                        Button::new("detail-page-filters", "Filters")
                            .variant(ButtonVariant::Ghost)
                            .icon(icon(outline::FUNNEL))
                            .icon_only(true)
                            .on_click(demo(
                                "Demo: timeline filters would open here",
                                "timeline-filters",
                            )),
                    ),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .children(ACTIVITY.iter().enumerate().map(|(i, a)| activity(i, a))),
            ),
    )
}

impl Render for DetailPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Mobile first: wide screens move the order details to the side panel.
        let narrow = max_width(1024., cx);
        let header = self.header(narrow, cx);
        let mut layout = Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(1000.))
            .default_has_dividers(true)
            .header(header)
            .content(
                LayoutContent::new("detail-page-content")
                    .role(Role::Main)
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S4)
                            .child(items_card())
                            .child(invoice_card(window, cx))
                            .child(timeline_section())
                            // Narrow: the order details follow the main column.
                            .when(narrow, |el| {
                                el.child(
                                    Stack::vertical()
                                        .gap(SpacingStep::S4)
                                        .child(Heading::new(HeadingLevel::H2, "Order details"))
                                        .child(panel_content(HeadingLevel::H3)),
                                )
                            }),
                    ),
            );
        if !narrow && self.show_side_panel {
            layout = layout.end(
                LayoutPanel::new("detail-page-panel-region")
                    .width(px(320.))
                    .padding(SpacingStep::S4)
                    .role(Role::Complementary)
                    .child(panel_content(HeadingLevel::H2)),
            );
        }
        layout
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-detail-page", cx, |_, _| DetailPage {
            active_tab: "details".into(),
            show_side_panel: true,
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoice_matches_upstream_arithmetic() {
        // Upstream under Node: SUBTOTAL 418.00, TAX 33.25, TOTAL 436.25.
        assert_eq!(fmt(subtotal()), "$418.00");
        assert_eq!(fmt(tax()), "$33.25");
        assert_eq!(fmt(total()), "$436.25");
    }
}
