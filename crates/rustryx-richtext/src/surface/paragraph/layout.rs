//! A paragraph's layout: its inline content as styled items, broken into lines
//! as core's inline text flow breaks them, and the geometry an editor reads
//! back (caret positions, hit testing, selection rectangles, lines, vertical
//! motion and word boundaries).
//!
//! Two ways to break lines:
//! - **Prose** (paragraphs, headings, list items, cells): core
//!   `text::inline`'s flow exactly, so a paragraph has the same lines as core
//!   Markdown's: the Unicode line-break opportunities (UAX #14) of the paragraph
//!   as one string (an inline box and the code chip are one object replacement
//!   character, a hard break a newline), greedy filling with half a pixel of
//!   slack, a word wider than the line broken between graphemes, trailing white
//!   space hanging past the line's end, every line at least the paragraph's own
//!   line height, boxes and the chip standing on the baseline with their bottom
//!   the paragraph's descent below it.
//! - **Code** (a code block's lines): GPUI's own wrapping, as core CodeBlock's
//!   wrapped lines are `StyledText` (DEC-9), each logical line aligned to its own
//!   direction.
//!
//! Offsets are byte offsets into the paragraph's text: its runs' text in order,
//! a line break a `\n`, a tab a `\t`, an inline box an object replacement
//! character (U+FFFC). Links add no text.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AbsoluteLength, Bounds, Pixels, Point, Refineable as _, ShapedLine, SharedString, Size,
    TextAlign, TextRun, TextStyle, TextStyleRefinement, Window, WrappedLine, point, px, size,
};
use rustryx_i18n::Direction;
use rustryx_primitives::editing::EditBuffer;
use rustryx_syntax::TokenLine;
use unicode_linebreak::{BreakOpportunity, linebreaks};
use unicode_segmentation::UnicodeSegmentation;

use super::super::theme::{self, ChipLook};
use super::super::tree::{AtomicBox, Inline, NodeId, TextFormat};

/// The object replacement character an inline box stands for in the text.
pub const OBJECT: char = '\u{FFFC}';

/// Which side of a soft line break an offset at the break belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Affinity {
    /// The end of the line before the break.
    Upstream,
    /// The start of the line after it (the default, as browsers place a caret).
    #[default]
    Downstream,
}

/// What a paragraph item is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ItemKind {
    Text,
    /// Inline code: one unbreakable chip.
    Chip,
    Break,
    Tab,
    /// An inline box, by its index among the paragraph's boxes.
    Box(usize),
}

/// One piece of a paragraph: a styled run, a break, a tab or a box.
#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub kind: ItemKind,
    /// Where it is in the paragraph's text.
    pub range: Range<usize>,
    /// Its text style (a chip's: the code style over the run's).
    pub style: TextStyle,
    /// The text style refinement it was built under, for a box's own layout.
    pub refinement: TextStyleRefinement,
    pub format: TextFormat,
    pub id: NodeId,
    pub link: Option<usize>,
    /// How far its baseline is raised (sub and superscript; negative is down).
    pub shift: Pixels,
}

/// A link's place in a paragraph.
#[derive(Clone, Debug)]
pub struct LinkSpan {
    /// The document node it maps back to.
    pub id: NodeId,
    /// Its destination.
    pub href: SharedString,
    /// Its title, exposed as its description.
    pub title: Option<SharedString>,
    /// Its `target` attribute (`_blank` opens a new tab).
    pub target: Option<SharedString>,
    /// Whether it is disabled: it keeps its look but never navigates.
    pub disabled: bool,
    /// Its text's range in the paragraph.
    pub range: Range<usize>,
}

/// A paragraph's content, ready to break into lines.
pub(crate) struct Content {
    pub text: String,
    pub items: Vec<Item>,
    pub links: Vec<LinkSpan>,
    pub boxes: Vec<AtomicBox>,
    /// Each leaf node's range (text runs, breaks, tabs and boxes).
    pub leaves: Vec<(NodeId, Range<usize>)>,
    pub base: TextStyle,
    pub chip: ChipLook,
    pub rem: Pixels,
}

struct Builder<'a> {
    content: Content,
    t: &'a rustryx_theme::Tokens,
}

/// The style and node an item is pushed with.
struct Piece<'a> {
    style: &'a TextStyle,
    refinement: &'a TextStyleRefinement,
    format: TextFormat,
    id: NodeId,
    link: Option<usize>,
    shift: Pixels,
}

impl<'a> Piece<'a> {
    fn plain(
        style: &'a TextStyle,
        refinement: &'a TextStyleRefinement,
        id: NodeId,
        link: Option<usize>,
    ) -> Self {
        Piece {
            style,
            refinement,
            format: TextFormat::empty(),
            id,
            link,
            shift: px(0.),
        }
    }
}

