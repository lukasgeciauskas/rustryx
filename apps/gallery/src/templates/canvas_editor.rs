//! Upstream template `canvas-editor` ("Canvas Editor"): a poster editor in the neutral
//! theme: a menu bar with nested File, Edit, View, Object and Help menus (panel toggles,
//! zoom and appearance), document tabs that close and add, a resizable layers and library
//! rail, the artboard at a zoom that fits on first show, a floating canvas toolbar, and a
//! resizable inspector for the selected layer (layout, position, styles with colour
//! pickers, transforms, then text type controls or image fit and filters). The rail folds
//! away below 840 px and the inspector below 1100 px.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, ElementId, Entity, Hsla, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, PathPromptOptions,
    Pixels, Render, Role, SharedString, Styled, Window, canvas, div, hsla, linear_color_stop,
    linear_gradient, prelude::*, px, relative, rgb,
};
use rustryx::components::button::{ButtonVariant, IconButton};
use rustryx::components::container_reveal::{
    ContainerRevealOptions, ContentRevealOptions, RevealVisibility, UseContainerRevealOptions,
    use_container_reveal,
};
use rustryx::components::containers::{Card, Elevation, Section, SectionSide, SectionVariant};
use rustryx::components::icon::{IconColor, IconSize};
use rustryx::components::input::{NumberInput, TextArea, TextInput};
use rustryx::components::item::{Item, ItemDensity};
use rustryx::components::layout::{
    Center, Divider, Layout, LayoutContent, LayoutFooter, LayoutHeader, LayoutHeight, LayoutPanel,
    Orientation, SpacingStep, Stack, StackAlign, StackItem, StackItemSize, VisuallyHidden,
};
use rustryx::components::list::{List, ListItem};
use rustryx::components::media::Thumbnail;
use rustryx::components::overlay::{
    DropdownMenu, MenuCheckboxItem, MenuEntry, MenuItem, MenuRadioGroup, MenuRadioItem, Popover,
};
use rustryx::components::resizable::{
    PillPlacement, ResizeDirection, ResizeHandle, UseResizable, use_resizable,
};
use rustryx::components::segmented::{SegmentLayout, SegmentedControl, SegmentedControlItem};
use rustryx::components::selector::{Selector, SelectorOptionData, SelectorVariant};
use rustryx::components::slider::{Slider, ValueDisplay};
use rustryx::components::text::{Text, TextColor, TextType, TextWeight};
use rustryx::components::toolbar::Toolbar;
use rustryx::components::tree_list::{TreeList, TreeListDensity, TreeListItemData};
use rustryx::i18n::Direction;
use rustryx::prelude::{ElementSize, LogicalStyled, ThemeStyled};
use rustryx::primitives::{LayerAlign, Placement};
use rustryx::theme::authoring::js::js_round;
use rustryx::theme::{Appearance, FontStack, Pointer, ResolvedTheme, Theme};

use super::icons::{icon, lucide};
use super::kit::toast;
use super::{TemplateImage, container_width, max_width, viewport_width};

/// Upstream `FRAME`: the poster's size.
const FRAME: (f32, f32) = (1080., 1920.);
/// Upstream `LABEL_COLUMN`: the inspector's label column.
const LABEL_COLUMN: f32 = 80.;
/// Upstream `TAB_MAX_WIDTH`, `TAB_MIN_WIDTH`, `TAB_STRIP_PADDING` and `TAB_STRIP_RESERVE`.
const TAB_MAX_WIDTH: f32 = 164.;
const TAB_MIN_WIDTH: f32 = 96.;
const TAB_STRIP_PADDING: f32 = 16.;
const TAB_STRIP_RESERVE: f32 = 320.;
/// Upstream `HIDE_INSPECTOR` and `HIDE_RAIL`: the viewport widths the panels fold at.
const HIDE_INSPECTOR: f32 = 1099.98;
const HIDE_RAIL: f32 = 839.98;
/// Upstream `FOLD_SAVE_NOTE`: the header width the save note hides at.
const FOLD_SAVE_NOTE: f32 = TAB_MIN_WIDTH + TAB_STRIP_PADDING + TAB_STRIP_RESERVE - 0.02;
/// Upstream `PHOTO_LAYER_SRC` (under `/template-assets/`).
const PHOTO_LAYER_SRC: &str = "moody-scene-vertical-1.png";

/// Upstream `canvasEditorTheme`'s heading family: Anton, then upstream's fallbacks.
const DISPLAY_FAMILY: &[std::borrow::Cow<'static, str>] = &[
    std::borrow::Cow::Borrowed("Anton"),
    std::borrow::Cow::Borrowed("Haettenschweiler"),
    std::borrow::Cow::Borrowed("Impact"),
    std::borrow::Cow::Borrowed("Arial Narrow"),
    std::borrow::Cow::Borrowed("sans-serif"),
];

/// Upstream `LayerKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LayerKind {
    Text,
    Image,
}

/// Upstream `AlignX`, `AlignY`, `Decoration` and `Transform`, by their values.
type Choice = (&'static str, &'static str, &'static str);

/// Upstream `ALIGN_X`: value, label, icon.
const ALIGN_X: [Choice; 4] = [
    ("start", "Align left", lucide::ALIGN_START),
    ("center", "Align centre", lucide::ALIGN_CENTER),
    ("end", "Align right", lucide::ALIGN_END),
    ("justify", "Justify", lucide::ALIGN_JUSTIFY),
];
/// Upstream `ALIGN_Y`.
const ALIGN_Y: [Choice; 3] = [
    ("start", "Align top", lucide::ALIGN_TOP),
    ("center", "Align middle", lucide::ALIGN_MIDDLE),
    ("end", "Align bottom", lucide::ALIGN_BOTTOM),
];
/// Upstream `DECORATIONS`.
const DECORATIONS: [Choice; 3] = [
    ("none", "No decoration", lucide::TEXT_CASE),
    ("underline", "Underline", lucide::UNDERLINE),
    ("line-through", "Strikethrough", lucide::STRIKETHROUGH),
];
/// Upstream `TRANSFORMS`.
const TRANSFORMS: [Choice; 4] = [
    ("none", "As typed", lucide::REMOVE),
    ("capitalize", "Capitalise", lucide::TEXT_CASE),
    ("uppercase", "Uppercase", lucide::UPPERCASE),
    ("lowercase", "Lowercase", lucide::LOWERCASE),
];

/// Upstream `Filters`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Filters {
    blur: f64,
    brightness: f64,
    contrast: f64,
    grayscale: f64,
    hue: f64,
    invert: f64,
    opacity: f64,
    saturate: f64,
    sepia: f64,
}

/// Upstream `NO_FILTERS`.
const NO_FILTERS: Filters = Filters {
    blur: 0.,
    brightness: 100.,
    contrast: 100.,
    grayscale: 0.,
    hue: 0.,
    invert: 0.,
    opacity: 100.,
    saturate: 100.,
    sepia: 0.,
};

impl Filters {
    fn get(&self, key: &str) -> f64 {
        match key {
            "blur" => self.blur,
            "brightness" => self.brightness,
            "contrast" => self.contrast,
            "grayscale" => self.grayscale,
            "hue" => self.hue,
            "invert" => self.invert,
            "opacity" => self.opacity,
            "saturate" => self.saturate,
            _ => self.sepia,
        }
    }

    fn set(mut self, key: &str, value: f64) -> Self {
        match key {
            "blur" => self.blur = value,
            "brightness" => self.brightness = value,
            "contrast" => self.contrast = value,
            "grayscale" => self.grayscale = value,
            "hue" => self.hue = value,
            "invert" => self.invert = value,
            "opacity" => self.opacity = value,
            "saturate" => self.saturate = value,
            _ => self.sepia = value,
        }
        self
    }
}

/// Upstream `FILTERS`: key, label, max, unit.
const FILTERS: [(&str, &str, f64, &str); 9] = [
    ("blur", "Blur", 20., "px"),
    ("brightness", "Brightness", 200., "%"),
    ("contrast", "Contrast", 200., "%"),
    ("grayscale", "Grayscale", 100., "%"),
    ("hue", "Hue", 360., "deg"),
    ("invert", "Invert", 100., "%"),
    ("opacity", "Opacity", 100., "%"),
    ("saturate", "Saturate", 200., "%"),
    ("sepia", "Sepia", 100., "%"),
];

/// Upstream `filterCss`: the CSS `filter` for the photo, its non-neutral parts in order.
/// GPUI draws no CSS filters, so the photo takes only the opacity; the string is kept
/// for the comparison with upstream.
#[cfg_attr(not(test), allow(dead_code))]
fn filter_css(filters: &Filters) -> String {
    let parts = [
        ("blur", filters.blur, 0., "px"),
        ("brightness", filters.brightness, 100., "%"),
        ("contrast", filters.contrast, 100., "%"),
        ("grayscale", filters.grayscale, 0., "%"),
        ("hue-rotate", filters.hue, 0., "deg"),
        ("invert", filters.invert, 0., "%"),
        ("opacity", filters.opacity, 100., "%"),
        ("saturate", filters.saturate, 100., "%"),
        ("sepia", filters.sepia, 0., "%"),
    ];
    let active: Vec<String> = parts
        .iter()
        .filter(|(_, value, neutral, _)| value != neutral)
        .map(|(name, value, _, unit)| format!("{name}({}{unit})", js_number(*value)))
        .collect();
    if active.is_empty() {
        "none".into()
    } else {
        active.join(" ")
    }
}

/// Upstream `Shadow`.
#[derive(Clone, Debug, PartialEq)]
struct Shadow {
    x: f64,
    y: f64,
    blur: f64,
    spread: f64,
    color: SharedString,
}

/// Upstream `NO_SHADOW`.
fn no_shadow() -> Shadow {
    Shadow {
        x: 0.,
        y: 0.,
        blur: 0.,
        spread: 0.,
        color: "#000000".into(),
    }
}

/// Upstream `Layer`: the optional fields stay optional, as upstream's `??` defaults read them.
#[derive(Clone, Debug)]
struct Layer {
    id: &'static str,
    name: &'static str,
    kind: LayerKind,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation: f64,
    padding_inline: f64,
    padding_block: f64,
    radius: f64,
    locked: bool,
    content: SharedString,
    border: Option<SharedString>,
    fill: Option<SharedString>,
    shadow: Option<Shadow>,
    family: Option<SharedString>,
    weight: Option<SharedString>,
    color: Option<SharedString>,
    size: Option<f64>,
    line: Option<f64>,
    tracking: Option<f64>,
    align_x: Option<&'static str>,
    align_y: Option<&'static str>,
    italic: Option<bool>,
    decoration: Option<&'static str>,
    transform: Option<&'static str>,
    text_shadow: Option<Shadow>,
    stroke: Option<f64>,
    fit: Option<SharedString>,
    filters: Option<Filters>,
}

