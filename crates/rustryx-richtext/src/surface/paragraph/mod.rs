//! The rich paragraph: a paragraph's inline runs laid out and drawn (mixed
//! fonts, sizes, weights, italics, colors, highlight backgrounds, decorations,
//! the inline code chip, sub and superscript shifts, inline boxes), or a code
//! block's lines, wrapping as core draws them, with the geometry an editor
//! needs read back after layout.
//!
//! - [RichParagraph] is the element. The caller gives it, in the paragraph's
//!   own offsets, an optional selection, a caret (it blinks as the text fields'
//!   caret does: solid for half a second after each change, then every half
//!   second, never under reduced motion) and an IME composition range to
//!   underline.
//! - [ParagraphRegistry] collects each paragraph's bounds and
//!   [ParagraphLayout] during prepaint, by its [NodeId], for mouse hit testing
//!   and motion across blocks after a frame.
//! - Links navigate in a read surface (a tab stop each, Enter or a click opens
//!   them through the link handler) and are inert in an editor, which hit
//!   tests them itself ([ParagraphLayout::link_at]). A disabled link never
//!   navigates and takes no tab stop.
//! - Each run is exposed to assistive technology with its semantics
//!   ([crate::surface::semantics]), a link as a link. The paragraph's text is
//!   reported to GPUI as painted text (fork patch R41), so `Window::text_content`
//!   reads it; where the runs' stand-ins expose it, it is hidden from assistive
//!   technology, which would read it twice, and a code block's text is exposed as
//!   text nodes.
//!
//! The line breaking follows core's inline text flow (`rustryx_components::text`,
//! itself adapted from GPUI's text layout) so the same paragraph breaks into the
//! same lines; code follows GPUI's `StyledText` wrapping (Apache-2.0, Copyright
//! Zed Industries), as core CodeBlock's lines do. The caret's blink and its
//! painting follow `rustryx_primitives::editing`'s element, adapted from GPUI's
//! `examples/input.rs` (Apache-2.0, Copyright Zed Industries).
//!
//! GPUI shapes and draws each run in logical order: it does no bidirectional
//! reordering (UAX #9), so a right-to-left run is aligned and laid out on its
//! block's side but its glyphs keep the order the platform's shaper gives one
//! run, and a run of the other direction inside a line is not moved.

pub mod layout;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::panic::Location;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AvailableSpace, BorderStyle, Bounds, ClickEvent, CursorStyle, DispatchPhase,
    Element, ElementId, FocusHandle, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, InteractiveElement as _, IntoElement as _, LayoutId, MouseButton,
    MouseClickEvent, MouseDownEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Role,
    SharedString, StatefulInteractiveElement as _, Style, Styled as _, TextAlign, TextStyle,
    TextStyleRefinement, Window, accesskit, canvas, div, fill, point, px, quad, size,
    transparent_black,
};
use rustryx_syntax::TokenLine;
use web_time::Instant;

use super::semantics::RunSemantics;
use super::tree::{Inline, NodeId};
pub use layout::{Affinity, CaretPosition, LineInfo, LinkSpan, OBJECT, ParagraphLayout};
use layout::{CodeLines, Content, FragmentKind, ItemKind, Lines, Prepared};

/// The caret blinks this often, after holding solid as long after a change
/// (the text fields' rule).
pub const CARET_BLINK: Duration = Duration::from_millis(500);
/// The caret's width.
pub const CARET_WIDTH: Pixels = px(1.5);

/// A caret the caller draws in a paragraph.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    /// Its byte offset in the paragraph's text.
    pub offset: usize,
    /// Which line an offset at a soft wrap sits on.
    pub affinity: Affinity,
    /// Its color.
    pub color: Hsla,
    /// When the text or the caret last changed: the caret holds solid for a
    /// blink after it. `None` blinks from the start.
    pub since: Option<Instant>,
}

/// What a paragraph's links do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkBehavior {
    /// A read surface's: each link is a tab stop, and a click or Enter opens it.
    #[default]
    Navigate,
    /// An editor's: links are text; the editor hit tests them itself.
    Inert,
}

type LinkClickFn = Rc<dyn Fn(&LinkSpan, &ClickEvent, &mut Window, &mut App)>;

/// A paragraph's place on screen after a frame, and its layout.
#[derive(Clone, Debug)]
pub struct ParagraphGeometry {
    /// Its bounds in the window.
    pub bounds: Bounds<Pixels>,
    /// Its lines and their geometry.
    pub layout: Rc<ParagraphLayout>,
}

