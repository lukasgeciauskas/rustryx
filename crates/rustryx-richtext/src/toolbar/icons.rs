//! The toolbar's glyphs (upstream RichTextEditorToolbar.tsx's
//! RICHTEXT_ICON_KEYS and defaultToolbarIcons, and linkForm.tsx's
//! REMOVE_LINK_GLYPH): each control resolves its glyph under a stable
//! `richtext:*` key, the active theme's icon first, then an app's
//! component-icon slot of that key, then the bundled glyph drawn here on
//! upstream's 24-unit grid. Undo and redo point backward and forward in
//! time, so they mirror under RTL whichever glyph draws them.

use gpui::prelude::*;
use gpui::{
    App, Bounds, Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Point, SharedString,
    StrokeOptions, Window, canvas, div, point, px,
};
use rustryx_components::icon::{Icon, IconSource, component_icon};
use rustryx_i18n::use_direction;
use rustryx_theme::current;

/// Upstream RICHTEXT_ICON_KEYS: the icon-registry key of each control's glyph.
/// A theme restyles a glyph by naming its key in its icons.
pub mod richtext_icon_keys {
    /// Bold.
    pub const BOLD: &str = "richtext:bold";
    /// Italic.
    pub const ITALIC: &str = "richtext:italic";
    /// Underline.
    pub const UNDERLINE: &str = "richtext:underline";
    /// Strikethrough.
    pub const STRIKETHROUGH: &str = "richtext:strikethrough";
    /// Inline code.
    pub const CODE: &str = "richtext:code";
    /// Link.
    pub const LINK: &str = "richtext:link";
    /// Paragraph.
    pub const PARAGRAPH: &str = "richtext:paragraph";
    /// Heading 1.
    pub const H1: &str = "richtext:h1";
    /// Heading 2.
    pub const H2: &str = "richtext:h2";
    /// Heading 3.
    pub const H3: &str = "richtext:h3";
    /// Block quote.
    pub const QUOTE: &str = "richtext:quote";
    /// Bulleted list.
    pub const BULLET: &str = "richtext:bullet";
    /// Numbered list.
    pub const NUMBER: &str = "richtext:number";
    /// Undo.
    pub const UNDO: &str = "richtext:undo";
    /// Redo.
    pub const REDO: &str = "richtext:redo";
}

/// Upstream RICHTEXT_ICON_KEYS as (name, key) pairs, in upstream's order.
pub const RICHTEXT_ICON_KEYS: [(&str, &str); 15] = [
    ("bold", richtext_icon_keys::BOLD),
    ("italic", richtext_icon_keys::ITALIC),
    ("underline", richtext_icon_keys::UNDERLINE),
    ("strikethrough", richtext_icon_keys::STRIKETHROUGH),
    ("code", richtext_icon_keys::CODE),
    ("link", richtext_icon_keys::LINK),
    ("paragraph", richtext_icon_keys::PARAGRAPH),
    ("h1", richtext_icon_keys::H1),
    ("h2", richtext_icon_keys::H2),
    ("h3", richtext_icon_keys::H3),
    ("quote", richtext_icon_keys::QUOTE),
    ("bullet", richtext_icon_keys::BULLET),
    ("number", richtext_icon_keys::NUMBER),
    ("undo", richtext_icon_keys::UNDO),
    ("redo", richtext_icon_keys::REDO),
];

/// Upstream ToolbarIconName: a toolbar glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolbarIconName {
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Underline.
    Underline,
    /// Strikethrough.
    Strikethrough,
    /// Inline code.
    Code,
    /// Link.
    Link,
    /// Paragraph.
    Paragraph,
    /// Heading 1.
    H1,
    /// Heading 2.
    H2,
    /// Heading 3.
    H3,
    /// Quote.
    Quote,
    /// Bulleted list.
    Bullet,
    /// Numbered list.
    Number,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
}