impl Layer {
    fn base(id: &'static str, name: &'static str, kind: LayerKind) -> Self {
        Layer {
            id,
            name,
            kind,
            x: 0.,
            y: 0.,
            width: 0.,
            height: 0.,
            rotation: 0.,
            padding_inline: 0.,
            padding_block: 0.,
            radius: 0.,
            locked: false,
            content: SharedString::default(),
            border: None,
            fill: None,
            shadow: None,
            family: None,
            weight: None,
            color: None,
            size: None,
            line: None,
            tracking: None,
            align_x: None,
            align_y: None,
            italic: None,
            decoration: None,
            transform: None,
            text_shadow: None,
            stroke: None,
            fit: None,
            filters: None,
        }
    }
}

/// Upstream `INITIAL_LAYERS`: the headline, the dateline and the photo under them.
fn initial_layers() -> Vec<Layer> {
    vec![
        Layer {
            x: 56.,
            y: 136.,
            width: 968.,
            height: 300.,
            content: "A weekend in Salzburg".into(),
            fill: Some("#111111".into()),
            family: Some("Anton".into()),
            weight: Some("Regular".into()),
            color: Some("#111111".into()),
            size: Some(112.),
            line: Some(100.),
            tracking: Some(-2.),
            align_x: Some("start"),
            align_y: Some("start"),
            italic: Some(false),
            decoration: Some("none"),
            transform: Some("uppercase"),
            stroke: Some(0.),
            ..Layer::base("headline", "Headline", LayerKind::Text)
        },
        Layer {
            x: 56.,
            y: 56.,
            width: 968.,
            height: 56.,
            content: "March 14\u{2013}16 \u{b7} Austria".into(),
            family: Some("Inter Tight".into()),
            weight: Some("Medium".into()),
            color: Some("#111111".into()),
            size: Some(26.),
            line: Some(120.),
            tracking: Some(32.),
            align_x: Some("center"),
            align_y: Some("start"),
            italic: Some(false),
            decoration: Some("none"),
            transform: Some("uppercase"),
            stroke: Some(0.),
            ..Layer::base("dateline", "Dateline", LayerKind::Text)
        },
        Layer {
            width: 1080.,
            height: 1920.,
            locked: true,
            content: "The Salzach river and old town rooftops at dusk".into(),
            fit: Some("Cover".into()),
            filters: Some(NO_FILTERS),
            ..Layer::base("photo", "Photo", LayerKind::Image)
        },
    ]
}

/// Upstream `DocumentTabData` (every tab's icon is the file).
#[derive(Clone, Debug, PartialEq)]
struct DocumentTab {
    id: SharedString,
    name: SharedString,
}

/// Upstream `INITIAL_TABS`.
fn initial_tabs() -> Vec<DocumentTab> {
    [
        ("poster", "Salzburg poster"),
        ("brand", "Brand sheet"),
        ("draft", "Untitled draft"),
    ]
    .map(|(id, name)| DocumentTab {
        id: id.into(),
        name: name.into(),
    })
    .to_vec()
}

/// Upstream `closeTab`: the strip without the tab, and the active tab after it (the
/// closed tab's right neighbour, else its left, else none).
fn close_tab(
    tabs: &[DocumentTab],
    active: &SharedString,
    id: &str,
) -> (Vec<DocumentTab>, SharedString) {
    let index = tabs.iter().position(|t| t.id.as_ref() == id);
    let next: Vec<DocumentTab> = tabs
        .iter()
        .filter(|t| t.id.as_ref() != id)
        .cloned()
        .collect();
    let active = if active.as_ref() == id {
        index
            .and_then(|i| {
                next.get(i)
                    .or_else(|| i.checked_sub(1).and_then(|j| next.get(j)))
            })
            .map_or_else(SharedString::default, |t| t.id.clone())
    } else {
        active.clone()
    };
    (next, active)
}

/// Upstream `ZOOM_OPTIONS`.
const ZOOM_OPTIONS: [(&str, &str); 4] = [
    ("0.25", "25%"),
    ("0.4", "40%"),
    ("0.6", "60%"),
    ("1", "100%"),
];

/// Upstream `attachCanvas`: the zoom kept if the poster fits the room, else the largest
/// that does (the smallest when none does).
fn fit_zoom(room: f32, current: &str) -> &'static str {
    let fits = |zoom: &str| FRAME.0 * zoom.parse::<f32>().unwrap_or(1.) <= room;
    if let Some((value, _)) = ZOOM_OPTIONS.iter().find(|(v, _)| *v == current)
        && fits(value)
    {
        return value;
    }
    ZOOM_OPTIONS
        .iter()
        .rev()
        .find(|(v, _)| fits(v))
        .map_or(ZOOM_OPTIONS[0].0, |(v, _)| v)
}

/// Upstream `FONT_OPTIONS` and `WEIGHT_OPTIONS`.
const FONT_OPTIONS: [&str; 4] = ["Anton", "Archivo Black", "Bebas Neue", "Inter Tight"];
const WEIGHT_OPTIONS: [&str; 4] = ["Regular", "Medium", "Semibold", "Bold"];
/// Upstream `INSERT_ITEMS`.
const INSERT_ITEMS: [(&str, &str); 4] = [
    ("Frame", lucide::FRAME),
    ("Group", lucide::GROUP),
    ("Text", lucide::TEXT),
    ("Image", lucide::IMAGE),
];
/// Upstream `EFFECT_PRESETS`.
const EFFECT_PRESETS: [(&str, &str); 3] = [
    ("Grain overlay", lucide::PHOTO_EFFECT),
    ("Halftone", lucide::HALFTONE),
    ("Duotone teal", lucide::CONTRAST),
];
/// Upstream `EXPORT_FORMATS`.
const EXPORT_FORMATS: [&str; 3] = [
    "PNG \u{b7} 1080 \u{d7} 1920",
    "JPG \u{b7} 1080 \u{d7} 1920",
    "PDF \u{b7} print ready",
];

/// Upstream `Hsv`: hue in degrees, saturation and value in percent.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hsv {
    h: f64,
    s: f64,
    v: f64,
}

/// Upstream `hsvToHex`.
fn hsv_to_hex(Hsv { h, s, v }: Hsv) -> String {
    let channel = |n: f64| {
        let k = (n + h / 60.) % 6.;
        let value = (v / 100.) * (1. - (s / 100.) * 0f64.max(k.min(4. - k).min(1.)));
        format!("{:02x}", js_round(value * 255.) as i64)
    };
    format!("#{}{}{}", channel(5.), channel(3.), channel(1.))
}

/// Upstream `hexToHsv`: black for anything but six hex digits (an optional `#`, spaces
/// trimmed).
fn hex_to_hsv(hex: &str) -> Hsv {
    let black = Hsv {
        h: 0.,
        s: 0.,
        v: 0.,
    };
    let Some(digits) = parse_hex(hex) else {
        return black;
    };
    let Ok(int) = u32::from_str_radix(digits, 16) else {
        return black;
    };
    let r = ((int >> 16) & 255) as f64 / 255.;
    let g = ((int >> 8) & 255) as f64 / 255.;
    let b = (int & 255) as f64 / 255.;
    let max = r.max(g).max(b);
    let span = max - r.min(g).min(b);
    let mut h = 0.;
    if span != 0. {
        h = if max == r {
            ((g - b) / span) % 6.
        } else if max == g {
            (b - r) / span + 2.
        } else {
            (r - g) / span + 4.
        };
    }
    Hsv {
        h: (js_round(h * 60.) + 360.) % 360.,
        s: if max == 0. {
            0.
        } else {
            js_round(span / max * 100.)
        },
        v: js_round(max * 100.),
    }
}

/// Upstream's `/^#?([\da-f]{6})$/i` on the trimmed text: the six digits.
fn parse_hex(hex: &str) -> Option<&str> {
    let hex = hex.trim();
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    (digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit())).then_some(digits)
}

/// A colour string upstream paints with (`#rrggbb`), when it is one.
fn paint_color(value: &str) -> Option<Hsla> {
    let digits = parse_hex(value)?;
    u32::from_str_radix(digits, 16).ok().map(|n| rgb(n).into())
}

/// Upstream's CSS `text-transform` on the layer's text.
fn transformed(content: &str, transform: &str) -> String {
    match transform {
        "uppercase" => content.to_uppercase(),
        "lowercase" => content.to_lowercase(),
        "capitalize" => {
            let mut start = true;
            content
                .chars()
                .map(|c| {
                    let out = if start {
                        c.to_uppercase().collect()
                    } else {
                        c.to_string()
                    };
                    start = c.is_whitespace();
                    out
                })
                .collect()
        }
        _ => content.to_string(),
    }
}

/// JavaScript's `String(number)` for the values the inspector holds.
fn js_number(n: f64) -> String {
    if n.fract() == 0. && n.abs() < 1e21 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn cid(parts: &[&str]) -> ElementId {
    ElementId::Name(format!("canvas-editor-{}", parts.join("-")).into())
}

/// Upstream `Shortcut`: a menu row's key hint.
fn shortcut(keys: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |_, _| {
        Text::new(keys)
            .text_type(TextType::Supporting)
            .color(TextColor::Secondary)
            .into_any_element()
    }
}

fn menu_item(label: &'static str, keys: &'static str) -> MenuEntry {
    MenuItem::new(label, label)
        .end_content(shortcut(keys))
        .into()
}

/// Upstream `glyph(char)`: a letter drawn as an icon (the position and size fields).
fn glyph(letter: &'static str) -> AnyElement {
    // Upstream's 17-unit letter in a 24-unit box, at the small icon's 16 px.
    let size = if letter.len() > 1 { 13. } else { 17. } * 16. / 24.;
    div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(size))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(letter)
        .into_any_element()
}

/// Upstream `InspectorRow`: a label column and the row's controls.
fn inspector_row(
    label: impl Into<SharedString>,
    label_width: f32,
    end: bool,
    children: Vec<AnyElement>,
) -> AnyElement {
    let mut controls = Stack::horizontal()
        .gap(SpacingStep::S1)
        .v_align(StackAlign::Center);
    if end {
        controls = controls.h_align(StackAlign::End);
    }
    Stack::horizontal()
        .gap(SpacingStep::S2)
        .v_align(StackAlign::Center)
        .child(
            div().w(px(label_width)).flex_shrink_0().flex().child(
                Text::new(label.into())
                    .text_type(TextType::Label)
                    .color(TextColor::Secondary)
                    .max_lines(1),
            ),
        )
        .child(
            StackItem::new()
                .size(StackItemSize::Fill)
                .child(controls.children(children)),
        )
        .into_any_element()
}

fn row(label: &'static str, children: Vec<AnyElement>) -> AnyElement {
    inspector_row(label, LABEL_COLUMN, false, children)
}

fn fill(child: impl IntoElement) -> AnyElement {
    StackItem::new()
        .size(StackItemSize::Fill)
        .child(child)
        .into_any_element()
}

/// Upstream `InspectorSection`.
fn inspector_section(title: &'static str, children: Vec<AnyElement>) -> AnyElement {
    Section::new()
        .padding(SpacingStep::S3)
        .dividers([SectionSide::Bottom])
        .child(
            Stack::vertical()
                .gap(SpacingStep::S3)
                .child(
                    Text::new(title)
                        .text_type(TextType::Label)
                        .weight(TextWeight::Semibold),
                )
                .children(children),
        )
        .into_any_element()
}

