//! The view's half of selection movement: the engine's
//! [SelectionLayout](crate::lexical::modify::SelectionLayout) answered from the
//! geometry each paragraph recorded in the last frame (the browser's
//! Selection.modify by line boundary, and its vertical caret movement).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{Pixels, px};

use super::document::{DocumentMap, TextPos};
use crate::lexical::modify::SelectionLayout;
use crate::lexical::{Cx, Point};
use crate::surface::{Affinity, ParagraphGeometry, ParagraphRegistry};

/// The geometry behind line-boundary and vertical moves: the document map of
/// the last reconciliation, the paragraphs' geometry from the last frame, the
/// caret's side of a soft wrap and the goal x of a run of vertical moves.
pub struct ViewLayout {
    pub(crate) map: RefCell<Rc<DocumentMap>>,
    pub(crate) registry: ParagraphRegistry,
    /// The caret's side of a soft wrap.
    pub(crate) affinity: Cell<Affinity>,
    /// The x, in window coordinates, a run of Up and Down presses keeps.
    pub(crate) goal_x: Cell<Option<Pixels>>,
}

impl ViewLayout {
    /// A layout over registry, with an empty map.
    pub fn new(registry: ParagraphRegistry) -> Self {
        ViewLayout {
            map: RefCell::new(Rc::new(DocumentMap::default())),
            registry,
            affinity: Cell::new(Affinity::Downstream),
            goal_x: Cell::new(None),
        }
    }

    fn geometry(&self, map: &DocumentMap, entry: usize) -> Option<ParagraphGeometry> {
        self.registry.get(map.entries.get(entry)?.id)
    }

    /// The caret's x for pos, in window coordinates.
    pub fn caret_x(&self, pos: TextPos) -> Option<Pixels> {
        let map = self.map.borrow().clone();
        let geo = self.geometry(&map, pos.entry)?;
        Some(geo.caret_bounds(pos.offset, self.affinity.get()).origin.x)
    }

    /// The paragraph entry above (backward) or below the line holding pos:
    /// the nearest row of paragraphs on screen past that line, and in it the
    /// one under x (a table's cell in the same column), else the nearest.
    fn neighbour(
        &self,
        map: &DocumentMap,
        pos: TextPos,
        x: Pixels,
        backward: bool,
    ) -> Option<usize> {
        let geo = self.geometry(map, pos.entry)?;
        let line = geo
            .layout
            .position_for_offset(pos.offset, self.affinity.get());
        let top = geo.bounds.top() + line.top;
        let bottom = top + line.height;
        let mut best: Option<(Pixels, Pixels, usize)> = None;
        for (index, entry) in map.entries.iter().enumerate() {
            if index == pos.entry {
                continue;
            }
            let Some(g) = self.registry.get(entry.id) else {
                continue;
            };
            let b = g.bounds;
            let distance = if backward {
                if b.bottom() > top + px(0.5) {
                    continue;
                }
                top - b.bottom()
            } else {
                if b.top() < bottom - px(0.5) {
                    continue;
                }
                b.top() - bottom
            };
            let dx = if x < b.left() {
                b.left() - x
            } else if x > b.right() {
                x - b.right()
            } else {
                px(0.)
            };
            // The nearest row first (within a pixel), then the nearest by x.
            let better = match best {
                None => true,
                Some((d, bx, _)) => {
                    distance + px(1.) < d || ((distance - d).abs() <= px(1.) && dx < bx)
                }
            };
            if better {
                best = Some((distance, dx, index));
            }
        }
        best.map(|(_, _, index)| index)
    }

    /// The position one line up or down from pos at x, or None when no line
    /// is there.
    pub fn vertical_pos(
        &self,
        pos: TextPos,
        x: Pixels,
        backward: bool,
    ) -> Option<(TextPos, Affinity)> {
        let map = self.map.borrow().clone();
        let geo = self.geometry(&map, pos.entry)?;
        let local_x = x - geo.bounds.origin.x;
        let within = if backward {
            geo.layout
                .offset_above(pos.offset, self.affinity.get(), local_x)
        } else {
            geo.layout
                .offset_below(pos.offset, self.affinity.get(), local_x)
        };
        if let Some((offset, affinity)) = within {
            return Some((
                TextPos {
                    entry: pos.entry,
                    offset,
                },
                affinity,
            ));
        }
        let next = self.neighbour(&map, pos, x, backward)?;
        let g = self.geometry(&map, next)?;
        let line = if backward {
            g.layout.line_count().saturating_sub(1)
        } else {
            0
        };
        let (offset, affinity) = g.layout.offset_on_line(line, x - g.bounds.origin.x);
        Some((
            TextPos {
                entry: next,
                offset,
            },
            affinity,
        ))
    }
}

impl SelectionLayout for ViewLayout {
    fn line_boundary(&self, cx: &Cx, point: &Point, backward: bool) -> Option<Point> {
        let map = self.map.borrow().clone();
        let pos = map.pos_of_point(point)?;
        let geo = self.geometry(&map, pos.entry)?;
        let line = geo.layout.line_for_offset(pos.offset, self.affinity.get());
        let range = geo.layout.line_range(line);
        let offset = if backward { range.start } else { range.end };
        // At a soft wrap the end of a line is the start of the next one: the
        // caret stays on this line's side.
        self.affinity
            .set(if backward || geo.layout.lines()[line].hard_end {
                Affinity::Downstream
            } else {
                Affinity::Upstream
            });
        Some(map.point_at(
            cx,
            TextPos {
                entry: pos.entry,
                offset,
            },
        ))
    }

    fn vertical(&self, cx: &Cx, point: &Point, backward: bool) -> Option<Point> {
        let map = self.map.borrow().clone();
        let pos = map.pos_of_point(point)?;
        let x = match self.goal_x.get() {
            Some(x) => x,
            None => {
                let x = self.caret_x(pos)?;
                self.goal_x.set(Some(x));
                x
            }
        };
        let (target, affinity) = self.vertical_pos(pos, x, backward)?;
        self.affinity.set(affinity);
        Some(map.point_at(cx, target))
    }
}