impl ParagraphGeometry {
    fn local(&self, point: Point<Pixels>) -> Point<Pixels> {
        point - self.bounds.origin
    }

    /// The offset closest to a window point, and its side of a soft wrap.
    pub fn offset_for_point(&self, point: Point<Pixels>) -> (usize, Affinity) {
        self.layout.offset_for_position(self.local(point))
    }

    /// The caret's rectangle for `offset`, in the window.
    pub fn caret_bounds(&self, offset: usize, affinity: Affinity) -> Bounds<Pixels> {
        let at = self.layout.position_for_offset(offset, affinity);
        Bounds::new(
            self.bounds.origin + point(at.x, at.top),
            size(CARET_WIDTH, at.height),
        )
    }

    /// The selection's rectangles for `range`, in the window.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.layout
            .selection_rects(range)
            .into_iter()
            .map(|b| Bounds::new(b.origin + self.bounds.origin, b.size))
            .collect()
    }

    /// The link under a window point.
    pub fn link_at(&self, point: Point<Pixels>) -> Option<&LinkSpan> {
        self.layout.link_at(self.local(point))
    }

    /// Whether a window point is inside the paragraph.
    pub fn contains(&self, point: &Point<Pixels>) -> bool {
        self.bounds.contains(point)
    }
}

/// The paragraphs drawn in a frame, by their node: filled during prepaint, read
/// after it. Clone it to share; [ParagraphRegistry::clear] it before a frame
/// that may draw fewer paragraphs.
#[derive(Clone, Default)]
pub struct ParagraphRegistry(Rc<RefCell<RegistryInner>>);

#[derive(Default)]
struct RegistryInner {
    paragraphs: HashMap<NodeId, ParagraphGeometry>,
    blocks: HashMap<NodeId, Bounds<Pixels>>,
    scrolls: HashMap<NodeId, gpui::ScrollHandle>,
}

impl ParagraphRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// The paragraph `id`'s geometry from the last frame that drew it.
    pub fn get(&self, id: NodeId) -> Option<ParagraphGeometry> {
        self.0.borrow().paragraphs.get(&id).cloned()
    }

    /// A block's bounds in the window from the last frame that drew it (every
    /// block a [crate::surface::DocumentSurface] draws: rules, code frames,
    /// tables and atomic blocks too).
    pub fn block_bounds(&self, id: NodeId) -> Option<Bounds<Pixels>> {
        self.0.borrow().blocks.get(&id).copied()
    }

    /// Records a block's bounds.
    pub fn insert_block(&self, id: NodeId, bounds: Bounds<Pixels>) {
        self.0.borrow_mut().blocks.insert(id, bounds);
    }

    /// A table's sideways scroll region, from the last frame that drew it.
    pub fn table_scroll(&self, id: NodeId) -> Option<gpui::ScrollHandle> {
        self.0.borrow().scrolls.get(&id).cloned()
    }

    /// Records a table's scroll region.
    pub fn insert_table_scroll(&self, id: NodeId, handle: gpui::ScrollHandle) {
        self.0.borrow_mut().scrolls.insert(id, handle);
    }

    /// Every paragraph's geometry, top to bottom on screen.
    pub fn all(&self) -> Vec<(NodeId, ParagraphGeometry)> {
        let mut all: Vec<_> = self
            .0
            .borrow()
            .paragraphs
            .iter()
            .map(|(id, g)| (*id, g.clone()))
            .collect();
        all.sort_by(|a, b| {
            a.1.bounds
                .top()
                .partial_cmp(&b.1.bounds.top())
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(
                    a.1.bounds
                        .left()
                        .partial_cmp(&b.1.bounds.left())
                        .unwrap_or(std::cmp::Ordering::Equal),
                )
        });
        all
    }

    /// The paragraph under a window point, else the nearest one on its line of
    /// sight (the closest by vertical distance).
    pub fn hit(&self, point: Point<Pixels>) -> Option<(NodeId, ParagraphGeometry)> {
        let all = self.all();
        if let Some(found) = all.iter().find(|(_, g)| g.bounds.contains(&point)) {
            return Some(found.clone());
        }
        all.into_iter().min_by(|a, b| {
            let d = |g: &ParagraphGeometry| {
                let b = g.bounds;
                let dy = if point.y < b.top() {
                    b.top() - point.y
                } else if point.y > b.bottom() {
                    point.y - b.bottom()
                } else {
                    px(0.)
                };
                let dx = if point.x < b.left() {
                    b.left() - point.x
                } else if point.x > b.right() {
                    point.x - b.right()
                } else {
                    px(0.)
                };
                (dy, dx)
            };
            let (ay, ax) = d(&a.1);
            let (by, bx) = d(&b.1);
            ay.partial_cmp(&by)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(ax.partial_cmp(&bx).unwrap_or(std::cmp::Ordering::Equal))
        })
    }

    /// Forgets every paragraph.
    pub fn clear(&self) {
        let mut inner = self.0.borrow_mut();
        inner.paragraphs.clear();
        inner.blocks.clear();
        inner.scrolls.clear();
    }

    fn insert(&self, id: NodeId, geometry: ParagraphGeometry) {
        self.0.borrow_mut().paragraphs.insert(id, geometry);
    }
}

