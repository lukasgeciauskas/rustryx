//! Upstream template `table-page` ("Searchable Table"): an invoice's line items: the invoice
//! masthead with its facts, a billing-basis filter and a search box, a sortable table with
//! filter popovers on its columns and a detail card on each description, the subtotal, tax
//! and total for the lines shown, and a warning when a filter makes those totals partial.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, ElementId, IntoElement, ParentElement, Render, Role, SharedString,
    Window, prelude::*, px, relative,
};
use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::containers::EmptyState;
use rustryx::components::feedback::{Banner, BannerStatus};
use rustryx::components::icon::IconSize;
use rustryx::components::input::TextInput;
use rustryx::components::layout::{
    Divider, Layout, LayoutContent, LayoutHeight, SpacingStep, Stack, StackAlign, StackItem,
    StackItemSize, StackWrap,
};
use rustryx::components::metadata::{
    MetadataColumns, MetadataLabelPosition, MetadataList, MetadataListItem, MetadataOrientation,
};
use rustryx::components::overlay::{
    FocusTrigger, HoverCardAttachment, HoverCardContentFn, HoverCardOptions, use_hover_card,
};
use rustryx::components::power_search::{
    EnumItem, FieldDefinition, FieldKind, FilterRow, PowerSearchConfigured, RowValue,
    create_power_search_config,
};
use rustryx::components::segmented::{SegmentedControl, SegmentedControlItem};
use rustryx::components::table::{
    BodyCellProps, HeaderCellProps, SortableStateConfig, Table, TableColumn, TableColumnAlign,
    TableDensity, TableDividers, TableFilterRef, TableItem, TablePlugin, TableRecord,
    TableRowContext, TableTextOverflow, TableValue, pixel, proportional, to_search_filters,
    use_table_filter_state, use_table_filtering, use_table_sortable_state,
};
use rustryx::components::text::{
    Heading, HeadingLevel, Justify, Text, TextColor, TextDisplay, TextWeight,
};
use rustryx::primitives::{LayerAlign, Placement};
use rustryx::theme::authoring::js::js_round;

use super::icons::{icon, outline};
use super::kit::{locale_int, to_fixed, toast};

/// Upstream `LineCategory`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    Design,
    Development,
    Content,
    Project,
}

impl Category {
    /// Upstream `CATEGORY_LABEL`.
    fn label(self) -> &'static str {
        match self {
            Category::Design => "Design",
            Category::Development => "Development",
            Category::Content => "Content",
            Category::Project => "Project management",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Category::Design => "design",
            Category::Development => "development",
            Category::Content => "content",
            Category::Project => "project",
        }
    }
}

/// Upstream `InvoiceRow`: a line with its extended amount, in integer cents.
#[derive(Clone, Debug)]
struct InvoiceRow {
    id: &'static str,
    description: &'static str,
    category: Category,
    /// Upstream `basis === 'hourly'`; fixed-fee otherwise.
    hourly: bool,
    quantity: i64,
    unit_price_cents: i64,
    amount_cents: i64,
}

const fn line(
    id: &'static str,
    description: &'static str,
    category: Category,
    hourly: bool,
    quantity: i64,
    unit_price_cents: i64,
) -> InvoiceRow {
    InvoiceRow {
        id,
        description,
        category,
        hourly,
        quantity,
        unit_price_cents,
        amount_cents: quantity * unit_price_cents,
    }
}

