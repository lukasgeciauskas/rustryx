//! Upstream template `editor` ("Page Editor"): a block page builder: a side panel with the
//! page title, a viewport switch (desktop, tablet, phone), preview and publish, and Blocks
//! and Properties tabs (add a block; reorder, select or delete layers; edit the selected
//! block's fields), beside a canvas of block previews at the chosen width. At 768 px and
//! below the panel moves above the canvas and the tabs open in a full-screen dialog.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Styled, Window, div, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::{Card, EmptyState, Section, SectionVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::{TextArea, TextInput};
use rustryx::components::item::ItemDensity;
use rustryx::components::layout::{
    Center, Divider, Layout, LayoutContent, LayoutHeader, LayoutHeight, LayoutPanel, SpacingStep,
    Stack, StackAlign, StackItem, VisuallyHidden,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::overlay::{Dialog, DialogPurpose, DialogVariant};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::Selector;
use rustryx::components::status::Spinner;
use rustryx::components::table::{Table, TableColumn, TableRecord, TableValue, proportional_min};
use rustryx::components::tabs::{Tab, TabLayout, TabList};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor, TextType, TextWeight};
use rustryx::components::toolbar::Toolbar;
use rustryx::prelude::ElementSize;

use super::icons::{icon, outline};
use super::kit::{selector_options, toast};
use super::max_width;

/// Upstream `BlockType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockType {
    Hero,
    Text,
    Image,
    Button,
    Cards,
    Features,
    Cta,
}

impl BlockType {
    const ALL: [BlockType; 7] = [
        BlockType::Hero,
        BlockType::Text,
        BlockType::Image,
        BlockType::Button,
        BlockType::Cards,
        BlockType::Features,
        BlockType::Cta,
    ];

    /// Upstream `BLOCK_META`: label and icon.
    fn meta(self) -> (&'static str, &'static str) {
        match self {
            BlockType::Hero => ("Hero", outline::GRID_VIEW),
            BlockType::Text => ("Text", outline::DOCUMENT),
            BlockType::Image => ("Image", outline::IMAGE),
            BlockType::Button => ("Button", outline::CLICK),
            BlockType::Cards => ("Cards", outline::VIEW_COLUMNS),
            BlockType::Features => ("Features", outline::SPARKLES),
            BlockType::Cta => ("CTA", outline::ANNOUNCEMENT),
        }
    }
}

/// Upstream `Transaction`.
#[derive(Clone, Debug)]
struct Transaction {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    date: &'static str,
    amount: &'static str,
}

impl TableRecord for Transaction {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "name" => self.name.into(),
            "category" => self.category.into(),
            "date" => self.date.into(),
            "amount" => self.amount.into(),
            _ => TableValue::Null,
        }
    }
}

/// Upstream `CATEGORY_ICONS`, sparkles for any other.
fn category_icon(category: &str) -> &'static str {
    match category {
        "Food & Drink" => outline::SHOPPING_BAG,
        "Groceries" => outline::CART,
        "Income" => outline::MONEY,
        "Transport" => outline::MESSAGE,
        "Entertainment" => outline::MEDIA,
        _ => outline::SPARKLES,
    }
}

/// Upstream `TRANSACTION_COLUMNS`.
fn transaction_columns() -> Vec<TableColumn<Transaction>> {
    vec![
        TableColumn::new("name")
            .header("Transaction")
            .width(proportional_min(3., 180.))
            .render_cell(|item: &Transaction, _, _| {
                Stack::horizontal()
                    .gap(SpacingStep::S3)
                    .v_align(StackAlign::Center)
                    .child(icon(category_icon(item.category)))
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S0)
                            .child(
                                Text::new(item.name)
                                    .text_type(TextType::Label)
                                    .weight(TextWeight::Semibold),
                            )
                            .child(
                                Text::new(item.category)
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    )
                    .into_any_element()
            }),
        TableColumn::new("date")
            .header("Date")
            .width(proportional_min(2., 120.))
            .render_cell(|item: &Transaction, _, _| {
                Text::new(item.date)
                    .text_type(TextType::Body)
                    .color(TextColor::Secondary)
                    .into_any_element()
            }),
        TableColumn::new("amount")
            .header("Amount")
            .width(proportional_min(2., 120.))
            .render_cell(|item: &Transaction, _, _| {
                Text::new(item.amount)
                    .text_type(TextType::Label)
                    .weight(TextWeight::Semibold)
                    .tabular_numbers(true)
                    .into_any_element()
            }),
        TableColumn::new("actions")
            .header_element(|_, _| VisuallyHidden::new().child("Actions").into_any_element())
            .width(proportional_min(1., 60.))
            .render_cell(|item: &Transaction, _, _| {
                Button::new(
                    ElementId::Name(format!("editor-more-{}", item.id).into()),
                    "More",
                )
                .icon(icon(outline::MORE_HORIZONTAL).size(IconSize::Sm))
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .icon_only(true)
                .into_any_element()
            }),
    ]
}

