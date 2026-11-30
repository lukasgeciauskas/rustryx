//! The document surface: a [Document] drawn as core Markdown draws a document
//! (spec AST-061 FR2-FR8), through the same components where they exist
//! (Heading's type styles, Blockquote, List and ListItem with their markers,
//! CheckboxList, Table, Code's chip, CodeBlock's frame and controls), with
//! every paragraph, heading, list item's text, table cell and code block's
//! lines a [RichParagraph], so an editor reads their geometry back.
//!
//! - Blocks are spaced by FR3's table for the density, the margins that meet
//!   collapsing into the larger, none before the first block or after the last.
//! - Prose caps at the measure (FR4); code and tables span the width; a code
//!   frame is at least the measure wide where the space allows and as wide as
//!   its longest line, which wraps past the width (DEC-9).
//! - Direction (FR6): each prose block in its own text's direction, a container
//!   in its parent's, a code line in its own; a block reading against the
//!   provider is drawn inside a provider of its direction, so the components
//!   inside it (a quote's rule, a list's markers) mirror with it.
//! - Lists cycle their markers by depth (DEC-6); a list of task items that hold
//!   only paragraphs is a CheckboxList, as core Markdown draws one, and a task
//!   among plain items shows its checkbox in its marker's place.
//! - A code block shows CodeBlock's header with its language label and copy
//!   control, or the corner cluster when it names no language (FR8), outside
//!   the code's paragraph, so an editor never edits it.
//! - A table is core Table with grid dividers and wrapping cells, each column at
//!   least its content-derived floor or the width a writer set (AST-106 DEC-3),
//!   scrolling inside its own region.

use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ClipboardItem, ElementId, FontWeight, Hsla, IntoElement, ParentElement,
    Pixels, Refineable as _, RenderOnce, Role, SharedString, StyleRefinement, Styled, TextAlign,
    TextStyleRefinement, Window, canvas, div, prelude::*, px,
};
use rustryx_components::button::{ButtonVariant, IconButton};
use rustryx_components::choice::{CheckboxList, CheckboxListItem};
use rustryx_components::code_block::CODE_BLOCK_COPY;
use rustryx_components::content::Blockquote;
use rustryx_components::icon::{IconColor, IconSize, ResolvedComponentIcon, component_slot_icon};
use rustryx_components::item::ItemDensity;
use rustryx_components::list::{
    List as CoreList, ListCounterGroup, ListEdge, ListItem as CoreListItem, ListMarker, ListStyle,
    ListTask, ListTaskToggle, list_marker_scope,
};
use rustryx_components::syntax_theme::syntax_colors;
use rustryx_components::table::{
    Table as CoreTable, TableBody, TableCell as CoreCell, TableColumnAlign, TableDividers,
    TableHeader, TableHeaderCell, TableRow as CoreRow, TableTextOverflow,
};
use rustryx_components::text::{Heading as CoreHeading, HeadingLevel};
use rustryx_i18n::{Direction, LogicalStyled as _};
use rustryx_primitives::{ElementSize, Politeness, announce, provide};
use rustryx_syntax::{CodeLanguage, TokenLine, language_key};
use rustryx_theme::{ResolvedTheme, ThemeStyled as _};
use web_time::Instant;

use super::code::{CodeLineTokens, header_label, paint_language};
use super::direction::{DirectionScope, block_own_direction, inline_direction, item_own_direction};
use super::paragraph::{Caret, LinkBehavior, LinkSpan, ParagraphRegistry, RichParagraph};
use super::theme::{self, Density, SpacingKind};
use super::tree::{
    Block, BlockLayout, CellAlign, CodeBlock, Document, Heading, Inline, List, ListItem, ListKind,
    NodeId, Paragraph, Table,
};

/// What an editor draws in one paragraph: its selection, caret and IME
/// composition, in the paragraph's own offsets.
#[derive(Clone, Debug, Default)]
pub struct Decoration {
    /// The selected range and its color.
    pub selection: Option<(Range<usize>, Hsla)>,
    /// The caret.
    pub caret: Option<Caret>,
    /// The IME composition's range, drawn underlined.
    pub marked: Option<Range<usize>>,
}

type TaskToggleFn = Rc<dyn Fn(NodeId, bool, &mut Window, &mut App)>;
type LinkClickFn = Rc<dyn Fn(&LinkSpan, &gpui::ClickEvent, &mut Window, &mut App)>;

/// How long the copy control shows that it copied (CodeBlock's feedback).
const COPY_FEEDBACK: Duration = Duration::from_millis(2000);

/// A document drawn as core Markdown draws one. See the module docs.
///
/// ```
/// # use std::rc::Rc;
/// # use rustryx_richtext::surface::{Density, Document, DocumentSurface, ParagraphRegistry};
/// # fn example(document: Document, registry: ParagraphRegistry) -> impl gpui::IntoElement {
/// DocumentSurface::new("notes", Rc::new(document))
///     .density(Density::Compact)
///     .registry(&registry)
/// # }
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct DocumentSurface {
    id: ElementId,
    document: Rc<Document>,
    density: Density,
    content_width: Option<Pixels>,
    code_languages: Rc<[CodeLanguage]>,
    links: LinkBehavior,
    tasks_read_only: bool,
    semantics: bool,
    table_tab_stops: bool,
    registry: Option<ParagraphRegistry>,
    decorations: Rc<HashMap<NodeId, Decoration>>,
    on_task_toggle: Option<TaskToggleFn>,
    on_link_click: Option<LinkClickFn>,
    role: Option<Role>,
    style: StyleRefinement,
}

