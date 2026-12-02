//! The web engine: the browser's own `RegExp`.
//!
//! A `RegExp` is a JavaScript object, which a `Pattern` (`Send + Sync`, kept in statics)
//! cannot hold. Each pattern has a number, and the objects live in a table of the thread
//! that uses them, compiled when first asked for. Searches set `lastIndex` and call
//! `exec`; the `d` flag gives each group's position. Positions are UTF-16 units there and
//! bytes here: a [`Prepared`] text maps between the two (nothing to map for ASCII).

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use js_sys::{Array, JsString};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::syntax::Flags;
use crate::{Error, Text};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = RegExp)]
    #[derive(Clone)]
    type Re;

    #[wasm_bindgen(catch, constructor, js_class = "RegExp")]
    fn new(source: &str, flags: &str) -> Result<Re, JsValue>;

    #[wasm_bindgen(method, setter = lastIndex)]
    fn set_last_index(this: &Re, index: u32);

    #[wasm_bindgen(method, getter = lastIndex)]
    fn last_index(this: &Re) -> u32;

    #[wasm_bindgen(method)]
    fn exec(this: &Re, text: &JsString) -> Option<Exec>;

    type Exec;

    #[wasm_bindgen(method, getter)]
    fn index(this: &Exec) -> u32;

    #[wasm_bindgen(method, getter)]
    fn indices(this: &Exec) -> Array;
}

/// A pattern's two `RegExp`s: one that finds (`g`), one that also gives groups (`dg`).
#[derive(Default)]
struct Entry {
    find: Option<Re>,
    captures: Option<Re>,
}

thread_local! {
    static TABLE: RefCell<HashMap<u32, Entry>> = RefCell::new(HashMap::new());
}

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

fn message(error: &JsValue) -> String {
    error
        .dyn_ref::<js_sys::Error>()
        .map(|e| String::from(e.message()))
        .or_else(|| error.as_string())
        .unwrap_or_else(|| "the browser refused the pattern".into())
}

pub(crate) struct Compiled {
    id: u32,
    source: Box<str>,
    find_flags: String,
    captures_flags: String,
}

impl Compiled {
    pub fn new(source: &str, flags: &Flags) -> Result<Self, Error> {
        let compiled = Compiled {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            source: source.into(),
            find_flags: flags.for_regexp("g"),
            captures_flags: flags.for_regexp("dg"),
        };
        // Compiled now, so a syntax error is reported here and not at a search.
        let re = Re::new(source, &compiled.find_flags).map_err(|e| Error::new(message(&e)))?;
        TABLE.with(|table| {
            table.borrow_mut().entry(compiled.id).or_default().find = Some(re);
        });
        Ok(compiled)
    }

    fn regexp(&self, captures: bool) -> Re {
        TABLE.with(|table| {
            let mut table = table.borrow_mut();
            let entry = table.entry(self.id).or_default();
            let (slot, flags) = if captures {
                (&mut entry.captures, &self.captures_flags)
            } else {
                (&mut entry.find, &self.find_flags)
            };
            slot.get_or_insert_with(|| {
                Re::new(&self.source, flags).expect("the pattern compiled when it was made")
            })
            .clone()
        })
    }

    pub fn find(&self, text: &Text<'_>, start: usize) -> Option<(usize, usize)> {
        let prepared = &text.web;
        let re = self.regexp(false);
        re.set_last_index(prepared.to_units(text.text, start));
        let found = re.exec(&prepared.js)?;
        // After a match, a global RegExp's lastIndex is where the match ends.
        let (start, end) = (found.index(), re.last_index());
        Some((
            prepared.to_bytes(text.text, start),
            prepared.to_bytes(text.text, end),
        ))
    }

    pub fn captures(
        &self,
        text: &Text<'_>,
        start: usize,
        spans: &mut Vec<Option<(usize, usize)>>,
    ) -> bool {
        let prepared = &text.web;
        let re = self.regexp(true);
        re.set_last_index(prepared.to_units(text.text, start));
        let Some(found) = re.exec(&prepared.js) else {
            return false;
        };
        let indices = found.indices();
        spans.clear();
        for i in 0..indices.length() {
            let pair = indices.get(i);
            if pair.is_undefined() {
                spans.push(None);
                continue;
            }
            let pair: Array = pair.unchecked_into();
            let unit = |at: u32| pair.get(at).as_f64().unwrap_or_default() as u32;
            spans.push(Some((
                prepared.to_bytes(text.text, unit(0)),
                prepared.to_bytes(text.text, unit(1)),
            )));
        }
        true
    }
}

impl Drop for Compiled {
    fn drop(&mut self) {
        let _ = TABLE.try_with(|table| {
            if let Ok(mut table) = table.try_borrow_mut() {
                table.remove(&self.id);
            }
        });
    }
}

/// A text as a JavaScript string, and the map between its UTF-16 units and UTF-8 bytes.
pub(crate) struct Prepared {
    js: JsString,
    ascii: bool,
    maps: OnceCell<Maps>,
}

struct Maps {
    /// The unit at each byte (a byte inside a character: that character's first unit).
    units: Vec<u32>,
    /// The byte at each unit (the second unit of a pair: its character's first byte).
    bytes: Vec<u32>,
}

impl Prepared {
    pub fn new(text: &str) -> Self {
        Prepared {
            js: JsString::from(text),
            ascii: text.is_ascii(),
            maps: OnceCell::new(),
        }
    }

    fn maps(&self, text: &str) -> &Maps {
        self.maps.get_or_init(|| {
            let mut units = Vec::with_capacity(text.len() + 1);
            let mut bytes = Vec::with_capacity(text.len() + 1);
            let mut unit = 0u32;
            for (byte, c) in text.char_indices() {
                for _ in 0..c.len_utf8() {
                    units.push(unit);
                }
                for _ in 0..c.len_utf16() {
                    bytes.push(byte as u32);
                }
                unit += c.len_utf16() as u32;
            }
            units.push(unit);
            bytes.push(text.len() as u32);
            Maps { units, bytes }
        })
    }

    fn to_units(&self, text: &str, byte: usize) -> u32 {
        if self.ascii {
            return byte as u32;
        }
        self.maps(text).units[byte.min(text.len())]
    }

    fn to_bytes(&self, text: &str, unit: u32) -> usize {
        if self.ascii {
            return unit as usize;
        }
        let bytes = &self.maps(text).bytes;
        bytes[(unit as usize).min(bytes.len() - 1)] as usize
    }
}