/// What a paragraph draws.
#[derive(Clone)]
enum Source {
    Prose(Rc<[Inline]>),
    Code {
        text: SharedString,
        tokens: Rc<Vec<TokenLine>>,
    },
}

/// The rich paragraph element. See the module docs.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
pub struct RichParagraph {
    element_id: ElementId,
    node: NodeId,
    source: Source,
    role: Option<Role>,
    level: Option<usize>,
    label: Option<SharedString>,
    selection: Option<(Range<usize>, Hsla)>,
    caret: Option<Caret>,
    marked: Option<Range<usize>>,
    registry: Option<ParagraphRegistry>,
    links: LinkBehavior,
    on_link_click: Option<LinkClickFn>,
    semantics: bool,
}

impl RichParagraph {
    /// A paragraph of `inlines`, drawn in the text style around it.
    pub fn new(
        id: impl Into<ElementId>,
        node: impl Into<NodeId>,
        inlines: impl Into<Rc<[Inline]>>,
    ) -> Self {
        RichParagraph {
            element_id: id.into(),
            node: node.into(),
            source: Source::Prose(inlines.into()),
            role: Some(Role::Paragraph),
            level: None,
            label: None,
            selection: None,
            caret: None,
            marked: None,
            registry: None,
            links: LinkBehavior::Navigate,
            on_link_click: None,
            semantics: true,
        }
    }

    /// A code block's lines: `text` (lines separated by `\n`) with each line's
    /// tokens, in the text style around it, each token in its syntax color.
    pub fn code(
        id: impl Into<ElementId>,
        node: impl Into<NodeId>,
        text: impl Into<SharedString>,
        tokens: Rc<Vec<TokenLine>>,
    ) -> Self {
        RichParagraph {
            source: Source::Code {
                text: text.into(),
                tokens,
            },
            role: None,
            ..RichParagraph::new(id, node, Vec::new())
        }
    }

    /// Its accessibility role (a paragraph by default; `None` for none).
    pub fn role(mut self, role: Option<Role>) -> Self {
        self.role = role;
        self
    }

    /// A heading's level, exposed with the heading role.
    pub fn heading_level(mut self, level: usize) -> Self {
        self.role = Some(Role::Heading);
        self.level = Some(level);
        self
    }

    /// Its accessible name.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// A selection to paint behind the text, in the paragraph's offsets.
    pub fn selection(mut self, range: Range<usize>, color: Hsla) -> Self {
        self.selection = Some((range, color));
        self
    }

    /// A caret to draw.
    pub fn caret(mut self, caret: Caret) -> Self {
        self.caret = Some(caret);
        self
    }

    /// An IME composition to underline, in the paragraph's offsets.
    pub fn marked(mut self, range: Range<usize>) -> Self {
        self.marked = Some(range);
        self
    }

    /// Where to record its geometry each frame.
    pub fn registry(mut self, registry: &ParagraphRegistry) -> Self {
        self.registry = Some(registry.clone());
        self
    }

    /// What its links do.
    pub fn links(mut self, behavior: LinkBehavior) -> Self {
        self.links = behavior;
        self
    }

