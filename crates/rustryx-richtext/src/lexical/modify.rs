//! Moving and extending the selection (RangeSelection.modify and the
//! deletion extension), without a DOM: characters by grapheme cluster, words
//! by Unicode word boundaries, and line boundaries through a layout hook the
//! view fills in.
//!
//! Ported from Lexical 0.52 (MIT, Meta Platforms): lexical/src/LexicalSelection.ts
//! (modify, $extendSelectionForDeletion). Lexical leaves the movement itself
//! to the browser's Selection.modify; this module does it on the model.

use unicode_segmentation::UnicodeSegmentation;

use super::cx::Cx;
use super::node::*;
use super::range_ops::{Alter, Granularity, step_grapheme};
use super::selection::{Point, PointRef, PointType};

/// The layout facts selection movement needs from the view: where visual
/// lines start and end, and what lies above or below a point. Without one,
/// a line is the whole block and vertical moves go to the block's edges.
pub trait SelectionLayout {
    /// The start (backward) or end of the visual line holding point.
    fn line_boundary(&self, cx: &Cx, point: &Point, backward: bool) -> Option<Point>;
    /// The point one line up (backward) or down from point, keeping the
    /// horizontal position; None at the first or last line.
    fn vertical(&self, cx: &Cx, point: &Point, backward: bool) -> Option<Point>;
}

impl Cx {
    /// RangeSelection.modify(alter, isBackward, granularity).
    pub fn selection_modify(&mut self, alter: Alter, is_backward: bool, granularity: Granularity) {
        if self.range_selection().is_none() {
            return;
        }
        if self.modify_selection_around_decorators_and_blocks(
            alter,
            is_backward,
            granularity,
            false,
        ) {
            return;
        }
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        let collapse = alter == Alter::Move;
        let focus_node = sel.focus.key;
        if granularity == Granularity::Character
            && self.node(focus_node).is_text()
            && self.is_unmergeable(focus_node)
        {
            let at_boundary = if is_backward {
                sel.focus.offset == 0
            } else {
                sel.focus.offset == self.get_text_content_size(focus_node)
            };
            if at_boundary {
                let sibling = if is_backward {
                    self.node(focus_node).prev
                } else {
                    self.node(focus_node).next
                };
                if let Some(s) = sibling.filter(|s| self.node(*s).is_text()) {
                    if collapse {
                        let off = if is_backward {
                            self.get_text_content_size(s)
                        } else {
                            0
                        };
                        self.set_selection_point(PointRef::Anchor, s, off, PointType::Text);
                        self.set_selection_point(PointRef::Focus, s, off, PointType::Text);
                    } else {
                        let len = self.get_text_content_size(s);
                        let t = self.node(s).text_str();
                        let off = if is_backward {
                            t.char_indices().last().map_or(0, |(i, _)| i)
                        } else {
                            t.chars().next().map_or(0, char::len_utf8)
                        };
                        let _ = len;
                        self.set_selection_point(PointRef::Focus, s, off, PointType::Text);
                    }
                    return;
                }
            }
        }
        let target = self.moved_point(&sel.focus, is_backward, granularity);
        if let Some(t) = target {
            self.set_selection_point(PointRef::Focus, t.key, t.offset, t.ty);
            if collapse {
                self.set_selection_point(PointRef::Anchor, t.key, t.offset, t.ty);
            }
        }
        if granularity == Granularity::LineBoundary {
            self.modify_selection_around_decorators_and_blocks(
                alter,
                is_backward,
                granularity,
                true,
            );
        }
    }

    /// Moves the selection's focus a line up or down (the browser's vertical
    /// caret movement); returns false at the first or last line.
    pub fn selection_move_vertical(&mut self, alter: Alter, is_backward: bool) -> bool {
        let Some(sel) = self.range_selection().cloned() else {
            return false;
        };
        let layout = self.editor.selection_layout();
        let target = match &layout {
            Some(l) => l.vertical(self, &sel.focus, is_backward),
            None => self.block_vertical(&sel.focus, is_backward),
        };
        let Some(t) = target else {
            return false;
        };
        self.set_selection_point(PointRef::Focus, t.key, t.offset, t.ty);
        if alter == Alter::Move {
            self.set_selection_point(PointRef::Anchor, t.key, t.offset, t.ty);
        }
        true
    }

