//! Code block syntax for the surface: upstream `codeLineTokens.ts` (core
//! CodeBlock's tokens kept line by line, re-tokenizing only the lines an edit
//! can change) and `codeLanguages.ts` (`listedLanguage`, `sameLanguages`), with
//! the fence rules RichText applies to a code block's language (CodeSyntaxPlugin
//! and CodeBlockHeaderPlugin): the fence's whole first word, painted by the
//! listed language value that claims it or by the built-in grammar it names, and
//! labelled with the value's name or the word itself.
//!
//! Offsets are byte offsets into the UTF-8 code, as `rustryx_syntax`'s (upstream's
//! are UTF-16 units); an edit's offsets must fall on character boundaries.

use gpui::SharedString;
use rustryx_syntax::{CodeLanguage, CodeLanguageInput, TokenLine};

pub use rustryx_syntax::listed_language;

/// Upstream `sameLanguages`: whether two lists name the same values in the same
/// order (an absent list is the same only as another absent one).
pub fn same_languages(a: Option<&[CodeLanguage]>, b: Option<&[CodeLanguage]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y),
        _ => false,
    }
}

/// The language a code block paints with: the listed value whose identifiers
/// include its word (a later entry wins), else the built-in grammar the word
/// names (upstream `listedLanguage(languages, language) ?? language`).
pub fn paint_language(languages: &[CodeLanguage], word: &str) -> CodeLanguageInput {
    match listed_language(languages, word) {
        Some(listed) => CodeLanguageInput::Language(listed.clone()),
        None => CodeLanguageInput::Name(word.to_string().into()),
    }
}

/// Upstream `displayLanguageOf`: the language a header names, none for a block
/// without one and none for exactly `plaintext`.
pub fn display_language(language: Option<&str>) -> Option<&str> {
    language.filter(|l| !l.is_empty() && *l != "plaintext")
}