    /// Called when a navigating link is activated, in place of the link
    /// handler's navigation.
    pub fn on_link_click(
        mut self,
        f: impl Fn(&LinkSpan, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_link_click = Some(Rc::new(f));
        self
    }

    /// Whether its runs join the accessibility tree (on by default; an editor
    /// that exposes its own text model turns it off).
    pub fn semantics(mut self, on: bool) -> Self {
        self.semantics = on;
        self
    }
}

/// The code a code paragraph measures, with its last lines.
struct CodeMeasure {
    text: SharedString,
    tokens: Rc<Vec<TokenLine>>,
    colors: rustryx_components::syntax_theme::SyntaxColors,
    style: TextStyle,
    rem: Pixels,
    last: RefCell<Option<(Option<Pixels>, Rc<CodeLines>)>>,
}

impl CodeMeasure {
    fn lines(&self, wrap_width: Option<Pixels>, window: &Window) -> Rc<CodeLines> {
        if let Some((w, lines)) = self.last.borrow().as_ref()
            && *w == wrap_width
        {
            return lines.clone();
        }
        let colors = self.colors;
        let lines = Rc::new(layout::lay_out_code(
            &self.text,
            &self.tokens,
            &move |ty| colors.token(ty),
            &self.style,
            self.rem,
            wrap_width,
            window,
        ));
        *self.last.borrow_mut() = Some((wrap_width, lines.clone()));
        lines
    }
}

/// What a paragraph keeps from layout to prepaint.
pub struct ParagraphFrame {
    prose: Option<Rc<Prepared>>,
    code: Option<Rc<CodeMeasure>>,
    boxes: Vec<AnyElement>,
    align: TextAlign,
    text_color: Hsla,
}

/// One link's hit areas and focus.
struct LinkHit {
    link: usize,
    bounds: Vec<Bounds<Pixels>>,
    hitboxes: Vec<Hitbox>,
    focus: Option<FocusHandle>,
}

/// What a paragraph keeps from prepaint to paint.
pub struct ParagraphPaint {
    layout: Rc<ParagraphLayout>,
    /// Reports the paragraph's text (fork patch R41); hidden from assistive technology
    /// where the stand-ins below expose it.
    text_record: Option<AnyElement>,
    proxies: Vec<AnyElement>,
    links: Vec<LinkHit>,
    caret: Option<Bounds<Pixels>>,
}

/// A piece of the paragraph's accessibility: runs that read alike, a link, or a
/// box (which is its own element).
enum A11yPiece {
    Runs {
        range: Range<usize>,
        semantics: RunSemantics,
    },
    Link(usize),
}

impl RichParagraph {
    fn pieces(content: &Content) -> Vec<A11yPiece> {
        let mut pieces: Vec<A11yPiece> = Vec::new();
        for item in &content.items {
            if let Some(link) = item.link {
                if !matches!(pieces.last(), Some(A11yPiece::Link(l)) if *l == link) {
                    pieces.push(A11yPiece::Link(link));
                }
                continue;
            }
            match item.kind {
                ItemKind::Text | ItemKind::Chip | ItemKind::Tab => {
                    let semantics = RunSemantics::of(item.format);
                    if let Some(A11yPiece::Runs {
                        range,
                        semantics: last,
                    }) = pieces.last_mut()
                        && *last == semantics
                        && range.end == item.range.start
                    {
                        range.end = item.range.end;
                        continue;
                    }
                    pieces.push(A11yPiece::Runs {
                        range: item.range.clone(),
                        semantics,
                    });
                }
                ItemKind::Break | ItemKind::Box(_) => {}
            }
        }
        pieces
    }
}

impl Element for RichParagraph {
    type RequestLayoutState = ParagraphFrame;
    type PrepaintState = ParagraphPaint;