/// Upstream `VIEWPORT_MAX`.
fn viewport_max(viewport: &str) -> f32 {
    match viewport {
        "tablet" => 768.,
        "phone" => 375.,
        _ => 960.,
    }
}

/// Upstream `Block`: its string props by key, and the list props some types carry.
#[derive(Clone)]
struct Block {
    id: SharedString,
    kind: BlockType,
    label: SharedString,
    props: HashMap<&'static str, SharedString>,
    cards: Vec<(&'static str, &'static str)>,
    items: Rc<[Transaction]>,
}

impl Block {
    fn prop(&self, key: &str) -> SharedString {
        self.props.get(key).cloned().unwrap_or_default()
    }
}

fn props(pairs: &[(&'static str, &'static str)]) -> HashMap<&'static str, SharedString> {
    pairs
        .iter()
        .map(|(k, v)| (*k, SharedString::from(*v)))
        .collect()
}

/// Upstream `DEFAULT_BLOCKS`.
fn default_blocks() -> Vec<Block> {
    vec![
        Block {
            id: "2".into(),
            kind: BlockType::Features,
            label: "Recent Transactions".into(),
            props: props(&[
                ("heading", "Recent Transactions"),
                ("description", "Your latest account activity."),
            ]),
            cards: Vec::new(),
            items: Rc::from(vec![
                Transaction {
                    id: "t1",
                    name: "Blue Bottle Coffee",
                    category: "Food & Drink",
                    date: "Today, 10:24 AM",
                    amount: "-$6.50",
                },
                Transaction {
                    id: "t2",
                    name: "Whole Foods Market",
                    category: "Groceries",
                    date: "Yesterday",
                    amount: "-$142.30",
                },
                Transaction {
                    id: "t3",
                    name: "Stripe Payout",
                    category: "Income",
                    date: "Oct 12",
                    amount: "+$4,200.00",
                },
                Transaction {
                    id: "t4",
                    name: "Uber Technologies",
                    category: "Transport",
                    date: "Oct 11",
                    amount: "-$24.10",
                },
                Transaction {
                    id: "t5",
                    name: "Netflix Subscription",
                    category: "Entertainment",
                    date: "Oct 10",
                    amount: "-$19.99",
                },
            ]),
        },
        Block {
            id: "3".into(),
            kind: BlockType::Text,
            label: "Syncing State".into(),
            props: props(&[
                ("heading", "Syncing your accounts"),
                (
                    "description",
                    "We're pulling in your latest transactions.\nThis usually takes a few seconds.",
                ),
                ("buttonLabel", "Cancel"),
            ]),
            cards: Vec::new(),
            items: Rc::from(Vec::new()),
        },
        Block {
            id: "4".into(),
            kind: BlockType::Cta,
            label: "Trust Notice".into(),
            props: props(&[
                ("heading", "Adding devices from people you trust"),
                (
                    "description",
                    "When you approve a request, you grant someone full access to your account. They'll be able to change reservations and send messages on your behalf.",
                ),
            ]),
            cards: Vec::new(),
            items: Rc::from(Vec::new()),
        },
    ]
}