/// Upstream `ROWS` (`LINE_ITEMS` with their amounts).
const ROWS: [InvoiceRow; 19] = [
    line(
        "li-01",
        "Discovery workshop",
        Category::Design,
        false,
        1,
        240000,
    ),
    line(
        "li-02",
        "Stakeholder interviews",
        Category::Design,
        true,
        12,
        14500,
    ),
    line(
        "li-03",
        "User research synthesis",
        Category::Design,
        true,
        18,
        14500,
    ),
    line(
        "li-04",
        "Wireframes — key templates",
        Category::Design,
        true,
        34,
        14500,
    ),
    line(
        "li-05",
        "Visual design system",
        Category::Design,
        false,
        1,
        680000,
    ),
    line(
        "li-06",
        "Page designs — 14 templates",
        Category::Design,
        true,
        62,
        14500,
    ),
    line(
        "li-07",
        "Prototype & usability testing",
        Category::Design,
        true,
        22,
        14500,
    ),
    line(
        "li-08",
        "Frontend build — component library",
        Category::Development,
        true,
        88,
        16500,
    ),
    line(
        "li-09",
        "Frontend build — page templates",
        Category::Development,
        true,
        104,
        16500,
    ),
    line(
        "li-10",
        "CMS setup & content modelling",
        Category::Development,
        true,
        40,
        16500,
    ),
    line(
        "li-11",
        "Search & filtering integration",
        Category::Development,
        true,
        26,
        16500,
    ),
    line(
        "li-12",
        "Analytics & tag manager setup",
        Category::Development,
        true,
        10,
        16500,
    ),
    line(
        "li-13",
        "Accessibility audit & remediation",
        Category::Development,
        false,
        1,
        320000,
    ),
    line(
        "li-14",
        "Cross-browser QA",
        Category::Development,
        true,
        24,
        13500,
    ),
    line(
        "li-15",
        "Copywriting — 14 pages",
        Category::Content,
        true,
        36,
        12500,
    ),
    line(
        "li-16",
        "Content migration",
        Category::Content,
        true,
        28,
        9500,
    ),
    line(
        "li-17",
        "Stock photography licences",
        Category::Content,
        false,
        24,
        1800,
    ),
    line(
        "li-18",
        "Project management — 12 weeks",
        Category::Project,
        false,
        12,
        85000,
    ),
    line(
        "li-19",
        "Training & handover session",
        Category::Project,
        false,
        2,
        120000,
    ),
];

impl TableRecord for InvoiceRow {
    fn value(&self, key: &str) -> TableValue {
        match key {
            "id" => self.id.into(),
            "description" => self.description.into(),
            // What the sort compares: the label, as upstream's comparator does.
            "category" => self.category.label().into(),
            "quantity" => self.quantity.into(),
            "unitPrice" => self.unit_price_cents.into(),
            "amount" => self.amount_cents.into(),
            _ => TableValue::Null,
        }
    }
}

impl FilterRow for InvoiceRow {
    fn value(&self, field: &str) -> Option<RowValue> {
        Some(match field {
            "description" => RowValue::String(self.description.into()),
            "category" => RowValue::String(self.category.key().into()),
            "quantity" => RowValue::Number(self.quantity as f64),
            _ => return None,
        })
    }
}

/// Upstream `TAX_RATE`.
const TAX_RATE: f64 = 0.0875;

/// Upstream `INVOICE_DETAILS`.
const INVOICE_DETAILS: [(&str, &str); 6] = [
    ("Billed to", "Brightwater Coffee Co."),
    ("Project", "Website redesign"),
    ("Issue date", "Mar 31, 2026"),
    ("Due date", "Apr 30, 2026"),
    ("Payment terms", "Net 30"),
    ("Purchase order", "PO-4471"),
];

/// Upstream `AMOUNT_COLUMN_WIDTH`.
const AMOUNT_COLUMN_WIDTH: f32 = 132.;

/// Upstream `SEARCH_FIELDS` through `usePowerSearchConfig`.
fn search_config() -> PowerSearchConfigured {
    create_power_search_config(
        [
            FieldDefinition::new("description", FieldKind::String).label("Description"),
            FieldDefinition::new("category", FieldKind::Enum)
                .label("Category")
                .enum_values(
                    [
                        Category::Design,
                        Category::Development,
                        Category::Content,
                        Category::Project,
                    ]
                    .map(|c| EnumItem::new(c.key(), c.label())),
                ),
            FieldDefinition::new("quantity", FieldKind::Number).label("Quantity"),
        ],
        Some("Lines"),
    )
}