impl ToolbarIconName {
    /// The glyph's registry key (RICHTEXT_ICON_KEYS[name]).
    pub fn key(self) -> &'static str {
        use richtext_icon_keys::*;
        match self {
            Self::Bold => BOLD,
            Self::Italic => ITALIC,
            Self::Underline => UNDERLINE,
            Self::Strikethrough => STRIKETHROUGH,
            Self::Code => CODE,
            Self::Link => LINK,
            Self::Paragraph => PARAGRAPH,
            Self::H1 => H1,
            Self::H2 => H2,
            Self::H3 => H3,
            Self::Quote => QUOTE,
            Self::Bullet => BULLET,
            Self::Number => NUMBER,
            Self::Undo => UNDO,
            Self::Redo => REDO,
        }
    }

    /// The bundled glyph (upstream defaultToolbarIcons).
    fn glyph(self) -> Glyph {
        const ROUND: (LineCap, LineJoin) = (LineCap::Round, LineJoin::Round);
        const CAP: (LineCap, LineJoin) = (LineCap::Round, LineJoin::Miter);
        const JOIN: (LineCap, LineJoin) = (LineCap::Butt, LineJoin::Round);
        let strokes =
            |d: &'static [&'static str], (cap, join): (LineCap, LineJoin)| Glyph::Strokes {
                paths: d,
                cap,
                join,
                dots: &[],
                numbers: false,
            };
        match self {
            Self::Bold => strokes(&["M6 4h7a4 4 0 0 1 0 8H6zM6 12h8a4 4 0 0 1 0 8H6z"], JOIN),
            Self::Italic => strokes(&["M10 4h6M8 20h6M14 4l-4 16"], CAP),
            Self::Underline => strokes(&["M6 4v6a6 6 0 0 0 12 0V4M5 21h14"], CAP),
            Self::Strikethrough => strokes(&["M4 12h16M8 6a4 3 0 0 1 8 0M8 16a4 3 0 0 0 8 0"], CAP),
            Self::Code => strokes(&["M9 8l-4 4 4 4M15 8l4 4-4 4"], ROUND),
            Self::Link => strokes(
                &[
                    "M10 13a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1.5 1.5M14 11a5 5 0 0 0-7 0l-3 3a5 5 0 0 0 7 7l1.5-1.5",
                ],
                ROUND,
            ),
            Self::Paragraph => Glyph::Text("¶"),
            Self::H1 => Glyph::Text("H1"),
            Self::H2 => Glyph::Text("H2"),
            Self::H3 => Glyph::Text("H3"),
            Self::Quote => strokes(&["M6 17h3l2-4V7H5v6h3zM15 17h3l2-4V7h-6v6h3z"], JOIN),
            Self::Bullet => Glyph::Strokes {
                paths: &["M9 6h11M9 12h11M9 18h11"],
                cap: LineCap::Round,
                join: LineJoin::Miter,
                dots: &[(4.5, 6.), (4.5, 12.), (4.5, 18.)],
                numbers: false,
            },
            Self::Number => Glyph::Strokes {
                paths: &["M10 6h10M10 12h10M10 18h10"],
                cap: LineCap::Round,
                join: LineJoin::Miter,
                dots: &[],
                numbers: true,
            },
            Self::Undo => strokes(&["M9 7L4 12l5 5M4 12h11a5 5 0 0 1 0 10"], ROUND),
            Self::Redo => strokes(&["M15 7l5 5-5 5M20 12H9a5 5 0 0 0 0 10"], ROUND),
        }
    }
}

/// Upstream REMOVE_LINK_GLYPH's paths: the link form's Remove, fixed
/// component artwork (no shared icon name means "unlink").
pub const REMOVE_LINK_GLYPH: &[&str] =
    &["M18 13l2-2a5 5 0 0 0-7-7l-2 2M6 11l-2 2a5 5 0 0 0 7 7l2-2M8 2v3M2 8h3M16 22v-3M22 16h-3"];