impl DocumentSurface {
    /// The surface of `document`.
    pub fn new(id: impl Into<ElementId>, document: impl Into<Rc<Document>>) -> Self {
        DocumentSurface {
            id: id.into(),
            document: document.into(),
            density: Density::Default,
            content_width: Some(theme::PROSE_MEASURE),
            code_languages: Rc::from(Vec::new()),
            links: LinkBehavior::Navigate,
            tasks_read_only: true,
            semantics: true,
            table_tab_stops: true,
            registry: None,
            decorations: Rc::new(HashMap::new()),
            on_task_toggle: None,
            on_link_click: None,
            role: None,
            style: StyleRefinement::default(),
        }
    }

    /// The space between blocks (FR3's column).
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The measure prose caps at, 680px by default (FR4); `None` drops the cap.
    pub fn content_width(mut self, width: Option<Pixels>) -> Self {
        self.content_width = width;
        self
    }

    /// Upstream `codeLanguages`: CodeBlock language values a fence may name.
    pub fn code_languages(mut self, languages: impl IntoIterator<Item = CodeLanguage>) -> Self {
        self.code_languages = languages.into_iter().collect();
        self
    }

    /// What links do: navigate (a read surface) or nothing (an editor).
    pub fn links(mut self, behavior: LinkBehavior) -> Self {
        self.links = behavior;
        self
    }

    /// Whether task checkboxes are read-only (a read surface's are).
    pub fn tasks_read_only(mut self, read_only: bool) -> Self {
        self.tasks_read_only = read_only;
        self
    }

    /// Whether the runs join the accessibility tree (on by default).
    pub fn semantics(mut self, on: bool) -> Self {
        self.semantics = on;
        self
    }

    /// Whether a wide table's scroll region takes a tab stop (on by default,
    /// as RichTextView's TableScrollRegionPlugin gives it one). An editable
    /// surface turns it off: its caret scrolls a wide table.
    pub fn table_tab_stops(mut self, on: bool) -> Self {
        self.table_tab_stops = on;
        self
    }

    /// Where every paragraph records its geometry each frame, and every block
    /// its bounds.
    pub fn registry(mut self, registry: &ParagraphRegistry) -> Self {
        self.registry = Some(registry.clone());
        self
    }

    /// The editor's selection, caret and composition, per paragraph.
    pub fn decorations(mut self, decorations: Rc<HashMap<NodeId, Decoration>>) -> Self {
        self.decorations = decorations;
        self
    }

    /// Called when a task's checkbox is toggled (a surface whose tasks are not
    /// read-only).
    pub fn on_task_toggle(
        mut self,
        f: impl Fn(NodeId, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_task_toggle = Some(Rc::new(f));
        self
    }

    /// Called when a navigating link is activated, in place of the link handler.
    pub fn on_link_click(
        mut self,
        f: impl Fn(&LinkSpan, &gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_link_click = Some(Rc::new(f));
        self
    }

    /// The root's accessibility role (none by default, as RichTextView's root).
    pub fn role(mut self, role: Option<Role>) -> Self {
        self.role = role;
        self
    }
}

impl Styled for DocumentSurface {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// What every part of one render shares.
struct Cx<'a> {
    id: &'a ElementId,
    theme: &'a ResolvedTheme,
    density: Density,
    measure: Option<Pixels>,
    rem: Pixels,
    /// The width of the body font's "0", upstream's `ch`.
    ch: Pixels,
    provider: Direction,
    /// The direction the components being built are provided.
    ambient: Cell<Direction>,
    code_languages: &'a [CodeLanguage],
    links: LinkBehavior,
    tasks_read_only: bool,
    semantics: bool,
    table_tab_stops: bool,
    registry: Option<&'a ParagraphRegistry>,
    decorations: &'a HashMap<NodeId, Decoration>,
    on_task_toggle: Option<&'a TaskToggleFn>,
    on_link_click: Option<&'a LinkClickFn>,
}

impl Cx<'_> {
    fn part(&self, kind: &str, node: NodeId) -> ElementId {
        ElementId::NamedInteger(format!("{}-{kind}", self.id).into(), node.0)
    }

    /// A paragraph element for a node's inline content.
    fn paragraph(&self, node: NodeId, inlines: &[Inline]) -> RichParagraph {
        let mut p = RichParagraph::new(self.part("text", node), node, inlines.to_vec())
            .links(self.links)
            .semantics(self.semantics);
        if let Some(registry) = self.registry {
            p = p.registry(registry);
        }
        if let Some(f) = self.on_link_click {
            let f = f.clone();
            p = p.on_link_click(move |span, event, window, cx| f(span, event, window, cx));
        }
        if let Some(decoration) = self.decorations.get(&node) {
            if let Some((range, color)) = &decoration.selection {
                p = p.selection(range.clone(), *color);
            }
            if let Some(caret) = decoration.caret {
                p = p.caret(caret);
            }
            if let Some(marked) = &decoration.marked {
                p = p.marked(marked.clone());
            }
        }
        p
    }

    /// Records a block's bounds in the registry each frame.
    fn probe(&self, node: NodeId) -> Option<AnyElement> {
        let registry = self.registry?.clone();
        Some(
            canvas(
                move |bounds, _, _| registry.insert_block(node, bounds),
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element(),
        )
    }

    /// Caps prose at the measure, at the provider's start.
    fn prose<E: Styled>(&self, el: E) -> E {
        let el = el.w_full().min_w_0();
        let el = match self.measure {
            None => el,
            Some(width) => el.max_w(width),
        };
        match self.provider {
            Direction::Rtl => el.ml_auto(),
            Direction::Ltr => el,
        }
    }

    /// A block in its own direction: the components inside it mirror with it.
    fn in_direction(&self, direction: Direction, el: AnyElement, app: &App) -> AnyElement {
        if direction == self.ambient.get() {
            return el;
        }
        let current = rustryx_i18n::current(app);
        rustryx_i18n::provider(current.dir(direction), el).into_any_element()
    }

    /// Builds `f`'s elements in `direction`'s provider.
    fn within<T>(&self, direction: Direction, f: impl FnOnce() -> T) -> T {
        let saved = self.ambient.replace(direction);
        let out = f();
        self.ambient.set(saved);
        out
    }
}

/// The text style of a block reading in `direction`: its lines start on that
/// side.
fn aligned(direction: Direction) -> TextStyleRefinement {
    TextStyleRefinement {
        text_align: Some(match direction {
            Direction::Ltr => TextAlign::Left,
            Direction::Rtl => TextAlign::Right,
        }),
        ..TextStyleRefinement::default()
    }
}

/// The text style of a block reading in `direction` with its own alignment
/// (Lexical's text-align from the element's format).
fn aligned_as(layout: BlockLayout, direction: Direction) -> TextStyleRefinement {
    TextStyleRefinement {
        text_align: Some(layout.text_align(direction)),
        ..TextStyleRefinement::default()
    }
}

/// A block's indent: Lexical's padding-inline-start, which replaces the
/// block's own start padding.
fn indented<E: Styled>(el: E, layout: BlockLayout, direction: Direction) -> E {
    if layout.indent == 0 {
        return el;
    }
    el.padding_start(direction, layout.indent_width())
}

/// A paragraph in a text style (core Markdown's `InlineSpan` around its flow).
fn span(refinement: TextStyleRefinement, child: impl IntoElement) -> AnyElement {
    let mut el = div();
    el.style().text = refinement;
    el.child(child).into_any_element()
}

/// The text of inline content (runs, inside links too), as cells measure it.
fn inline_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(t) => out.push_str(&t.text),
            Inline::Link(l) => out.push_str(&inline_text(&l.children)),
            Inline::LineBreak(_) => out.push('\n'),
            Inline::Tab(_) => out.push('\t'),
            Inline::Box(b) => out.push_str(&b.text),
        }
    }
    out
}