/// Upstream `defaultProps`.
fn default_block(id: SharedString, kind: BlockType) -> Block {
    let (label, _) = kind.meta();
    let mut block = Block {
        id,
        kind,
        label: label.into(),
        props: HashMap::new(),
        cards: Vec::new(),
        items: Rc::from(Vec::new()),
    };
    match kind {
        BlockType::Hero => {
            block.props = props(&[
                ("heading", "New Hero"),
                ("subheading", "Subtitle goes here"),
                ("buttonLabel", "Click Me"),
                ("alignment", "center"),
            ])
        }
        BlockType::Text => block.props = props(&[("content", "Enter your text here.")]),
        BlockType::Image => {}
        BlockType::Button => {
            block.props = props(&[("label", "Button"), ("variant", "primary"), ("size", "md")])
        }
        BlockType::Cards => {
            block.cards = vec![
                ("Pricing", "Flexible plans for every team size."),
                ("Support", "Get help whenever you need it."),
            ];
        }
        BlockType::Features => {
            block.props = props(&[("heading", "Activity"), ("description", "")]);
            block.items = Rc::from(vec![Transaction {
                id: "t1",
                name: "New Item",
                category: "General",
                date: "Today",
                amount: "$0.00",
            }]);
        }
        BlockType::Cta => {
            block.props = props(&[
                ("heading", "Call to Action"),
                ("description", "Description text"),
                ("primaryLabel", "Primary"),
                ("secondaryLabel", "Secondary"),
            ])
        }
    }
    block
}

/// The editor's state.
pub struct PageEditor {
    blocks: Vec<Block>,
    selected_id: Option<SharedString>,
    sidebar_tab: SharedString,
    page_title: SharedString,
    editing_title: bool,
    viewport: SharedString,
    customize_open: bool,
    /// Upstream `nextId`.
    next_id: usize,
}

impl PageEditor {
    fn new() -> Self {
        PageEditor {
            blocks: default_blocks(),
            selected_id: None,
            sidebar_tab: "blocks".into(),
            page_title: "Page Editor".into(),
            editing_title: false,
            viewport: "desktop".into(),
            customize_open: false,
            next_id: 5,
        }
    }

    /// Upstream `moveBlock`.
    fn move_block(&mut self, id: &str, dir: isize) {
        let Some(idx) = self.blocks.iter().position(|b| b.id == id) else {
            return;
        };
        let target = idx as isize + dir;
        if target < 0 || target as usize >= self.blocks.len() {
            return;
        }
        self.blocks.swap(idx, target as usize);
    }

    /// Upstream `addBlock`.
    fn add_block(&mut self, kind: BlockType) {
        let id: SharedString = self.next_id.to_string().into();
        self.next_id += 1;
        self.blocks.push(default_block(id.clone(), kind));
        self.selected_id = Some(id);
        self.sidebar_tab = "properties".into();
    }

    /// Upstream `selectBlock`: tapping again deselects; on a phone it opens the dialog.
    fn select_block(&mut self, id: SharedString, mobile: bool) {
        self.selected_id = if self.selected_id.as_ref() == Some(&id) {
            None
        } else {
            Some(id)
        };
        self.sidebar_tab = "properties".into();
        if mobile {
            self.customize_open = true;
        }
    }

    fn update_prop(&mut self, id: &str, key: &'static str, value: SharedString) {
        if let Some(block) = self.blocks.iter_mut().find(|b| b.id == id) {
            block.props.insert(key, value);
        }
    }