/// Upstream `formatCents`: `Intl.NumberFormat('en-US', {style: 'currency', currency: 'USD'})`.
fn format_cents(cents: i64) -> String {
    format!("${}.{:02}", locale_int(cents / 100), cents % 100)
}

/// Upstream `Figure`: a tabular figure.
fn figure(text: String) -> AnyElement {
    Text::new(text).tabular_numbers(true).into_any_element()
}

/// Upstream `columns`.
fn columns() -> Vec<TableColumn<InvoiceRow>> {
    vec![
        TableColumn::new("description")
            .header("Description")
            .width(proportional(3.))
            .sortable(true)
            .filter(TableFilterRef::Field("description".into()))
            .render_cell(|item: &InvoiceRow, _, _| {
                Text::new(item.description).max_lines(1).into_any_element()
            }),
        TableColumn::new("category")
            .header("Category")
            .width(pixel(160.))
            .sortable(true)
            .filter(TableFilterRef::Field("category".into()))
            .render_cell(|item: &InvoiceRow, _, _| {
                Text::new(item.category.label())
                    .color(TextColor::Secondary)
                    .max_lines(1)
                    .into_any_element()
            }),
        TableColumn::new("quantity")
            .header("Qty")
            .width(pixel(80.))
            .align(TableColumnAlign::End)
            .sortable(true)
            .filter(TableFilterRef::Field("quantity".into()))
            .render_cell(|item: &InvoiceRow, _, _| figure(locale_int(item.quantity))),
        TableColumn::new("unitPrice")
            .header("Rate")
            .width(pixel(120.))
            .align(TableColumnAlign::End)
            .sortable(true)
            .render_cell(|item: &InvoiceRow, _, _| figure(format_cents(item.unit_price_cents))),
        TableColumn::new("amount")
            .header("Amount")
            .width(pixel(AMOUNT_COLUMN_WIDTH))
            .align(TableColumnAlign::End)
            .sortable(true)
            .render_cell(|item: &InvoiceRow, _, _| figure(format_cents(item.amount_cents))),
    ]
}

/// Upstream `DescriptionCell`'s card: the line's detail, shown over its row.
fn detail_card(item: &InvoiceRow) -> AnyElement {
    let subtotal: i64 = ROWS.iter().map(|r| r.amount_cents).sum();
    let share = item.amount_cents as f64 / subtotal as f64 * 100.;
    let (id, description) = (item.id, item.description);
    Stack::vertical()
        .gap(SpacingStep::S3)
        .width(px(280.))
        // h3 sizing, h2 in the outline, under the invoice's h1.
        .child(Heading::new(HeadingLevel::H3, description).accessibility_level(HeadingLevel::H2))
        .child(
            MetadataList::new(ElementId::Name(
                format!("table-page-detail-list-{id}").into(),
            ))
            .label_position(MetadataLabelPosition::Start)
            .child(MetadataListItem::new(
                "Category",
                Text::new(item.category.label()),
            ))
            .child(MetadataListItem::new(
                "Billing",
                Text::new(if item.hourly { "Hourly" } else { "Fixed fee" }),
            ))
            .child(MetadataListItem::new(
                "Calculation",
                Text::new(format!(
                    "{} \u{d7} {}",
                    locale_int(item.quantity),
                    format_cents(item.unit_price_cents)
                )),
            ))
            .child(MetadataListItem::new(
                "Amount",
                Text::new(format_cents(item.amount_cents)),
            ))
            .child(MetadataListItem::new(
                "Share of invoice",
                Text::new(format!("{}%", to_fixed(share, 1))),
            )),
        )
        .child(
            Button::new(
                ElementId::Name(format!("table-page-dispute-{id}").into()),
                "Dispute this line",
            )
            .variant(ButtonVariant::Secondary)
            .width(relative(1.))
            .on_click(move |_, window, cx| {
                // Demo only: replace this toast with the call that performs the action.
                toast(
                    format!("Demo: a dispute for {description} would open here"),
                    format!("dispute-{id}"),
                    window,
                    cx,
                )
            }),
        )
        .into_any_element()
}