impl Builder<'_> {
    fn push(&mut self, kind: ItemKind, text: &str, piece: &Piece) {
        let start = self.content.text.len();
        self.content.text.push_str(text);
        let range = start..self.content.text.len();
        self.content.leaves.push((piece.id, range.clone()));
        self.content.items.push(Item {
            kind,
            range,
            style: piece.style.clone(),
            refinement: piece.refinement.clone(),
            format: piece.format,
            id: piece.id,
            link: piece.link,
            shift: piece.shift,
        });
    }

    fn inlines(
        &mut self,
        inlines: &[Inline],
        style: &TextStyle,
        refinement: &TextStyleRefinement,
        link: Option<usize>,
    ) {
        for inline in inlines {
            match inline {
                Inline::Text(run) => {
                    self.run(run.id, &run.text, run.format, style, refinement, link)
                }
                Inline::Link(l) => {
                    let index = self.content.links.len();
                    let start = self.content.text.len();
                    self.content.links.push(LinkSpan {
                        id: l.id,
                        href: l.href.clone(),
                        title: l.title.clone(),
                        target: l.target.clone(),
                        disabled: l.disabled,
                        range: start..start,
                    });
                    let look = theme::link_refinement(self.t);
                    let mut inner = style.clone();
                    inner.refine(&look);
                    let mut inner_refinement = refinement.clone();
                    inner_refinement.refine(&look);
                    self.inlines(&l.children, &inner, &inner_refinement, Some(index));
                    self.content.links[index].range.end = self.content.text.len();
                }
                Inline::LineBreak(id) => {
                    let piece = Piece::plain(style, refinement, *id, link);
                    self.push(ItemKind::Break, "\n", &piece)
                }
                Inline::Tab(id) => {
                    let piece = Piece::plain(style, refinement, *id, link);
                    self.push(ItemKind::Tab, "\t", &piece)
                }
                Inline::Box(b) => {
                    let index = self.content.boxes.len();
                    self.content.boxes.push(b.clone());
                    let mut buf = [0; 4];
                    let piece = Piece::plain(style, refinement, b.id, link);
                    self.push(ItemKind::Box(index), OBJECT.encode_utf8(&mut buf), &piece);
                }
            }
        }
    }

    /// A text run: its formats over the style around it, a chip for code, a
    /// break for each newline in it.
    fn run(
        &mut self,
        id: NodeId,
        text: &str,
        format: TextFormat,
        style: &TextStyle,
        refinement: &TextStyleRefinement,
        link: Option<usize>,
    ) {
        let look = theme::format_refinement(format, self.t);
        let mut run_style = style.clone();
        run_style.refine(&look);
        let mut run_refinement = refinement.clone();
        run_refinement.refine(&look);
        let parent = style.font_size.to_pixels(self.content.rem);
        let mut shift = px(0.);
        if format.contains(TextFormat::SUBSCRIPT) || format.contains(TextFormat::SUPERSCRIPT) {
            let smaller = theme::script_font_size(parent);
            run_style.font_size = AbsoluteLength::Pixels(smaller);
            run_refinement.font_size = Some(AbsoluteLength::Pixels(smaller));
            shift = theme::script_shift(format, parent);
        }
        let kind = if format.contains(TextFormat::CODE) {
            let chip = self.content.chip.text.clone();
            run_style.refine(&chip);
            run_refinement.refine(&chip);
            ItemKind::Chip
        } else {
            ItemKind::Text
        };
        let piece = Piece {
            style: &run_style,
            refinement: &run_refinement,
            format,
            id,
            link,
            shift,
        };
        for (i, part) in text.split('\n').enumerate() {
            if i > 0 {
                self.push(ItemKind::Break, "\n", &piece);
            }
            if !part.is_empty() {
                self.push(kind.clone(), part, &piece);
            }
        }
    }
}

impl Content {
    /// The content of `inlines` in the paragraph's base style.
    pub fn build(
        inlines: &[Inline],
        base: TextStyle,
        theme: &rustryx_theme::ResolvedTheme,
        rem: Pixels,
    ) -> Content {
        let mut builder = Builder {
            content: Content {
                text: String::new(),
                items: Vec::new(),
                links: Vec::new(),
                boxes: Vec::new(),
                leaves: Vec::new(),
                base: base.clone(),
                chip: theme::chip_look(theme, rem),
                rem,
            },
            t: theme.tokens(),
        };
        builder.inlines(inlines, &base, &TextStyleRefinement::default(), None);
        builder.content
    }
}

/// A shaped piece of an item.
fn shape(text: &str, style: &TextStyle, rem: Pixels, window: &Window) -> ShapedLine {
    let font_size = style.font_size.to_pixels(rem);
    window.text_system().shape_line(
        SharedString::from(text.to_string()),
        font_size,
        &[style.to_run(text.len())],
        None,
    )
}

/// A text style's line height and baseline, as core's flow measures them.
fn metrics(style: &TextStyle, rem: Pixels, window: &Window) -> (Pixels, Pixels) {
    let line_height = window.pixel_snap(style.line_height_in_pixels(rem));
    let font_size = style.font_size.to_pixels(rem);
    let text_system = window.text_system();
    let font = text_system.resolve_font(&style.font());
    let baseline = text_system.baseline_offset(font, font_size, line_height);
    (line_height, baseline)
}

/// A piece of a word: part of one item.
#[derive(Clone, Debug)]
enum Seg {
    Text {
        item: usize,
        /// In the paragraph's offsets.
        range: Range<usize>,
        width: Pixels,
        /// The width of its trailing white space.
        space: Pixels,
    },
    Chip {
        item: usize,
        width: Pixels,
    },
    Box {
        item: usize,
        width: Pixels,
    },
    Tab {
        item: usize,
        width: Pixels,
    },
}

impl Seg {
    fn width(&self) -> Pixels {
        match self {
            Seg::Text { width, .. }
            | Seg::Chip { width, .. }
            | Seg::Box { width, .. }
            | Seg::Tab { width, .. } => *width,
        }
    }

    fn item(&self) -> usize {
        match self {
            Seg::Text { item, .. }
            | Seg::Chip { item, .. }
            | Seg::Box { item, .. }
            | Seg::Tab { item, .. } => *item,
        }
    }
}

/// What a laid-out line holds.
#[derive(Clone, Debug)]
pub(crate) enum FragmentKind {
    Text {
        shaped: ShapedLine,
        line_height: Pixels,
        /// From the top of the fragment's own line box to its baseline, its
        /// shift included.
        baseline: Pixels,
    },
    Chip {
        shaped: ShapedLine,
        /// The chip text's own line height.
        line_height: Pixels,
        /// The chip's height above the line's baseline.
        above: Pixels,
        height: Pixels,
    },
    Box {
        index: usize,
        above: Pixels,
    },
    Tab,
}

/// One item's piece of a line.
#[derive(Clone, Debug)]
pub(crate) struct Fragment {
    /// Its range in the paragraph, the line's hanging white space included.
    pub range: Range<usize>,
    pub x: Pixels,
    pub width: Pixels,
    pub kind: FragmentKind,
}

/// One line of a prose paragraph.
#[derive(Clone, Debug)]
pub(crate) struct ProseLine {
    pub top: Pixels,
    /// From the line's top.
    pub baseline: Pixels,
    pub height: Pixels,
    /// The content's width, without hanging white space.
    pub width: Pixels,
    /// The line's text range; a hard break that ends it is just after.
    pub start: usize,
    pub end: usize,
    /// The hard break that ends it.
    pub hard_break: Option<Range<usize>>,
    pub fragments: Vec<Fragment>,
}