/// The text of blocks, joined.
fn blocks_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(inline_text(&p.inlines)),
            Block::Heading(h) => Some(inline_text(&h.inlines)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn spacing_kind(block: &Block) -> SpacingKind {
    match block {
        Block::Heading(h) if h.level <= 3 => SpacingKind::MajorHeading,
        Block::Heading(_) => SpacingKind::MinorHeading,
        Block::Paragraph(_) | Block::List(_) | Block::Atomic(_) => SpacingKind::Text,
        Block::Code(_) | Block::Quote(_) | Block::Table(_) => SpacingKind::Wide,
        Block::Rule(_) => SpacingKind::Rule,
    }
}

fn heading_level(level: u8) -> HeadingLevel {
    match level.clamp(1, 6) {
        1 => HeadingLevel::H1,
        2 => HeadingLevel::H2,
        3 => HeadingLevel::H3,
        4 => HeadingLevel::H4,
        5 => HeadingLevel::H5,
        _ => HeadingLevel::H6,
    }
}

/// Blocks with the collapsed margins between them. Each block's wrapper has
/// the debug selector `{path}-{index}`, as core Markdown's.
fn render_blocks(
    blocks: &[Block],
    path: &str,
    list_depth: usize,
    scope: DirectionScope,
    cx: &Cx,
    window: &mut Window,
    app: &mut App,
) -> Vec<AnyElement> {
    let t = cx.theme.tokens();
    let mut out = Vec::with_capacity(blocks.len());
    let mut previous_end = px(0.);
    for (index, block) in blocks.iter().enumerate() {
        let selector = format!("{path}-{index}");
        let (start, end) = theme::block_spacing(spacing_kind(block), cx.density, t, cx.rem);
        let element = render_block(block, &selector, list_depth, scope, cx, window, app);
        let gap = if index == 0 {
            px(0.)
        } else {
            previous_end.max(start)
        };
        previous_end = end;
        out.push(
            div()
                .debug_selector(move || selector.clone())
                .relative()
                .flex()
                .flex_col()
                .w_full()
                .min_w_0()
                .mt(gap)
                .child(element)
                .children(cx.probe(block.id()))
                .into_any_element(),
        );
    }
    out
}

fn render_block(
    block: &Block,
    selector: &str,
    list_depth: usize,
    scope: DirectionScope,
    cx: &Cx,
    window: &mut Window,
    app: &mut App,
) -> AnyElement {
    match block {
        Block::Paragraph(p) => render_paragraph(p, selector, scope, cx, app),
        Block::Heading(h) => render_heading(h, scope, cx, app),
        Block::Quote(q) => {
            let own = block_own_direction(block);
            let direction = scope.prose(own);
            let children = cx.within(direction, || {
                render_blocks(
                    &q.blocks,
                    selector,
                    list_depth,
                    scope.inner(own),
                    cx,
                    window,
                    app,
                )
            });
            let mut el = cx.prose(Blockquote::new()).children(children);
            theme::target(el.style(), cx.theme, cx.density, "markdown-blockquote", &[]);
            el.style().text.refine(&aligned_as(q.layout, direction));
            let el = indented(el, q.layout, direction);
            cx.in_direction(direction, el.into_any_element(), app)
        }
        Block::List(list) => {
            // A container reads its parent's way.
            let direction = scope.container();
            let content = render_list(list, selector, list_depth, scope, cx, window, app);
            let mut el = cx.prose(div().flex().flex_col());
            theme::target(el.style(), cx.theme, cx.density, "markdown-list", &[]);
            let el = el.child(content);
            cx.in_direction(direction, el.into_any_element(), app)
        }
        Block::Code(code) => render_code(code, selector, scope, cx, window, app),
        Block::Table(table) => render_table(table, selector, scope, cx, window, app),
        Block::Rule(rule) => {
            let t = cx.theme.tokens();
            let mut el = div()
                .id(cx.part("hr", rule.id))
                .role(Role::Splitter)
                .w_full()
                .h(px(0.))
                .border_t(t.border.width)
                .border_color(t.color.border);
            theme::target(el.style(), cx.theme, cx.density, "markdown-hr", &[]);
            el.into_any_element()
        }
        Block::Atomic(atomic) => {
            let content = (atomic.content.render)(window, app);
            cx.prose(div()).child(content).into_any_element()
        }
    }
}

fn render_paragraph(
    p: &Paragraph,
    selector: &str,
    scope: DirectionScope,
    cx: &Cx,
    app: &App,
) -> AnyElement {
    let direction = scope.prose(p.direction.or_else(|| inline_direction(&p.inlines)));
    let part = format!("{selector}-paragraph");
    let mut el = cx.prose(div().debug_selector(move || part.clone()));
    theme::target(el.style(), cx.theme, cx.density, "markdown-paragraph", &[]);
    let el = indented(el, p.layout, direction).child(span(
        aligned_as(p.layout, direction),
        cx.paragraph(p.id, &p.inlines),
    ));
    cx.in_direction(direction, el.into_any_element(), app)
}

fn render_heading(h: &Heading, scope: DirectionScope, cx: &Cx, app: &App) -> AnyElement {
    let direction = scope.prose(h.direction.or_else(|| inline_direction(&h.inlines)));
    let level = heading_level(h.level);
    let mut el = CoreHeading::new(level, "").root(cx.theme);
    el.style().text.refine(&aligned_as(h.layout, direction));
    let level_name = ["1", "2", "3", "4", "5", "6"][level as usize - 1];
    theme::target(
        el.style(),
        cx.theme,
        cx.density,
        "markdown-heading",
        &[("level", level_name)],
    );
    let label = inline_text(&h.inlines);
    let text = cx
        .paragraph(h.id, &h.inlines)
        .heading_level(level as usize)
        .label(label);
    let el = indented(cx.prose(el), h.layout, direction).child(text);
    cx.in_direction(direction, el.into_any_element(), app)
}

/// The markers nested lists cycle through (DEC-6).
const BULLET_MARKERS: [ListMarker; 3] = [ListMarker::Disc, ListMarker::Circle, ListMarker::Square];
const NUMBER_MARKERS: [ListMarker; 3] = [
    ListMarker::Decimal,
    ListMarker::LowerAlpha,
    ListMarker::LowerRoman,
];

/// An item's label: its paragraph's text when that is all it holds, its blocks
/// otherwise.
fn item_content(
    item: &ListItem,
    selector: String,
    list_depth: usize,
    scope: DirectionScope,
    cx: &Cx,
    window: &mut Window,
    app: &mut App,
) -> AnyElement {
    let own = item_own_direction(item);
    let direction = scope.prose(own);
    let inner = scope.inner(own);
    let content = cx.within(direction, || match item.blocks.as_slice() {
        [Block::Paragraph(p)] => {
            let paragraph_direction =
                inner.prose(p.direction.or_else(|| inline_direction(&p.inlines)));
            span(
                aligned_as(p.layout, paragraph_direction),
                cx.paragraph(p.id, &p.inlines).role(None),
            )
        }
        blocks => div()
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .children(render_blocks(
                blocks,
                &selector,
                list_depth + 1,
                inner,
                cx,
                window,
                app,
            ))
            .into_any_element(),
    });
    indented(
        div()
            .debug_selector(move || selector.clone())
            .flex()
            .flex_col()
            .w_full()
            .min_w_0(),
        item.layout,
        direction,
    )
    .child(content)
    .into_any_element()
}

/// The plain text of an item's first paragraph: its task box's name.
fn item_name(item: &ListItem) -> Option<SharedString> {
    item.blocks.iter().find_map(|block| match block {
        Block::Paragraph(p) => Some(inline_text(&p.inlines).into()),
        _ => None,
    })
}

fn render_list(
    list: &List,
    selector: &str,
    list_depth: usize,
    scope: DirectionScope,
    cx: &Cx,
    window: &mut Window,
    app: &mut App,
) -> AnyElement {
    let task_label = rustryx_i18n::current(app).t("@astryx.markdown.taskList");
    let checked_of = |item: &ListItem| match list.kind {
        ListKind::Check => Some(item.checked.unwrap_or(false)),
        _ => item.checked,
    };
    // A list of task items that hold only paragraphs is a CheckboxList.
    let task_list = !list.items.is_empty()
        && list.items.iter().all(|item| {
            checked_of(item).is_some()
                && item.blocks.iter().all(|b| matches!(b, Block::Paragraph(_)))
        });
    if task_list {
        let mut checked = Vec::new();
        let mut items = Vec::new();
        let mut values: Vec<(SharedString, NodeId, bool)> = Vec::new();
        for (i, item) in list.items.iter().enumerate() {
            let value: SharedString = format!("task-{i}").into();
            let is_checked = checked_of(item) == Some(true);
            if is_checked {
                checked.push(value.clone());
            }
            values.push((value.clone(), item.id, is_checked));
            let label = item_content(
                item,
                format!("{selector}-item-{i}"),
                list_depth,
                scope,
                cx,
                window,
                app,
            );
            items.push(
                CheckboxListItem::new_element(label)
                    .value(value)
                    .aria_label(item_name(item).unwrap_or_default()),
            );
        }
        let mut el = CheckboxList::new(cx.part("tasks", list.id), task_label)
            .label_hidden(true)
            .value(checked)
            .read_only(cx.tasks_read_only)
            .density(ItemDensity::Compact)
            .items(items);
        if let Some(toggle) = cx.on_task_toggle.cloned() {
            el = el.on_change(move |next, window, cx| {
                for (value, id, was) in &values {
                    let now = next.contains(value);
                    if now != *was {
                        toggle(*id, now, window, cx);
                    }
                }
            });
        }
        return el.into_any_element();
    }
    let ordered = list.kind == ListKind::Number;
    let markers = if ordered {
        NUMBER_MARKERS
    } else {
        BULLET_MARKERS
    };
    let marker = markers[list_depth % 3];
    let mut el = CoreList::new(cx.part("list", list.id))
        .list_style(if ordered {
            ListStyle::Decimal
        } else {
            ListStyle::Disc
        })
        .density(ItemDensity::Compact)
        .edge(ListEdge::Flush);
    if ordered {
        el = el.start(list.start);
    }
    // FR11: items that read against their list start on its other edge, with
    // a counter column of their own, as wide as their own widest counter;
    // the items that agree with the list share theirs.
    let list_direction = scope.container();
    let directions: Vec<Direction> = list
        .items
        .iter()
        .map(|item| scope.prose(item_own_direction(item)))
        .collect();
    let groups = (ordered && directions.iter().any(|d| *d != list_direction)).then(|| {
        let numbers = |against: bool| -> Rc<[i64]> {
            directions
                .iter()
                .enumerate()
                .filter(|(_, d)| (**d != list_direction) == against)
                .map(|(i, _)| list.start + i as i64)
                .collect()
        };
        (numbers(false), numbers(true))
    });
    for (i, item) in list.items.iter().enumerate() {
        let direction = directions[i];
        let label = item_content(
            item,
            format!("{selector}-item-{i}"),
            list_depth,
            scope,
            cx,
            window,
            app,
        );
        let task = checked_of(item).map(|checked| ListTask {
            checked,
            label: item_name(item).unwrap_or_else(|| task_label.clone()),
        });
        let row = CoreListItem::new_element(cx.part("item", item.id), label);
        // A task item among plain ones toggles as a checklist's does
        // (TaskCheckboxPlugin), unless the surface is read-only.
        let toggle = match (cx.on_task_toggle, task.is_some() && !cx.tasks_read_only) {
            (Some(f), true) => {
                let (f, id) = (f.clone(), item.id);
                Some(ListTaskToggle(Rc::new(move |checked, window, cx| {
                    f(id, checked, window, cx)
                })))
            }
            _ => None,
        };
        let scoped = MarkerScope { marker, task, row }.into_any_element();
        let scoped = match toggle {
            Some(toggle) => provide(toggle, scoped).into_any_element(),
            None => scoped,
        };
        let scoped = match &groups {
            Some((with, against)) => {
                let group = if direction == list_direction {
                    with.clone()
                } else {
                    against.clone()
                };
                provide(ListCounterGroup(group), scoped).into_any_element()
            }
            None => scoped,
        };
        // An item that reads against its list starts on the other edge (FR5).
        let row = cx.in_direction(direction, scoped, app);
        el = el.child(row);
    }
    el.into_any_element()
}

/// A row in its marker scope, which reads the list's context as the row renders.
#[derive(IntoElement)]
struct MarkerScope {
    marker: ListMarker,
    task: Option<ListTask>,
    row: CoreListItem,
}

impl RenderOnce for MarkerScope {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        list_marker_scope(self.marker, self.task, self.row, cx)
    }
}

