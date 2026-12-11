//! The element tree: every element a frame painted, with what it painted (bounds, colors,
//! opacity, blur, text and its style) and what it declares (id path, role, name), after
//! rune's `--tree`. GPUI records it while a tool asks (fork patch R26).

use gpui::{Bounds, Hsla, PaintedElement, Pixels, Rgba};
use rustryx_primitives::painted_text::PaintedRun;
use serde_json::{Map, Value, json};

/// The text style an element paints text in.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStyle {
    /// The font family as the element names it (a registered font, or GPUI's
    /// `.SystemUIFont`).
    pub family: String,
    /// The font size, in logical pixels.
    pub size: f32,
    /// The weight, 100 to 900.
    pub weight: f32,
    /// The line height, in logical pixels.
    pub line_height: f32,
    /// Italic or oblique.
    pub italic: bool,
}

/// A box shadow.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    /// Its color.
    pub color: Hsla,
    /// Its offset, in logical pixels.
    pub offset: (f32, f32),
    /// Its blur radius.
    pub blur: f32,
    /// Its spread.
    pub spread: f32,
}

/// One painted element.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// Its index in [`Elements::elements`].
    pub index: usize,
    /// The element it painted inside.
    pub parent: Option<usize>,
    /// The elements painted inside it.
    pub children: Vec<usize>,
    /// How many elements it is inside.
    pub depth: usize,
    /// `"div"` (any styled element), `"text"`, `"img"` or `"svg"`.
    pub kind: &'static str,
    /// The ids from the window's root to it (views show as `view-N`), joined by `/`.
    pub path: String,
    /// Its debug selector.
    pub selector: Option<String>,
    /// The role it declares, AccessKit's name for it (`Button`, `TextInput`, …).
    pub role: Option<String>,
    /// The accessible name it declares.
    pub label: Option<String>,
    /// A text element's text.
    pub text: Option<String>,
    /// What an SVG draws or an image shows.
    pub source: Option<String>,
    /// Its layout bounds, in logical pixels, before any transform.
    pub bounds: Bounds<Pixels>,
    /// The part of its bounds not clipped away; `None` when all of it is.
    pub visible: Option<Bounds<Pixels>>,
    /// Its opacity with its ancestors'.
    pub opacity: f32,
    /// Its own opacity, when it sets one.
    pub layer_opacity: Option<f32>,
    /// Its solid background as painted.
    pub fill: Option<Hsla>,
    /// Whether its background is a gradient or a pattern.
    pub gradient: bool,
    /// Its border color, where it has one.
    pub border_color: Option<Hsla>,
    /// Its border widths: top, right, bottom, left.
    pub border_widths: [f32; 4],
    /// Its corner radii: top left, top right, bottom right, bottom left.
    pub radius: [f32; 4],
    /// Its box shadows.
    pub shadows: Vec<Shadow>,
    /// Its own blur.
    pub blur: Option<f32>,
    /// The blur of what is behind it.
    pub backdrop_blur: Option<f32>,
    /// Its text color as painted (a text element's first run, else the inherited one).
    pub color: Hsla,
    /// The text style it paints text in.
    pub text_style: TextStyle,
    /// The pointer is over it.
    pub hovered: bool,
    /// It is pressed.
    pub pressed: bool,
    /// It holds the focus.
    pub focused: bool,
}

/// Every element a frame painted, parents before their children.
#[derive(Clone, Debug, Default)]
pub struct Elements {
    /// The elements in paint order.
    pub elements: Vec<Element>,
}