/// A prose paragraph's lines for one width.
#[derive(Clone, Debug, Default)]
pub(crate) struct ProseLines {
    pub lines: Vec<ProseLine>,
    pub width: Pixels,
    pub height: Pixels,
}

struct RawLine {
    segs: Vec<Seg>,
    start: usize,
    hard_break: Option<usize>,
}

/// The paragraph's measurements that layout needs again for every width.
pub(crate) struct Prepared {
    pub content: Content,
    pub box_sizes: Vec<Size<Pixels>>,
    /// Each chip item's shaped text and full width.
    chips: Vec<Option<(ShapedLine, Pixels)>>,
    tab_stop: Pixels,
    cache: RefCell<Option<CachedLines>>,
}

/// Lines laid out for a width, and whether long words could split.
type CachedLines = (Option<Pixels>, bool, Rc<ProseLines>);

impl Prepared {
    pub fn new(content: Content, box_sizes: Vec<Size<Pixels>>, window: &Window) -> Self {
        let rem = content.rem;
        let pad = content.chip.padding_x;
        let chips = content
            .items
            .iter()
            .map(|item| {
                (item.kind == ItemKind::Chip).then(|| {
                    let shaped = shape(&content.text[item.range.clone()], &item.style, rem, window);
                    // A chip is laid out as core Code's box: its text's width rounded up,
                    // as GPUI's text element measures, and its padding.
                    let width = shaped.width.ceil() + pad * 2.;
                    (shaped, width)
                })
            })
            .collect();
        // CSS's `tab-size: 8`: eight spaces of the paragraph's font.
        let space = shape(" ", &content.base, rem, window).width;
        Prepared {
            content,
            box_sizes,
            chips,
            tab_stop: space * 8.,
            cache: RefCell::new(None),
        }
    }

    fn text_seg(&self, item: usize, range: Range<usize>, window: &Window) -> Seg {
        let style = &self.content.items[item].style;
        let slice = &self.content.text[range.clone()];
        let shaped = shape(slice, style, self.content.rem, window);
        let trimmed = slice.trim_end().len();
        let space = if trimmed < slice.len() {
            shaped.width - shaped.x_for_index(trimmed)
        } else {
            px(0.)
        };
        Seg::Text {
            item,
            range,
            width: shaped.width,
            space,
        }
    }

    fn tab_width(&self, x: Pixels) -> Pixels {
        if self.tab_stop <= px(0.) {
            return px(0.);
        }
        let next = ((x / self.tab_stop).floor() + 1.) * self.tab_stop;
        next - x
    }

    /// Gives each tab its width at `x`, where the segments start.
    fn place_tabs(&self, segs: &mut [Seg], mut x: Pixels) {
        for seg in segs {
            if let Seg::Tab { width, .. } = seg {
                *width = self.tab_width(x);
            }
            x += seg.width();
        }
    }

    /// The lines for `width` (`None`: no wrapping); `split` lets a word longer
    /// than a line break between graphemes.
    pub fn lines(&self, width: Option<Pixels>, split: bool, window: &Window) -> Rc<ProseLines> {
        if let Some((w, s, lines)) = self.cache.borrow().as_ref()
            && *w == width
            && *s == split
        {
            return lines.clone();
        }
        let lines = Rc::new(self.lay_out(width, split, window));
        *self.cache.borrow_mut() = Some((width, split, lines.clone()));
        lines
    }