/// A code block's state between frames: its copy feedback, its tokens and the
/// space it may take.
#[derive(Default)]
struct CodeState {
    copied_at: Option<Instant>,
    tokens: Option<(u64, Rc<Vec<TokenLine>>)>,
    available: Option<Pixels>,
}

fn render_code(
    code: &CodeBlock,
    selector: &str,
    scope: DirectionScope,
    cx: &Cx,
    window: &mut Window,
    app: &mut App,
) -> AnyElement {
    let t = cx.theme.tokens().clone();
    let rem = cx.rem;
    let i18n = rustryx_i18n::current(app);
    let colors = syntax_colors(window, app);
    let id = ElementId::Name(format!("{selector}-code").into());
    let state = window.use_keyed_state(
        ElementId::Name(format!("{selector}-code-state").into()),
        app,
        |_, _| CodeState::default(),
    );
    let word = code.language.as_deref().unwrap_or("");
    let language = paint_language(cx.code_languages, word);
    let label = header_label(cx.code_languages, code.language.as_deref());
    // The block's tokens: the caller's (an editor keeps CodeLineTokens), else a
    // whole tokenize, kept while the code and its language stay.
    let tokens = match &code.tokens {
        Some(tokens) => tokens.clone(),
        None => {
            let key = {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                code.text.hash(&mut h);
                language_key(&language).hash(&mut h);
                matches!(language, rustryx_syntax::CodeLanguageInput::Language(_)).hash(&mut h);
                h.finish()
            };
            match state.read(app).tokens.clone() {
                Some((k, tokens)) if k == key => tokens,
                _ => {
                    let tokens = Rc::new(
                        CodeLineTokens::new(&code.text, language.clone())
                            .tokens()
                            .to_vec(),
                    );
                    state.update(app, |s, _| s.tokens = Some((key, tokens.clone())));
                    tokens
                }
            }
        }
    };
    let language_attr = language_key(&language).to_string();

    // FR2, FR15: copy, with its feedback.
    let now = app.background_executor().now();
    let copied = state
        .read(app)
        .copied_at
        .is_some_and(|at| now.saturating_duration_since(at) < COPY_FEEDBACK);
    let copy_button = {
        let fallback = if copied { "check" } else { "copy" };
        let icon = component_slot_icon(
            CODE_BLOCK_COPY,
            if copied { "copied" } else { "idle" },
            ResolvedComponentIcon::new(fallback).size(IconSize::Sm),
            app,
        );
        let glyph = match icon {
            Some(icon) => icon.color(IconColor::Inherit).into_any_element(),
            None => div().size(px(16.)).into_any_element(),
        };
        let label_text = if copied {
            i18n.t("@astryx.codeBlock.copied")
        } else {
            i18n.t("@astryx.codeBlock.copyCode")
        };
        let text = code.text.clone();
        let state = state.clone();
        let announcement = i18n.t("@astryx.codeBlock.copied");
        let mut button = IconButton::new(
            ElementId::Name(format!("{selector}-code-copy").into()),
            label_text,
            glyph,
        )
        .variant(ButtonVariant::Ghost)
        .size(ElementSize::Sm)
        .tooltip(i18n.t("@astryx.codeBlock.copyCode"))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            let now = cx.background_executor().now();
            state.update(cx, |s, _| s.copied_at = Some(now));
            announce(announcement.clone(), Politeness::Polite, window, cx);
            let timer = cx.background_executor().timer(COPY_FEEDBACK);
            window
                .spawn(cx, async move |cx| {
                    timer.await;
                    cx.update(|window, _| window.refresh()).ok();
                })
                .detach();
            window.refresh();
        });
        button.style().text.color = Some(colors.comment);
        let mut wrap = div()
            .id(ElementId::Name(format!("{selector}-code-copy-wrap").into()))
            .debug_selector({
                let s = format!("{selector}-code-copy");
                move || s
            })
            .text_color(colors.comment)
            .child(button);
        cx.theme
            .refine(wrap.style(), "code-block-copy-button", &[], None);
        wrap
    };
    let controls = || div().flex().items_center().gap(t.spacing.s1).flex_none();

    // FR8: the header names the language; a block that names none has the
    // corner cluster instead.
    let header = label.clone().map(|label| {
        let mut title = div()
            .flex()
            .items_center()
            .min_w_0()
            .font_stack(&t.font.family.code)
            .text_style(&t.text.supporting)
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors.comment)
            .child(label);
        cx.theme.refine(
            title.style(),
            "code-block-title",
            &[("size", "md"), ("language", &language_attr)],
            None,
        );
        let mut row = div()
            .debug_selector({
                let s = format!("{selector}-code-header");
                move || s
            })
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .px(t.spacing.s4)
            .py(t.spacing.s2)
            .bg(colors.background)
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .flex_1()
                    .min_w_0()
                    .child(title),
            );
        cx.theme.refine(
            row.style(),
            "code-block-header",
            &[
                ("size", "md"),
                ("language", &language_attr),
                ("container", "card"),
            ],
            None,
        );
        row
    });
    let show_header = header.is_some();

    // The code: one paragraph of its lines, each in its own direction.
    let mut lines =
        RichParagraph::code(cx.part("code", code.id), code.id, code.text.clone(), tokens)
            .semantics(cx.semantics);
    if let Some(registry) = cx.registry {
        lines = lines.registry(registry);
    }
    if let Some(decoration) = cx.decorations.get(&code.id) {
        if let Some((range, color)) = &decoration.selection {
            lines = lines.selection(range.clone(), *color);
        }
        if let Some(caret) = decoration.caret {
            lines = lines.caret(caret);
        }
        if let Some(marked) = &decoration.marked {
            lines = lines.marked(marked.clone());
        }
    }
    let body = div().relative().flex().flex_col().min_w_0().flex_1().child(
        div()
            .flex()
            .w_full()
            .when(show_header, |d| d.mt(-t.spacing.s2.to_pixels(rem)))
            .child(
                div()
                    .debug_selector({
                        let s = format!("{selector}-code-lines");
                        move || s
                    })
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .py(t.spacing.s3)
                    .px(t.spacing.s4)
                    .font_stack(&t.font.family.code)
                    .text_style(&t.text.code)
                    .text_color(colors.variable)
                    .min_w_0()
                    .child(lines),
            ),
    );

    let direction = scope.container();
    let floor = cx.measure.unwrap_or(px(400.));
    let available = state.read(app).available.unwrap_or(floor);
    let mut root = div()
        .id(id.clone())
        .debug_selector({
            let s = format!("{id}");
            move || s
        })
        .relative()
        .flex()
        .overflow_hidden()
        .bg(colors.background)
        .rounded(t.radius.element)
        .border_1()
        .border_color(t.color.border)
        .role(Role::Group)
        .max_w_full()
        .min_w(floor.min(available));
    root = if show_header {
        root.flex_col()
    } else {
        root.flex_row()
    };
    root = root.self_start_logical(direction);
    cx.theme.refine(
        root.style(),
        "code-block",
        &[
            ("size", "md"),
            ("language", &language_attr),
            ("container", "card"),
        ],
        None,
    );
    if let Some(h) = header {
        root = root.child(h.child(controls().child(copy_button)));
        root = root.child(body);
    } else {
        root = root.child(body);
        // FR11: the corner cluster beside the code, centred on the first line.
        let line_height = t.text.code.size.to_pixels(rem) * t.text.code.leading;
        root = root.child(
            controls()
                .self_start()
                .mx(t.spacing.s2)
                .h(t.spacing.s3.to_pixels(rem) * 2. + line_height)
                .child(copy_button),
        );
    }
    let probe_state = state.clone();
    let mut wrapper = div().flex().flex_col().w_full().min_w_0();
    theme::target(
        wrapper.style(),
        cx.theme,
        cx.density,
        "markdown-codeblock",
        &[],
    );
    let el = wrapper
        .child(
            canvas(
                move |bounds, _, cx| {
                    let width = bounds.size.width;
                    if probe_state.read(cx).available != Some(width) {
                        probe_state.update(cx, |s, _| s.available = Some(width));
                    }
                },
                |_, _, _, _| {},
            )
            .w_full()
            .h(px(0.)),
        )
        .child(root)
        .into_any_element();
    cx.in_direction(direction, el, app)
}