    fn block_vertical(&self, point: &Point, is_backward: bool) -> Option<Point> {
        let block = self.find_text_block(point.key)?;
        let mut sib = if is_backward {
            self.node(block).prev
        } else {
            self.node(block).next
        };
        while let Some(s) = sib {
            if self.node(s).is_element() {
                let d = if is_backward {
                    self.get_last_descendant(s)
                } else {
                    self.get_first_descendant(s)
                };
                return Some(match d {
                    Some(t) if self.node(t).is_text() => Point::text(
                        t,
                        if is_backward {
                            self.get_text_content_size(t)
                        } else {
                            0
                        },
                    ),
                    _ => Point::element(
                        s,
                        if is_backward {
                            self.get_children_size(s)
                        } else {
                            0
                        },
                    ),
                });
            }
            sib = if is_backward {
                self.node(s).prev
            } else {
                self.node(s).next
            };
        }
        None
    }

    fn find_text_block(&self, key: NodeKey) -> Option<NodeKey> {
        let mut n = Some(key);
        while let Some(k) = n {
            if self.node(k).is_element() && !self.is_inline(k) {
                return Some(k);
            }
            n = self.node(k).parent;
        }
        None
    }

    /// The point a focus moves to by one unit of granularity.
    fn moved_point(
        &self,
        focus: &Point,
        is_backward: bool,
        granularity: Granularity,
    ) -> Option<Point> {
        match granularity {
            Granularity::Character => self.step_character(focus, is_backward),
            Granularity::Word => self.step_word(focus, is_backward),
            Granularity::LineBoundary => {
                if let Some(l) = self.editor.selection_layout() {
                    return l.line_boundary(self, focus, is_backward);
                }
                let block = self.find_text_block(focus.key)?;
                let d = if is_backward {
                    self.get_first_descendant(block)
                } else {
                    self.get_last_descendant(block)
                };
                Some(match d {
                    Some(t) if self.node(t).is_text() => Point::text(
                        t,
                        if is_backward {
                            0
                        } else {
                            self.get_text_content_size(t)
                        },
                    ),
                    _ => Point::element(
                        block,
                        if is_backward {
                            0
                        } else {
                            self.get_children_size(block)
                        },
                    ),
                })
            }
        }
    }

    /// The text leaves of the block holding key, in order, and line breaks.
    fn block_leaves(&self, block: NodeKey) -> Vec<NodeKey> {
        let mut out = Vec::new();
        let mut stack = self.get_children(block);
        stack.reverse();
        while let Some(n) = stack.pop() {
            let node = self.node(n);
            if node.is_element() && self.is_inline(n) {
                let mut kids = self.get_children(n);
                kids.reverse();
                stack.extend(kids);
            } else if !node.is_element() {
                out.push(n);
            }
        }
        out
    }

    fn step_character(&self, focus: &Point, is_backward: bool) -> Option<Point> {
        if focus.ty == PointType::Text {
            let len = self.get_text_content_size(focus.key);
            if (is_backward && focus.offset > 0) || (!is_backward && focus.offset < len) {
                return Some(Point::text(
                    focus.key,
                    self.grapheme_step(focus.key, focus.offset, is_backward),
                ));
            }
        }
        // Across a node boundary: the next leaf in the block, or the
        // neighbouring block's edge.
        let block = self.find_text_block(focus.key)?;
        let leaves = self.block_leaves(block);
        let current = if focus.ty == PointType::Text {
            leaves.iter().position(|k| *k == focus.key)
        } else {
            None
        };
        if let Some(i) = current {
            let next_i = if is_backward {
                i.checked_sub(1)
            } else {
                Some(i + 1).filter(|j| *j < leaves.len())
            };
            if let Some(j) = next_i {
                let n = leaves[j];
                if self.node(n).is_text() {
                    let len = self.get_text_content_size(n);
                    let off = if is_backward {
                        step_grapheme(self.node(n).text_str(), len, true)
                    } else {
                        step_grapheme(self.node(n).text_str(), 0, false)
                    };
                    return Some(Point::text(n, off));
                }
                let parent = self.get_parent_or_throw(n);
                let idx = self.get_index_within_parent(n).unwrap_or(0);
                return Some(Point::element(
                    parent,
                    if is_backward { idx } else { idx + 1 },
                ));
            }
        }
        self.block_vertical(focus, is_backward).or_else(|| {
            let mut sib = if is_backward {
                self.node(block).prev
            } else {
                self.node(block).next
            };
            while let Some(s) = sib {
                if self.node(s).is_element() {
                    return Some(Point::element(
                        s,
                        if is_backward {
                            self.get_children_size(s)
                        } else {
                            0
                        },
                    ));
                }
                sib = if is_backward {
                    self.node(s).prev
                } else {
                    self.node(s).next
                };
            }
            None
        })
    }

