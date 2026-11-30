//! The legend's items (upstream `legend.ts`) and `ChartLegend`.

use gpui::prelude::*;
use gpui::{App, Hsla, Role, SharedString, Window, div};
use rustryx_components::text::{Text, TextType};
use rustryx_i18n::LogicalStyled;

use crate::swatch::{ChartSwatch, swatch_variant_for};

use crate::types::{SeriesDef, is_utility_mark_type};

/// One legend entry (upstream `LegendItem`).
#[derive(Clone, Debug, PartialEq)]
pub struct LegendItem {
    /// The series' name.
    pub label: SharedString,
    /// Its swatch color.
    pub color: Hsla,
    /// The mark type, which picks the swatch (a square for bars, a line otherwise).
    pub kind: Option<SharedString>,
}

/// The legend items of the series (upstream `deriveLegendItems`): each primary
/// series, colored by its static color, else the palette color the chart gave it
/// (`palette[i]` for `series[i]`), else `accent`.
pub fn derive_legend_items(
    series: &[SeriesDef],
    palette: &[Option<Hsla>],
    accent: Hsla,
) -> Vec<LegendItem> {
    series
        .iter()
        .enumerate()
        .filter(|(_, s)| !is_utility_mark_type(s.kind()))
        .map(|(i, s)| LegendItem {
            label: s.label().unwrap_or_else(|| s.key()),
            color: s
                .color()
                .or(palette.get(i).copied().flatten())
                .unwrap_or(accent),
            kind: Some(s.kind().into()),
        })
        .collect()
}

/// The legend list's accessible name, in the locale (upstream
/// `t('@astryx.chartLegend.label')`): "Chart legend" in English.
pub(crate) fn legend_label(i18n: &rustryx_i18n::I18n) -> SharedString {
    i18n.t("@astryx.chartLegend.label")
}

/// Where the legend sits (upstream `LegendPosition`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LegendPosition {
    /// Above the plot.
    Top,
    #[default]
    /// Below the plot.
    Bottom,
    /// At the plot's start side.
    Start,
    /// At the plot's end side.
    End,
}

/// How the legend's items align (upstream `LegendAlignment`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LegendAlignment {
    #[default]
    /// At the start.
    Start,
    /// Centered.
    Center,
    /// At the end.
    End,
}

/// A chart's legend (upstream `ChartLegend`), on its own or through `Chart::legend`: a
/// labelled list of swatches and labels, in a wrapping row above or below the plot, or
/// a column beside it.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement, Clone, Debug, Default)]
pub struct ChartLegend {
    pub(crate) items: Option<Vec<LegendItem>>,
    pub(crate) position: Option<LegendPosition>,
    pub(crate) alignment: Option<LegendAlignment>,
}

impl ChartLegend {
    /// A legend with upstream's defaults: below the plot, centered.
    pub fn new() -> Self {
        Self::default()
    }

    /// Upstream `items`.
    pub fn items(mut self, items: impl IntoIterator<Item = LegendItem>) -> Self {
        self.items = Some(items.into_iter().collect());
        self
    }

    /// Upstream `position`.
    pub fn position(mut self, position: LegendPosition) -> Self {
        self.position = Some(position);
        self
    }

    /// Upstream `alignment`.
    pub fn alignment(mut self, alignment: LegendAlignment) -> Self {
        self.alignment = Some(alignment);
        self
    }
}

impl RenderOnce for ChartLegend {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let items = self.items.unwrap_or_default();
        if items.is_empty() {
            return div().into_any_element();
        }
        let theme = rustryx_theme::current(window, cx);
        let t = theme.tokens();
        let i18n = rustryx_i18n::current(cx);
        let position = self.position.unwrap_or_default();
        let alignment = self.alignment.unwrap_or_default();
        let vertical = matches!(position, LegendPosition::Start | LegendPosition::End);
        // Rows run in the reading direction (CSS's flex rows).
        let dir = rustryx_i18n::use_direction(cx);
        // Labels need not be unique, so each row is keyed by its index too.
        let rows = items.into_iter().enumerate().map(|(i, item)| {
            div()
                .id(("chart-legend-item", i))
                .debug_selector(move || format!("chart-legend-item-{i}"))
                .role(Role::ListItem)
                .flex_row_logical(dir)
                .items_center()
                .gap(t.spacing.s2)
                .child(ChartSwatch::new(item.color).variant(swatch_variant_for(item.kind.as_ref())))
                .child(Text::new(item.label).text_type(TextType::Supporting))
        });
        let list = div()
            .id("chart-legend")
            .debug_selector(|| "chart-legend".into())
            .role(Role::List)
            .aria_label(legend_label(&i18n))
            .flex();
        let list = if vertical {
            let list = list.flex_col().gap(t.spacing.s2);
            match alignment {
                LegendAlignment::Start => list.items_start(),
                LegendAlignment::Center => list.items_center(),
                LegendAlignment::End => list.items_end(),
            }
        } else {
            let mut list = list
                .flex_row_logical(dir)
                .flex_wrap()
                .items_center()
                .gap(t.spacing.s4);
            // Start and end along the row, whichever way it runs.
            list.style().justify_content = Some(match alignment {
                LegendAlignment::Start => gpui::JustifyContent::FlexStart,
                LegendAlignment::Center => gpui::JustifyContent::Center,
                LegendAlignment::End => gpui::JustifyContent::FlexEnd,
            });
            list
        };
        list.children(rows).into_any_element()
    }
}