/// A small ghost icon button with a tooltip.
fn tool(id: &str, label: &'static str, tooltip: &'static str, glyph: &'static str) -> IconButton {
    IconButton::new(cid(&["tool", id]), label, icon(glyph).size(IconSize::Sm))
        .variant(ButtonVariant::Ghost)
        .size(ElementSize::Sm)
        .tooltip(tooltip)
}

/// Upstream `ItemAction`: a quiet icon button at a row's end, pulled into its padding.
fn item_action(id: ElementId, label: impl Into<SharedString>, glyph: &'static str) -> IconButton {
    IconButton::new(
        id,
        label,
        icon(glyph).size(IconSize::Sm).color(IconColor::Secondary),
    )
    .variant(ButtonVariant::Ghost)
    .size(ElementSize::Sm)
    .m(px(-4.))
}

/// A change to the page's state.
type Apply = Rc<dyn Fn(Box<dyn FnOnce(&mut CanvasEditor)>, &mut App)>;
/// A shadow's change.
type ShadowFn = Rc<dyn Fn(Shadow, &mut App)>;
/// A colour picker's commit.
type HsvFn = Rc<dyn Fn(Hsv, &mut Window, &mut App)>;
/// A press or drag on the colour plane, as fractions of its width and height.
type TrackFn = Rc<dyn Fn((f32, f32), &mut Window, &mut App)>;
type Commit = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
type Edit = Rc<dyn Fn(Box<dyn FnOnce(&mut Layer)>, &mut App)>;

/// The page's state.
struct CanvasEditor {
    layers: Vec<Layer>,
    selected_id: &'static str,
    panel: SharedString,
    zoom: SharedString,
    /// Upstream `attachCanvas` runs once, when the canvas first has a width.
    zoom_fitted: bool,
    image_name: SharedString,
    left: bool,
    right: bool,
    toolbar: bool,
    appearance: SharedString,
    tabs: Vec<DocumentTab>,
    active_tab: SharedString,
    untitled: usize,
    /// Each colour picker's HSV and hex draft, from its swatch's value when it opened.
    pickers: HashMap<&'static str, (Hsv, SharedString)>,
    neutral: Arc<Theme>,
    /// The poster's theme (upstream `canvasEditorTheme` over the defaults).
    poster: Arc<Theme>,
}

impl CanvasEditor {
    fn selected(&self) -> &Layer {
        self.layers
            .iter()
            .find(|l| l.id == self.selected_id)
            .unwrap_or(&self.layers[0])
    }

    /// Upstream `addTab`.
    fn add_tab(&mut self) {
        self.untitled += 1;
        let tab = DocumentTab {
            id: format!("untitled-{}", self.untitled).into(),
            name: format!("Untitled {}", self.untitled).into(),
        };
        self.active_tab = tab.id.clone();
        self.tabs.push(tab);
    }
}

fn update(this: &Entity<CanvasEditor>) -> Apply {
    let this = this.clone();
    Rc::new(move |f, cx| {
        this.update(cx, |s, cx| {
            f(s);
            cx.notify();
        })
    })
}

/// Upstream `updateSelected`: a patch to the selected layer.
fn editor(this: &Entity<CanvasEditor>) -> Edit {
    let this = this.clone();
    Rc::new(move |f, cx| {
        this.update(cx, |s, cx| {
            let id = s.selected_id;
            if let Some(layer) = s.layers.iter_mut().find(|l| l.id == id) {
                f(layer);
            }
            cx.notify();
        })
    })
}

/// A number field's change into a layer field (a cleared field changes nothing).
fn num(
    edit: &Edit,
    f: fn(&mut Layer, f64),
) -> impl Fn(Option<f64>, &mut Window, &mut App) + 'static {
    let edit = edit.clone();
    move |value, _, cx| {
        if let Some(value) = value {
            edit(Box::new(move |l| f(l, value)), cx)
        }
    }
}

/// A text change into a layer field.
fn text(edit: &Edit, f: fn(&mut Layer, SharedString)) -> Commit {
    let edit = edit.clone();
    Rc::new(move |value, _, cx| edit(Box::new(move |l| f(l, value)), cx))
}

/// Upstream `AxisInput`.
fn axis_input(
    id: &str,
    start: AnyElement,
    label: &'static str,
    value: f64,
    on_change: impl Fn(Option<f64>, &mut Window, &mut App) + 'static,
) -> AnyElement {
    fill(
        NumberInput::new(cid(&["axis", id]), label, value)
            .label_hidden(true)
            .start_icon(start)
            .size(ElementSize::Sm)
            .wheel_enabled(false)
            .on_change(on_change),
    )
}

/// Upstream `StepperRow`.
fn stepper_row(
    label: &'static str,
    value: f64,
    on_change: impl Fn(Option<f64>, &mut Window, &mut App) + 'static,
) -> AnyElement {
    row(
        label,
        vec![fill(
            NumberInput::new(cid(&["stepper", label]), label, value)
                .label_hidden(true)
                .size(ElementSize::Sm)
                .number_steppers(true)
                .wheel_enabled(false)
                .on_change(on_change),
        )],
    )
}

/// Upstream `ShadowFields`: offset, blur and spread for a shadow.
fn shadow_fields(name: &'static str, shadow: &Shadow, on_change: ShadowFn) -> AnyElement {
    let field = |key: &'static str, label: &'static str, value: f64, set: fn(&mut Shadow, f64)| {
        let (shadow, on_change) = (shadow.clone(), on_change.clone());
        inspector_row(
            label,
            56.,
            false,
            vec![fill(
                NumberInput::new(
                    cid(&["shadow", name, key]),
                    format!("{name} {}", label.to_lowercase()),
                    value,
                )
                .label_hidden(true)
                .size(ElementSize::Sm)
                .number_steppers(true)
                .wheel_enabled(false)
                .on_change(move |v, _, cx| {
                    if let Some(v) = v {
                        let mut next = shadow.clone();
                        set(&mut next, v);
                        on_change(next, cx)
                    }
                }),
            )],
        )
    };
    Stack::vertical()
        .gap(SpacingStep::S2)
        .child(field("x", "X", shadow.x, |s, v| s.x = v))
        .child(field("y", "Y", shadow.y, |s, v| s.y = v))
        .child(field("blur", "Blur", shadow.blur, |s, v| s.blur = v))
        .child(field("spread", "Spread", shadow.spread, |s, v| {
            s.spread = v
        }))
        .into_any_element()
}