/// Upstream `DescriptionCell`'s hook: one hover card per row, triggered by the whole
/// row (a tab stop for it, so the card is reachable without a pointer).
struct RowDetail {
    cards: Rc<RefCell<HashMap<&'static str, (gpui::FocusHandle, HoverCardAttachment)>>>,
}

impl TablePlugin<InvoiceRow> for RowDetail {
    fn transforms_body(&self) -> bool {
        true
    }

    fn transform_body_row(
        &self,
        mut props: rustryx::components::table::BodyRowProps,
        item: &TableItem<InvoiceRow>,
        _: &TableRowContext,
        _: &mut Window,
        _: &mut App,
    ) -> rustryx::components::table::BodyRowProps {
        let id = item.data()[item.index()].id;
        if let Some((focus, card)) = self.cards.borrow_mut().remove(id) {
            props
                .hooks
                .push(Box::new(move |row| card.apply(row.track_focus(&focus))));
        }
        props
    }
}

/// Upstream `useFlushEdges`: the outer cells lose their inline padding, so the table's
/// text sits on the same content line as the masthead.
struct FlushEdges;

fn flush(style: &mut gpui::StyleRefinement, index: usize, total: usize, cx: &App) {
    let rtl = rustryx::i18n::use_direction(cx).is_rtl();
    let zero = Some(gpui::DefiniteLength::from(px(0.)));
    if index == 0 {
        if rtl {
            style.padding.right = zero
        } else {
            style.padding.left = zero
        }
    } else if index + 1 == total {
        if rtl {
            style.padding.left = zero
        } else {
            style.padding.right = zero
        }
    }
}

impl TablePlugin<InvoiceRow> for FlushEdges {
    fn transform_header_cell(
        &self,
        mut props: HeaderCellProps,
        _: &TableColumn<InvoiceRow>,
        columns: &[TableColumn<InvoiceRow>],
        _: &mut Window,
        cx: &mut App,
    ) -> HeaderCellProps {
        flush(&mut props.style, props.column_index, columns.len(), cx);
        props
    }

    fn transform_body_cell(
        &self,
        mut props: BodyCellProps,
        _: &TableColumn<InvoiceRow>,
        _: &TableItem<InvoiceRow>,
        columns: &[TableColumn<InvoiceRow>],
        _: &TableRowContext,
        _: &mut Window,
        cx: &mut App,
    ) -> BodyCellProps {
        flush(&mut props.style, props.column_index, columns.len(), cx);
        props
    }
}

/// Upstream `TotalRow`.
fn total_row(label: &'static str, value: String, emphasis: Option<bool>) -> AnyElement {
    let weight = if emphasis == Some(true) {
        TextWeight::Semibold
    } else {
        TextWeight::Normal
    };
    Stack::horizontal()
        .gap(SpacingStep::S6)
        .h_align(StackAlign::End)
        .v_align(StackAlign::Center)
        .child(
            Text::new(label)
                .weight(weight)
                .color(if emphasis == Some(false) {
                    TextColor::Secondary
                } else {
                    TextColor::Primary
                }),
        )
        .child(
            Stack::vertical().width(px(AMOUNT_COLUMN_WIDTH)).child(
                Text::new(value)
                    .justify(Justify::End)
                    .display(TextDisplay::Block)
                    .tabular_numbers(true)
                    .weight(weight),
            ),
        )
        .into_any_element()
}

/// The invoice page's state.
pub struct InvoicePage {
    query: SharedString,
    /// Upstream `basis`: `all` or `hourly`.
    basis: SharedString,
    search: Rc<PowerSearchConfigured>,
}