    fn step_word(&self, focus: &Point, is_backward: bool) -> Option<Point> {
        let block = self.find_text_block(focus.key)?;
        let leaves = self.block_leaves(block);
        // The block's text and where each text leaf starts in it.
        let mut text = String::new();
        let mut starts: Vec<(NodeKey, usize)> = Vec::new();
        for &l in &leaves {
            starts.push((l, text.len()));
            if self.node(l).is_text() {
                text.push_str(self.node(l).text_str());
            } else {
                text.push('\n');
            }
        }
        let abs = if focus.ty == PointType::Text {
            starts
                .iter()
                .find(|(k, _)| *k == focus.key)
                .map(|(_, s)| s + focus.offset)?
        } else if focus.key == block {
            starts.get(focus.offset).map_or(text.len(), |(_, s)| *s)
        } else {
            return None;
        };
        let target = if is_backward {
            let mut t = 0;
            for (i, w) in text.split_word_bound_indices() {
                if i >= abs {
                    break;
                }
                if !w.chars().all(char::is_whitespace) {
                    t = i;
                }
            }
            if abs == 0 {
                return self.step_character(focus, true);
            }
            t
        } else {
            let mut t = text.len();
            for (i, w) in text.split_word_bound_indices() {
                if i + w.len() <= abs {
                    continue;
                }
                if !w.chars().all(char::is_whitespace) {
                    t = i + w.len();
                    break;
                }
            }
            if abs >= text.len() {
                return self.step_character(focus, false);
            }
            t
        };
        // Back to a point.
        let mut best: Option<Point> = None;
        for (i, &(k, s)) in starts.iter().enumerate() {
            let len = if self.node(k).is_text() {
                self.get_text_content_size(k)
            } else {
                1
            };
            let end = s + len;
            if target >= s && target <= end && self.node(k).is_text() {
                let p = Point::text(k, target - s);
                if is_backward || target < end || i + 1 == starts.len() {
                    return Some(p);
                }
                best = Some(p);
            }
        }
        best.or_else(|| {
            Some(Point::element(
                block,
                if is_backward {
                    0
                } else {
                    self.get_children_size(block)
                },
            ))
        })
    }

    /// $extendSelectionForDeletion(selection, isBackward, granularity): the
    /// focus moves over what Backspace or Delete removes.
    pub(crate) fn extend_selection_for_deletion(
        &mut self,
        is_backward: bool,
        granularity: Granularity,
    ) {
        if self.modify_selection_around_decorators_and_blocks(
            Alter::Extend,
            is_backward,
            granularity,
            false,
        ) {
            return;
        }
        let Some(sel) = self.range_selection().cloned() else {
            return;
        };
        let anchor = sel.anchor;
        let was_collapsed = sel.is_collapsed();
        let anchor_node = anchor.key;
        if was_collapsed
            && granularity == Granularity::Character
            && anchor.ty == PointType::Text
            && self.node(anchor_node).is_text()
            && self.is_unmergeable(anchor_node)
        {
            let boundary = if is_backward {
                0
            } else {
                self.get_text_content_size(anchor_node)
            };
            if anchor.offset == boundary {
                let sibling = if is_backward {
                    self.node(anchor_node).prev
                } else {
                    self.node(anchor_node).next
                };
                if let Some(s) = sibling.filter(|s| self.node(*s).is_text()) {
                    let len = self.get_text_content_size(s);
                    let t = self.node(s).text_str();
                    let off = if is_backward {
                        t.char_indices().last().map_or(0, |(i, _)| i)
                    } else {
                        t.chars().next().map_or(0, char::len_utf8)
                    };
                    let _ = len;
                    self.set_selection_point(PointRef::Focus, s, off, PointType::Text);
                    return;
                }
            }
        }
        if was_collapsed && granularity == Granularity::Character && anchor.ty == PointType::Text {
            // The browser moves within the anchor's text; Lexical clamps a
            // move that lands elsewhere to the node's edge.
            let edge = if is_backward {
                0
            } else {
                self.get_text_content_size(anchor_node)
            };
            let clamped = if anchor.offset != edge {
                Some(self.grapheme_step(anchor_node, anchor.offset, is_backward))
            } else {
                None
            };
            if let Some(c) = clamped {
                if c != anchor.offset {
                    self.set_selection_point(PointRef::Focus, anchor.key, c, PointType::Text);
                }
                return;
            }
        }
        let start = sel.focus;
        let Some(target) = self.moved_point(&start, is_backward, granularity) else {
            return;
        };
        self.set_selection_point(PointRef::Focus, target.key, target.offset, target.ty);
        if granularity == Granularity::LineBoundary {
            self.modify_selection_around_decorators_and_blocks(
                Alter::Extend,
                is_backward,
                granularity,
                true,
            );
        }
    }
}

/// Grapheme clusters of text (for the view's caret stops).
pub fn graphemes(text: &str) -> Vec<(usize, &str)> {
    text.grapheme_indices(true).collect()
}