/// A segmented control of icon-only choices filling its row.
fn choices(
    id: &str,
    label: &'static str,
    value: &'static str,
    options: &'static [Choice],
    on_change: impl Fn(&'static str, &mut Window, &mut App) + 'static,
) -> AnyElement {
    fill(
        options.iter().fold(
            SegmentedControl::new(cid(&["segmented", id]), label, value)
                .size(ElementSize::Sm)
                .layout(SegmentLayout::Fill)
                .on_change(move |v, window, cx| {
                    if let Some((value, _, _)) = options.iter().find(|o| o.0 == v.as_ref()) {
                        on_change(value, window, cx)
                    }
                }),
            |control, (value, label, glyph)| {
                control.item(
                    SegmentedControlItem::new(*value, *label)
                        .label_hidden(true)
                        .icon(icon(glyph).size(IconSize::Sm)),
                )
            },
        ),
    )
}

fn options(values: &[&'static str]) -> Vec<SelectorOptionData> {
    values.iter().map(|v| SelectorOptionData::new(*v)).collect()
}

/// Upstream `swatch`'s empty look: a diagonal stroke across the square, `side` wide (the
/// swatch inside its border).
fn slash(color: Hsla, side: Pixels) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let side = bounds.size.width.min(bounds.size.height);
            let mut path = gpui::PathBuilder::stroke(side * 0.1 * std::f32::consts::SQRT_2);
            path.move_to(bounds.bottom_left());
            path.line_to(bounds.top_right());
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .size(side)
    .flex_none()
    .into_any_element()
}

fn plane_point(bounds: Bounds<Pixels>, p: gpui::Point<Pixels>) -> (f32, f32) {
    (
        ((p.x - bounds.left()) / bounds.size.width).clamp(0., 1.),
        ((p.y - bounds.top()) / bounds.size.height).clamp(0., 1.),
    )
}

impl CanvasEditor {
    /// Upstream `ColorPicker`: a saturation and brightness plane (drag, or the arrow keys
    /// by 2), a hue slider and a hex field that commits once it holds six digits.
    #[allow(clippy::too_many_arguments)]
    fn color_picker(
        this: &Entity<Self>,
        key: &'static str,
        hsv: Hsv,
        draft: SharedString,
        on_change: Commit,
        t: &rustryx::theme::Tokens,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let commit: HsvFn = {
            let (this, on_change) = (this.clone(), on_change.clone());
            Rc::new(move |next, window, cx| {
                let hex: SharedString = hsv_to_hex(next).into();
                let draft = hex.clone();
                this.update(cx, |s, cx| {
                    s.pickers.insert(key, (next, draft));
                    cx.notify();
                });
                on_change(hex, window, cx);
            })
        };
        let focus = window
            .use_keyed_state(cid(&["plane-focus", key]), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let dragging = window.use_keyed_state(cid(&["plane-drag", key]), cx, |_, _| false);
        let track: TrackFn = {
            let commit = commit.clone();
            Rc::new(move |(x, y), window, cx| {
                commit(
                    Hsv {
                        h: hsv.h,
                        s: js_round(x as f64 * 100.),
                        v: js_round(100. - y as f64 * 100.),
                    },
                    window,
                    cx,
                )
            })
        };
        // Upstream `usePointerTrack`: a press on the plane captures the pointer until release.
        let tracker = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let (down_drag, down_track) = (dragging.clone(), track.clone());
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Bubble
                        && e.button == MouseButton::Left
                        && bounds.contains(&e.position)
                    {
                        down_drag.update(cx, |d, _| *d = true);
                        down_track(plane_point(bounds, e.position), window, cx);
                    }
                });
                let (move_drag, move_track) = (dragging.clone(), track.clone());
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Bubble
                        && *move_drag.read(cx)
                        && e.pressed_button == Some(MouseButton::Left)
                    {
                        move_track(plane_point(bounds, e.position), window, cx);
                    }
                });
                let up_drag = dragging.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Bubble && *up_drag.read(cx) {
                        up_drag.update(cx, |d, _| *d = false);
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let rem = window.rem_size();
        let half = t.spacing.s3.to_pixels(rem) / 2.;
        let (s, v) = ((hsv.s / 100.) as f32, (hsv.v / 100.) as f32);
        let thumb = div()
            .absolute()
            .size(t.spacing.s3)
            .border_2()
            .border_color(gpui::white())
            .rounded_full()
            .shadow(vec![gpui::BoxShadow {
                color: hsla(0., 0., 0., 0.35),
                inset: false,
                offset: gpui::point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
            }])
            .when_some(paint_color(&hsv_to_hex(hsv)), |el, c| el.bg(c))
            .top(relative(1. - v))
            .mt(-half);
        // Upstream `insetInlineStart`: the saturation runs from the inline start.
        let thumb = if dir.is_rtl() {
            thumb.right(relative(s)).mr(-half)
        } else {
            thumb.left(relative(s)).ml(-half)
        };
        let ring = rustryx::primitives::is_focus_visible(&focus, window)
            .then(|| rustryx::components::focus::focus_ring(t, px(8.), rem));
        let nudge = commit.clone();
        let plane = div()
            .id(cid(&["plane", key]))
            .track_focus(&focus)
            .role(Role::Slider)
            .aria_label("Saturation and brightness")
            .aria_value(format!(
                "{}% saturation, {}% brightness",
                js_number(hsv.s),
                js_number(hsv.v)
            ))
            .aria_numeric_value(hsv.s)
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .relative()
            .h(px(160.))
            .rounded(t.radius.inner)
            .bg(hsla(((hsv.h / 360.).rem_euclid(1.)) as f32, 1., 0.5, 1.))
            .cursor_crosshair()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(t.radius.inner)
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(gpui::white(), 0.),
                        linear_color_stop(gpui::white().opacity(0.), 1.),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(t.radius.inner)
                    .bg(linear_gradient(
                        0.,
                        linear_color_stop(gpui::black(), 0.),
                        linear_color_stop(gpui::black().opacity(0.), 1.),
                    )),
            )
            .child(thumb)
            .child(tracker)
            .children(ring)
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                let key = e.keystroke.key.as_str();
                let sign = match key {
                    "right" | "up" => 1.,
                    "left" | "down" => -1.,
                    _ => return,
                };
                window.prevent_default();
                let horizontal = key == "right" || key == "left";
                let clamp = |n: f64| n.clamp(0., 100.);
                nudge(
                    Hsv {
                        h: hsv.h,
                        s: clamp(hsv.s + if horizontal { sign * 2. } else { 0. }),
                        v: clamp(hsv.v + if horizontal { 0. } else { sign * 2. }),
                    },
                    window,
                    cx,
                )
            });
        let hue = {
            let commit = commit.clone();
            Slider::new(cid(&["hue", key]), "Hue", hsv.h)
                .label_hidden(true)
                .min(0.)
                .max(360.)
                .value_display(ValueDisplay::None)
                .on_change(move |h, window, cx| {
                    if let rustryx::components::slider::SliderValue::Single(h) = h {
                        commit(Hsv { h, ..hsv }, window, cx)
                    }
                })
        };
        let hex = {
            let this = this.clone();
            TextInput::new(cid(&["hex", key]), "Hex", draft)
                .label_hidden(true)
                .size(ElementSize::Sm)
                .on_change(move |next: SharedString, window, cx| {
                    let valid = parse_hex(&next).is_some();
                    let typed = next.clone();
                    this.update(cx, |s, cx| {
                        let entry = s
                            .pickers
                            .entry(key)
                            .or_insert((hsv, SharedString::default()));
                        entry.1 = typed.clone();
                        if valid {
                            entry.0 = hex_to_hsv(&typed);
                        }
                        cx.notify();
                    });
                    if valid {
                        let value = if next.starts_with('#') {
                            next
                        } else {
                            format!("#{next}").into()
                        };
                        on_change(value, window, cx);
                    }
                })
        };
        Stack::vertical()
            .gap(SpacingStep::S3)
            .child(plane)
            .child(hue)
            .child(hex)
            .into_any_element()
    }

    /// Upstream `Swatch`: the colour square that opens the picker beside it.
    #[allow(clippy::too_many_arguments)]
    fn swatch(
        &self,
        this: &Entity<Self>,
        key: &'static str,
        label: &'static str,
        value: Option<SharedString>,
        on_change: Commit,
        extra: Option<AnyElement>,
        t: &rustryx::theme::Tokens,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let shown: SharedString = value.clone().unwrap_or_else(|| "#ffffff".into());
        let (hsv, draft) = self
            .pickers
            .get(key)
            .cloned()
            .unwrap_or_else(|| (hex_to_hsv(&shown), shown.clone()));
        let picker = Self::color_picker(this, key, hsv, draft, on_change, t, dir, window, cx);
        let aria = match &value {
            Some(v) => format!("{label}, {v}"),
            None => format!("{label}, not set"),
        };
        let filled = value.as_deref().and_then(paint_color);
        let trigger = IconButton::new(
            cid(&["swatch", key]),
            aria,
            if value.is_some() {
                div().into_any_element()
            } else {
                slash(
                    t.color.border_emphasized,
                    t.spacing.s7.to_pixels(window.rem_size()) - px(2.),
                )
            },
        )
        .variant(ButtonVariant::Ghost)
        .w(t.spacing.s7)
        .h(t.spacing.s7)
        .p_0()
        .flex_shrink_0()
        .border_1()
        .border_color(t.color.border_emphasized)
        .rounded(t.radius.element)
        .overflow_hidden()
        .when_some(filled, |b, c| b.bg(c));
        let reset = this.clone();
        Popover::new(cid(&["swatch-popover", key]), label)
            .placement(Placement::Start)
            .alignment(LayerAlign::Start)
            .width(px(248.))
            .on_open_change(move |open, _, cx| {
                // The picker mounts with the swatch's value each time it opens.
                if open {
                    let shown = shown.clone();
                    reset.update(cx, |s, cx| {
                        s.pickers.insert(key, (hex_to_hsv(&shown), shown));
                        cx.notify();
                    })
                }
            })
            .content(
                Stack::vertical()
                    .gap(SpacingStep::S3)
                    .child(
                        Text::new(label)
                            .text_type(TextType::Label)
                            .weight(TextWeight::Semibold),
                    )
                    .child(picker)
                    .children(extra),
            )
            .child(trigger)
            .into_any_element()
    }

    /// Upstream `StyleRow`: a colour as text, its swatch, and Clear.
    #[allow(clippy::too_many_arguments)]
    fn style_row(
        &self,
        this: &Entity<Self>,
        key: &'static str,
        label: &'static str,
        name: &'static str,
        value: Option<SharedString>,
        on_change: Commit,
        on_clear: Rc<dyn Fn(&mut App)>,
        extra: Option<AnyElement>,
        t: &rustryx::theme::Tokens,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let typed = on_change.clone();
        row(
            label,
            vec![
                fill(
                    TextInput::new(
                        cid(&["style", key]),
                        name,
                        value.clone().unwrap_or_default(),
                    )
                    .label_hidden(true)
                    .size(ElementSize::Sm)
                    .placeholder("Add\u{2026}")
                    .on_change(move |v, window, cx| typed(v, window, cx)),
                ),
                self.swatch(
                    this,
                    key,
                    name,
                    value.clone(),
                    on_change,
                    extra,
                    t,
                    dir,
                    window,
                    cx,
                ),
                IconButton::new(
                    cid(&["clear", key]),
                    format!("Clear {}", name.to_lowercase()),
                    icon(lucide::CLOSE).size(IconSize::Sm),
                )
                .tooltip("Clear")
                .size(ElementSize::Sm)
                .variant(ButtonVariant::Ghost)
                .disabled(value.is_none())
                .on_click(move |_, _, cx| on_clear(cx))
                .into_any_element(),
            ],
        )
    }

    /// Upstream `DocumentTab`: an item that selects the document, its close button shown
    /// on hover, focus, or while it is the open one.
    fn document_tab(
        &self,
        this: &Entity<Self>,
        tab: &DocumentTab,
        t: &rustryx::theme::Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let active = tab.id == self.active_tab;
        let reveal = use_container_reveal(
            cid(&["tab-reveal", &tab.id]),
            UseContainerRevealOptions::default(),
            window,
            cx,
        );
        let up = update(this);
        let (select_id, close_id) = (tab.id.clone(), tab.id.clone());
        let close = {
            let up = up.clone();
            item_action(
                cid(&["close-tab", &tab.id]),
                format!("Close {}", tab.name),
                lucide::CLOSE,
            )
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                let id = close_id.clone();
                up(
                    Box::new(move |s| {
                        let (tabs, active) = close_tab(&s.tabs, &s.active_tab, &id);
                        s.tabs = tabs;
                        s.active_tab = active;
                    }),
                    cx,
                )
            })
        };
        let hovered = reveal.is_revealed();
        reveal
            .container(ContainerRevealOptions::default())
            .flex_shrink(1.)
            .w(px(TAB_MAX_WIDTH))
            .min_w(px(TAB_MIN_WIDTH))
            .child(
                Item::new(
                    cid(&["tab", &tab.id]),
                    Text::new(tab.name.clone()).max_lines(1),
                )
                .density(ItemDensity::Compact)
                .selected(active)
                .on_click(move |_, _, cx| {
                    let id = select_id.clone();
                    up(Box::new(move |s| s.active_tab = id), cx)
                })
                .start_content(icon(lucide::FILE).size(IconSize::Sm).color(if active {
                    IconColor::Primary
                } else {
                    IconColor::Secondary
                }))
                .end_content(
                    reveal
                        .content(ContentRevealOptions {
                            force_visibility: active.then_some(RevealVisibility::Shown),
                            ..ContentRevealOptions::default()
                        })
                        .child(close),
                )
                .gap(t.spacing.s1_5)
                .pr(t.spacing.s1)
                .when(active || hovered, |item| item.bg(t.color.background_muted)),
            )
            .into_any_element()
    }

    /// The menu bar's menu: File, Edit, View, Object and Help.
    fn menu(&self, this: &Entity<Self>) -> DropdownMenu {
        let up = update(this);
        let selected = self.selected();
        let check = |label: &'static str,
                     glyph: &'static str,
                     keys: &'static str,
                     value: bool,
                     f: fn(&mut CanvasEditor, bool)|
         -> MenuEntry {
            let up = up.clone();
            MenuCheckboxItem::new(label, label, value)
                .icon(super::icons::source(glyph))
                .end_content(shortcut(keys))
                .on_change(move |next, _, cx| up(Box::new(move |s| f(s, next)), cx))
                .into()
        };
        let radio = |value: &SharedString,
                     title: &'static str,
                     items: &[(&'static str, &'static str)],
                     f: fn(&mut CanvasEditor, SharedString)|
         -> MenuEntry {
            let up = up.clone();
            items
                .iter()
                .fold(
                    MenuRadioGroup::new(value.clone())
                        .title(title)
                        .on_change(move |next, _, cx| up(Box::new(move |s| f(s, next)), cx)),
                    |group, (value, label)| group.item(MenuRadioItem::new(*value, *label)),
                )
                .into()
        };
        let lock_id = self.selected_id;
        let entries: Vec<MenuEntry> = vec![
            MenuItem::new("file", "File")
                .submenu([
                    menu_item("New poster", "\u{2318}N"),
                    menu_item("Open\u{2026}", "\u{2318}O"),
                    MenuEntry::Divider,
                    menu_item("Save", "\u{2318}S"),
                    menu_item("Save as\u{2026}", "\u{21e7}\u{2318}S"),
                    MenuItem::new("export", "Export")
                        .submenu(EXPORT_FORMATS.map(|f| MenuItem::new(f, f).into()))
                        .into(),
                    MenuEntry::Divider,
                    menu_item("Close", "\u{2318}W"),
                ])
                .into(),
            MenuItem::new("edit", "Edit")
                .submenu([
                    menu_item("Undo", "\u{2318}Z"),
                    menu_item("Redo", "\u{21e7}\u{2318}Z"),
                    MenuEntry::Divider,
                    menu_item("Cut", "\u{2318}X"),
                    menu_item("Copy", "\u{2318}C"),
                    menu_item("Paste", "\u{2318}V"),
                    MenuEntry::Divider,
                    menu_item("Duplicate", "\u{2318}D"),
                    MenuItem::new("delete", format!("Delete {}", selected.name))
                        .destructive(true)
                        .end_content(shortcut("\u{232b}"))
                        .into(),
                ])
                .into(),
            MenuItem::new("view", "View")
                .submenu([
                    check(
                        "Left panel",
                        lucide::PANEL_LEFT,
                        "\u{2318}B",
                        self.left,
                        |s, v| s.left = v,
                    ),
                    check(
                        "Right panel",
                        lucide::PANEL_RIGHT,
                        "\u{21e7}\u{2318}B",
                        self.right,
                        |s, v| s.right = v,
                    ),
                    check(
                        "Canvas tools",
                        lucide::PANEL_BOTTOM,
                        "\u{2318}.",
                        self.toolbar,
                        |s, v| s.toolbar = v,
                    ),
                    MenuEntry::Divider,
                    MenuItem::new("zoom", "Zoom")
                        .submenu([radio(&self.zoom, "Zoom", &ZOOM_OPTIONS, |s, v| s.zoom = v)])
                        .into(),
                    MenuItem::new("appearance", "Appearance")
                        .submenu([radio(
                            &self.appearance,
                            "Appearance",
                            &[("light", "Light"), ("dark", "Dark"), ("system", "System")],
                            |s, v| s.appearance = v,
                        )])
                        .into(),
                ])
                .into(),
            MenuItem::new("object", "Object")
                .submenu([
                    MenuItem::new("insert", "Insert")
                        .submenu(INSERT_ITEMS.map(|(label, glyph)| {
                            MenuItem::new(label, label)
                                .icon(super::icons::source(glyph))
                                .into()
                        }))
                        .into(),
                    MenuEntry::Divider,
                    menu_item("Bring forward", "\u{2318}]"),
                    menu_item("Send backward", "\u{2318}["),
                    MenuEntry::Divider,
                    {
                        let up = up.clone();
                        MenuCheckboxItem::new(
                            "lock",
                            format!("Lock {}", selected.name),
                            selected.locked,
                        )
                        .icon(super::icons::source(if selected.locked {
                            lucide::LOCK
                        } else {
                            lucide::UNLOCK
                        }))
                        .end_content(shortcut("\u{21e7}\u{2318}L"))
                        .on_change(move |next, _, cx| {
                            up(
                                Box::new(move |s| {
                                    if let Some(l) = s.layers.iter_mut().find(|l| l.id == lock_id) {
                                        l.locked = next;
                                    }
                                }),
                                cx,
                            )
                        })
                        .into()
                    },
                ])
                .into(),
            MenuEntry::Divider,
            MenuItem::new("help", "Help")
                .submenu([
                    menu_item("Keyboard shortcuts", "\u{2318}/"),
                    MenuItem::new("Documentation", "Documentation").into(),
                    MenuEntry::Divider,
                    MenuItem::new("About this editor", "About this editor").into(),
                ])
                .into(),
        ];
        DropdownMenu::new("canvas-editor-menu")
            .button_label("Menu")
            .button_variant(ButtonVariant::Ghost)
            .button_size(ElementSize::Sm)
            .button_icon(icon(lucide::MENU).size(IconSize::Sm))
            .icon_only(true)
            .button(|b| b.tooltip("Menu"))
            .chevron(false)
            .menu_width(px(280.))
            .items(entries)
    }

    /// Upstream's header: the menu, the document tabs, New document, the save note and
    /// Export.
    fn header(
        &self,
        this: &Entity<Self>,
        t: &rustryx::theme::Tokens,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let (header_width, probe) = container_width("canvas-editor-header", window, cx);
        let mut strip = div()
            .id("canvas-editor-tabs")
            .role(Role::Group)
            .aria_label("Open documents")
            .flex()
            .flex_row_logical(dir)
            .items_center()
            .px(t.spacing.s2)
            .py(t.spacing.s1)
            .overflow_x_scroll()
            .min_w_0()
            .flex_shrink(1.);
        if let Some(width) = header_width {
            // Upstream `max(112px, calc(100cqw - 320px))` on the header's width.
            strip = strip.max_w(px(
                (TAB_MIN_WIDTH + TAB_STRIP_PADDING).max(width - TAB_STRIP_RESERVE)
            ));
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            if let Some(previous) = i.checked_sub(1).and_then(|j| self.tabs.get(j)) {
                let hidden = previous.id == self.active_tab || tab.id == self.active_tab;
                strip = strip.child(
                    div()
                        .h(px(16.))
                        .flex_shrink_0()
                        .when(hidden, |d| d.invisible())
                        .child(Divider::new().orientation(Orientation::Vertical)),
                );
            }
            strip = strip.child(self.document_tab(this, tab, t, window, cx));
        }
        let up = update(this);
        let new_tab = IconButton::new(
            "canvas-editor-new-tab",
            "New document",
            icon(lucide::ADD)
                .size(IconSize::Sm)
                .color(IconColor::Secondary),
        )
        .tooltip("New document")
        .variant(ButtonVariant::Ghost)
        .size(ElementSize::Sm)
        .on_click(move |_, _, cx| up(Box::new(|s| s.add_tab()), cx));
        let note = Text::new("Saved \u{b7} 2 min ago")
            .text_type(TextType::Supporting)
            .color(TextColor::Secondary);
        let note: AnyElement = if header_width.is_some_and(|w| w <= FOLD_SAVE_NOTE) {
            VisuallyHidden::new().child(note).into_any_element()
        } else {
            note.into_any_element()
        };
        let export = DropdownMenu::new("canvas-editor-export")
            .button_label("Export")
            .button_variant(ButtonVariant::Ghost)
            .button_size(ElementSize::Sm)
            .button_icon(icon(lucide::DOWNLOAD).size(IconSize::Sm))
            .alignment(LayerAlign::End)
            .items(EXPORT_FORMATS.map(|f| MenuItem::new(f, f).into()));
        LayoutHeader::new()
            .has_divider(true)
            .padding(SpacingStep::S1)
            .child(
                div().relative().w_full().child(probe).child(
                    Stack::horizontal()
                        .gap(SpacingStep::S0_5)
                        .v_align(StackAlign::Center)
                        .h_align(StackAlign::Between)
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S0_5)
                                .v_align(StackAlign::Center)
                                .min_w_0()
                                .child(self.menu(this))
                                .child(strip)
                                .child(new_tab),
                        )
                        .child(
                            Stack::horizontal()
                                .gap(SpacingStep::S3)
                                .v_align(StackAlign::Center)
                                .flex_shrink_0()
                                .child(note)
                                .child(export),
                        ),
                ),
            )
            .into_any_element()
    }

    /// Upstream `layerTree`: the layers under Text and Images groups, each row selecting its
    /// layer, its lock shown on hover or focus (always while locked).
    fn layer_tree(
        &self,
        this: &Entity<Self>,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> TreeList {
        let up = update(this);
        let mut rows = |kind: LayerKind| -> Vec<TreeListItemData> {
            self.layers
                .iter()
                .filter(|l| l.kind == kind)
                .map(|layer| {
                    let reveal = use_container_reveal(
                        cid(&["layer-reveal", layer.id]),
                        UseContainerRevealOptions::default(),
                        window,
                        cx,
                    );
                    let (id, name, locked) = (layer.id, layer.name, layer.locked);
                    let (select, lock) = (up.clone(), up.clone());
                    TreeListItemData::new(id, name)
                        .selected(id == self.selected_id)
                        .on_click(move |_, _, cx| select(Box::new(move |s| s.selected_id = id), cx))
                        .start_content(move |_, _| {
                            icon(if kind == LayerKind::Text {
                                lucide::TEXT
                            } else {
                                lucide::IMAGE
                            })
                            .size(IconSize::Sm)
                            .color(IconColor::Secondary)
                            .into_any_element()
                        })
                        // The row's label and its lock share the reveal container, so the
                        // pointer can travel from one to the other.
                        .label_content(move |_, _| {
                            let lock = lock.clone();
                            reveal
                                .container(ContainerRevealOptions::default())
                                .w_full()
                                .flex()
                                .flex_row_logical(dir)
                                .items_center()
                                .gap(px(4.))
                                .child(div().flex_1().min_w_0().child(Text::new(name).max_lines(1)))
                                .child(
                                    reveal
                                        .content(ContentRevealOptions {
                                            force_visibility: locked
                                                .then_some(RevealVisibility::Shown),
                                            ..ContentRevealOptions::default()
                                        })
                                        .child(
                                            item_action(
                                                cid(&["lock", id]),
                                                if locked {
                                                    format!("Unlock {name}")
                                                } else {
                                                    format!("Lock {name}")
                                                },
                                                if locked { lucide::LOCK } else { lucide::UNLOCK },
                                            )
                                            .on_click(
                                                move |_, _, cx| {
                                                    cx.stop_propagation();
                                                    lock(
                                                        Box::new(move |s| {
                                                            if let Some(l) = s
                                                                .layers
                                                                .iter_mut()
                                                                .find(|l| l.id == id)
                                                            {
                                                                l.locked = !l.locked;
                                                            }
                                                        }),
                                                        cx,
                                                    )
                                                },
                                            ),
                                        ),
                                )
                                .into_any_element()
                        })
                })
                .collect()
        };
        let groups: Vec<TreeListItemData> = [
            ("group-text", "Text", LayerKind::Text),
            ("group-images", "Images", LayerKind::Image),
        ]
        .into_iter()
        .map(|(id, label, kind)| {
            TreeListItemData::new(id, label)
                .expanded(true)
                .start_content(|_, _| {
                    icon(lucide::FRAME)
                        .size(IconSize::Sm)
                        .color(IconColor::Secondary)
                        .into_any_element()
                })
                .children(rows(kind))
        })
        .filter(|group| !group.children.is_empty())
        .collect();
        TreeList::new("canvas-editor-layers", groups).density(TreeListDensity::Compact)
    }

    /// The poster: the photo under its filters, the dateline and the headline, drawn at
    /// the zoom (upstream scales the 1080 px poster with a transform).
    fn artboard(&self, scale: f32, base: &rustryx::theme::Tokens) -> AnyElement {
        let (width, height) = (px(FRAME.0 * scale), px(FRAME.1 * scale));
        let text: Vec<&Layer> = self
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::Text)
            .collect();
        let photo = self.layers.iter().find(|l| l.kind == LayerKind::Image);
        let filters = photo.and_then(|p| p.filters).unwrap_or(NO_FILTERS);
        let type_layer = |layer: &Layer, heading: bool| -> AnyElement {
            let color = layer
                .color
                .as_deref()
                .and_then(paint_color)
                .unwrap_or_else(|| rgb(0x111111).into());
            let content = transformed(&layer.content, layer.transform.unwrap_or("none"));
            let family = if heading {
                FontStack(std::borrow::Cow::Borrowed(DISPLAY_FAMILY))
            } else {
                base.font.family.body.clone()
            };
            let el = div()
                .id(cid(&["type", layer.id]))
                .w_full()
                .font_stack(&family)
                .text_size(px(layer.size.unwrap_or(0.) as f32 * scale))
                .line_height(relative(layer.line.unwrap_or(100.) as f32 / 100.))
                .text_color(color)
                .when(heading, |el| {
                    el.font_weight(base.text.display_1.weight)
                        .role(Role::Heading)
                        .aria_level(2)
                })
                .when(layer.italic.unwrap_or(false), |el| el.italic())
                .when(layer.decoration == Some("underline"), |el| el.underline())
                .when(layer.decoration == Some("line-through"), |el| {
                    el.line_through()
                });
            // The artboard is left to right whatever the page's direction (upstream
            // `dir="ltr"`); justified text starts at the left.
            match layer.align_x.unwrap_or("start") {
                "center" => el.text_center(),
                "end" => el.text_right(),
                _ => el.text_left(),
            }
            .child(content)
            .into_any_element()
        };
        let headline = text.first();
        let stack = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .p(px(56. * scale))
            .gap(px(24. * scale));
        let stack = match headline.and_then(|h| h.align_y).unwrap_or("start") {
            "center" => stack.justify_center(),
            "end" => stack.justify_end(),
            _ => stack.justify_start(),
        };
        div()
            .relative()
            .w(width)
            .h(height)
            .overflow_hidden()
            .children(photo.map(|p| {
                div().absolute().top_0().left_0().w(width).h(height).child(
                    TemplateImage::new(PHOTO_LAYER_SRC, p.content.clone())
                        .size_full()
                        .opacity((filters.opacity / 100.) as f32),
                )
            }))
            .child(
                stack
                    .children(text.get(1).map(|d| type_layer(d, false)))
                    .children(headline.map(|h| type_layer(h, true))),
            )
            .into_any_element()
    }

    /// Upstream's inspector: the selected layer's sections.
    fn inspector(
        &self,
        this: &Entity<Self>,
        t: &rustryx::theme::Tokens,
        dir: Direction,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let sel = self.selected().clone();
        let edit = editor(this);
        let demo = |body: &'static str, id: &'static str| {
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                toast(body, id, window, cx)
            }
        };
        let set_shadow = |f: fn(&mut Layer, Option<Shadow>)| -> ShadowFn {
            let edit = edit.clone();
            Rc::new(move |shadow, cx| edit(Box::new(move |l| f(l, Some(shadow))), cx))
        };
        let clear = |f: fn(&mut Layer)| -> Rc<dyn Fn(&mut App)> {
            let edit = edit.clone();
            Rc::new(move |cx| edit(Box::new(f), cx))
        };
        let mut sections = vec![
            inspector_section(
                "Layout",
                vec![row(
                    "Padding",
                    vec![
                        axis_input(
                            "padding-inline",
                            icon(lucide::PADDING_HORIZONTAL)
                                .size(IconSize::Sm)
                                .into_any_element(),
                            "Horizontal padding",
                            sel.padding_inline,
                            num(&edit, |l, v| l.padding_inline = v),
                        ),
                        axis_input(
                            "padding-block",
                            icon(lucide::PADDING_VERTICAL)
                                .size(IconSize::Sm)
                                .into_any_element(),
                            "Vertical padding",
                            sel.padding_block,
                            num(&edit, |l, v| l.padding_block = v),
                        ),
                        tool(
                            "padding-per-side",
                            "Set padding per side",
                            "Per side",
                            lucide::PADDING_PER_SIDE,
                        )
                        .on_click(demo(
                            "Demo: padding fields for each side would open here",
                            "set-padding-per-side",
                        ))
                        .into_any_element(),
                    ],
                )],
            ),
            inspector_section(
                "Layer",
                vec![
                    row(
                        "Position",
                        vec![
                            axis_input(
                                "x",
                                glyph("X"),
                                "Horizontal position",
                                sel.x,
                                num(&edit, |l, v| l.x = v),
                            ),
                            axis_input(
                                "y",
                                glyph("Y"),
                                "Vertical position",
                                sel.y,
                                num(&edit, |l, v| l.y = v),
                            ),
                        ],
                    ),
                    row(
                        "Size",
                        vec![
                            axis_input(
                                "width",
                                glyph("W"),
                                "Width",
                                sel.width,
                                num(&edit, |l, v| l.width = v),
                            ),
                            axis_input(
                                "height",
                                glyph("H"),
                                "Height",
                                sel.height,
                                num(&edit, |l, v| l.height = v),
                            ),
                        ],
                    ),
                ],
            ),
            inspector_section(
                "Styles",
                vec![
                    row(
                        "Radius",
                        vec![
                            axis_input(
                                "radius",
                                icon(lucide::CORNER_RADIUS)
                                    .size(IconSize::Sm)
                                    .into_any_element(),
                                "Corner radius",
                                sel.radius,
                                num(&edit, |l, v| l.radius = v),
                            ),
                            tool(
                                "radius-per-corner",
                                "Set radius per corner",
                                "Per corner",
                                lucide::RADIUS_PER_CORNER,
                            )
                            .on_click(demo(
                                "Demo: radius fields for each corner would open here",
                                "set-radius-per-corner",
                            ))
                            .into_any_element(),
                        ],
                    ),
                    self.style_row(
                        this,
                        "border",
                        "Border",
                        "Border",
                        sel.border.clone(),
                        text(&edit, |l, v| l.border = Some(v)),
                        clear(|l| l.border = None),
                        None,
                        t,
                        dir,
                        window,
                        cx,
                    ),
                    self.style_row(
                        this,
                        "box-shadow",
                        "Shadow",
                        "Box shadow",
                        sel.shadow.as_ref().map(|s| s.color.clone()),
                        text(&edit, |l, v| {
                            l.shadow = Some(Shadow {
                                color: v,
                                ..l.shadow.clone().unwrap_or_else(no_shadow)
                            })
                        }),
                        clear(|l| l.shadow = None),
                        Some(shadow_fields(
                            "Box shadow",
                            &sel.shadow.clone().unwrap_or_else(no_shadow),
                            set_shadow(|l, s| l.shadow = s),
                        )),
                        t,
                        dir,
                        window,
                        cx,
                    ),
                    self.style_row(
                        this,
                        "fill",
                        "Fill",
                        "Fill",
                        sel.fill.clone(),
                        text(&edit, |l, v| l.fill = Some(v)),
                        clear(|l| l.fill = None),
                        None,
                        t,
                        dir,
                        window,
                        cx,
                    ),
                ],
            ),
            {
                let (ccw, cw) = (edit.clone(), edit.clone());
                let rotation = sel.rotation;
                inspector_section(
                    "Transforms",
                    vec![
                        row(
                            "Rotate",
                            vec![
                                axis_input(
                                    "rotation",
                                    icon(lucide::ANGLE).size(IconSize::Sm).into_any_element(),
                                    "Rotation",
                                    rotation,
                                    num(&edit, |l, v| l.rotation = v),
                                ),
                                tool(
                                    "rotate-ccw",
                                    "Rotate counterclockwise",
                                    "\u{2212}90\u{b0}",
                                    lucide::ROTATE_COUNTERCLOCKWISE,
                                )
                                .on_click(move |_, _, cx| {
                                    ccw(
                                        Box::new(move |l| l.rotation = (rotation + 270.) % 360.),
                                        cx,
                                    )
                                })
                                .into_any_element(),
                                tool("rotate-cw", "Rotate clockwise", "+90\u{b0}", lucide::ROTATE)
                                    .on_click(move |_, _, cx| {
                                        cw(
                                            Box::new(move |l| l.rotation = (rotation + 90.) % 360.),
                                            cx,
                                        )
                                    })
                                    .into_any_element(),
                            ],
                        ),
                        inspector_row(
                            "Flip",
                            LABEL_COLUMN,
                            true,
                            vec![
                                tool(
                                    "flip-horizontal",
                                    "Flip horizontally",
                                    "Flip horizontally",
                                    lucide::FLIP_HORIZONTAL,
                                )
                                .on_click(demo(
                                    "Demo: the layer would flip horizontally here",
                                    "flip-horizontally",
                                ))
                                .into_any_element(),
                                tool(
                                    "flip-vertical",
                                    "Flip vertically",
                                    "Flip vertically",
                                    lucide::FLIP_VERTICAL,
                                )
                                .on_click(demo(
                                    "Demo: the layer would flip vertically here",
                                    "flip-vertically",
                                ))
                                .into_any_element(),
                            ],
                        ),
                    ],
                )
            },
        ];
        if sel.kind == LayerKind::Text {
            let select = |id: &'static str,
                          label: &'static str,
                          values: &[&'static str],
                          value: Option<SharedString>,
                          f: fn(&mut Layer, SharedString)| {
                let edit = edit.clone();
                fill(
                    Selector::new(cid(&["select", id]), label, options(values))
                        .label_hidden(true)
                        .size(ElementSize::Sm)
                        .value(value)
                        .on_change(move |v, _, cx| {
                            if let Some(v) = v {
                                edit(Box::new(move |l| f(l, v)), cx)
                            }
                        }),
                )
            };
            let choose = |f: fn(&mut Layer, &'static str)| {
                let edit = edit.clone();
                move |v: &'static str, _: &mut Window, cx: &mut App| {
                    edit(Box::new(move |l| f(l, v)), cx)
                }
            };
            let color_text = text(&edit, |l, v| l.color = Some(v));
            let stroke = sel.stroke.unwrap_or(0.);
            let clear_stroke = edit.clone();
            sections.push(inspector_section(
                "Text",
                vec![
                    TextArea::new(cid(&["content"]), "Content", sel.content.clone())
                        .label_hidden(true)
                        .size(ElementSize::Sm)
                        .rows(2)
                        .on_change({
                            let set = text(&edit, |l, v| l.content = v);
                            move |v, window, cx| set(v, window, cx)
                        })
                        .into_any_element(),
                    row(
                        "Font",
                        vec![select(
                            "family",
                            "Font family",
                            &FONT_OPTIONS,
                            sel.family.clone(),
                            |l, v| l.family = Some(v),
                        )],
                    ),
                    row(
                        "Weight",
                        vec![select(
                            "weight",
                            "Font weight",
                            &WEIGHT_OPTIONS,
                            sel.weight.clone(),
                            |l, v| l.weight = Some(v),
                        )],
                    ),
                    row(
                        "Color",
                        vec![
                            fill(
                                TextInput::new(
                                    cid(&["text-color"]),
                                    "Text colour",
                                    sel.color.clone().unwrap_or_default(),
                                )
                                .label_hidden(true)
                                .size(ElementSize::Sm)
                                .on_change({
                                    let set = color_text.clone();
                                    move |v, window, cx| set(v, window, cx)
                                }),
                            ),
                            self.swatch(
                                this,
                                "text-color",
                                "Text colour",
                                sel.color.clone(),
                                color_text,
                                None,
                                t,
                                dir,
                                window,
                                cx,
                            ),
                        ],
                    ),
                    stepper_row(
                        "Size",
                        sel.size.unwrap_or(0.),
                        num(&edit, |l, v| l.size = Some(v)),
                    ),
                    stepper_row(
                        "Line",
                        sel.line.unwrap_or(100.),
                        num(&edit, |l, v| l.line = Some(v)),
                    ),
                    stepper_row(
                        "Spacing",
                        sel.tracking.unwrap_or(0.),
                        num(&edit, |l, v| l.tracking = Some(v)),
                    ),
                    row(
                        "Align",
                        vec![choices(
                            "align-x",
                            "Horizontal alignment",
                            sel.align_x.unwrap_or("start"),
                            &ALIGN_X,
                            choose(|l, v| l.align_x = Some(v)),
                        )],
                    ),
                    row(
                        "Align",
                        vec![choices(
                            "align-y",
                            "Vertical alignment",
                            sel.align_y.unwrap_or("start"),
                            &ALIGN_Y,
                            choose(|l, v| l.align_y = Some(v)),
                        )],
                    ),
                    row(
                        "Style",
                        vec![choices(
                            "style",
                            "Font style",
                            if sel.italic.unwrap_or(false) {
                                "italic"
                            } else {
                                "normal"
                            },
                            &[
                                ("normal", "Regular", lucide::TEXT_REGULAR),
                                ("italic", "Italic", lucide::ITALIC),
                            ],
                            choose(|l, v| l.italic = Some(v == "italic")),
                        )],
                    ),
                    row(
                        "Decoration",
                        vec![choices(
                            "decoration",
                            "Text decoration",
                            sel.decoration.unwrap_or("none"),
                            &DECORATIONS,
                            choose(|l, v| l.decoration = Some(v)),
                        )],
                    ),
                    row(
                        "Transform",
                        vec![choices(
                            "transform",
                            "Text transform",
                            sel.transform.unwrap_or("none"),
                            &TRANSFORMS,
                            choose(|l, v| l.transform = Some(v)),
                        )],
                    ),
                    self.style_row(
                        this,
                        "text-shadow",
                        "Shadow",
                        "Text shadow",
                        sel.text_shadow.as_ref().map(|s| s.color.clone()),
                        text(&edit, |l, v| {
                            l.text_shadow = Some(Shadow {
                                color: v,
                                ..l.text_shadow.clone().unwrap_or_else(no_shadow)
                            })
                        }),
                        clear(|l| l.text_shadow = None),
                        Some(shadow_fields(
                            "Text shadow",
                            &sel.text_shadow.clone().unwrap_or_else(no_shadow),
                            set_shadow(|l, s| l.text_shadow = s),
                        )),
                        t,
                        dir,
                        window,
                        cx,
                    ),
                    row(
                        "Stroke",
                        vec![
                            fill(
                                NumberInput::new(cid(&["stroke"]), "Text stroke", stroke)
                                    .label_hidden(true)
                                    .size(ElementSize::Sm)
                                    .wheel_enabled(false)
                                    .on_change(num(&edit, |l, v| l.stroke = Some(v))),
                            ),
                            IconButton::new(
                                cid(&["clear-stroke"]),
                                "Clear stroke",
                                icon(lucide::CLOSE).size(IconSize::Sm),
                            )
                            .tooltip("Clear")
                            .size(ElementSize::Sm)
                            .variant(ButtonVariant::Ghost)
                            .disabled(stroke == 0.)
                            .on_click(move |_, _, cx| {
                                clear_stroke(Box::new(|l| l.stroke = Some(0.)), cx)
                            })
                            .into_any_element(),
                        ],
                    ),
                ],
            ));
        } else {
            let filters = sel.filters.unwrap_or(NO_FILTERS);
            let replace = {
                let this = this.clone();
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                    // Upstream's hidden file input: the picked file's name becomes the source.
                    let paths = cx.prompt_for_paths(PathPromptOptions {
                        files: true,
                        directories: false,
                        multiple: false,
                        prompt: None,
                    });
                    let this = this.clone();
                    window
                        .spawn(cx, async move |cx| {
                            let Ok(Ok(Some(paths))) = paths.await else {
                                return;
                            };
                            let Some(name) = paths
                                .first()
                                .and_then(|p| p.file_name())
                                .map(|n| n.to_string_lossy().to_string())
                            else {
                                return;
                            };
                            cx.update(|_, cx| {
                                this.update(cx, |s, cx| {
                                    s.image_name = name.into();
                                    cx.notify();
                                })
                            })
                            .ok();
                        })
                        .detach();
                }
            };
            sections.push(inspector_section(
                "Image",
                vec![
                    row(
                        "Edit",
                        vec![
                            fill(
                                TextInput::new(
                                    cid(&["image-source"]),
                                    "Image source",
                                    self.image_name.clone(),
                                )
                                .label_hidden(true)
                                .size(ElementSize::Sm)
                                .read_only(true),
                            ),
                            Thumbnail::new(cid(&["image-thumbnail"]))
                                .src(format!("template-assets/{PHOTO_LAYER_SRC}"))
                                .alt(format!("Current image, {}", self.image_name))
                                .label("Replace image")
                                .on_click(replace)
                                .w(t.spacing.s7)
                                .into_any_element(),
                        ],
                    ),
                    {
                        let edit = edit.clone();
                        row(
                            "Fit",
                            vec![fill(
                                Selector::new(
                                    cid(&["select", "fit"]),
                                    "Image fit",
                                    options(&["Cover", "Contain", "Fill"]),
                                )
                                .label_hidden(true)
                                .size(ElementSize::Sm)
                                .value(Some(sel.fit.clone().unwrap_or_else(|| "Cover".into())))
                                .on_change(move |v, _, cx| {
                                    if let Some(v) = v {
                                        edit(Box::new(move |l| l.fit = Some(v)), cx)
                                    }
                                }),
                            )],
                        )
                    },
                ],
            ));
            sections.push(inspector_section(
                "Filters",
                FILTERS
                    .iter()
                    .map(|(key, label, max, _)| {
                        let key: &'static str = key;
                        let value = filters.get(key);
                        let set = {
                            let edit = edit.clone();
                            Rc::new(move |v: f64, cx: &mut App| {
                                edit(
                                    Box::new(move |l| l.filters = Some(l.filters.unwrap_or(NO_FILTERS).set(key, v))),
                                    cx,
                                )
                            })
                        };
                        let by_number = set.clone();
                        row(
                            label,
                            vec![
                                fill(
                                    Slider::new(cid(&["filter-slider", key]), format!("{label} slider"), value)
                                        .label_hidden(true)
                                        .min(0.)
                                        .max(*max)
                                        .value_display(ValueDisplay::None)
                                        .on_change(move |v, _, cx| {
                                            if let rustryx::components::slider::SliderValue::Single(v) = v {
                                                set(v, cx)
                                            }
                                        }),
                                ),
                                NumberInput::new(cid(&["filter", key]), *label, value)
                                    .label_hidden(true)
                                    .size(ElementSize::Sm)
                                    .min(0.)
                                    .max(*max)
                                    .wheel_enabled(false)
                                    .width(px(64.))
                                    .on_change(move |v, _, cx| {
                                        if let Some(v) = v {
                                            by_number(v, cx)
                                        }
                                    })
                                    .into_any_element(),
                            ],
                        )
                    })
                    .collect(),
            ));
        }
        sections
    }
}