    fn id(&self) -> Option<ElementId> {
        Some(self.element_id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<Role> {
        self.role
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        if let Some(level) = self.level {
            node.set_level(level);
        }
        if let Some(label) = &self.label {
            node.set_label(label.to_string());
        }
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ParagraphFrame) {
        let base = window.text_style();
        let rem = window.rem_size();
        let align = base.text_align;
        let text_color = base.color;
        match &self.source {
            Source::Code { text, tokens } => {
                let measure = Rc::new(CodeMeasure {
                    text: text.clone(),
                    tokens: tokens.clone(),
                    colors: rustryx_components::syntax_theme::syntax_colors(window, cx),
                    style: base.clone(),
                    rem,
                    last: RefCell::new(None),
                });
                let m = measure.clone();
                let nowrap = base.white_space == gpui::WhiteSpace::Nowrap;
                let layout_id = window.request_measured_layout(
                    Style::default(),
                    move |known, available, window, _| {
                        // GPUI's text element: wrap at the width it knows, else not at all.
                        let wrap = if nowrap {
                            None
                        } else {
                            known.width.or(match available.width {
                                AvailableSpace::Definite(w) => Some(w),
                                _ => None,
                            })
                        };
                        let lines = m.lines(wrap, window);
                        size(
                            known.width.unwrap_or(lines.width),
                            lines.height.max(lines.line_height),
                        )
                    },
                );
                (
                    layout_id,
                    ParagraphFrame {
                        prose: None,
                        code: Some(measure),
                        boxes: Vec::new(),
                        align,
                        text_color,
                    },
                )
            }
            Source::Prose(inlines) => {
                let theme = rustryx_theme::current(window, cx);
                let content = Content::build(inlines, base.clone(), &theme, rem);
                // Each box at its max-content size, in the style around it (core's
                // inline boxes).
                let mut boxes = Vec::with_capacity(content.boxes.len());
                let mut sizes = Vec::with_capacity(content.boxes.len());
                for (index, b) in content.boxes.iter().enumerate() {
                    let refinement = content
                        .items
                        .iter()
                        .find(|i| i.kind == ItemKind::Box(index))
                        .map(|i| i.refinement.clone())
                        .unwrap_or_default();
                    let mut element = div().child((b.render)(window, cx)).into_any_element();
                    let measured = window.with_text_style(Some(refinement), |window| {
                        element.layout_as_root(
                            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                            window,
                            cx,
                        )
                    });
                    boxes.push(element);
                    sizes.push(measured);
                }
                let prepared = Rc::new(Prepared::new(content, sizes, window));
                let measure = prepared.clone();
                let layout_id = window.request_measured_layout(
                    Style::default(),
                    move |known, available, window, _| {
                        let min_content =
                            known.width.is_none() && available.width == AvailableSpace::MinContent;
                        let width = if min_content {
                            Some(px(0.))
                        } else {
                            known.width.or(match available.width {
                                AvailableSpace::Definite(w) => Some(w),
                                _ => None,
                            })
                        };
                        let lines = measure.lines(width, !min_content, window);
                        size(known.width.unwrap_or(lines.width), lines.height)
                    },
                );
                // The first baseline, for baseline alignment (core's flow does the same).
                let first = prepared
                    .lines(None, true, window)
                    .lines
                    .first()
                    .map(|l| l.baseline);
                if let Some(baseline) = first {
                    window.set_layout_baseline(layout_id, baseline);
                }
                (
                    layout_id,
                    ParagraphFrame {
                        prose: Some(prepared),
                        code: None,
                        boxes,
                        align,
                        text_color,
                    },
                )
            }
        }
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        frame: &mut ParagraphFrame,
        window: &mut Window,
        cx: &mut App,
    ) -> ParagraphPaint {
        let layout = if let Some(prepared) = &frame.prose {
            let lines = prepared.lines(Some(bounds.size.width), true, window);
            ParagraphLayout::prose(lines, prepared, bounds.size.width, frame.align, window)
        } else if let Some(code) = &frame.code {
            let nowrap = code.style.white_space == gpui::WhiteSpace::Nowrap;
            let lines = code.lines((!nowrap).then_some(bounds.size.width), window);
            let space = window
                .text_system()
                .shape_line(
                    " ".into(),
                    code.style.font_size.to_pixels(code.rem),
                    &[code.style.to_run(1)],
                    None,
                )
                .width;
            ParagraphLayout::code(lines, code.text.clone(), bounds.size.width, space)
        } else {
            unreachable!("a paragraph is prose or code")
        };
        let layout = Rc::new(layout);
        if let Some(registry) = &self.registry {
            registry.insert(
                self.node,
                ParagraphGeometry {
                    bounds,
                    layout: layout.clone(),
                },
            );
        }

        // Boxes and accessibility pieces, in document order.
        let mut proxies = Vec::new();
        let mut links = Vec::new();
        if let (Some(prepared), Lines::Prose(lines)) = (&frame.prose, &layout.lines) {
            let content = &prepared.content;
            let mut box_origins: Vec<Option<Point<Pixels>>> = vec![None; frame.boxes.len()];
            for (l, line) in lines.lines.iter().enumerate() {
                let dx = layout.offsets[l];
                for f in &line.fragments {
                    if let FragmentKind::Box { index, above } = &f.kind {
                        box_origins[*index] = Some(
                            bounds.origin + point(dx + f.x, line.top + line.baseline - *above),
                        );
                    }
                }
            }
            let pieces = if self.semantics {
                RichParagraph::pieces(content)
            } else {
                Vec::new()
            };
            // Boxes take their place among the pieces by their offset.
            let mut order: Vec<(usize, Option<usize>, Option<usize>)> = pieces
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let start = match p {
                        A11yPiece::Runs { range, .. } => range.start,
                        A11yPiece::Link(l) => content.links[*l].range.start,
                    };
                    (start, Some(i), None)
                })
                .collect();
            // Every box is prepainted; one inside a link comes after the link.
            for item in &content.items {
                if let ItemKind::Box(b) = item.kind {
                    order.push((item.range.start, None, Some(b)));
                }
            }
            order.sort_by_key(|(start, piece, _)| (*start, piece.is_none()));
            for (_, piece, boxed) in order {
                if let Some(b) = boxed {
                    if let Some(origin) = box_origins[b] {
                        let refinement = content
                            .items
                            .iter()
                            .find(|i| i.kind == ItemKind::Box(b))
                            .map(|i| i.refinement.clone())
                            .unwrap_or_default();
                        let element = &mut frame.boxes[b];
                        window.with_text_style(Some(refinement), |window| {
                            element.prepaint_at(origin, window, cx)
                        });
                    }
                    continue;
                }
                let Some(piece) = piece else { continue };
                let (range, mut proxy) = match &pieces[piece] {
                    A11yPiece::Runs { range, semantics } => {
                        let text = visible_text(&content.text[range.clone()]);
                        let node = semantics.text_node(&text);
                        let proxy = div()
                            .id(ElementId::NamedInteger(
                                format!("{}-run", self.element_id).into(),
                                range.start as u64,
                            ))
                            .role(match semantics.role() {
                                Role::TextRun => Role::Label,
                                role => role,
                            })
                            .aria_label(text)
                            .a11y_synthetic_children(move |builder| {
                                let id = builder.synthetic_node_id(0);
                                builder.push_child(id, node);
                            });
                        (range.clone(), proxy)
                    }
                    A11yPiece::Link(l) => {
                        let span = &content.links[*l];
                        let link_id = ElementId::NamedInteger(
                            format!("{}-link", self.element_id).into(),
                            *l as u64,
                        );
                        let text = visible_text(&content.text[span.range.clone()]);
                        let mut proxy = div().id(link_id.clone()).role(Role::Link).aria_label(text);
                        if let Some(title) = &span.title {
                            proxy = proxy.aria_description(title.clone());
                        }
                        let navigate = self.links == LinkBehavior::Navigate && !span.disabled;
                        let focus = navigate
                            .then(|| rustryx_primitives::control_focus(&link_id, window, cx));
                        if span.disabled {
                            proxy = proxy.aria_disabled(true);
                        }
                        if let Some(focus) = &focus {
                            let activate = activation(span.clone(), self.on_link_click.clone(), cx);
                            proxy = proxy.track_focus(focus).on_click(move |event, window, cx| {
                                // The fragments take the pointer; this, the keyboard.
                                if event.is_keyboard() {
                                    activate(event, window, cx);
                                }
                            });
                        }
                        let rects = layout.range_bounds(span.range.clone());
                        let hit_bounds: Vec<Bounds<Pixels>> = rects
                            .iter()
                            .map(|b| Bounds::new(b.origin + bounds.origin, b.size))
                            .collect();
                        links.push(LinkHit {
                            link: *l,
                            bounds: hit_bounds,
                            hitboxes: Vec::new(),
                            focus,
                        });
                        (span.range.clone(), proxy)
                    }
                };
                let rect = layout
                    .range_bounds(range.clone())
                    .first()
                    .copied()
                    .unwrap_or_else(|| {
                        let at = layout.position_for_offset(range.start, Affinity::Downstream);
                        Bounds::new(point(at.x, at.top), size(px(1.), at.height))
                    });
                proxy = proxy.w(rect.size.width).h(rect.size.height);
                let mut proxy = proxy.into_any_element();
                proxy.layout_as_root(rect.size.map(AvailableSpace::Definite), window, cx);
                proxy.prepaint_at(bounds.origin + rect.origin, window, cx);
                proxies.push(proxy);
            }
        }
        // The fragments' hitboxes over the stand-ins, for the pointer.
        for hit in &mut links {
            let navigates = hit.focus.is_some();
            if navigates {
                hit.hitboxes = hit
                    .bounds
                    .iter()
                    .map(|b| window.insert_hitbox(*b, HitboxBehavior::Normal))
                    .collect();
            }
        }

        // The paragraph's text for `text_content` and names (fork patch R41), its boxes'
        // left to them. Where stand-ins expose its runs and links to assistive
        // technology, the text is hidden from it, so it is not read twice.
        let text: SharedString = match (&frame.prose, &frame.code) {
            (Some(prepared), _) => prepared
                .content
                .text
                .chars()
                .filter(|c| *c != OBJECT)
                .collect::<String>()
                .into(),
            (None, Some(code)) => code.text.clone(),
            (None, None) => SharedString::default(),
        };
        let text_record = (!text.trim().is_empty()).then(|| {
            let mut record = div()
                .aria_hidden(!proxies.is_empty())
                .child(canvas(
                    |_, _, _| {},
                    move |_, _, window, _| window.record_text_content(text, bounds),
                ))
                .into_any_element();
            record.layout_as_root(
                size(px(0.), px(0.)).map(AvailableSpace::Definite),
                window,
                cx,
            );
            record.prepaint_at(bounds.origin, window, cx);
            record
        });

        let caret = self.caret.map(|caret| {
            let at = layout.position_for_offset(caret.offset, caret.affinity);
            Bounds::new(
                bounds.origin + point(at.x, at.top),
                size(CARET_WIDTH, at.height),
            )
        });
        ParagraphPaint {
            layout,
            text_record,
            proxies,
            links,
            caret,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        frame: &mut ParagraphFrame,
        paint: &mut ParagraphPaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = paint.layout.clone();
        // The selection, behind the text. Forced colors paint it in Highlight (the
        // browser's `::selection` there); as a fill it would be forced to Canvas.
        if let Some((range, color)) = &self.selection {
            let color = window
                .forced_colors()
                .map_or(*color, |palette| palette.get(gpui::SystemColor::Highlight));
            window.with_forced_color_adjust(gpui::ForcedColorAdjust::None, |window| {
                for rect in layout.selection_rects(range.clone()) {
                    window.paint_quad(fill(
                        Bounds::new(rect.origin + bounds.origin, rect.size),
                        color,
                    ));
                }
            });
        }
        match &layout.lines {
            Lines::Prose(lines) => {
                let prepared = frame.prose.as_ref().expect("prose has its content");
                let chip = &prepared.content.chip;
                for (l, line) in lines.lines.iter().enumerate() {
                    let dx = layout.offsets[l];
                    for f in &line.fragments {
                        match &f.kind {
                            FragmentKind::Text {
                                shaped,
                                line_height,
                                baseline,
                            } => {
                                let origin = bounds.origin
                                    + point(dx + f.x, line.top + line.baseline - *baseline);
                                shaped
                                    .paint_background(
                                        origin,
                                        *line_height,
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    )
                                    .ok();
                                shaped
                                    .paint(origin, *line_height, TextAlign::Left, None, window, cx)
                                    .ok();
                            }
                            FragmentKind::Chip {
                                shaped,
                                line_height,
                                above,
                                height,
                            } => {
                                let origin = bounds.origin
                                    + point(dx + f.x, line.top + line.baseline - *above);
                                if let Some(background) = chip.background {
                                    window.paint_quad(
                                        fill(
                                            Bounds::new(origin, size(f.width, *height)),
                                            background,
                                        )
                                        .corner_radii(chip.radius),
                                    );
                                }
                                let text_origin = origin + point(chip.padding_x, chip.padding_y);
                                shaped
                                    .paint(
                                        text_origin,
                                        *line_height,
                                        TextAlign::Left,
                                        None,
                                        window,
                                        cx,
                                    )
                                    .ok();
                            }
                            FragmentKind::Box { .. } | FragmentKind::Tab => {}
                        }
                    }
                }
                for element in &mut frame.boxes {
                    element.paint(window, cx);
                }
            }
            Lines::Code(code) => {
                for line in &code.lines {
                    let origin = bounds.origin + point(px(0.), line.top);
                    line.wrapped
                        .paint_background(
                            origin,
                            code.line_height,
                            line.align,
                            Some(bounds),
                            window,
                            cx,
                        )
                        .ok();
                    line.wrapped
                        .paint(
                            origin,
                            code.line_height,
                            line.align,
                            Some(bounds),
                            window,
                            cx,
                        )
                        .ok();
                }
            }
        }
        if let Some(record) = &mut paint.text_record {
            record.paint(window, cx);
        }
        for proxy in &mut paint.proxies {
            proxy.paint(window, cx);
        }
        // The IME composition, underlined as platform fields do.
        if let Some(marked) = &self.marked {
            // In the text's color, forced colors' included (a fill would turn Canvas).
            let color = window.forced_color(gpui::ForcedColorProperty::Text, frame.text_color);
            window.with_forced_color_adjust(gpui::ForcedColorAdjust::None, |window| {
                for rect in layout.range_bounds(marked.clone()) {
                    let info_bottom = rect.bottom();
                    window.paint_quad(fill(
                        Bounds::new(
                            bounds.origin + point(rect.left(), info_bottom - px(2.)),
                            size(rect.size.width, px(1.)),
                        ),
                        color,
                    ));
                }
            });
        }
        self.paint_links(paint, window, cx);
        // The caret: solid for a moment after each change, then blinking (never
        // under reduced motion).
        if let (Some(caret), Some(rect)) = (self.caret, paint.caret) {
            let reduced = rustryx_primitives::prefers_reduced_motion(cx);
            let now = cx.background_executor().now();
            let elapsed = caret
                .since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
            let phase = elapsed.as_millis() / CARET_BLINK.as_millis();
            if reduced || phase.is_multiple_of(2) {
                // `caret-color: auto` follows the text, forced colors' included.
                let color = window.forced_color(gpui::ForcedColorProperty::Text, caret.color);
                window.with_forced_color_adjust(gpui::ForcedColorAdjust::None, |window| {
                    window.paint_quad(fill(rect, color))
                });
            }
            if !reduced {
                let wait = CARET_BLINK
                    - Duration::from_millis((elapsed.as_millis() % CARET_BLINK.as_millis()) as u64);
                let scheduled = window.use_keyed_state(
                    ElementId::Name(format!("{}-caret-blink", self.element_id).into()),
                    cx,
                    |_, _| false,
                );
                if !*scheduled.read(cx) {
                    scheduled.update(cx, |s, _| *s = true);
                    window
                        .spawn(cx, async move |cx| {
                            cx.background_executor().timer(wait).await;
                            cx.update(|window, cx| {
                                scheduled.update(cx, |s, _| *s = false);
                                window.refresh();
                            })
                            .ok();
                        })
                        .detach();
                }
            }
        }
    }
}

impl RichParagraph {
    /// Each navigating link's focus ring, cursor and pointer activation.
    fn paint_links(&self, paint: &mut ParagraphPaint, window: &mut Window, cx: &mut App) {
        let theme = rustryx_theme::current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        for hit in &paint.links {
            let Some(focus) = &hit.focus else { continue };
            if rustryx_primitives::is_focus_visible(focus, window) {
                let width = t.focus.outline_width.to_pixels(rem);
                let grow = width + t.focus.outline_offset.to_pixels(rem);
                for b in &hit.bounds {
                    window.paint_quad(quad(
                        b.dilate(grow),
                        px(0.),
                        transparent_black(),
                        width,
                        t.focus.outline_color,
                        if t.focus.outline_style.0 == "dashed" {
                            BorderStyle::Dashed
                        } else {
                            BorderStyle::Solid
                        },
                    ));
                }
            }
            for hitbox in &hit.hitboxes {
                window.set_cursor_style(CursorStyle::PointingHand, hitbox);
            }
            let span = paint.layout.links()[hit.link].clone();
            let activate = activation(span, self.on_link_click.clone(), cx);
            let pressed = window.use_keyed_state(
                ElementId::NamedInteger(
                    format!("{}-link-press", self.element_id).into(),
                    hit.link as u64,
                ),
                cx,
                |_, _| None::<MouseDownEvent>,
            );
            let hitboxes: Rc<Vec<Hitbox>> = Rc::new(hit.hitboxes.clone());
            let focus = focus.clone();
            window.on_mouse_event({
                let hitboxes = hitboxes.clone();
                let pressed = pressed.clone();
                move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || event.button != MouseButton::Left
                        || !hitboxes.iter().any(|h| h.is_hovered(window))
                    {
                        return;
                    }
                    window.focus(&focus, cx);
                    pressed.update(cx, |p, _| *p = Some(event.clone()));
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let Some(down) = pressed.update(cx, |p, _| p.take()) else {
                    return;
                };
                if hitboxes.iter().any(|h| h.is_hovered(window)) {
                    let click = ClickEvent::Mouse(MouseClickEvent {
                        down,
                        up: event.clone(),
                    });
                    activate(&click, window, cx);
                }
            });
        }
    }
}

type ActivateFn = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What activating a link does: the caller's callback, else navigation through
/// the link handler to its href and target.
fn activation(span: LinkSpan, on_click: Option<LinkClickFn>, cx: &App) -> ActivateFn {
    let handler = rustryx_primitives::use_link_handler(cx);
    Rc::new(move |event, window, cx| {
        cx.stop_propagation();
        match &on_click {
            Some(f) => f(&span, event, window, cx),
            None => handler.open(&span.href, span.target.clone(), window, cx),
        }
    })
}

/// Text for assistive technology: boxes and breaks dropped.
fn visible_text(text: &str) -> SharedString {
    text.chars()
        .filter(|c| *c != OBJECT)
        .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
        .collect::<String>()
        .into()
}

/// The text style refinement a paragraph lays out in, for callers that build
/// one: unused fields stay the text style around it.
pub fn paragraph_style(align: Option<TextAlign>) -> TextStyleRefinement {
    TextStyleRefinement {
        text_align: align,
        ..TextStyleRefinement::default()
    }
}

#[cfg(test)]
mod tests;