/// A bundled glyph.
#[derive(Clone, Copy)]
enum Glyph {
    /// Stroked paths, with filled dots (r 1.5) and upstream's "1 2 3" labels.
    Strokes {
        paths: &'static [&'static str],
        cap: LineCap,
        join: LineJoin,
        dots: &'static [(f32, f32)],
        numbers: bool,
    },
    /// A short text label (upstream TextGlyph).
    Text(&'static str),
}

/// One SVG path command, absolute.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd {
    Move(f32, f32),
    Line(f32, f32),
    Arc {
        rx: f32,
        ry: f32,
        rotation: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

/// The numbers of a command's arguments, as SVG reads them ("1-1", ".5").
fn numbers(text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b' ' || c == b',' {
            i += 1;
            continue;
        }
        let start = i;
        if c == b'-' || c == b'+' {
            i += 1;
        }
        let mut dot = false;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && !dot)) {
            dot |= bytes[i] == b'.';
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        if let Ok(n) = text[start..i].parse::<f32>() {
            out.push(n);
        }
    }
    out
}

/// A path's d as absolute commands (M, L, H, V, A and Z, either case).
fn parse(d: &str) -> Vec<Cmd> {
    let mut out = Vec::new();
    let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32);
    let starts: Vec<usize> = d
        .char_indices()
        .filter(|(_, c)| c.is_ascii_alphabetic())
        .map(|(i, _)| i)
        .collect();
    for (n, &i) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(d.len());
        let c = d.as_bytes()[i] as char;
        let rel = c.is_ascii_lowercase();
        let body = &d[i + 1..end];
        match c.to_ascii_uppercase() {
            'M' | 'L' => {
                for (k, pair) in numbers(body).chunks(2).enumerate() {
                    if pair.len() < 2 {
                        break;
                    }
                    let (ox, oy) = if rel { (x, y) } else { (0., 0.) };
                    (x, y) = (ox + pair[0], oy + pair[1]);
                    if k == 0 && c.eq_ignore_ascii_case(&'m') {
                        (sx, sy) = (x, y);
                        out.push(Cmd::Move(x, y));
                    } else {
                        out.push(Cmd::Line(x, y));
                    }
                }
            }
            'H' => {
                for v in numbers(body) {
                    x = if rel { x + v } else { v };
                    out.push(Cmd::Line(x, y));
                }
            }
            'V' => {
                for v in numbers(body) {
                    y = if rel { y + v } else { v };
                    out.push(Cmd::Line(x, y));
                }
            }
            'A' => {
                for a in numbers(body).chunks(7).filter(|a| a.len() == 7) {
                    let (ox, oy) = if rel { (x, y) } else { (0., 0.) };
                    (x, y) = (ox + a[5], oy + a[6]);
                    out.push(Cmd::Arc {
                        rx: a[0],
                        ry: a[1],
                        rotation: a[2],
                        large: a[3] != 0.,
                        sweep: a[4] != 0.,
                        x,
                        y,
                    });
                }
            }
            'Z' => {
                (x, y) = (sx, sy);
                out.push(Cmd::Close);
            }
            _ => {}
        }
    }
    out
}

/// What a stroke of a glyph is drawn with.
#[derive(Clone, Copy)]
struct Pen {
    bounds: Bounds<Pixels>,
    color: Hsla,
    mirrored: bool,
    cap: LineCap,
    join: LineJoin,
}

impl Pen {
    fn unit(&self) -> f32 {
        f32::from(self.bounds.size.width) / 24.
    }

    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        let x = if self.mirrored { 24. - x } else { x };
        self.bounds.origin + point(px(x * self.unit()), px(y * self.unit()))
    }
}