impl Render for CanvasEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let gallery = rustryx::theme::current(window, cx);
        let width = viewport_width(cx);
        // Upstream `<Theme theme={neutralTheme} mode={appearance}>`: System follows the page.
        let appearance = match self.appearance.as_ref() {
            "light" => Appearance::Light,
            "dark" => Appearance::Dark,
            _ => gallery.appearance,
        };
        let text_size = gallery.text_size_category();
        let theme = ResolvedTheme::at_text_size(
            self.neutral.clone(),
            appearance,
            width,
            Pointer::Fine,
            text_size,
        );
        let t = theme.tokens().clone();
        // The poster's own theme (upstream `canvasEditorTheme`, light): the default theme's
        // type, Anton for the headline.
        let poster = ResolvedTheme::at_text_size(
            self.poster.clone(),
            Appearance::Light,
            width,
            Pointer::Fine,
            text_size,
        );
        let base = poster.tokens().clone();
        let dir = rustryx::i18n::use_direction(cx);
        let rem = window.rem_size();

        // Upstream `attachCanvas`: on first show, a zoom at which the poster fits.
        let (room, room_probe) = container_width("canvas-editor-room", window, cx);
        if let Some(room) = room
            && !self.zoom_fitted
        {
            self.zoom_fitted = true;
            let next = fit_zoom(room, &self.zoom);
            if next != self.zoom.as_ref() {
                self.zoom = next.into();
                cx.notify();
            }
        }
        let scale: f32 = self.zoom.parse().unwrap_or(0.4);
        let up = update(&this);

        let rail = use_resizable(
            "canvas-editor-rail",
            UseResizable::new()
                .default_size(216.)
                .min_size(176.)
                .max_size(320.),
            window,
            cx,
        );
        let inspector = use_resizable(
            "canvas-editor-inspector",
            UseResizable::new()
                .default_size(288.)
                .min_size(264.)
                .max_size(400.),
            window,
            cx,
        );
        let header = self.header(&this, &t, dir, window, cx);

        let start = (self.left && !max_width(HIDE_RAIL, cx)).then(|| {
            let set_panel = up.clone();
            let body = if self.panel.as_ref() == "layers" {
                self.layer_tree(&this, dir, window, cx).into_any_element()
            } else {
                EFFECT_PRESETS
                    .iter()
                    .fold(
                        List::new("canvas-editor-library").density(ItemDensity::Compact),
                        |list, (label, glyph)| {
                            list.child(
                                ListItem::new(cid(&["preset", label]), *label).start_content(
                                    icon(glyph).size(IconSize::Sm).color(IconColor::Secondary),
                                ),
                            )
                        },
                    )
                    .into_any_element()
            };
            div()
                .flex()
                .flex_row_logical(dir)
                .h_full()
                .child(
                    LayoutPanel::new("canvas-editor-rail-panel")
                        .resizable(&rail)
                        .has_divider(true)
                        .padding(SpacingStep::S2)
                        .label("Layers and assets")
                        .child(
                            Stack::vertical()
                                .gap(SpacingStep::S3)
                                .child(
                                    SegmentedControl::new(
                                        "canvas-editor-left-panel",
                                        "Left panel",
                                        self.panel.clone(),
                                    )
                                    .size(ElementSize::Sm)
                                    .layout(SegmentLayout::Fill)
                                    .on_change(move |v, _, cx| {
                                        set_panel(Box::new(move |s| s.panel = v), cx)
                                    })
                                    .item(SegmentedControlItem::new("layers", "Layers"))
                                    .item(SegmentedControlItem::new("library", "Library")),
                                )
                                .child(body),
                        ),
                )
                .child(
                    ResizeHandle::new("canvas-editor-rail-resize")
                        .direction(ResizeDirection::Horizontal)
                        .resizable(&rail)
                        .always_visible(false)
                        .pill_placement(PillPlacement::Center)
                        .label("Resize layers panel"),
                )
                .into_any_element()
        });

        let control_radius = t.radius.container.to_pixels(rem) - t.spacing.s1.to_pixels(rem);
        let rule = || {
            div()
                .h(px(20.))
                .flex_shrink_0()
                .child(Divider::new().orientation(Orientation::Vertical))
        };
        let demo = |body: &'static str, id: &'static str| {
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                toast(body, id, window, cx)
            }
        };
        let canvas_tool = |id: &str, label: &'static str, glyph: AnyElement| {
            IconButton::new(cid(&["canvas-tool", id]), label, glyph)
                .tooltip(label)
                .variant(ButtonVariant::Ghost)
                .size(ElementSize::Sm)
                .rounded(control_radius)
        };
        let set_zoom = up.clone();
        let footer =
            self.toolbar.then(|| {
                LayoutFooter::new().child(
                    Center::new().child(
                        Card::new()
                            .padding(SpacingStep::S1)
                            .elevation(Elevation::High)
                            .child(
                                Toolbar::new("canvas-editor-tools", "Canvas tools")
                                    .size(ElementSize::Sm)
                                    .start_content(
                                        div()
                                            .flex()
                                            .flex_row_logical(dir)
                                            .items_center()
                                            .gap(t.spacing.s1)
                                            .child(
                                                canvas_tool(
                                                    "undo",
                                                    "Undo",
                                                    icon(lucide::UNDO)
                                                        .size(IconSize::Sm)
                                                        .mirror_in_rtl(dir)
                                                        .into_any_element(),
                                                )
                                                .on_click(demo(
                                                    "Demo: the last change would be undone here",
                                                    "undo",
                                                )),
                                            )
                                            .child(
                                                canvas_tool(
                                                    "redo",
                                                    "Redo",
                                                    icon(lucide::REDO)
                                                        .size(IconSize::Sm)
                                                        .mirror_in_rtl(dir)
                                                        .into_any_element(),
                                                )
                                                .on_click(demo(
                                                    "Demo: the change would be redone here",
                                                    "redo",
                                                )),
                                            )
                                            .child(rule())
                                            .child(
                                                canvas_tool(
                                                    "frame",
                                                    "Add frame",
                                                    icon(lucide::FRAME)
                                                        .size(IconSize::Sm)
                                                        .into_any_element(),
                                                )
                                                .on_click(demo(
                                                    "Demo: a new frame would be added here",
                                                    "add-frame",
                                                )),
                                            )
                                            .child(
                                                canvas_tool(
                                                    "text",
                                                    "Add text",
                                                    icon(lucide::TEXT)
                                                        .size(IconSize::Sm)
                                                        .into_any_element(),
                                                )
                                                .on_click(demo(
                                                    "Demo: a new text layer would be added here",
                                                    "add-text",
                                                )),
                                            )
                                            .child(
                                                canvas_tool(
                                                    "image",
                                                    "Add image",
                                                    icon(lucide::IMAGE)
                                                        .size(IconSize::Sm)
                                                        .into_any_element(),
                                                )
                                                .on_click(demo(
                                                    "Demo: an image picker would open here",
                                                    "add-image",
                                                )),
                                            )
                                            .child(rule())
                                            .child(
                                                Selector::new(
                                                    "canvas-editor-zoom",
                                                    "Zoom",
                                                    ZOOM_OPTIONS
                                                        .iter()
                                                        .map(|(v, l)| {
                                                            SelectorOptionData::new(*v).label(*l)
                                                        })
                                                        .collect::<Vec<_>>(),
                                                )
                                                .label_hidden(true)
                                                .variant(SelectorVariant::Ghost)
                                                .value(Some(self.zoom.clone()))
                                                .placement(Placement::Above)
                                                .width(px(92.))
                                                .mr(t.spacing.s2)
                                                .on_change(move |v, _, cx| {
                                                    if let Some(v) = v {
                                                        set_zoom(Box::new(move |s| s.zoom = v), cx)
                                                    }
                                                }),
                                            ),
                                    ),
                            ),
                    ),
                )
            });

        let artboard = rustryx::theme::scope(poster, self.artboard(scale, &base));
        let canvas_area = LayoutContent::new("canvas-editor-canvas-area")
            .padding(SpacingStep::S0)
            .child(
                Section::new()
                    .variant(SectionVariant::Muted)
                    .padding(SpacingStep::S0)
                    .size_full()
                    .child({
                        let mut layout = Layout::new()
                            .height(LayoutHeight::Fill)
                            .padding(SpacingStep::S4)
                            .content(
                                LayoutContent::new("canvas-editor-canvas")
                                    .padding(SpacingStep::S6)
                                    .child(
                                        div()
                                            .relative()
                                            .flex()
                                            .min_w_full()
                                            .min_h_full()
                                            .child(room_probe)
                                            .child(
                                                Card::new()
                                                    .padding(SpacingStep::S0)
                                                    .elevation(Elevation::Med)
                                                    .w(px(FRAME.0 * scale))
                                                    .h(px(FRAME.1 * scale))
                                                    .flex_none()
                                                    .m_auto()
                                                    .overflow_hidden()
                                                    .child(artboard),
                                            ),
                                    ),
                            );
                        if let Some(footer) = footer {
                            layout = layout.footer(footer);
                        }
                        layout
                    }),
            );

        let end = (self.right && !max_width(HIDE_INSPECTOR, cx)).then(|| {
            let name = self.selected().name;
            let sections = self.inspector(&this, &t, dir, window, cx);
            div()
                .flex()
                .flex_row_logical(dir)
                .h_full()
                .child(
                    ResizeHandle::new("canvas-editor-inspector-resize")
                        .direction(ResizeDirection::Horizontal)
                        .resizable(&inspector)
                        .reversed(true)
                        .always_visible(false)
                        .pill_placement(PillPlacement::Center)
                        .label("Resize properties panel"),
                )
                .child(
                    LayoutPanel::new("canvas-editor-inspector-panel")
                        .resizable(&inspector)
                        .has_divider(true)
                        .padding(SpacingStep::S0)
                        .scrollable(true)
                        .label(format!("{name} properties"))
                        .children(sections),
                )
                .into_any_element()
        });

        let mut workspace = Layout::new()
            .height(LayoutHeight::Fill)
            .content(canvas_area);
        if let Some(start) = start {
            workspace = workspace.start(start);
        }
        if let Some(end) = end {
            workspace = workspace.end(end);
        }
        rustryx::theme::scope(
            theme,
            Section::new()
                .variant(SectionVariant::Section)
                .padding(SpacingStep::S0)
                .size_full()
                .child(
                    Layout::new()
                        .height(LayoutHeight::Fill)
                        .padding(SpacingStep::S0)
                        .header(header)
                        .content(
                            LayoutContent::new("canvas-editor-main")
                                .role(Role::Main)
                                .padding(SpacingStep::S0)
                                .child(
                                    VisuallyHidden::new().child(
                                        div()
                                            .id("canvas-editor-title")
                                            .role(Role::Heading)
                                            .aria_level(1)
                                            .child("Canvas editor"),
                                    ),
                                )
                                .child(workspace),
                        ),
                ),
        )
    }
}