impl Elements {
    /// The tree of `painted`, leaving out the elements under any path segment `skip`
    /// names (the harness's own overlay), with the `runs` of text components painted
    /// themselves as text elements, each inside the innermost element that holds it.
    pub(crate) fn new(painted: &[PaintedElement], skip: Option<&str>, runs: &[PaintedRun]) -> Self {
        let mut index_of = vec![None; painted.len()];
        let mut elements: Vec<Element> = Vec::new();
        for (source_index, element) in painted.iter().enumerate() {
            let path: Vec<&str> = element
                .path
                .iter()
                .map(|segment| segment.as_ref())
                .collect();
            if skip.is_some_and(|skip| path.contains(&skip)) {
                continue;
            }
            let parent = element.parent.and_then(|parent| index_of[parent]);
            let index = elements.len();
            index_of[source_index] = Some(index);
            let depth = parent.map_or(0, |parent: usize| elements[parent].depth + 1);
            if let Some(parent) = parent {
                elements[parent].children.push(index);
            }
            let visible = element.visible_bounds;
            let px = |pixels: Pixels| f32::from(pixels);
            elements.push(Element {
                index,
                parent,
                children: Vec::new(),
                depth,
                kind: element.kind,
                path: path.join("/"),
                selector: element.selector.as_ref().map(ToString::to_string),
                role: element.role.as_ref().map(ToString::to_string),
                label: element.label.as_ref().map(ToString::to_string),
                text: element.text.as_ref().map(ToString::to_string),
                source: element.source.as_ref().map(ToString::to_string),
                bounds: element.bounds,
                visible: (visible.size.width > Pixels::ZERO && visible.size.height > Pixels::ZERO)
                    .then_some(visible),
                opacity: element.opacity,
                layer_opacity: element.layer_opacity,
                fill: element.background,
                gradient: element.gradient,
                border_color: element.border_color,
                border_widths: [
                    px(element.border_widths.top),
                    px(element.border_widths.right),
                    px(element.border_widths.bottom),
                    px(element.border_widths.left),
                ],
                radius: [
                    px(element.corner_radii.top_left),
                    px(element.corner_radii.top_right),
                    px(element.corner_radii.bottom_right),
                    px(element.corner_radii.bottom_left),
                ],
                shadows: element
                    .shadows
                    .iter()
                    .map(|shadow| Shadow {
                        color: shadow.color,
                        offset: (px(shadow.offset.x), px(shadow.offset.y)),
                        blur: px(shadow.blur_radius),
                        spread: px(shadow.spread_radius),
                    })
                    .collect(),
                blur: element.blur.map(px),
                backdrop_blur: element.backdrop_blur.map(px),
                color: element.text_color,
                text_style: TextStyle {
                    family: element.font_family.to_string(),
                    size: px(element.font_size),
                    weight: element.font_weight,
                    line_height: px(element.line_height),
                    italic: element.italic,
                },
                hovered: element.hovered,
                pressed: element.active,
                focused: element.focused,
            });
        }
        for run in runs {
            let center = run.bounds.center();
            let Some(parent) = elements
                .iter()
                .filter(|element| element.kind != "text" && element.bounds.contains(&center))
                .max_by_key(|element| (element.depth, element.index))
                .map(|element| element.index)
            else {
                continue;
            };
            let index = elements.len();
            let (depth, path, opacity, visible) = {
                let parent = &elements[parent];
                let visible = parent
                    .visible
                    .map(|shown| shown.intersect(&run.bounds))
                    .filter(|shown| {
                        shown.size.width > Pixels::ZERO && shown.size.height > Pixels::ZERO
                    });
                (
                    parent.depth + 1,
                    parent.path.clone(),
                    parent.opacity,
                    visible,
                )
            };
            elements[parent].children.push(index);
            elements.push(Element {
                index,
                parent: Some(parent),
                children: Vec::new(),
                depth,
                kind: "text",
                path,
                selector: None,
                role: None,
                label: None,
                text: Some(run.text.to_string()),
                source: None,
                bounds: run.bounds,
                visible,
                opacity,
                layer_opacity: None,
                fill: None,
                gradient: false,
                border_color: None,
                border_widths: [0.0; 4],
                radius: [0.0; 4],
                shadows: Vec::new(),
                blur: None,
                backdrop_blur: None,
                color: run.color,
                text_style: TextStyle {
                    family: run.font_family.to_string(),
                    size: f32::from(run.font_size),
                    weight: run.font_weight,
                    line_height: f32::from(run.line_height),
                    italic: run.italic,
                },
                hovered: false,
                pressed: false,
                focused: false,
            });
        }
        Elements { elements }
    }

    /// The first element `name` names: its debug selector, its accessible name, its
    /// text, or the last segment of its id path.
    pub fn find(&self, name: &str) -> Option<&Element> {
        let named = |element: &&Element| {
            element.selector.as_deref() == Some(name)
                || element.label.as_deref() == Some(name)
                || element.text.as_deref() == Some(name)
                || element.path.rsplit('/').next() == Some(name)
        };
        let visible = self
            .elements
            .iter()
            .filter(|element| element.visible.is_some() && element.opacity > 0.0)
            .find(named);
        visible.or_else(|| self.elements.iter().find(named))
    }