    fn lay_out(&self, width: Option<Pixels>, split: bool, window: &Window) -> ProseLines {
        let content = &self.content;
        let nowrap = content.base.white_space == gpui::WhiteSpace::Nowrap;
        let wrap_width = if nowrap { None } else { width };
        let items = &content.items;

        // The paragraph as one string for UAX #14: a chip or a box is an object
        // replacement character, a break a newline.
        let mut combined = String::new();
        let mut starts = Vec::with_capacity(items.len());
        for item in items {
            starts.push(combined.len());
            match item.kind {
                ItemKind::Text => combined.push_str(&content.text[item.range.clone()]),
                ItemKind::Chip | ItemKind::Box(_) => combined.push(OBJECT),
                ItemKind::Break => combined.push('\n'),
                ItemKind::Tab => combined.push('\t'),
            }
        }

        struct Word {
            segs: Vec<Seg>,
            hard: Option<usize>,
        }
        let mut words: Vec<Word> = Vec::new();
        let mut from = 0;
        let mut index = 0;
        for (at, opportunity) in linebreaks(&combined) {
            if nowrap && opportunity == BreakOpportunity::Allowed {
                continue;
            }
            let mut segs = Vec::new();
            let mut hard = None;
            while index < items.len() {
                let start = starts[index];
                let end = starts.get(index + 1).copied().unwrap_or(combined.len());
                if start >= at {
                    break;
                }
                let lo = from.max(start) - start;
                let hi = at.min(end) - start;
                if lo < hi {
                    let item = &items[index];
                    match item.kind {
                        ItemKind::Text => {
                            let base = item.range.start;
                            segs.push(self.text_seg(index, base + lo..base + hi, window));
                        }
                        ItemKind::Chip => segs.push(Seg::Chip {
                            item: index,
                            width: self.chips[index].as_ref().map_or(px(0.), |c| c.1),
                        }),
                        ItemKind::Box(b) => segs.push(Seg::Box {
                            item: index,
                            width: self.box_sizes.get(b).map_or(px(0.), |s| s.width),
                        }),
                        ItemKind::Tab => segs.push(Seg::Tab {
                            item: index,
                            width: px(0.),
                        }),
                        ItemKind::Break => hard = Some(index),
                    }
                }
                if end <= at {
                    index += 1;
                } else {
                    break;
                }
            }
            words.push(Word { segs, hard });
            from = at;
        }

        // Greedy filling, as core's flow fills.
        let eps = px(0.5);
        let mut raw: Vec<RawLine> = Vec::new();
        let mut current = RawLine {
            segs: Vec::new(),
            start: 0,
            hard_break: None,
        };
        let mut x = px(0.);
        for word in words {
            let mut segs = word.segs;
            loop {
                if segs.is_empty() {
                    break;
                }
                self.place_tabs(&mut segs, x);
                let full: Pixels = segs.iter().map(Seg::width).sum();
                let space = match segs.last() {
                    Some(Seg::Text { space, .. }) => *space,
                    Some(Seg::Tab { width, .. }) => *width,
                    _ => px(0.),
                };
                let trimmed = full - space;
                if let Some(limit) = wrap_width
                    && !current.segs.is_empty()
                    && x + trimmed > limit + eps
                {
                    let start = self.seg_start(&segs[0]);
                    raw.push(std::mem::replace(
                        &mut current,
                        RawLine {
                            segs: Vec::new(),
                            start,
                            hard_break: None,
                        },
                    ));
                    x = px(0.);
                    self.place_tabs(&mut segs, x);
                }
                match wrap_width {
                    Some(limit) if split && current.segs.is_empty() && trimmed > limit + eps => {
                        let (head, tail) = self.split_word(segs, limit, window);
                        let next = tail.first().map(|s| self.seg_start(s));
                        current.segs = head;
                        let start = next.unwrap_or(current.start);
                        raw.push(std::mem::replace(
                            &mut current,
                            RawLine {
                                segs: Vec::new(),
                                start,
                                hard_break: None,
                            },
                        ));
                        segs = tail;
                    }
                    _ => {
                        x += full;
                        current.segs.extend(segs);
                        break;
                    }
                }
            }
            if let Some(break_item) = word.hard {
                current.hard_break = Some(break_item);
                let start = items[break_item].range.end;
                raw.push(std::mem::replace(
                    &mut current,
                    RawLine {
                        segs: Vec::new(),
                        start,
                        hard_break: None,
                    },
                ));
                x = px(0.);
            }
        }
        // A paragraph that ends in a hard break shows the empty line after it,
        // where an editor's caret goes (Lexical draws one).
        let ends_in_break = items.last().is_some_and(|i| i.kind == ItemKind::Break);
        if !current.segs.is_empty() || raw.is_empty() || ends_in_break {
            raw.push(current);
        }

        // Shape each line's runs and stack the lines.
        let (strut_height, strut_baseline) = metrics(&content.base, content.rem, window);
        let mut out = ProseLines::default();
        let mut top = px(0.);
        for line in raw {
            let fragments = self.fragments(line.segs, strut_height - strut_baseline, window);
            let mut above = strut_baseline;
            let mut below = strut_height - strut_baseline;
            for fragment in &fragments {
                let (a, b) = match &fragment.kind {
                    FragmentKind::Text {
                        line_height,
                        baseline,
                        ..
                    } => (*baseline, *line_height - *baseline),
                    FragmentKind::Chip { above, height, .. } => (*above, *height - *above),
                    FragmentKind::Box { index, above } => {
                        let height = self.box_sizes.get(*index).map_or(px(0.), |s| s.height);
                        (*above, height - *above)
                    }
                    FragmentKind::Tab => (px(0.), px(0.)),
                };
                above = above.max(a);
                below = below.max(b);
            }
            let line_width = fragments
                .iter()
                .filter(|f| !matches!(f.kind, FragmentKind::Tab) || f.width > px(0.))
                .map(|f| f.x + content_width(f))
                .fold(px(0.), Pixels::max);
            out.width = out.width.max(line_width);
            let start = fragments
                .first()
                .map_or(line.start, |f| f.range.start.min(line.start));
            let end = fragments.last().map_or(start, |f| f.range.end);
            let hard_break = line.hard_break.map(|i| items[i].range.clone());
            out.lines.push(ProseLine {
                top,
                baseline: above,
                height: above + below,
                width: line_width,
                start: if fragments.is_empty() {
                    line.start
                } else {
                    start
                },
                end: if fragments.is_empty() {
                    line.start
                } else {
                    end
                },
                hard_break,
                fragments,
            });
            top += above + below;
        }
        out.height = top;
        out
    }

    /// Where a segment starts in the paragraph.
    fn seg_start(&self, seg: &Seg) -> usize {
        match seg {
            Seg::Text { range, .. } => range.start,
            other => self.content.items[other.item()].range.start,
        }
    }

    /// Splits a word wider than `limit`: as much as fits (at least one grapheme),
    /// and the rest.
    fn split_word(&self, segs: Vec<Seg>, limit: Pixels, window: &Window) -> (Vec<Seg>, Vec<Seg>) {
        let mut head = Vec::new();
        let mut x = px(0.);
        let mut rest = segs.into_iter();
        while let Some(seg) = rest.next() {
            if x + seg.width() <= limit {
                x += seg.width();
                head.push(seg);
                continue;
            }
            match seg {
                Seg::Text { item, range, .. } => {
                    let style = &self.content.items[item].style;
                    let slice = &self.content.text[range.clone()];
                    let shaped = shape(slice, style, self.content.rem, window);
                    let at = shaped.index_for_x(limit - x).unwrap_or(slice.len());
                    let mut cut = slice
                        .grapheme_indices(true)
                        .map(|(i, _)| i)
                        .take_while(|i| *i <= at)
                        .last()
                        .unwrap_or(0);
                    if cut == 0 && head.is_empty() {
                        cut = slice
                            .grapheme_indices(true)
                            .nth(1)
                            .map_or(slice.len(), |(i, _)| i);
                    }
                    if cut > 0 {
                        head.push(self.text_seg(item, range.start..range.start + cut, window));
                    }
                    let mut tail = Vec::new();
                    if range.start + cut < range.end {
                        tail.push(self.text_seg(item, range.start + cut..range.end, window));
                    }
                    tail.extend(rest);
                    return (head, tail);
                }
                atomic => {
                    if head.is_empty() {
                        head.push(atomic);
                        return (head, rest.collect());
                    }
                    let mut tail = vec![atomic];
                    tail.extend(rest);
                    return (head, tail);
                }
            }
        }
        (head, Vec::new())
    }

