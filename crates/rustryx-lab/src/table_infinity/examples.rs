//! Table Infinity examples (upstream lab `useTableInfinityVirtualization`'s usage): a
//! billion rows by a million columns in a fixed-pitch, read-only table.

use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, ParentElement, Window};
use rustryx_components::button::Button;
use rustryx_components::layout::{SpacingStep, Stack};
use rustryx_components::table::{Record, Table, TableColumn, TableValue, pixel};
use rustryx_components::text::Text;

use super::{TableInfinityOptions, use_table_infinity_virtualization};

/// The archive: row `R1` to `R1000000000`, column `C1` to `C1000000`.
fn archive(window: &mut Window, cx: &mut App) -> AnyElement {
    let infinity = use_table_infinity_virtualization(
        "table-infinity-archive",
        TableInfinityOptions {
            row_count: 1_000_000_000,
            column_count: 1_000_000,
            row_height: 32,
            column_width: 112,
            viewport_width: 448,
            viewport_height: 320,
            header_height: 36,
            direction: None,
            viewport_label: "Table viewport".into(),
            row_scrollbar_label: "Scroll rows".into(),
            column_scrollbar_label: "Scroll columns".into(),
            get_row: Rc::new(|index| Record::new().with("id", index)),
            get_column: Rc::new(|index| {
                TableColumn::new(index.to_string())
                    .width(pixel(112.))
                    .header(format!("Column {}", index + 1))
                    .render_cell(move |row: &Record, _, _| {
                        let id = match row.get("id") {
                            Some(TableValue::Number(id)) => *id as u64,
                            _ => 0,
                        };
                        format!("R{} C{}", id + 1, index + 1).into_any_element()
                    })
            }),
        },
        window,
        cx,
    );
    let infinity = match infinity {
        Ok(infinity) => infinity,
        Err(error) => return Text::new(error.to_string()).into_any_element(),
    };
    let jump = infinity.clone();
    Stack::vertical()
        .gap(SpacingStep::S3)
        .child(Stack::horizontal().child(
            Button::new("table-infinity-middle", "Middle").on_click(move |_, window, cx| {
                jump.scroll_to_cell(500_000_000, 500_000, window, cx)
            }),
        ))
        .child(infinity.table_props(Table::new("table-infinity").id_key("id").label("Archive")))
        .into_any_element()
}

/// Every Table Infinity example.
#[must_use]
pub fn examples(window: &mut Window, cx: &mut App) -> AnyElement {
    Stack::vertical()
        .gap(SpacingStep::S4)
        .child(Text::new(
            "Wheel, trackpad and the two scrollbars reach every cell; only the cells near \
             the viewport mount.",
        ))
        .child(archive(window, cx))
        .into_any_element()
}
