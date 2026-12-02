//! The native engine: fancy-regex, over the pattern translated into its dialect.

use crate::syntax::{Flags, translate};
use crate::{Error, Text};

pub(crate) struct Compiled {
    regex: fancy_regex::Regex,
}

impl Compiled {
    pub fn new(source: &str, flags: &Flags) -> Result<Self, Error> {
        let translated = translate(source, flags)?;
        let regex = fancy_regex::Regex::new(&translated).map_err(|e| Error::new(e.to_string()))?;
        Ok(Compiled { regex })
    }

    /// The first match at or after `start`, in bytes. A search that runs out of its
    /// backtracking budget finds nothing.
    pub fn find(&self, text: &Text<'_>, start: usize) -> Option<(usize, usize)> {
        let found = self.regex.find_from_pos(text.text, start).ok().flatten()?;
        Some((found.start(), found.end()))
    }

    /// The groups of the first match at or after `start`, into `spans`.
    pub fn captures(
        &self,
        text: &Text<'_>,
        start: usize,
        spans: &mut Vec<Option<(usize, usize)>>,
    ) -> bool {
        let Some(found) = self
            .regex
            .captures_from_pos(text.text, start)
            .ok()
            .flatten()
        else {
            return false;
        };
        spans.clear();
        spans.extend((0..found.len()).map(|i| found.get(i).map(|m| (m.start(), m.end()))));
        true
    }
}