    /// A line's fragments: adjacent pieces of one item shaped together, the
    /// line's trailing white space hanging (kept in the range, not drawn).
    fn fragments(&self, segs: Vec<Seg>, strut_descent: Pixels, window: &Window) -> Vec<Fragment> {
        let content = &self.content;
        let mut runs: Vec<Seg> = Vec::new();
        for seg in segs {
            if let (
                Some(Seg::Text {
                    item: last_item,
                    range: last_range,
                    ..
                }),
                Seg::Text { item, range, .. },
            ) = (runs.last_mut(), &seg)
                && *last_item == *item
                && last_range.end == range.start
            {
                last_range.end = range.end;
                continue;
            }
            runs.push(seg);
        }
        let last = runs.len().saturating_sub(1);
        let mut x = px(0.);
        let mut fragments = Vec::with_capacity(runs.len());
        for (i, run) in runs.into_iter().enumerate() {
            match run {
                Seg::Text { item, range, .. } => {
                    let style = &content.items[item].style;
                    let slice = &content.text[range.clone()];
                    // The line's trailing white space hangs: drawn nowhere.
                    let drawn = if i == last { slice.trim_end() } else { slice };
                    if drawn.is_empty() && i == last {
                        fragments.push(Fragment {
                            range,
                            x,
                            width: px(0.),
                            kind: FragmentKind::Text {
                                shaped: shape("", style, content.rem, window),
                                line_height: metrics(style, content.rem, window).0,
                                baseline: metrics(style, content.rem, window).1,
                            },
                        });
                        continue;
                    }
                    let shaped = shape(drawn, style, content.rem, window);
                    let (line_height, baseline) = metrics(style, content.rem, window);
                    let width = shaped.width;
                    fragments.push(Fragment {
                        range,
                        x,
                        width,
                        kind: FragmentKind::Text {
                            shaped,
                            line_height,
                            baseline: baseline + content.items[item].shift,
                        },
                    });
                    x += width;
                }
                Seg::Chip { item, width } => {
                    let style = &content.items[item].style;
                    let (line_height, _) = metrics(style, content.rem, window);
                    let height = line_height + content.chip.padding_y * 2.;
                    let below = strut_descent.min(height) - content.items[item].shift;
                    let shaped = self.chips[item]
                        .as_ref()
                        .map(|c| c.0.clone())
                        .unwrap_or_default();
                    fragments.push(Fragment {
                        range: content.items[item].range.clone(),
                        x,
                        width,
                        kind: FragmentKind::Chip {
                            shaped,
                            line_height,
                            above: height - below,
                            height,
                        },
                    });
                    x += width;
                }
                Seg::Box { item, width } => {
                    let ItemKind::Box(index) = content.items[item].kind else {
                        continue;
                    };
                    let height = self.box_sizes.get(index).map_or(px(0.), |s| s.height);
                    let below = strut_descent.min(height);
                    fragments.push(Fragment {
                        range: content.items[item].range.clone(),
                        x,
                        width,
                        kind: FragmentKind::Box {
                            index,
                            above: height - below,
                        },
                    });
                    x += width;
                }
                Seg::Tab { item, .. } => {
                    let width = self.tab_width(x);
                    fragments.push(Fragment {
                        range: content.items[item].range.clone(),
                        x,
                        width,
                        kind: FragmentKind::Tab,
                    });
                    x += width;
                }
            }
        }
        // A tab that ends a line hangs too.
        if let Some(f) = fragments.last_mut()
            && matches!(f.kind, FragmentKind::Tab)
        {
            f.width = px(0.);
        }
        fragments
    }
}

/// A fragment's drawn width (a chip's includes its padding).
fn content_width(fragment: &Fragment) -> Pixels {
    fragment.width
}

/// One visual row of a code line.
#[derive(Clone, Debug)]
pub(crate) struct CodeRow {
    /// Its range within the logical line.
    pub start: usize,
    pub end: usize,
    /// The unwrapped layout's x at the row's start.
    pub x0: Pixels,
    pub width: Pixels,
}

/// One logical line of code, wrapped.
#[derive(Debug)]
pub(crate) struct CodeLine {
    /// Where the line starts in the code.
    pub start: usize,
    pub wrapped: WrappedLine,
    pub top: Pixels,
    pub rows: Vec<CodeRow>,
    pub align: TextAlign,
}

/// A code block's lines for one width.
#[derive(Debug, Default)]
pub(crate) struct CodeLines {
    pub lines: Vec<CodeLine>,
    pub line_height: Pixels,
    /// The baseline, from a row's top.
    pub baseline: Pixels,
    pub width: Pixels,
    pub height: Pixels,
}

/// Lays out code as core CodeBlock's wrapped lines do: GPUI's wrapping at
/// `wrap_width`, each logical line aligned to its own direction (FR6).
pub(crate) fn lay_out_code(
    text: &str,
    tokens: &[TokenLine],
    colors: &dyn Fn(&str) -> Option<gpui::Hsla>,
    style: &TextStyle,
    rem: Pixels,
    wrap_width: Option<Pixels>,
    window: &Window,
) -> CodeLines {
    let font_size = style.font_size.to_pixels(rem);
    let line_height = window.pixel_snap(style.line_height_in_pixels(rem));
    // The runs over the whole code: each token in its color.
    let mut runs: Vec<TextRun> = Vec::new();
    let mut at = 0;
    let mut line_start = 0;
    for (index, line) in text.split('\n').enumerate() {
        let line_end = line_start + line.len();
        if let Some(line_tokens) = tokens.get(index) {
            for token in line_tokens {
                let start = (line_start + token.start).min(line_end);
                let end = (line_start + token.end).min(line_end);
                let Some(color) = colors(&token.ty) else {
                    continue;
                };
                if start < at
                    || start >= end
                    || !text.is_char_boundary(start)
                    || !text.is_char_boundary(end)
                {
                    continue;
                }
                if start > at {
                    runs.push(style.to_run(start - at));
                }
                runs.push(TextRun {
                    color,
                    ..style.to_run(end - start)
                });
                at = end;
            }
        }
        line_start = line_end + 1;
    }
    if at < text.len() {
        runs.push(style.to_run(text.len() - at));
    }
    let shaped = window
        .text_system()
        .shape_text(
            SharedString::from(text.to_string()),
            font_size,
            &runs,
            wrap_width,
            None,
        )
        .unwrap_or_default();
    let text_system = window.text_system();
    let baseline = text_system.baseline_offset(
        text_system.resolve_font(&style.font()),
        font_size,
        line_height,
    );
    let mut out = CodeLines {
        line_height,
        baseline,
        ..CodeLines::default()
    };
    let mut start = 0;
    let mut top = px(0.);
    for wrapped in shaped {
        let len = wrapped.len();
        let line_text = &text[start..start + len];
        let layout = &wrapped.unwrapped_layout;
        let mut boundaries: Vec<(usize, Pixels)> = wrapped
            .wrap_boundaries()
            .iter()
            .map(|b| {
                let glyph = &layout.runs[b.run_ix].glyphs[b.glyph_ix];
                (glyph.index, glyph.position.x)
            })
            .collect();
        boundaries.push((len, layout.width));
        let mut rows = Vec::with_capacity(boundaries.len());
        let mut row_start = (0, px(0.));
        for (end, end_x) in boundaries {
            rows.push(CodeRow {
                start: row_start.0,
                end,
                x0: row_start.1,
                width: end_x - row_start.1,
            });
            row_start = (end, end_x);
        }
        let align = match super::super::direction::code_line_direction(line_text) {
            Direction::Ltr => TextAlign::Left,
            Direction::Rtl => TextAlign::Right,
        };
        let height = wrapped.size(line_height).height;
        out.width = out.width.max(wrapped.size(line_height).width);
        out.lines.push(CodeLine {
            start,
            wrapped,
            top,
            rows,
            align,
        });
        top += height;
        start += len + 1;
    }
    out.width = out.width.ceil();
    out.height = top;
    out
}