    /// Upstream `PropertiesForm`.
    fn properties_form(&self, block: &Block, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let id = block.id.clone();
        let field_id = |key: &str| ElementId::Name(format!("editor-prop-{id}-{key}").into());
        let text = |key: &'static str, label: &'static str| {
            let (this, id) = (this.clone(), id.clone());
            TextInput::new(field_id(key), label, block.prop(key)).on_change(move |v, _, cx| {
                this.update(cx, |s, cx| {
                    s.update_prop(&id, key, v);
                    cx.notify();
                })
            })
        };
        let area = |key: &'static str, label: &'static str| {
            let (this, id) = (this.clone(), id.clone());
            TextArea::new(field_id(key), label, block.prop(key)).on_change(move |v, _, cx| {
                this.update(cx, |s, cx| {
                    s.update_prop(&id, key, v);
                    cx.notify();
                })
            })
        };
        let select = |key: &'static str,
                      label: &'static str,
                      fallback: &'static str,
                      options: &'static [(&'static str, &'static str)]| {
            let (this, id) = (this.clone(), id.clone());
            let value = block.props.get(key).cloned().unwrap_or(fallback.into());
            Selector::new(field_id(key), label, selector_options(options))
                .value(Some(value))
                .on_change(move |v, _, cx| {
                    if let Some(v) = v {
                        this.update(cx, |s, cx| {
                            s.update_prop(&id, key, v);
                            cx.notify();
                        })
                    }
                })
        };
        let form = Stack::vertical().gap(SpacingStep::S4);
        match block.kind {
            BlockType::Hero => form
                .child(text("heading", "Heading"))
                .child(area("subheading", "Subheading"))
                .child(text("buttonLabel", "Button Label"))
                .child(select(
                    "alignment",
                    "Alignment",
                    "center",
                    &[("left", "Left"), ("center", "Center"), ("right", "Right")],
                ))
                .into_any_element(),
            BlockType::Text => form
                .child(text("heading", "Heading"))
                .child(area("description", "Description"))
                .child(text("buttonLabel", "Button Label"))
                .into_any_element(),
            BlockType::Features | BlockType::Cta => form
                .child(text("heading", "Heading"))
                .child(area("description", "Description"))
                .into_any_element(),
            BlockType::Button => form
                .child(text("label", "Label"))
                .child(select(
                    "variant",
                    "Variant",
                    "primary",
                    &[
                        ("primary", "Primary"),
                        ("secondary", "Secondary"),
                        ("ghost", "Ghost"),
                    ],
                ))
                .child(select(
                    "size",
                    "Size",
                    "md",
                    &[("sm", "Small"), ("md", "Medium"), ("lg", "Large")],
                ))
                .into_any_element(),
            _ => EmptyState::new("No configurable properties")
                .compact(true)
                .into_any_element(),
        }
    }

    /// Upstream `BlockPreview`: the block as it renders, a card that selects it.
    fn block_preview(
        &self,
        block: &Block,
        mobile: bool,
        t: &rustryx::theme::Tokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selected_id.as_ref() == Some(&block.id);
        let prop = |key: &str, fallback: &'static str| {
            let v = block.prop(key);
            if v.is_empty() {
                SharedString::from(fallback)
            } else {
                v
            }
        };
        let bid = block.id.clone();
        let card = |padded: bool, body: AnyElement| {
            let card = Card::new();
            let card = if padded {
                card.padding(SpacingStep::S6)
            } else {
                card
            };
            card.child(body)
        };
        let body: AnyElement = match block.kind {
            BlockType::Hero => card(
                true,
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(Heading::new(
                        HeadingLevel::H2,
                        prop("heading", "Hero Heading"),
                    ))
                    .child(
                        Text::new(prop("subheading", "Subtitle text goes here"))
                            .text_type(TextType::Supporting)
                            .color(TextColor::Secondary),
                    )
                    .when(!block.prop("buttonLabel").is_empty(), |el| {
                        el.child(Button::new(
                            ElementId::Name(format!("editor-hero-button-{bid}").into()),
                            block.prop("buttonLabel"),
                        ))
                    })
                    .into_any_element(),
            )
            .into_any_element(),
            BlockType::Text if !block.prop("heading").is_empty() => {
                let mut empty = EmptyState::new(block.prop("heading"))
                    .description(block.prop("description"))
                    .icon(Spinner::new(ElementId::Name(
                        format!("editor-spinner-{bid}").into(),
                    )));
                if !block.prop("buttonLabel").is_empty() {
                    empty = empty.actions(
                        Button::new(
                            ElementId::Name(format!("editor-text-button-{bid}").into()),
                            block.prop("buttonLabel"),
                        )
                        .variant(ButtonVariant::Secondary),
                    );
                }
                card(true, empty.into_any_element()).into_any_element()
            }
            BlockType::Text => card(
                false,
                Text::new(prop("content", "Text content goes here"))
                    .text_type(TextType::Body)
                    .into_any_element(),
            )
            .into_any_element(),
            BlockType::Image => card(
                false,
                EmptyState::new("Image Block")
                    .description("Drop an image or enter a URL")
                    .icon(icon(outline::IMAGE))
                    .compact(true)
                    .into_any_element(),
            )
            .into_any_element(),
            BlockType::Button => {
                let variant = match block.prop("variant").as_ref() {
                    "secondary" => ButtonVariant::Secondary,
                    "ghost" => ButtonVariant::Ghost,
                    _ => ButtonVariant::Primary,
                };
                let size = match block.prop("size").as_ref() {
                    "sm" => ElementSize::Sm,
                    "lg" => ElementSize::Lg,
                    _ => ElementSize::Md,
                };
                card(
                    true,
                    Center::new()
                        .child(
                            Button::new(
                                ElementId::Name(format!("editor-button-{bid}").into()),
                                prop("label", "Button"),
                            )
                            .variant(variant)
                            .size(size),
                        )
                        .into_any_element(),
                )
                .into_any_element()
            }
            BlockType::Features => Card::new()
                .padding(SpacingStep::S6)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Start)
                        .h_align(StackAlign::Between)
                        .padding_block_end(SpacingStep::S4)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S1)
                                .child(
                                    Heading::new(HeadingLevel::H3, prop("heading", "Features"))
                                        .accessibility_level(HeadingLevel::H2),
                                )
                                .when(!block.prop("description").is_empty(), |el| {
                                    el.child(
                                        Text::new(block.prop("description"))
                                            .text_type(TextType::Supporting)
                                            .color(TextColor::Secondary),
                                    )
                                }),
                        )
                        .child(
                            StackItem::new().child(
                                Button::new(
                                    ElementId::Name(format!("editor-view-all-{bid}").into()),
                                    "View All",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ElementSize::Sm),
                            ),
                        ),
                )
                .child(
                    Table::new(ElementId::Name(format!("editor-table-{bid}").into()))
                        .data(block.items.clone())
                        .columns(transaction_columns())
                        .id_key("id")
                        .hover(true),
                )
                .into_any_element(),
            BlockType::Cards => card(
                false,
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Heading::new(HeadingLevel::H3, "Cards")
                            .accessibility_level(HeadingLevel::H2),
                    )
                    .child(Divider::new())
                    .child(
                        List::new(ElementId::Name(format!("editor-cards-{bid}").into()))
                            .density(ItemDensity::Balanced)
                            .dividers(false)
                            .children(block.cards.iter().enumerate().map(
                                |(i, (title, description))| {
                                    ListItem::new(
                                        ElementId::Name(format!("editor-card-{bid}-{i}").into()),
                                        *title,
                                    )
                                    .description(*description)
                                },
                            )),
                    )
                    .into_any_element(),
            )
            .into_any_element(),
            BlockType::Cta => card(
                true,
                Stack::horizontal()
                    .gap(SpacingStep::S4)
                    .v_align(StackAlign::Start)
                    .child(
                        Center::new()
                            .width(px(40.))
                            .height(px(40.))
                            .flex_none()
                            .rounded_full()
                            .bg(t.color.background_muted)
                            .child(icon(outline::LOCK).color(IconColor::Secondary)),
                    )
                    .child(
                        Stack::vertical()
                            .gap(SpacingStep::S1)
                            .child(
                                Text::new(prop("heading", "Notice"))
                                    .text_type(TextType::Label)
                                    .weight(TextWeight::Semibold),
                            )
                            .child(
                                Text::new(prop("description", "Description text"))
                                    .text_type(TextType::Supporting)
                                    .color(TextColor::Secondary),
                            ),
                    )
                    .into_any_element(),
            )
            .into_any_element(),
        };
        let this = cx.entity();
        // The card selects its block; a selected card carries a 2 px inset ring.
        div()
            .id(ElementId::Name(format!("editor-block-{}", block.id).into()))
            .relative()
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                this.update(cx, |s, cx| {
                    s.select_block(bid.clone(), mobile);
                    cx.notify();
                })
            })
            .child(body)
            .when(selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .border_color(t.color.border_blue)
                        .rounded(t.radius.container),
                )
            })
            .into_any_element()
    }

    /// The tabs and the active tab's content (upstream `editingContent`).
    fn editing_content(&self, mobile: bool, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let blocks_tab = Stack::vertical()
            .gap(SpacingStep::S2)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(Heading::new(HeadingLevel::H4, "Add Block").accessibility_level(HeadingLevel::H2))
                    .child(List::new("editor-add-block").density(ItemDensity::Balanced).dividers(false).children(BlockType::ALL.iter().map(|kind| {
                        let (label, glyph) = kind.meta();
                        let (this, kind) = (this.clone(), *kind);
                        ListItem::new(ElementId::Name(format!("editor-add-{label}").into()), label)
                            .start_content(icon(glyph).color(IconColor::Secondary))
                            .on_click(move |_, _, cx| this.update(cx, |s, cx| {
                                s.add_block(kind);
                                cx.notify();
                            }))
                    }))),
            )
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S1)
                    .child(Heading::new(HeadingLevel::H4, "Layers").accessibility_level(HeadingLevel::H2))
                    .child(List::new("editor-layers").density(ItemDensity::Balanced).dividers(false).children(self.blocks.iter().map(|block| {
                        let id = block.id.clone();
                        let action = |suffix: &str, label: &'static str, glyph: &'static str, f: fn(&mut PageEditor, &str)| {
                            let (this, id) = (this.clone(), id.clone());
                            Button::new(ElementId::Name(format!("editor-layer-{id}-{suffix}").into()), label)
                                .icon(icon(glyph).size(IconSize::Sm))
                                .variant(ButtonVariant::Ghost)
                                .size(ElementSize::Sm)
                                .icon_only(true)
                                .on_click(move |_, _, cx| {
                                    // The row's own click must not run too.
                                    cx.stop_propagation();
                                    this.update(cx, |s, cx| {
                                        f(s, &id);
                                        cx.notify();
                                    })
                                })
                        };
                        let select = this.clone();
                        let sid = id.clone();
                        ListItem::new(ElementId::Name(format!("editor-layer-{id}").into()), block.label.clone())
                            .selected(self.selected_id.as_ref() == Some(&id))
                            .on_click(move |_, _, cx| select.update(cx, |s, cx| {
                                s.select_block(sid.clone(), mobile);
                                cx.notify();
                            }))
                            .start_content(icon(block.kind.meta().1).color(IconColor::Secondary))
                            .end_content(
                                Stack::horizontal()
                                    .gap(SpacingStep::S1)
                                    .child(action("up", "Move up", outline::CHEVRON_UP, |s, id| s.move_block(id, -1)))
                                    .child(action("down", "Move down", outline::CHEVRON_DOWN, |s, id| s.move_block(id, 1)))
                                    .child(action("delete", "Delete", outline::DELETE, |s, id| {
                                        s.blocks.retain(|b| b.id != id);
                                        if s.selected_id.as_deref() == Some(id) {
                                            s.selected_id = None;
                                        }
                                    })),
                            )
                    }))),
            );
        let selected = self
            .selected_id
            .as_ref()
            .and_then(|id| self.blocks.iter().find(|b| &b.id == id))
            .cloned();
        let properties_tab = match &selected {
            Some(block) => self.properties_form(block, cx),
            None => EmptyState::new("No block selected")
                .description("Select a block to edit its properties")
                .compact(true)
                .into_any_element(),
        };
        let tabs = this.clone();
        Stack::vertical()
            .gap(SpacingStep::S4)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S0)
                    .child(
                        TabList::new("editor-tabs", self.sidebar_tab.clone())
                            .layout(TabLayout::Fill)
                            .on_change(move |v, _, cx| {
                                tabs.update(cx, |s, cx| {
                                    s.sidebar_tab = v;
                                    cx.notify();
                                })
                            })
                            .tab(Tab::new("blocks", "Blocks"))
                            .tab(Tab::new("properties", "Properties")),
                    )
                    .child(Divider::new()),
            )
            .child(
                Section::new()
                    .variant(SectionVariant::Transparent)
                    .padding(SpacingStep::S4)
                    .child(if self.sidebar_tab == "blocks" {
                        blocks_tab.into_any_element()
                    } else {
                        properties_tab
                    }),
            )
            .into_any_element()
    }

    /// Upstream's `sidebar` panel.
    fn sidebar(&self, mobile: bool, cx: &mut Context<Self>) -> LayoutPanel {
        let this = cx.entity();
        let title = self.page_title.clone();
        let publish = move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
            // Demo only: replace this toast with the call that publishes the page.
            toast(
                format!("Demo: {title} would be published here"),
                "publish",
                window,
                cx,
            )
        };
        let header = if mobile {
            let open = this.clone();
            Stack::horizontal()
                .gap(SpacingStep::S3)
                .v_align(StackAlign::Center)
                .h_align(StackAlign::Between)
                .child(
                    Heading::new(HeadingLevel::H2, self.page_title.clone())
                        .accessibility_level(HeadingLevel::H1),
                )
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S2)
                        .v_align(StackAlign::Center)
                        .child(
                            Button::new("editor-edit", "Edit")
                                .icon(icon(outline::ADJUSTMENTS).size(IconSize::Sm))
                                .variant(ButtonVariant::Ghost)
                                .icon_only(true)
                                .on_click(move |_, _, cx| {
                                    open.update(cx, |s, cx| {
                                        s.customize_open = true;
                                        cx.notify();
                                    })
                                }),
                        )
                        .child(
                            Button::new("editor-publish-mobile", "Publish")
                                .variant(ButtonVariant::Primary)
                                .on_click(publish),
                        ),
                )
                .into_any_element()
        } else {
            let title_el = if self.editing_title {
                let (set, done, enter) = (this.clone(), this.clone(), this.clone());
                TextInput::new("editor-title", "Page title", self.page_title.clone())
                    .label_hidden(true)
                    .auto_focus(true)
                    .on_change(move |v, _, cx| {
                        set.update(cx, |s, cx| {
                            s.page_title = v;
                            cx.notify();
                        })
                    })
                    .on_enter(move |_, cx| {
                        enter.update(cx, |s, cx| {
                            s.editing_title = false;
                            cx.notify();
                        })
                    })
                    .on_key_down(move |e, _, cx| {
                        if e.keystroke.key == "escape" {
                            done.update(cx, |s, cx| {
                                s.editing_title = false;
                                cx.notify();
                            })
                        }
                    })
                    .into_any_element()
            } else {
                Heading::new(HeadingLevel::H2, self.page_title.clone())
                    .accessibility_level(HeadingLevel::H1)
                    .into_any_element()
            };
            let viewport = this.clone();
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(title_el)
                .child(
                    Toolbar::new("editor-toolbar", "Viewport and actions")
                        .start_content(
                            SegmentedControl::new(
                                "editor-viewport",
                                "Viewport size",
                                self.viewport.clone(),
                            )
                            .on_change(move |v, _, cx| {
                                viewport.update(cx, |s, cx| {
                                    s.viewport = v;
                                    cx.notify();
                                })
                            })
                            .item(
                                SegmentedControlItem::new("desktop", "Desktop")
                                    .icon(icon(outline::DESKTOP).size(IconSize::Sm))
                                    .label_hidden(true),
                            )
                            .item(
                                SegmentedControlItem::new("tablet", "Tablet")
                                    .icon(icon(outline::TABLET).size(IconSize::Sm))
                                    .label_hidden(true),
                            )
                            .item(
                                SegmentedControlItem::new("phone", "Phone")
                                    .icon(icon(outline::MOBILE).size(IconSize::Sm))
                                    .label_hidden(true),
                            ),
                        )
                        .end_content(
                            Stack::horizontal()
                                .gap(SpacingStep::S2)
                                .child(
                                    Button::new("editor-preview", "Preview")
                                        .icon(icon(outline::EYE).size(IconSize::Sm))
                                        .variant(ButtonVariant::Ghost)
                                        .icon_only(true)
                                        .on_click(|_, window, cx| {
                                            // Demo only: replace this toast with the call that performs the action.
                                            toast(
                                                "Demo: a preview of the page would open here",
                                                "preview",
                                                window,
                                                cx,
                                            )
                                        }),
                                )
                                .child(
                                    Button::new("editor-publish", "Publish")
                                        .variant(ButtonVariant::Primary)
                                        .on_click(publish),
                                ),
                        ),
                )
                .into_any_element()
        };
        let panel = LayoutPanel::new("editor-panel")
            .has_divider(!mobile)
            .padding(SpacingStep::S0)
            .child(
                Stack::vertical()
                    .gap(SpacingStep::S4)
                    .child(
                        Section::new()
                            .variant(SectionVariant::Transparent)
                            .padding(SpacingStep::S4)
                            .child(header),
                    )
                    .when(!mobile, |el| el.child(self.editing_content(mobile, cx))),
            );
        if mobile {
            panel.width(relative(1.))
        } else {
            panel.width(px(320.))
        }
    }
}