/// Upstream `computeTableColumnMinWidths`: each column's floor in `ch`, the larger
/// of half its longest cell and its header label (up to 20), between 4 and 24.
/// Lengths are UTF-16 units, as upstream's.
pub fn table_column_floors(table: &Table) -> Vec<usize> {
    let Some((header, rows)) = table.rows.split_first() else {
        return Vec::new();
    };
    let len = |cell: &super::tree::TableCell| blocks_text(&cell.blocks).encode_utf16().count();
    header
        .cells
        .iter()
        .enumerate()
        .map(|(column, cell)| {
            let header_len = len(cell);
            let longest = rows
                .iter()
                .filter_map(|row| row.cells.get(column))
                .map(len)
                .fold(header_len, usize::max);
            longest.div_ceil(2).max(header_len.min(20)).clamp(4, 24)
        })
        .collect()
}

fn render_table(
    table: &Table,
    selector: &str,
    scope: DirectionScope,
    cx: &Cx,
    window: &mut Window,
    app: &mut App,
) -> AnyElement {
    let t = cx.theme.tokens();
    let floors = table_column_floors(table);
    let pad = t.spacing.s2;
    let pad_px = pad.to_pixels(cx.rem);
    let align = |column: usize| match table.align.get(column).copied() {
        Some(CellAlign::Center) => Some(TableColumnAlign::Center),
        Some(CellAlign::End) => Some(TableColumnAlign::End),
        _ => None,
    };
    let direction = scope.container();
    let cell_content = |cell: &super::tree::TableCell, window: &mut Window, app: &mut App| {
        // A cell orders with its table and its text reads its own way (FR6).
        let own = super::direction::blocks_direction(&cell.blocks);
        let cell_direction = scope.inner(Some(direction)).prose(own);
        match cell.blocks.as_slice() {
            [Block::Paragraph(p)] => span(
                aligned(cell_direction),
                cx.paragraph(p.id, &p.inlines).role(None),
            ),
            blocks => div()
                .flex()
                .flex_col()
                .children(render_blocks(
                    blocks,
                    &format!("{selector}-cell-{}", cell.id.0),
                    0,
                    scope.inner(Some(direction)),
                    cx,
                    window,
                    app,
                ))
                .into_any_element(),
        }
    };
    let (header, rows) = match table.rows.split_first() {
        Some((header, rows)) if header.cells.iter().all(|c| c.header) => (Some(header), rows),
        _ => (None, table.rows.as_slice()),
    };
    let mut head_row = CoreRow::new();
    if let Some(min) = header.and_then(|h| h.min_height) {
        head_row = head_row.min_h(min);
    }
    // Widths a writer set (AST-106 DEC-3): with every column set the table is
    // exactly as wide as its columns; a set column among unset ones is at least
    // its width, the grid sharing the rest of the width between them.
    let columns = table.rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    let set = |column: usize| table.column_widths.get(column).copied().flatten();
    let all_set = columns > 0 && (0..columns).all(|c| set(c).is_some());
    let sized = |el: gpui::StyleRefinement, column: usize| -> gpui::StyleRefinement {
        let mut el = el;
        if let Some(width) = set(column) {
            let outer: gpui::Length = (width + pad_px * 2.).into();
            el.min_size.width = Some(outer);
            if all_set {
                el.size.width = Some(outer);
            }
        }
        el
    };
    for (column, cell) in header.iter().flat_map(|h| h.cells.iter().enumerate()) {
        let content = cell_content(cell, window, app);
        // The cell's box, for a cell selection's ring.
        let mut el = TableHeaderCell::new()
            .p(pad)
            .relative()
            .child(content)
            .children(cx.probe(cell.id));
        if set(column).is_none() {
            let floor = floors.get(column).copied().unwrap_or(4) as f32;
            el = el.min_w(cx.ch * floor + pad_px * 2.);
        }
        let style = sized(el.style().clone(), column);
        *el.style() = style;
        if let Some(a) = align(column) {
            el = el.align(a);
        }
        head_row = head_row.child(el);
    }
    let mut body = TableBody::new();
    for row in rows {
        let mut row_el = CoreRow::new();
        if let Some(min) = row.min_height {
            row_el = row_el.min_h(min);
        }
        for (column, cell) in row.cells.iter().enumerate() {
            let content = cell_content(cell, window, app);
            let mut el = CoreCell::new()
                .p(pad)
                .relative()
                .child(content)
                .children(cx.probe(cell.id));
            let style = sized(el.style().clone(), column);
            *el.style() = style;
            if let Some(a) = align(column) {
                el = el.align(a);
            }
            row_el = row_el.child(el);
        }
        body = body.child(row_el);
    }
    // The region's scroll, kept by the surface so an editor can bring its
    // caret into view sideways.
    let scroll = window
        .use_keyed_state(
            ElementId::Name(format!("{selector}-table-scroll").into()),
            app,
            |_, _| gpui::ScrollHandle::new(),
        )
        .read(app)
        .clone();
    if let Some(registry) = cx.registry {
        registry.insert_table_scroll(table.id, scroll.clone());
    }
    let mut table_el = CoreTable::composed(ElementId::Name(format!("{selector}-table").into()))
        .dividers(TableDividers::Grid)
        .text_overflow(TableTextOverflow::Wrap)
        .scroll_handle(scroll)
        .scroll_tab_stop(cx.table_tab_stops)
        // A set column's track is its width (with its cells' padding); the
        // unset ones share the rest (AST-106 DEC-3).
        .column_widths((0..columns).map(|c| set(c).map(|w| w + pad_px * 2.)))
        .border(t.border.width)
        .border_color(t.color.border);
    if header.is_some() {
        table_el = table_el.child(TableHeader::new().child(head_row));
    }
    let table_el = table_el.child(body);
    let mut el = div().flex().flex_col().w_full().min_w_0();
    theme::target(el.style(), cx.theme, cx.density, "markdown-table", &[]);
    let table_el = if all_set {
        let total = (0..columns)
            .filter_map(set)
            .fold(px(0.), |sum, w| sum + w + pad_px * 2.)
            + t.border.width.to_pixels(cx.rem) * 2.;
        div()
            .w(total)
            .max_w_full()
            .child(table_el)
            .into_any_element()
    } else {
        table_el.into_any_element()
    };
    let el = el.child(table_el).into_any_element();
    cx.in_direction(direction, el, app)
}