/// A visual line of a laid-out paragraph, in the paragraph's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineInfo {
    /// Its text range (a hard break that ends it lies just after `end`).
    pub start: usize,
    /// The end of its text range.
    pub end: usize,
    /// Its top, from the paragraph's top.
    pub top: Pixels,
    /// Its height.
    pub height: Pixels,
    /// The baseline, from the paragraph's top.
    pub baseline: Pixels,
    /// Where its content starts (after alignment) and its width.
    pub left: Pixels,
    /// The width of its content.
    pub width: Pixels,
    /// It ends at a hard break or the paragraph's end, not a soft wrap.
    pub hard_end: bool,
}

/// A caret's place: its x, its line's top and height, and the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretPosition {
    /// The caret's x, from the paragraph's left.
    pub x: Pixels,
    /// Its line's top.
    pub top: Pixels,
    /// Its line's height.
    pub height: Pixels,
    /// The line's index.
    pub line: usize,
}

#[derive(Clone, Debug)]
pub(crate) enum Lines {
    Prose(Rc<ProseLines>),
    Code(Rc<CodeLines>),
}

/// A paragraph laid out at its width: its lines and the geometry an editor
/// reads (in the paragraph's own coordinates, its top left at zero).
#[derive(Clone)]
pub struct ParagraphLayout {
    pub(crate) lines: Lines,
    pub(crate) infos: Vec<LineInfo>,
    /// Each prose line's alignment offset.
    pub(crate) offsets: Vec<Pixels>,
    pub(crate) text: SharedString,
    pub(crate) links: Rc<[LinkSpan]>,
    pub(crate) leaves: Rc<[(NodeId, Range<usize>)]>,
    pub(crate) box_ids: Rc<[(NodeId, Range<usize>)]>,
    pub(crate) size: Size<Pixels>,
    pub(crate) space_width: Pixels,
}

impl std::fmt::Debug for ParagraphLayout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParagraphLayout")
            .field("text", &self.text)
            .field("lines", &self.infos)
            .field("size", &self.size)
            .finish()
    }
}

impl ParagraphLayout {
    pub(crate) fn prose(
        lines: Rc<ProseLines>,
        prepared: &Prepared,
        width: Pixels,
        align: TextAlign,
        window: &Window,
    ) -> Self {
        let content = &prepared.content;
        let align = align.resolve(window.text_direction() == gpui::TextDirection::Rtl);
        let offsets: Vec<Pixels> = lines
            .lines
            .iter()
            .map(|line| match align {
                TextAlign::Center => ((width - line.width) / 2.).max(px(0.)),
                TextAlign::Right | TextAlign::End => (width - line.width).max(px(0.)),
                TextAlign::Left | TextAlign::Start => px(0.),
            })
            .collect();
        let count = lines.lines.len();
        let infos = lines
            .lines
            .iter()
            .enumerate()
            .map(|(i, line)| LineInfo {
                start: line.start,
                end: line.end,
                top: line.top,
                height: line.height,
                baseline: line.top + line.baseline,
                left: offsets[i],
                width: line.width,
                hard_end: line.hard_break.is_some() || i + 1 == count,
            })
            .collect();
        let box_ids = content
            .items
            .iter()
            .filter(|i| matches!(i.kind, ItemKind::Box(_)))
            .map(|i| (i.id, i.range.clone()))
            .collect();
        ParagraphLayout {
            size: size(width, lines.height),
            lines: Lines::Prose(lines),
            infos,
            offsets,
            text: content.text.clone().into(),
            links: content.links.clone().into(),
            leaves: content.leaves.clone().into(),
            box_ids,
            space_width: shape(" ", &content.base, content.rem, window).width,
        }
    }

    pub(crate) fn code(
        lines: Rc<CodeLines>,
        text: SharedString,
        width: Pixels,
        space: Pixels,
    ) -> Self {
        let mut infos = Vec::new();
        for line in &lines.lines {
            let rows = line.rows.len();
            for (r, row) in line.rows.iter().enumerate() {
                // A code line's alignment is physical already (its own direction's).
                let left = match line.align {
                    TextAlign::Right | TextAlign::End => width - row.width,
                    TextAlign::Center => (width - row.width) / 2.,
                    TextAlign::Left | TextAlign::Start => px(0.),
                };
                let top = line.top + lines.line_height * r as f32;
                infos.push(LineInfo {
                    start: line.start + row.start,
                    end: line.start + row.end,
                    top,
                    height: lines.line_height,
                    baseline: top + lines.baseline,
                    left,
                    width: row.width,
                    hard_end: r + 1 == rows,
                });
            }
        }
        if infos.is_empty() {
            infos.push(LineInfo {
                start: 0,
                end: 0,
                top: px(0.),
                height: lines.line_height,
                baseline: lines.baseline,
                left: px(0.),
                width: px(0.),
                hard_end: true,
            });
        }
        ParagraphLayout {
            size: size(width, lines.height.max(lines.line_height)),
            lines: Lines::Code(lines),
            infos,
            offsets: Vec::new(),
            text,
            links: Rc::from(Vec::new()),
            leaves: Rc::from(Vec::new()),
            box_ids: Rc::from(Vec::new()),
            space_width: space,
        }
    }