    /// Every element whose text contains `text`.
    pub fn with_text<'a>(&'a self, text: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.elements
            .iter()
            .filter(move |element| element.text.as_deref().is_some_and(|t| t.contains(text)))
    }

    /// The tree as JSON: `{"elements": [...]}`, each element with only the fields it sets.
    /// Rectangles are `[x, y, width, height]` in logical pixels; colors are `#rrggbbaa`.
    pub fn to_json(&self) -> Value {
        json!({
            "elements": self.elements.iter().map(element_json).collect::<Vec<_>>(),
        })
    }
}

fn rect(bounds: Bounds<Pixels>) -> Value {
    let round = |value: Pixels| (f32::from(value) * 100.0).round() / 100.0;
    json!([
        round(bounds.origin.x),
        round(bounds.origin.y),
        round(bounds.size.width),
        round(bounds.size.height)
    ])
}

/// `#rrggbbaa`.
pub(crate) fn hex(color: Hsla) -> String {
    let rgba = Rgba::from(color);
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        byte(rgba.r),
        byte(rgba.g),
        byte(rgba.b),
        byte(rgba.a)
    )
}

fn element_json(element: &Element) -> Value {
    let mut out = Map::new();
    let mut put = |key: &str, value: Value| {
        out.insert(key.to_string(), value);
    };
    put("index", json!(element.index));
    if let Some(parent) = element.parent {
        put("parent", json!(parent));
    }
    put("kind", json!(element.kind));
    if !element.path.is_empty() {
        put("path", json!(element.path));
    }
    for (key, value) in [
        ("selector", &element.selector),
        ("role", &element.role),
        ("label", &element.label),
        ("text", &element.text),
        ("source", &element.source),
    ] {
        if let Some(value) = value {
            put(key, json!(value));
        }
    }
    put("rect", rect(element.bounds));
    match element.visible {
        Some(visible) if visible != element.bounds => put("visible", rect(visible)),
        Some(_) => {}
        None => put("visible", Value::Null),
    }
    if element.opacity < 1.0 {
        put("opacity", json!(element.opacity));
    }
    if let Some(opacity) = element.layer_opacity {
        put("layerOpacity", json!(opacity));
    }
    if let Some(fill) = element.fill.filter(|fill| fill.a > 0.0) {
        put("fill", json!(hex(fill)));
    }
    if element.gradient {
        put("gradient", json!(true));
    }
    if element.border_widths.iter().any(|width| *width > 0.0) {
        if let Some(color) = element.border_color {
            put("borderColor", json!(hex(color)));
        }
        put("borderWidths", json!(element.border_widths));
    }
    if element.radius.iter().any(|radius| *radius > 0.0) {
        put("radius", json!(element.radius));
    }
    if !element.shadows.is_empty() {
        put(
            "shadows",
            Value::Array(
                element
                    .shadows
                    .iter()
                    .map(|shadow| {
                        json!({
                            "color": hex(shadow.color),
                            "offset": [shadow.offset.0, shadow.offset.1],
                            "blur": shadow.blur,
                            "spread": shadow.spread,
                        })
                    })
                    .collect(),
            ),
        );
    }
    if let Some(blur) = element.blur {
        put("blur", json!(blur));
    }
    if let Some(blur) = element.backdrop_blur {
        put("backdropBlur", json!(blur));
    }
    if matches!(element.kind, "text" | "svg") {
        put("color", json!(hex(element.color)));
    }
    if element.kind == "text" {
        let style = &element.text_style;
        put(
            "textStyle",
            json!({
                "family": style.family,
                "size": style.size,
                "weight": style.weight,
                "lineHeight": (style.line_height * 100.0).round() / 100.0,
                "italic": style.italic,
            }),
        );
    }
    for (key, value) in [
        ("hovered", element.hovered),
        ("pressed", element.pressed),
        ("focused", element.focused),
    ] {
        if value {
            put(key, json!(true));
        }
    }
    Value::Object(out)
}