impl Render for PageEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        // On a phone the panel moves above the canvas and its tabs open in a dialog.
        let mobile = max_width(768., cx);
        let this = cx.entity();
        let sidebar = self.sidebar(mobile, cx);
        let blocks: Vec<Block> = self.blocks.clone();
        let canvas = Stack::vertical()
            .gap(SpacingStep::S4)
            .max_w(px(viewport_max(&self.viewport)))
            .w_full()
            .mx_auto()
            .children(if blocks.is_empty() {
                vec![
                    EmptyState::new("No blocks yet")
                        .description("Add blocks from the sidebar to start building your page")
                        .icon(icon(outline::CREATE))
                        .into_any_element(),
                ]
            } else {
                blocks
                    .iter()
                    .map(|b| self.block_preview(b, mobile, t, cx))
                    .collect()
            });
        let mut layout = Layout::new().height(LayoutHeight::Fill).content(
            LayoutContent::new("editor-content")
                .role(Role::Main)
                .padding(SpacingStep::S8)
                .child(canvas),
        );
        layout = if mobile {
            layout.header(sidebar)
        } else {
            layout.start(sidebar)
        };
        let close = this.clone();
        let editing = self.editing_content(mobile, cx);
        div().size_full().flex().flex_col().child(layout).child(
            Dialog::new("editor-customize", mobile && self.customize_open)
                .on_open_change(move |open, _, cx| {
                    this.update(cx, |s, cx| {
                        s.customize_open = open;
                        cx.notify();
                    })
                })
                .variant(DialogVariant::Fullscreen)
                .purpose(DialogPurpose::Info)
                .padding(SpacingStep::S0)
                .child(
                    Layout::new()
                        .height(LayoutHeight::Fill)
                        .header(
                            LayoutHeader::new().has_divider(true).child(
                                Stack::horizontal()
                                    .gap(SpacingStep::S3)
                                    .v_align(StackAlign::Center)
                                    .h_align(StackAlign::Between)
                                    .child(Heading::new(HeadingLevel::H3, "Customize"))
                                    .child(
                                        Button::new("editor-customize-close", "Close")
                                            .icon(icon(outline::CLOSE).size(IconSize::Sm))
                                            .variant(ButtonVariant::Ghost)
                                            .icon_only(true)
                                            .on_click(move |_, _, cx| {
                                                close.update(cx, |s, cx| {
                                                    s.customize_open = false;
                                                    cx.notify();
                                                })
                                            }),
                                    ),
                            ),
                        )
                        .content(
                            LayoutContent::new("editor-customize-content")
                                .padding(SpacingStep::S0)
                                .child(editing),
                        ),
                ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-editor", cx, |_, _| PageEditor::new())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream `addBlock`, `moveBlock` and `selectBlock`.
    #[test]
    fn blocks_add_move_and_select() {
        let mut e = PageEditor::new();
        e.add_block(BlockType::Hero);
        assert_eq!(e.blocks.last().map(|b| b.id.to_string()), Some("5".into()));
        assert_eq!(e.selected_id.as_deref(), Some("5"));
        assert_eq!(e.sidebar_tab, "properties");
        e.move_block("5", -1);
        assert_eq!(
            e.blocks
                .iter()
                .map(|b| b.id.to_string())
                .collect::<Vec<_>>(),
            ["2", "3", "5", "4"]
        );
        e.move_block("2", -1);
        assert_eq!(e.blocks[0].id, "2");
        e.select_block("5".into(), false);
        assert_eq!(e.selected_id, None, "a second tap deselects");
    }
}