    /// The paragraph's text, whose byte offsets every query takes.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Its laid-out size.
    pub fn size(&self) -> Size<Pixels> {
        self.size
    }

    /// Its visual lines, top to bottom.
    pub fn lines(&self) -> &[LineInfo] {
        &self.infos
    }

    /// How many visual lines it has.
    pub fn line_count(&self) -> usize {
        self.infos.len()
    }

    /// Each leaf node's range in the text (text runs, breaks, tabs, boxes).
    pub fn leaf_ranges(&self) -> &[(NodeId, Range<usize>)] {
        &self.leaves
    }

    /// Each link's place.
    pub fn links(&self) -> &[LinkSpan] {
        &self.links
    }

    /// Each inline box's node and its offset range (one object replacement
    /// character).
    pub fn boxes(&self) -> &[(NodeId, Range<usize>)] {
        &self.box_ids
    }

    /// The line an offset is on; at a soft wrap, `affinity` picks the side.
    pub fn line_for_offset(&self, offset: usize, affinity: Affinity) -> usize {
        let offset = offset.min(self.text.len());
        let mut wrapped_end = None;
        for (i, line) in self.infos.iter().enumerate() {
            if offset < line.start {
                break;
            }
            if offset <= line.end {
                if offset == line.end && !line.hard_end && affinity == Affinity::Downstream {
                    // A soft wrap: the offset also starts the next line.
                    wrapped_end = Some(i);
                    continue;
                }
                return i;
            }
        }
        wrapped_end.unwrap_or_else(|| {
            self.infos
                .iter()
                .rposition(|l| l.start <= offset)
                .unwrap_or(0)
        })
    }

    /// The x of `offset` on line `line`, alignment included.
    fn x_on_line(&self, line: usize, offset: usize) -> Pixels {
        let info = self.infos[line];
        match &self.lines {
            Lines::Prose(prose) => {
                let l = &prose.lines[line];
                let dx = self.offsets[line];
                let mut x = px(0.);
                for (i, f) in l.fragments.iter().enumerate() {
                    if offset < f.range.start {
                        break;
                    }
                    let last = i + 1 == l.fragments.len();
                    if offset < f.range.end || (offset == f.range.end && last) {
                        return dx + f.x + fragment_x(f, offset);
                    }
                    x = f.x + f.width;
                }
                dx + x
            }
            Lines::Code(code) => {
                let (line_index, row) = code_row(code, line);
                let l = &code.lines[line_index];
                let r = &l.rows[row];
                let local = offset.saturating_sub(l.start).clamp(r.start, r.end);
                info.left + l.wrapped.unwrapped_layout.x_for_index(local) - r.x0
            }
        }
    }

    /// Where a caret at `offset` is drawn.
    pub fn position_for_offset(&self, offset: usize, affinity: Affinity) -> CaretPosition {
        let line = self.line_for_offset(offset, affinity);
        let info = self.infos[line];
        CaretPosition {
            x: self.x_on_line(line, offset.clamp(info.start, info.end)),
            top: info.top,
            height: info.height,
            line,
        }
    }

    /// The offset closest to `x` on line `line`, and the side it belongs to.
    pub fn offset_on_line(&self, line: usize, x: Pixels) -> (usize, Affinity) {
        let line = line.min(self.infos.len() - 1);
        let info = self.infos[line];
        let upstream_end = (
            info.end,
            if info.hard_end {
                Affinity::Downstream
            } else {
                Affinity::Upstream
            },
        );
        match &self.lines {
            Lines::Prose(prose) => {
                let l = &prose.lines[line];
                let x = x - self.offsets[line];
                if x <= px(0.) || l.fragments.is_empty() {
                    return (info.start, Affinity::Downstream);
                }
                for f in &l.fragments {
                    if x < f.x + f.width {
                        let offset = fragment_offset(f, x - f.x, &self.text);
                        return if offset == info.end {
                            upstream_end
                        } else {
                            (offset, Affinity::Downstream)
                        };
                    }
                }
                // Past the content: the line's end, before any hanging space it drew.
                upstream_end
            }
            Lines::Code(code) => {
                let (line_index, row) = code_row(code, line);
                let l = &code.lines[line_index];
                let r = &l.rows[row];
                let local_x = (x - info.left).max(px(0.)) + r.x0;
                let index = closest_boundary(&l.wrapped.unwrapped_layout, local_x, r.start..r.end);
                let offset = l.start + index;
                if offset == info.end {
                    upstream_end
                } else {
                    (offset, Affinity::Downstream)
                }
            }
        }
    }

    /// Hit testing: the offset closest to a point, and its side of a wrap.
    pub fn offset_for_position(&self, position: Point<Pixels>) -> (usize, Affinity) {
        let line = self
            .infos
            .iter()
            .position(|l| position.y < l.top + l.height)
            .unwrap_or(self.infos.len() - 1);
        self.offset_on_line(line, position.x)
    }