/// Strokes upstream's paths (stroke width 2 on the 24 grid) into the pen's
/// bounds.
fn stroke(paths: &[&str], pen: Pen, window: &mut Window) {
    let unit = pen.unit();
    for d in paths {
        let mut b =
            PathBuilder::stroke(px(2. * unit)).with_style(PathStyle::Stroke(StrokeOptions {
                line_width: 2. * unit,
                line_cap: pen.cap,
                line_join: pen.join,
                ..StrokeOptions::default()
            }));
        for command in parse(d) {
            match command {
                Cmd::Move(x, y) => b.move_to(pen.at(x, y)),
                Cmd::Line(x, y) => b.line_to(pen.at(x, y)),
                Cmd::Arc {
                    rx,
                    ry,
                    rotation,
                    large,
                    sweep,
                    x,
                    y,
                } => b.arc_to(
                    point(px(rx * unit), px(ry * unit)),
                    px(rotation),
                    large,
                    sweep != pen.mirrored,
                    pen.at(x, y),
                ),
                Cmd::Close => b.close(),
            }
        }
        if let Ok(path) = b.build() {
            window.paint_path(path, pen.color);
        }
    }
}

/// A filled dot of radius 1.5 on the grid.
fn dot(cx_: f32, cy: f32, pen: Pen, window: &mut Window) {
    let unit = pen.unit();
    let r = 1.5;
    let mut b = PathBuilder::fill();
    b.move_to(pen.at(cx_ - r, cy));
    b.arc_to(
        point(px(r * unit), px(r * unit)),
        px(0.),
        false,
        true,
        pen.at(cx_ + r, cy),
    );
    b.arc_to(
        point(px(r * unit), px(r * unit)),
        px(0.),
        false,
        true,
        pen.at(cx_ - r, cy),
    );
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, pen.color);
    }
}

/// Draws a bundled glyph (16 px, as upstream's SVGs are) in the text color
/// it inherits, mirrored when asked.
fn bundled(glyph: Glyph, mirrored: bool, window: &mut Window, cx: &mut App) -> gpui::AnyElement {
    let theme = current(window, cx);
    let t = theme.tokens();
    let size = px(16.);
    match glyph {
        Glyph::Text(label) => div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .min_w(size)
            .h(size)
            .text_size(t.text.supporting.size)
            .font_weight(t.font.weight.bold)
            .line_height(size)
            .child(SharedString::new_static(label))
            .into_any_element(),
        Glyph::Strokes {
            paths,
            cap,
            join,
            dots,
            numbers,
        } => {
            let color = window.text_style().color;
            let labels = numbers.then(|| {
                // Upstream's <text x="2" y="8|14|20" font-size="6">, the
                // baseline at y: a 6-unit line box ending there.
                let scale = 16. / 24.;
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .text_size(px(6. * scale))
                    .line_height(px(6. * scale))
                    .children([(8., "1"), (14., "2"), (20., "3")].map(|(y, n)| {
                        let x = if mirrored { 24. - 2. - 3.5 } else { 2. };
                        div()
                            .absolute()
                            .left(px(x * scale))
                            .top(px((y - 5.) * scale))
                            .child(SharedString::new_static(n))
                    }))
            });
            div()
                .relative()
                .flex_none()
                .size(size)
                .child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let pen = Pen {
                                bounds,
                                color,
                                mirrored,
                                cap,
                                join,
                            };
                            stroke(paths, pen, window);
                            for &(x, y) in dots {
                                dot(x, y, pen, window);
                            }
                        },
                    )
                    .size_full(),
                )
                .children(labels)
                .into_any_element()
        }
    }
}

/// The component-icon slot state a toolbar glyph is asked for.
const SLOT_STATE: &str = "default";

/// The fallback handed to the component-icon slot, which says the slot left
/// the glyph to the toolbar.
fn bundled_marker() -> IconSource {
    IconSource::Path("richtext:bundled".into())
}

