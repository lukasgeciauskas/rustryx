//! The platform's text input: GPUI's IME client over the paragraph that holds
//! the selection's focus. Typed text goes in as Lexical's beforeinput does
//! (CONTROLLED_TEXT_INSERTION_COMMAND); a composition writes its marked text
//! into the document under Lexical's composition key, between the
//! composition-start and composition-end tags history merges on, and the
//! committed text goes in as typed text.

use std::ops::Range;

use gpui::{
    Bounds, ClipboardItem, Context, EntityInputHandler, Pixels, Point as GPoint,
    TextInputConfiguration, UTF16Selection, Window,
};

use super::document::TextPos;
use super::state::{RichTextEditorState, set_range};
use crate::lexical::{
    COMPOSITION_END_TAG, COMPOSITION_START_TAG, CONTROLLED_TEXT_INSERTION_COMMAND, ClipboardEvent,
    Cx, INSERT_PARAGRAPH_COMMAND, PASTE_COMMAND, Selection, UpdateOptions,
};

fn to_utf16(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].encode_utf16().count()
}

fn from_utf16(text: &str, offset: usize) -> usize {
    let mut count = 0;
    for (i, ch) in text.char_indices() {
        if count >= offset {
            return i;
        }
        count += ch.len_utf16();
    }
    text.len()
}

impl RichTextEditorState {
    /// The selection within one paragraph, its ends clamped to it.
    fn selection_in(&mut self, entry: usize) -> Option<(Range<usize>, bool)> {
        let map = self.layout.map.borrow().clone();
        let len = map.entries.get(entry)?.len();
        self.editor.read(|cx| {
            let Some(Selection::Range(r)) = cx.get_selection() else {
                return None;
            };
            let clamp = |p: TextPos| {
                if p.entry < entry {
                    0
                } else if p.entry > entry {
                    len
                } else {
                    p.offset
                }
            };
            let a = clamp(map.pos_of_point(&r.anchor)?);
            let f = clamp(map.pos_of_point(&r.focus)?);
            Some(if a <= f { (a..f, false) } else { (f..a, true) })
        })
    }

    fn select_in(&mut self, entry: usize, range: Range<usize>) {
        let map = self.layout.map.borrow().clone();
        self.editor.update(move |cx| {
            let a = map.point_at(
                cx,
                TextPos {
                    entry,
                    offset: range.start,
                },
            );
            let f = map.point_at(
                cx,
                TextPos {
                    entry,
                    offset: range.end,
                },
            );
            set_range(cx, a, f);
        });
    }
}