    /// The rectangles that show `range` selected, one per line it touches; a
    /// selected hard break shows as a space's width.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.rects(range, true)
    }

    fn rects(&self, range: Range<usize>, breaks: bool) -> Vec<Bounds<Pixels>> {
        let mut rects = Vec::new();
        if range.start >= range.end {
            return rects;
        }
        let count = self.infos.len();
        for (i, info) in self.infos.iter().enumerate() {
            let s = range.start.max(info.start);
            let e = range.end.min(info.end);
            let covers_break = breaks
                && info.hard_end
                && i + 1 < count
                && range.start <= info.end
                && range.end > info.end;
            if s > e || (s == e && !covers_break) {
                continue;
            }
            let left = self.x_on_line(i, s);
            let mut right = self.x_on_line(i, e);
            if covers_break {
                right += self.space_width;
            }
            if right > left {
                rects.push(Bounds::from_corners(
                    point(left, info.top),
                    point(right, info.top + info.height),
                ));
            }
        }
        rects
    }

    /// Line `line`'s text range: where Home and End go.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let info = self.infos[line.min(self.infos.len() - 1)];
        info.start..info.end
    }

    /// The offset a caret moving up from `offset` reaches with its goal `x`, or
    /// `None` on the first line (the caller moves to the block above).
    pub fn offset_above(
        &self,
        offset: usize,
        affinity: Affinity,
        goal_x: Pixels,
    ) -> Option<(usize, Affinity)> {
        let line = self.line_for_offset(offset, affinity);
        (line > 0).then(|| self.offset_on_line(line - 1, goal_x))
    }

    /// The offset a caret moving down reaches, or `None` on the last line.
    pub fn offset_below(
        &self,
        offset: usize,
        affinity: Affinity,
        goal_x: Pixels,
    ) -> Option<(usize, Affinity)> {
        let line = self.line_for_offset(offset, affinity);
        (line + 1 < self.infos.len()).then(|| self.offset_on_line(line + 1, goal_x))
    }

    fn buffer(&self) -> EditBuffer {
        EditBuffer::new(self.text.to_string(), true)
    }

    /// The word (or run of white space) around `offset`: a double click's.
    pub fn word_range(&self, offset: usize) -> Range<usize> {
        self.buffer().word_range_at(offset.min(self.text.len()))
    }

    /// Where Ctrl+Left lands from `offset`: the start of the word before it.
    pub fn previous_word_start(&self, offset: usize) -> usize {
        self.buffer().previous_word(offset.min(self.text.len()))
    }

    /// Where Ctrl+Right lands: the end of the word after it.
    pub fn next_word_end(&self, offset: usize) -> usize {
        self.buffer().next_word(offset.min(self.text.len()))
    }

    /// The grapheme boundary before `offset` (an inline box is one grapheme).
    pub fn previous_grapheme(&self, offset: usize) -> usize {
        self.buffer().previous_grapheme(offset.min(self.text.len()))
    }

    /// The grapheme boundary after `offset`.
    pub fn next_grapheme(&self, offset: usize) -> usize {
        self.buffer().next_grapheme(offset.min(self.text.len()))
    }

    /// The link at a point, if the point is over one of its fragments.
    pub fn link_at(&self, position: Point<Pixels>) -> Option<&LinkSpan> {
        let line = self
            .infos
            .iter()
            .position(|l| position.y >= l.top && position.y < l.top + l.height)?;
        let info = self.infos[line];
        if position.x < info.left || position.x > info.left + info.width {
            return None;
        }
        let (offset, _) = self.offset_on_line(line, position.x);
        let probe = if offset < info.end {
            offset
        } else {
            offset.saturating_sub(1)
        };
        self.links
            .iter()
            .find(|l| l.range.start <= probe && probe < l.range.end)
    }

    /// The bounds of `range`'s text on each line it touches (a link's, say).
    pub fn range_bounds(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.rects(range, false)
    }
}

/// The character boundary in `range` closest to `x`: each glyph's start, and
/// the range's end (GPUI's own `closest_index_for_x` ends past a line's last glyph
/// start, which would put a click on the last character after it).
fn closest_boundary(layout: &gpui::LineLayout, x: Pixels, range: Range<usize>) -> usize {
    let mut best = (range.start, None::<Pixels>);
    let mut consider = |index: usize, at: Pixels| {
        let distance = (at - x).abs();
        if best.1.is_none_or(|d| distance < d) {
            best = (index, Some(distance));
        }
    };
    for run in &layout.runs {
        for glyph in &run.glyphs {
            if glyph.index >= range.start && glyph.index < range.end {
                consider(glyph.index, glyph.position.x);
            }
        }
    }
    let end_x = if range.end >= layout.len {
        layout.width
    } else {
        layout.x_for_index(range.end)
    };
    consider(range.end, end_x);
    best.0
}

/// The visual row of a code layout's flat row index.
fn code_row(code: &CodeLines, mut flat: usize) -> (usize, usize) {
    for (l, line) in code.lines.iter().enumerate() {
        if flat < line.rows.len() {
            return (l, flat);
        }
        flat -= line.rows.len();
    }
    let last = code.lines.len().saturating_sub(1);
    (
        last,
        code.lines
            .get(last)
            .map_or(0, |l| l.rows.len().saturating_sub(1)),
    )
}

/// The x of `offset` within a fragment.
fn fragment_x(f: &Fragment, offset: usize) -> Pixels {
    match &f.kind {
        FragmentKind::Text { shaped, .. } => {
            let local = offset.saturating_sub(f.range.start).min(shaped.len());
            shaped.x_for_index(local)
        }
        FragmentKind::Chip { shaped, .. } => {
            if offset <= f.range.start {
                px(0.)
            } else if offset >= f.range.end {
                f.width
            } else {
                let pad = (f.width - shaped.width.ceil()) / 2.;
                pad + shaped.x_for_index(offset - f.range.start)
            }
        }
        FragmentKind::Box { .. } | FragmentKind::Tab => {
            if offset <= f.range.start {
                px(0.)
            } else {
                f.width
            }
        }
    }
}

/// The offset closest to `x` within a fragment.
fn fragment_offset(f: &Fragment, x: Pixels, text: &str) -> usize {
    match &f.kind {
        FragmentKind::Text { shaped, .. } => {
            let index = closest_boundary(shaped, x, 0..shaped.len());
            let offset = f.range.start + index;
            // Snap to a character boundary.
            let mut offset = offset.min(f.range.end);
            while offset > f.range.start && !text.is_char_boundary(offset) {
                offset -= 1;
            }
            offset
        }
        FragmentKind::Chip { shaped, .. } => {
            let pad = (f.width - shaped.width.ceil()) / 2.;
            if x <= pad / 2. {
                return f.range.start;
            }
            if x >= f.width - pad / 2. {
                return f.range.end;
            }
            let index = closest_boundary(shaped, x - pad, 0..shaped.len());
            f.range.start + index
        }
        FragmentKind::Box { .. } | FragmentKind::Tab => {
            if x < f.width / 2. {
                f.range.start
            } else {
                f.range.end
            }
        }
    }
}