/// The header's label (CodeBlockHeaderPlugin): the listed value's `name` for a
/// matched word, else the word; `None` for a block that names no language,
/// which shows the corner cluster instead.
pub fn header_label(languages: &[CodeLanguage], language: Option<&str>) -> Option<SharedString> {
    let word = display_language(language)?;
    Some(match listed_language(languages, word) {
        Some(listed) => listed.name.to_string().into(),
        None => word.to_string().into(),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    JavaScript,
    Python,
    Shell,
}

/// Upstream `FAMILIES`: the built-in grammars whose lines can re-tokenize alone.
fn family(language: &CodeLanguageInput) -> Option<Family> {
    let CodeLanguageInput::Name(name) = language else {
        return None;
    };
    Some(match name.as_ref() {
        "typescript" | "javascript" | "tsx" | "jsx" | "ts" | "js" => Family::JavaScript,
        "python" | "py" => Family::Python,
        "bash" | "sh" | "zsh" | "shell" => Family::Shell,
        _ => return None,
    })
}

/// JavaScript's `\s` (WhiteSpace and LineTerminator).
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// JavaScript's `trimEnd`.
fn trim_end_js(text: &str) -> &str {
    text.trim_end_matches(is_js_space)
}

/// Upstream `OPENERS`: what can open a string or comment that runs on past its
/// line.
fn has_opener(text: &str, family: Family) -> bool {
    match family {
        Family::JavaScript => text.contains(['\'', '"', '`']) || text.contains("/*"),
        Family::Python => text.contains(['\'', '"']),
        Family::Shell => {
            text.contains(['\'', '"', '`'])
                || text.contains("${")
                || text.contains("$(")
                || text.contains("<<")
        }
    }
}

/// Upstream `NAME_END` (`/[\w$]\s*$/`): the line's last visible character can end
/// a function name.
fn name_end(text: &str) -> bool {
    trim_end_js(text)
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

/// Upstream `endsInOpenName`: the name that ends a line can change color with the
/// code after it, its last visible character outside every token but a
/// function or type name.
fn ends_in_open_name(text: &str, tokens: &TokenLine) -> bool {
    if !name_end(text) {
        return false;
    }
    let last = trim_end_js(text).len() - 1;
    !tokens
        .iter()
        .any(|t| t.start <= last && t.end > last && t.ty != "function" && t.ty != "type")
}

/// Upstream `firstVisible`: a line's first visible character, if any.
fn first_visible(line: &str) -> Option<char> {
    line.chars().find(|c| !is_js_space(*c))
}

/// Upstream `standsAlone`: every string and comment on the line closes on it.
fn stands_alone(text: &str, tokens: &TokenLine, family: Family) -> bool {
    if family == Family::Python && (text.contains("'''") || text.contains("\"\"\"")) {
        return false;
    }
    let mut position = 0;
    for token in tokens {
        if token.end > text.len() {
            return false;
        }
        if token.ty == "string" || token.ty == "comment" {
            if has_opener(text.get(position..token.start).unwrap_or(""), family) {
                return false;
            }
            position = token.end;
        }
    }
    !has_opener(text.get(position..).unwrap_or(""), family)
}

#[cfg(test)]
thread_local! {
    /// The bytes tokenized, for the tests' count of what an edit re-reads.
    pub(crate) static TOKENIZED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn run_tokenize(text: &str, language: &CodeLanguageInput) -> Vec<TokenLine> {
    #[cfg(test)]
    TOKENIZED.with(|n| n.set(n.get() + text.len()));
    rustryx_syntax::tokenize(text, language)
}

/// Upstream `CodeLineTokens`: core CodeBlock's tokens for a block of code, kept
/// line by line with line-relative offsets, always exactly what
/// `rustryx_syntax::tokenize` returns for the whole code.
#[derive(Clone, Debug)]
pub struct CodeLineTokens {
    language: CodeLanguageInput,
    /// Where each line starts in the code.
    starts: Vec<usize>,
    /// Each line's tokens (none for plain code).
    tokens: Vec<TokenLine>,
    lines: Vec<String>,
    family: Option<Family>,
    lines_stand_alone: bool,
}

impl CodeLineTokens {
    /// Tokenizes `text` in `language`.
    pub fn new(text: &str, language: impl Into<CodeLanguageInput>) -> Self {
        let language = language.into();
        let mut lines = CodeLineTokens {
            family: family(&language),
            language,
            starts: Vec::new(),
            tokens: Vec::new(),
            lines: Vec::new(),
            lines_stand_alone: false,
        };
        lines.tokenize_all(text);
        lines
    }

    /// The language it tokenizes in.
    pub fn language(&self) -> &CodeLanguageInput {
        &self.language
    }

    /// The code.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Where each line starts in the code.
    pub fn starts(&self) -> &[usize] {
        &self.starts
    }

    /// Each line's tokens, offsets from the line's start; shorter than the lines
    /// (empty) for plain code.
    pub fn tokens(&self) -> &[TokenLine] {
        &self.tokens
    }

    /// Upstream `lineAt`: the line that holds `offset`.
    pub fn line_at(&self, offset: usize) -> usize {
        self.starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    }

    /// Upstream `replace`: replaces `removed` bytes at `offset` with `inserted`.
    /// Returns the lines it re-tokenized when the edit stays inside one line and
    /// every line still stands alone; otherwise it re-tokenizes all the code and
    /// returns `None`.
    pub fn replace(&mut self, offset: usize, removed: usize, inserted: &str) -> Option<Vec<usize>> {
        let line = self.line_at(offset);
        let before = self.lines[line].clone();
        let column = offset - self.starts[line];
        let Some(family) = self.family.filter(|_| {
            self.lines_stand_alone && column + removed <= before.len() && !inserted.contains('\n')
        }) else {
            let text = self.text();
            let end = (offset + removed).min(text.len());
            let next = format!(
                "{}{}{}",
                &text[..offset.min(text.len())],
                inserted,
                &text[end..]
            );
            self.tokenize_all(&next);
            return None;
        };
        let after = format!(
            "{}{}{}",
            &before[..column],
            inserted,
            &before[column + removed..]
        );
        self.lines[line] = after.clone();
        let tokens = self.tokenize_line(line);
        if !stands_alone(&after, &tokens, family) {
            let text = self.text();
            self.tokenize_all(&text);
            return None;
        }
        self.tokens[line] = tokens;
        let delta = inserted.len() as isize - removed as isize;
        for start in &mut self.starts[line + 1..] {
            *start = (*start as isize + delta) as usize;
        }
        let mut changed = vec![line];
        // A name that ends an earlier line looks past blank lines for `(`, so a
        // new first visible character here can change that name's color.
        if first_visible(&before) != first_visible(&after) {
            let mut above = line;
            while above > 0 && first_visible(&self.lines[above - 1]).is_none() {
                above -= 1;
            }
            if above > 0 {
                let above = above - 1;
                let empty = TokenLine::new();
                let tokens = self.tokens.get(above).unwrap_or(&empty);
                if ends_in_open_name(&self.lines[above], tokens) {
                    let retokenized = self.tokenize_line(above);
                    self.tokens[above] = retokenized;
                    changed.insert(0, above);
                }
            }
        }
        Some(changed)
    }

    /// Upstream `tokenizeLine`: a line's tokens as the whole code's tokenize finds
    /// them. A function name is a name followed by `(` past any whitespace, line
    /// breaks included, so a line ending in a name is tokenized with the code up
    /// to the next visible character.
    fn tokenize_line(&self, line: usize) -> TokenLine {
        let mut text = self.lines[line].clone();
        if name_end(&text) {
            for next in &self.lines[line + 1..] {
                text.push('\n');
                match next.char_indices().find(|(_, c)| !is_js_space(*c)) {
                    None => text.push_str(next),
                    Some((index, c)) => {
                        text.push_str(&next[..index + c.len_utf8()]);
                        break;
                    }
                }
            }
        }
        run_tokenize(&text, &self.language)
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    fn tokenize_all(&mut self, text: &str) {
        self.lines = text.split('\n').map(str::to_string).collect();
        let mut start = 0;
        self.starts = self
            .lines
            .iter()
            .map(|line| {
                let here = start;
                start += line.len() + 1;
                here
            })
            .collect();
        self.tokens = run_tokenize(text, &self.language);
        let empty = TokenLine::new();
        self.lines_stand_alone = self.family.is_some_and(|family| {
            self.lines
                .iter()
                .enumerate()
                .all(|(i, line)| stands_alone(line, self.tokens.get(i).unwrap_or(&empty), family))
        });
    }
}

#[cfg(test)]
mod tests;