impl Render for InvoicePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let filter_state = use_table_filter_state("table-page-filters", None, window, cx);
        let columns = columns();
        // Three narrowing steps, one pass: the column filters, the basis, the search.
        let predicates = to_search_filters(&filter_state.filters, &columns, &self.search.config);
        let term = self.query.trim().to_lowercase();
        let visible: Vec<InvoiceRow> = self
            .search
            .apply_filters(&predicates, &ROWS)
            .into_iter()
            .filter(|r| self.basis == "all" || r.hourly)
            .filter(|r| term.is_empty() || r.description.to_lowercase().contains(&term))
            .collect();
        let sorted = use_table_sortable_state(
            "table-page-sort",
            SortableStateConfig::new(visible.clone()),
            window,
            cx,
        );
        let filtering = use_table_filtering(
            filter_state.filters.clone(),
            filter_state.on_filter_change(),
            self.search.config.clone(),
        );
        let subtotal: i64 = visible.iter().map(|r| r.amount_cents).sum();
        let tax = js_round(subtotal as f64 * TAX_RATE) as i64;
        let active_filters = usize::from(!self.query.trim().is_empty())
            + filter_state.filters.len()
            + usize::from(self.basis != "all");
        let clear_everything = {
            let this = this.clone();
            let filters = filter_state.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| {
                    s.query = SharedString::default();
                    s.basis = "all".into();
                    cx.notify();
                });
                filters.clear_all(window, cx);
            }
        };
        let masthead =
            Stack::vertical()
                .gap(SpacingStep::S6)
                .padding_block_end(SpacingStep::S4)
                .child(
                    Stack::horizontal()
                        .gap(SpacingStep::S3)
                        .v_align(StackAlign::Center)
                        .wrap(StackWrap::Wrap)
                        .child(
                            StackItem::new()
                                .size(StackItemSize::Fill)
                                .child(Heading::new(HeadingLevel::H1, "Invoice INV-2043")),
                        )
                        .child(
                            Button::new("table-page-download", "Download PDF")
                                .variant(ButtonVariant::Secondary)
                                .icon(icon(outline::DOWNLOAD).size(IconSize::Sm))
                                .on_click(|_, window, cx| {
                                    // Demo only: replace this toast with the call that performs the action.
                                    toast(
                                        "Demo: the invoice PDF would download here",
                                        "download-pdf",
                                        window,
                                        cx,
                                    )
                                }),
                        ),
                )
                .child(
                    MetadataList::new("table-page-details")
                        .columns(MetadataColumns::Multi)
                        .orientation(MetadataOrientation::Vertical)
                        .label_position(MetadataLabelPosition::Top)
                        .children(INVOICE_DETAILS.iter().map(|(label, value)| {
                            MetadataListItem::new(*label, Text::new(*value))
                        })),
                );
        let controls = Stack::horizontal()
            .gap(SpacingStep::S3)
            .v_align(StackAlign::Center)
            .h_align(StackAlign::Between)
            .wrap(StackWrap::Wrap)
            .child(
                SegmentedControl::new(
                    "table-page-basis",
                    "Filter by billing basis",
                    self.basis.clone(),
                )
                .on_change({
                    let this = this.clone();
                    move |v, _, cx| {
                        this.update(cx, |s, cx| {
                            s.basis = v;
                            cx.notify();
                        })
                    }
                })
                .item(SegmentedControlItem::new("all", "All lines"))
                .item(SegmentedControlItem::new("hourly", "Hourly")),
            )
            .child(
                Stack::vertical().width(px(300.)).child(
                    TextInput::new("table-page-search", "Search line items", self.query.clone())
                        .label_hidden(true)
                        .placeholder("Search\u{2026}")
                        .start_icon(icon(outline::SEARCH).size(IconSize::Sm))
                        .on_change(move |v, _, cx| {
                            this.update(cx, |s, cx| {
                                s.query = v;
                                cx.notify();
                            })
                        }),
                ),
            );
        // Upstream `useHoverCard` per row, attached to the row.
        let cards = Rc::new(RefCell::new(HashMap::new()));
        for item in sorted.sorted_data.iter() {
            let id = item.id;
            let card = use_hover_card(
                ElementId::Name(format!("table-page-detail-{id}").into()),
                HoverCardOptions {
                    placement: Placement::Below,
                    alignment: LayerAlign::Start,
                    label: Some(format!("{} details", item.description).into()),
                    focus_trigger: FocusTrigger::Always,
                    ..HoverCardOptions::default()
                },
                window,
                cx,
            );
            let focus = window
                .use_keyed_state(
                    ElementId::Name(format!("table-page-row-focus-{id}").into()),
                    cx,
                    |_, cx| cx.focus_handle().tab_stop(true),
                )
                .read(cx)
                .clone();
            let row = item.clone();
            let content: HoverCardContentFn = Rc::new(move |_, _| detail_card(&row));
            let attach = card.attachment(Some(&focus), content, window, cx);
            cards.borrow_mut().insert(id, (focus, attach));
        }
        let lines = if visible.is_empty() {
            EmptyState::new("No matching line items")
                .description("No line on this invoice matches the current filters.")
                .actions(
                    Button::new("table-page-clear", "Clear filters")
                        .variant(ButtonVariant::Secondary)
                        .on_click(clear_everything.clone()),
                )
                .into_any_element()
        } else {
            Stack::vertical()
                .gap(SpacingStep::S4)
                .child(
                    Table::new("table-page-lines")
                        .data(sorted.sorted_data.clone())
                        .columns(columns)
                        .id_key("id")
                        .density(TableDensity::Balanced)
                        .dividers(TableDividers::None)
                        .hover(true)
                        .text_overflow(TableTextOverflow::Truncate)
                        .plugin("sort", sorted.plugin.clone())
                        .plugin("filter", filtering)
                        .plugin("flush", FlushEdges)
                        .plugin("detail", RowDetail { cards }),
                )
                .child(
                    Stack::vertical()
                        .gap(SpacingStep::S3)
                        .child(Divider::new())
                        .child(total_row("Subtotal", format_cents(subtotal), None))
                        .child(total_row("Tax (8.75%)", format_cents(tax), Some(false)))
                        .child(Divider::new())
                        .child(total_row(
                            "Total due",
                            format_cents(subtotal + tax),
                            Some(true),
                        ))
                        .child(Divider::new()),
                )
                .into_any_element()
        };
        Layout::new()
            .height(LayoutHeight::Fill)
            .content_width(px(960.))
            .content(
                // Padding 0 keeps the table on the masthead's content line; the stack pads.
                LayoutContent::new("table-page-content").role(Role::Main).padding(SpacingStep::S0).child(
                    Stack::vertical()
                        .padding(SpacingStep::S4)
                        .gap(SpacingStep::S8)
                        .child(masthead)
                        .child(controls)
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S6)
                                .child(lines)
                                .when(!visible.is_empty() && active_filters > 0, |el| {
                                    el.child(
                                        Banner::new("table-page-partial", BannerStatus::Warning, "Filtered view \u{2014} these totals are partial")
                                            .description(format!(
                                                "Showing {} of {} lines. The subtotal, tax, and total due above cover only the lines currently visible.",
                                                visible.len(),
                                                ROWS.len()
                                            ))
                                            .end_content(
                                                Button::new("table-page-clear-all", "Clear all filters")
                                                    .variant(ButtonVariant::Secondary)
                                                    .on_click(clear_everything),
                                            ),
                                    )
                                }),
                        ),
                ),
            )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-table-page", cx, |_, _| InvoicePage {
            query: SharedString::default(),
            basis: "all".into(),
            search: Rc::new(search_config()),
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream's figures under Node: the subtotal, its tax and the currency text.
    #[test]
    fn invoice_figures_match_upstream() {
        let subtotal: i64 = ROWS.iter().map(|r| r.amount_cents).sum();
        assert_eq!(format_cents(subtotal), "$101,512.00");
        assert_eq!(
            format_cents(js_round(subtotal as f64 * TAX_RATE) as i64),
            "$8,882.30"
        );
        assert_eq!(format_cents(1_800), "$18.00");
    }
}