/// The page.
pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    window
        .use_keyed_state("template-canvas-editor", cx, |_, _| {
            let themes = rustryx::themes::all();
            let poster = themes
                .iter()
                .find(|t| t.name == "default")
                .or_else(|| themes.first())
                .cloned()
                .map(Arc::new)
                .unwrap_or_else(|| Arc::new(rustryx::themes::neutral::theme()));
            CanvasEditor {
                layers: initial_layers(),
                selected_id: "headline",
                panel: "layers".into(),
                zoom: "0.4".into(),
                zoom_fitted: false,
                image_name: "Image".into(),
                left: true,
                right: true,
                toolbar: true,
                appearance: "system".into(),
                tabs: initial_tabs(),
                active_tab: "poster".into(),
                untitled: 1,
                pickers: HashMap::new(),
                neutral: Arc::new(rustryx::themes::neutral::theme()),
                poster,
            }
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Golden = (
        &'static [(f64, f64, f64, &'static str)],
        &'static [(&'static str, f64, f64, f64)],
        &'static [(f64, f64, f64)],
        &'static [&'static str],
        &'static [(f32, &'static str)],
        &'static [(&'static [&'static str], &'static str)],
    );

    /// Upstream's colour conversions, filter string, zoom fit and tab closing, against
    /// Node (`fixtures/canvas_editor.rs`).
    #[test]
    fn canvas_matches_upstream() {
        let (to_hex, to_hsv, round_trip, filters, fits, closes): Golden =
            include!("fixtures/canvas_editor.rs");
        for (&(h, s, v, hex), &(rh, rs, rv)) in to_hex.iter().zip(round_trip) {
            let got = hsv_to_hex(Hsv { h, s, v });
            assert_eq!(got, hex, "{h} {s} {v}");
            assert_eq!(
                hex_to_hsv(&got),
                Hsv {
                    h: rh,
                    s: rs,
                    v: rv
                },
                "{hex}"
            );
        }
        for &(hex, h, s, v) in to_hsv {
            assert_eq!(hex_to_hsv(hex), Hsv { h, s, v }, "{hex:?}");
        }
        let sets = [
            NO_FILTERS,
            Filters {
                blur: 4.,
                ..NO_FILTERS
            },
            Filters {
                brightness: 150.,
                hue: 90.,
                ..NO_FILTERS
            },
            Filters {
                opacity: 50.,
                sepia: 20.,
                invert: 100.,
                ..NO_FILTERS
            },
            Filters {
                blur: 1.,
                brightness: 2.,
                contrast: 3.,
                grayscale: 4.,
                hue: 5.,
                invert: 6.,
                opacity: 7.,
                saturate: 8.,
                sepia: 9.,
            },
        ];
        for (set, want) in sets.iter().zip(filters) {
            assert_eq!(filter_css(set), *want);
        }
        for &(room, zoom) in fits {
            assert_eq!(fit_zoom(room, "0.4"), zoom, "{room}");
        }
        let tabs = |ids: &[&str]| -> Vec<DocumentTab> {
            ids.iter()
                .map(|id| DocumentTab {
                    id: SharedString::from(id.to_string()),
                    name: SharedString::default(),
                })
                .collect()
        };
        let cases: [(&[&str], &str, &str); 5] = [
            (&["poster", "brand", "draft"], "poster", "poster"),
            (&["poster", "brand", "draft"], "draft", "draft"),
            (&["poster", "brand", "draft"], "brand", "poster"),
            (&["poster"], "poster", "poster"),
            (&["poster", "brand", "draft"], "brand", "brand"),
        ];
        for ((ids, active, close), (want_ids, want_active)) in cases.iter().zip(closes) {
            let (next, active) =
                close_tab(&tabs(ids), &SharedString::from(active.to_string()), close);
            let got: Vec<&str> = next.iter().map(|t| t.id.as_ref()).collect();
            assert_eq!(got, *want_ids);
            assert_eq!(active.as_ref(), *want_active);
        }
        assert_eq!(
            transformed("a weekend in salzburg", "capitalize"),
            "A Weekend In Salzburg"
        );
    }
}