impl EntityInputHandler for RichTextEditorState {
    fn text_input_configuration(
        &mut self,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> TextInputConfiguration {
        TextInputConfiguration {
            autocorrect: true,
            autocapitalize: gpui::Autocapitalize::Sentences,
            suggestions: true,
            spellcheck: Some(self.settings.spell_check),
            ..TextInputConfiguration::default()
        }
    }

    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        self.editor.is_editable()
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let (entry, map) = self.ime_entry()?;
        let text = &map.entries[entry].text;
        let start = from_utf16(text, range_utf16.start);
        let end = from_utf16(text, range_utf16.end).max(start);
        actual_range.replace(to_utf16(text, start)..to_utf16(text, end));
        Some(text[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (entry, map) = self.ime_entry()?;
        let (range, reversed) = self.selection_in(entry)?;
        let text = &map.entries[entry].text;
        Some(UTF16Selection {
            range: to_utf16(text, range.start)..to_utf16(text, range.end),
            reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let (id, range) = self.marked.as_ref()?;
        let map = self.layout.map.borrow();
        let entry = map.entry_index(*id)?;
        let text = &map.entries[entry].text;
        Some(to_utf16(text, range.start)..to_utf16(text, range.end))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.editor.update_with(
                |cx: &mut Cx| cx.set_composition_key(None),
                UpdateOptions::tag(COMPOSITION_END_TAG),
            );
        }
        self.after_dispatch(window, cx);
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor.is_editable() {
            self.marked = None;
            return;
        }
        let Some((entry, map)) = self.ime_entry() else {
            return;
        };
        let entry_text = map.entries[entry].text.clone();
        let composing = self.marked.take();
        let replace = match &composing {
            Some((_, range)) => Some(range.clone()),
            None => range_utf16
                .map(|r| from_utf16(&entry_text, r.start)..from_utf16(&entry_text, r.end)),
        };
        let text = text.to_string();
        let ended = composing.is_some();
        self.layout.goal_x.set(None);
        self.editor.update_with(
            move |cx: &mut Cx| {
                if let Some(r) = replace {
                    let a = map.point_at(
                        cx,
                        TextPos {
                            entry,
                            offset: r.start,
                        },
                    );
                    let f = map.point_at(
                        cx,
                        TextPos {
                            entry,
                            offset: r.end,
                        },
                    );
                    set_range(cx, a, f);
                }
                if ended {
                    cx.set_composition_key(None);
                }
                if text == "\n" || text == "\r" {
                    cx.dispatch_command(&INSERT_PARAGRAPH_COMMAND, &());
                } else if !text.is_empty() {
                    cx.dispatch_command(&CONTROLLED_TEXT_INSERTION_COMMAND, &text);
                } else if cx.range_selection().is_some_and(|r| !r.is_collapsed()) {
                    cx.selection_remove_text();
                }
            },
            if ended {
                UpdateOptions::tag(COMPOSITION_END_TAG)
            } else {
                UpdateOptions::default()
            },
        );
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        selected_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor.is_editable() {
            return;
        }
        let Some((entry, map)) = self.ime_entry() else {
            return;
        };
        let entry_text = map.entries[entry].text.clone();
        let id = map.entries[entry].id;
        let starting = self.marked.is_none();
        let replace = match &self.marked {
            Some((_, range)) => Some(range.clone()),
            None => range_utf16
                .map(|r| from_utf16(&entry_text, r.start)..from_utf16(&entry_text, r.end)),
        };
        let start = match &replace {
            Some(r) => r.start,
            None => self.selection_in(entry).map_or(0, |(r, _)| r.start),
        };
        let inserted = text.to_string();
        let map2 = map.clone();
        self.editor.update_with(
            move |cx: &mut Cx| {
                if let Some(r) = replace {
                    let a = map2.point_at(
                        cx,
                        TextPos {
                            entry,
                            offset: r.start,
                        },
                    );
                    let f = map2.point_at(
                        cx,
                        TextPos {
                            entry,
                            offset: r.end,
                        },
                    );
                    set_range(cx, a, f);
                }
                if inserted.is_empty() {
                    if cx.range_selection().is_some_and(|r| !r.is_collapsed()) {
                        cx.selection_remove_text();
                    }
                    cx.set_composition_key(None);
                    return;
                }
                cx.selection_insert_text(&inserted);
                if let Some(r) = cx.range_selection()
                    && r.anchor.ty == crate::lexical::PointType::Text
                {
                    let key = r.anchor.key;
                    cx.set_composition_key(Some(key));
                }
            },
            if starting {
                UpdateOptions::tag(COMPOSITION_START_TAG)
            } else {
                UpdateOptions::default()
            },
        );
        let _ = self.reconciled();
        self.marked = (!text.is_empty()).then(|| (id, start..start + text.len()));
        if let Some(sel) = selected_utf16.filter(|_| !text.is_empty()) {
            let a = start + from_utf16(text, sel.start);
            let b = start + from_utf16(text, sel.end);
            self.select_in(entry, a..b);
        }
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (entry, map) = self.ime_entry()?;
        let e = &map.entries[entry];
        let geo = self.registry.get(e.id)?;
        let start = from_utf16(&e.text, range_utf16.start);
        let end = from_utf16(&e.text, range_utf16.end);
        if start >= end {
            return Some(geo.caret_bounds(start, self.layout.affinity.get()));
        }
        geo.selection_rects(start..end)
            .into_iter()
            .reduce(|a, b| a.union(&b))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let Some((entry, map)) = self.ime_entry() else {
            return Vec::new();
        };
        let e = &map.entries[entry];
        let Some(geo) = self.registry.get(e.id) else {
            return Vec::new();
        };
        let start = from_utf16(&e.text, range_utf16.start);
        let end = from_utf16(&e.text, range_utf16.end);
        if start >= end {
            return self
                .bounds_for_range(range_utf16, bounds, window, cx)
                .into_iter()
                .collect();
        }
        geo.selection_rects(start..end)
    }

    fn character_index_for_point(
        &mut self,
        point: GPoint<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let (entry, map) = self.ime_entry()?;
        let e = &map.entries[entry];
        let geo = self.registry.get(e.id)?;
        let (offset, _) = geo.offset_for_point(point);
        Some(to_utf16(&e.text, offset))
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((entry, map)) = self.ime_entry() else {
            return;
        };
        let text = &map.entries[entry].text;
        let range = from_utf16(text, range_utf16.start)..from_utf16(text, range_utf16.end);
        self.select_in(entry, range);
        self.touched(cx);
        self.after_dispatch(window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let (entry, map) = self.ime_entry()?;
        Some(map.entries[entry].text.encode_utf16().count())
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editor.is_editable() {
            return;
        }
        let data = super::state::read_clipboard(&item);
        if data.types().is_empty() {
            return;
        }
        let event = ClipboardEvent::new(data);
        self.editor.dispatch_command(&PASTE_COMMAND, &event);
        self.reveal.set(true);
        self.touched(cx);
        self.after_dispatch(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_utf16_offsets() {
        let text = "a😀b";
        assert_eq!(to_utf16(text, 1), 1);
        assert_eq!(to_utf16(text, 5), 3);
        assert_eq!(from_utf16(text, 3), 5);
        assert_eq!(from_utf16(text, 9), text.len());
    }
}