impl RenderOnce for DocumentSurface {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let theme = rustryx_theme::current(window, app);
        let t = theme.tokens();
        let rem = window.rem_size();
        let ch = {
            let mut probe = div()
                .font_stack(&t.font.family.body)
                .text_style(&t.text.body);
            let mut style = window.text_style();
            style.refine(&probe.style().text);
            let font_size = style.font_size.to_pixels(rem);
            let text_system = window.text_system();
            let font = text_system.resolve_font(&style.font());
            text_system
                .advance(font, font_size, '0')
                .map(|s| s.width)
                .unwrap_or(font_size * 0.5)
        };
        let provider = rustryx_i18n::use_direction(app);
        let cx = Cx {
            id: &self.id,
            theme: &theme,
            density: self.density,
            measure: self.content_width.filter(|w| *w > px(0.)),
            rem,
            ch,
            provider,
            ambient: Cell::new(provider),
            code_languages: &self.code_languages,
            links: self.links,
            tasks_read_only: self.tasks_read_only,
            semantics: self.semantics,
            table_tab_stops: self.table_tab_stops,
            registry: self.registry.as_ref(),
            decorations: &self.decorations,
            on_task_toggle: self.on_task_toggle.as_ref(),
            on_link_click: self.on_link_click.as_ref(),
        };
        let path = format!("{}-block", self.id);
        let children = render_blocks(
            &self.document.blocks,
            &path,
            0,
            DirectionScope::root(provider),
            &cx,
            window,
            app,
        );
        let mut el = div()
            .id(self.id.clone())
            .flex()
            .flex_col()
            .w_full()
            .max_w_full()
            .min_w_0();
        el.style().refine(&theme::document_text(t));
        if let Some(role) = self.role {
            el = el.role(role);
        }
        theme::target(el.style(), &theme, self.density, "markdown", &[]);
        el.style().refine(&self.style);
        el.children(children)
    }
}

/// Renders `document` with the default options (a read surface, default density).
#[must_use]
pub fn render_document(id: impl Into<ElementId>, document: impl Into<Rc<Document>>) -> AnyElement {
    DocumentSurface::new(id, document).into_any_element()
}