/// A glyph resolved for the active theme (upstream resolveIcon): the theme's
/// icon for its key, then an app's component-icon slot of that key, then the
/// bundled glyph. Undo and redo mirror under RTL (upstream DirectionalGlyph).
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct ToolbarIcon {
    name: ToolbarIconName,
}

impl ToolbarIcon {
    /// The glyph for name.
    pub fn new(name: ToolbarIconName) -> Self {
        ToolbarIcon { name }
    }
}

/// Whether a glyph points along the reading direction.
fn is_directional(name: ToolbarIconName) -> bool {
    matches!(name, ToolbarIconName::Undo | ToolbarIconName::Redo)
}

impl RenderOnce for ToolbarIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let key = self.name.key();
        let mirrored = is_directional(self.name) && use_direction(cx).is_rtl();
        let registered = if theme.theme.icon(key).is_some() {
            Some(Some(IconSource::Named(key.into())))
        } else {
            match component_icon(key, SLOT_STATE, bundled_marker(), cx) {
                Some(source) if source == bundled_marker() => None,
                other => Some(other),
            }
        };
        let kind = match &registered {
            Some(Some(_)) => "icon",
            Some(None) => "hidden",
            None => "bundled",
        };
        let glyph = match registered {
            Some(Some(source)) => {
                let icon = Icon::new(source).into_any_element();
                if mirrored {
                    div()
                        .flex()
                        .flex_none()
                        .scale_xy(-1., 1.)
                        .child(icon)
                        .into_any_element()
                } else {
                    icon
                }
            }
            Some(None) => div().into_any_element(),
            None => bundled(self.name.glyph(), mirrored, window, cx),
        };
        let (selector, detail) = (
            format!("toolbar-glyph-{key}"),
            format!(
                "toolbar-glyph-{kind}{}-{key}",
                if mirrored { "-mirrored" } else { "" }
            ),
        );
        div()
            .flex()
            .flex_none()
            .items_center()
            .debug_selector(move || selector)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .debug_selector(move || detail)
                    .child(glyph),
            )
    }
}

/// Upstream REMOVE_LINK_GLYPH, drawn.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct RemoveLinkGlyph;

impl RenderOnce for RemoveLinkGlyph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        bundled(
            Glyph::Strokes {
                paths: REMOVE_LINK_GLYPH,
                cap: LineCap::Round,
                join: LineJoin::Round,
                dots: &[],
                numbers: false,
            },
            false,
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_upstreams_paths() {
        let bold = parse("M6 4h7a4 4 0 0 1 0 8H6zM6 12h8a4 4 0 0 1 0 8H6z");
        assert_eq!(bold[0], Cmd::Move(6., 4.));
        assert_eq!(bold[1], Cmd::Line(13., 4.));
        assert_eq!(
            bold[2],
            Cmd::Arc {
                rx: 4.,
                ry: 4.,
                rotation: 0.,
                large: false,
                sweep: true,
                x: 13.,
                y: 12.
            }
        );
        assert_eq!(bold[4], Cmd::Close);
        assert_eq!(bold[5], Cmd::Move(6., 12.));
        let code = parse("M9 8l-4 4 4 4M15 8l4 4-4 4");
        assert_eq!(
            &code[..3],
            &[Cmd::Move(9., 8.), Cmd::Line(5., 12.), Cmd::Line(9., 16.)]
        );
        let link = parse("M10 13a5 5 0 0 0 7 0l3-3a5 5 0 0 0-7-7l-1.5 1.5");
        assert_eq!(link.last(), Some(&Cmd::Line(11.5, 4.5)));
    }

    #[test]
    fn every_key_is_namespaced_and_the_form_adds_none() {
        assert!(
            RICHTEXT_ICON_KEYS
                .iter()
                .all(|(_, k)| k.starts_with("richtext:"))
        );
        for name in ["applyLink", "removeLink", "cancel"] {
            assert!(!RICHTEXT_ICON_KEYS.iter().any(|(n, _)| *n == name));
        }
    }
}
