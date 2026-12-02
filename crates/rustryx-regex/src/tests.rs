//! The same tests run natively (fancy-regex) and in Node (`RegExp`): both engines must
//! give the same answers. `cargo test -p rustryx-regex`, and for the web half
//! `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner cargo test -p
//! rustryx-regex --target wasm32-unknown-unknown`.

#[cfg(target_family = "wasm")]
use wasm_bindgen_test::wasm_bindgen_test as test;

use crate::{Pattern, Text, escape};

fn spans(pattern: &Pattern, text: &str) -> Vec<(usize, usize)> {
    pattern
        .find_iter(text)
        .map(|m| (m.start(), m.end()))
        .collect()
}

#[test]
fn finds_and_captures() {
    let p = Pattern::new(r"#(\d+)").unwrap();
    assert!(p.is_match("see #42"));
    assert!(!p.is_match("see #x"));
    let found = p.captures("see #42 and #7").unwrap();
    assert_eq!(&found[0], "#42");
    assert_eq!(&found[1], "42");
    assert_eq!(found.get(1).unwrap().range(), 5..7);
    assert_eq!(found.len(), 2);
    assert_eq!(p.captures_len(), 2);
    assert_eq!(spans(&p, "see #42 and #7"), vec![(4, 7), (12, 14)]);
}

#[test]
fn a_group_that_takes_no_part_is_none() {
    let p = Pattern::new(r"<([^>]*)>|(\S+)").unwrap();
    let found = p.captures("  word").unwrap();
    assert!(found.get(1).is_none());
    assert_eq!(found.get(2).unwrap().as_str(), "word");
    assert_eq!(found.len(), 3);
}

#[test]
fn named_groups() {
    let p = Pattern::new(r"(?<year>\d{4})-(?<month>\d\d)(?:-(\d\d))?").unwrap();
    assert_eq!(
        p.capture_names().collect::<Vec<_>>(),
        vec![None, Some("year"), Some("month"), None]
    );
    let found = p.captures("on 2026-12").unwrap();
    assert_eq!(&found["year"], "2026");
    assert_eq!(found.name("month").unwrap().as_str(), "12");
    assert!(found.get(3).is_none());
    assert_eq!(p.replace_all("2026-12", "$<month>/$<year>"), "12/2026");
}

#[test]
fn positions_are_bytes_in_text_that_is_not_ascii() {
    let p = Pattern::new(r"b+").unwrap();
    let text = "é😀bb ü bbb";
    let found: Vec<_> = p.find_iter(text).map(|m| (m.start(), m.as_str())).collect();
    assert_eq!(found, vec![(6, "bb"), (12, "bbb")]);
    // A search from a byte offset starts there.
    assert_eq!(p.find_at(text, 8).unwrap().start(), 12);
    // A start inside a character moves to the next one.
    assert_eq!(p.find_at(text, 3).unwrap().start(), 6);
    assert!(p.find_at(text, text.len() + 1).is_none());
}

#[test]
fn a_search_from_a_position_sees_the_text_before_it() {
    let p = Pattern::new(r"(?<=a)b").unwrap();
    assert_eq!(p.find_at("ab", 1).unwrap().start(), 1);
    let word = Pattern::new(r"\bfor\b").unwrap();
    // "xfor": no boundary before "for", even searching from it.
    assert!(word.find_at("xfor", 1).is_none());
}

#[test]
fn word_classes_and_boundaries_are_ascii() {
    // JavaScript's \b and \w know ASCII only: é is not a word character.
    let keyword = Pattern::new(r"\bfor\b").unwrap();
    assert_eq!(keyword.find("éfor").unwrap().start(), "é".len());
    assert!(!Pattern::new(r"\w").unwrap().is_match("é"));
    assert!(!Pattern::new(r"\d").unwrap().is_match("٣"));
    assert!(Pattern::new(r"^\W$").unwrap().is_match("é"));
    assert!(Pattern::new(r"\Bor").unwrap().is_match("for"));
}

#[test]
fn white_space_and_dot_are_javascripts() {
    let space = Pattern::new(r"^\s$").unwrap();
    assert!(space.is_match("\u{FEFF}"));
    assert!(space.is_match("\u{2028}"));
    assert!(!space.is_match("\u{85}"));
    assert!(Pattern::new(r"^[\S]$").unwrap().is_match("x"));
    let dot = Pattern::new(r"^.$").unwrap();
    for terminator in ["\n", "\r", "\u{2028}", "\u{2029}"] {
        assert!(!dot.is_match(terminator), "{terminator:?}");
    }
    assert!(dot.is_match("\u{85}"));
    assert!(Pattern::with_flags(r"^.$", "s").unwrap().is_match("\n"));
}

#[test]
fn flags() {
    assert!(Pattern::with_flags("HELLO", "i").unwrap().is_match("hello"));
    let lines = Pattern::with_flags(r"^b$", "m").unwrap();
    assert!(lines.is_match("a\nb\nc"));
    assert!(!Pattern::new(r"^b$").unwrap().is_match("a\nb\nc"));
    assert!(Pattern::with_flags("x", "gd").is_ok());
    assert!(Pattern::with_flags("x", "ii").is_err());
    assert!(Pattern::with_flags("x", "q").is_err());
    assert!(Pattern::with_flags("x", "i").unwrap().ignore_case());
    assert_eq!(Pattern::with_flags("x", "gi").unwrap().flags(), "gi");
}

#[test]
fn sticky_matches_only_where_the_search_starts() {
    let p = Pattern::with_flags(r"[a-z]+", "y").unwrap();
    assert_eq!(p.find_at("12ab", 2).unwrap().as_str(), "ab");
    assert!(p.find_at("12ab", 1).is_none());
    assert!(p.captures_at("12ab", 0).is_none());
    // Iterating stops at the first gap.
    assert_eq!(spans(&p, "ab cd"), vec![(0, 2)]);
}

#[test]
fn unicode_properties_and_escapes() {
    let slug = Pattern::with_flags(r"[^\p{Letter}\p{Number}]+", "u").unwrap();
    assert_eq!(
        slug.replace_all("Ünïcode — 2 ways!", "-"),
        "Ünïcode-2-ways-"
    );
    let punctuation = Pattern::with_flags(r"^[\p{P}\p{S}]$", "u").unwrap();
    assert!(punctuation.is_match("¿"));
    assert!(punctuation.is_match("€"));
    assert!(!punctuation.is_match("a"));
    let space = Pattern::with_flags(r"^[\t\n\f\r\p{Zs}]$", "u").unwrap();
    assert!(space.is_match("\u{3000}"));
    assert!(Pattern::new(r"^é$").unwrap().is_match("é"));
    assert!(Pattern::new(r"^😀$").unwrap().is_match("😀"));
    assert!(
        Pattern::with_flags(r"^\u{1F600}$", "u")
            .unwrap()
            .is_match("😀")
    );
    assert!(Pattern::new(r"^\x41\cJ\0$").unwrap().is_match("A\n\0"));
    assert!(
        Pattern::with_flags(r"\p{Emoji_Presentation}", "u")
            .unwrap()
            .is_match("a😀")
    );
}

#[test]
fn javascripts_literal_readings() {
    // A brace that starts no quantifier is a brace.
    assert!(Pattern::new(r"^a{$").unwrap().is_match("a{"));
    assert!(Pattern::new(r"^{x}$").unwrap().is_match("{x}"));
    assert!(Pattern::new(r"^a{2}$").unwrap().is_match("aa"));
    assert!(Pattern::new(r"^a{1,}b{0,1}$").unwrap().is_match("aaab"));
    // A lone ] and a [ inside a class are characters.
    assert!(Pattern::new(r"^]$").unwrap().is_match("]"));
    assert!(Pattern::new(r"^[[]$").unwrap().is_match("["));
    assert!(Pattern::new(r"^[a&&b]+$").unwrap().is_match("a&b"));
    // An escape that means nothing is the character.
    assert!(Pattern::new(r"^\/\-\a$").unwrap().is_match("/-a"));
    // [] matches nothing; [^] anything.
    assert!(!Pattern::new(r"[]").unwrap().is_match("abc"));
    assert!(Pattern::new(r"^a[^]b$").unwrap().is_match("a\nb"));
    // In a class, \b is a backspace.
    assert!(Pattern::new(r"^[\b]$").unwrap().is_match("\u{8}"));
}

#[test]
fn lookarounds_and_backreferences() {
    let p = Pattern::new(r#"\sd=(["'])([^"']+)\1"#).unwrap();
    assert_eq!(&p.captures(r#"<path d="M0 0z">"#).unwrap()[2], "M0 0z");
    assert!(!p.is_match(r#" d="M0 0z'"#));
    let named = Pattern::new(r"(?<q>['x])a\k<q>").unwrap();
    assert!(named.is_match("xax"));
    let command = Pattern::new(r"(^|\s)/(review|fix)(?=\s|$)").unwrap();
    let found: Vec<_> = command
        .captures_iter("/review this /fixed /fix")
        .map(|c| c[2].to_string())
        .collect();
    assert_eq!(found, vec!["review", "fix"]);
    assert!(
        Pattern::new(r"(?<!\$)\d")
            .unwrap()
            .find("$1 2")
            .unwrap()
            .start()
            == 3
    );
}

#[test]
fn empty_matches_advance_one_character() {
    let p = Pattern::new(r"a*").unwrap();
    assert_eq!(spans(&p, "aab"), vec![(0, 2), (2, 2), (3, 3)]);
    assert_eq!(
        spans(&Pattern::new("").unwrap(), "é😀"),
        vec![(0, 0), (2, 2), (6, 6)]
    );
    assert_eq!(Pattern::new("").unwrap().replace_all("ab", "-"), "-a-b-");
}

#[test]
fn replacements() {
    let p = Pattern::new(r"(\w+)@(\w+)").unwrap();
    assert_eq!(
        p.replace_all("me@home, you@work", "$2:$1"),
        "home:me, work:you"
    );
    assert_eq!(p.replace_all("a@b", "[$&] $$ $3 $0"), "[a@b] $ $3 $0");
    assert_eq!(p.replace_all("x a@b y", "<$\x60|$'>"), "x <x | y> y");
    assert_eq!(
        p.replace_all_with("a@b c@d", |c| c[1].to_uppercase()),
        "A C"
    );
    // Nothing matched: the text itself.
    assert!(matches!(
        p.replace_all("none", "x"),
        std::borrow::Cow::Borrowed("none")
    ));
    let soft = Pattern::new(r"\r?\n|\r").unwrap();
    assert_eq!(spans(&soft, "a\r\nb\rc\n"), vec![(1, 3), (4, 5), (6, 7)]);
}

#[test]
fn escape_makes_a_literal() {
    let text = r"a.b*c+d?e^f$g{h}i(j)k|l[m]n\o";
    let p = Pattern::new(&escape(text)).unwrap();
    assert_eq!(p.find(text).unwrap().as_str(), text);
    assert!(!p.is_match("aXb"));
}

#[test]
fn a_prepared_text_serves_many_searches() {
    let text = Text::new("let é = fn(x) // done");
    let rules = [
        Pattern::new(r"\b(?:let|fn)\b").unwrap(),
        Pattern::new(r"//[^\n]*").unwrap(),
    ];
    let starts: Vec<_> = rules
        .iter()
        .filter_map(|r| r.find_at(&text, 3))
        .map(|m| (m.start(), m.as_str()))
        .collect();
    assert_eq!(starts, vec![(9, "fn"), (15, "// done")]);
    assert_eq!(rules[0].find_iter(&text).count(), 2);
    assert_eq!(text.as_str().len(), 22);
}

#[test]
fn invalid_patterns_are_errors() {
    for source in [r"(", r"a)", r"*a", r"[b-a]", r"\"] {
        assert!(Pattern::new(source).is_err(), "{source}");
    }
    let error = Pattern::new("(").unwrap_err();
    assert!(error.to_string().starts_with("/(/"));
}

#[test]
fn patterns_are_send_and_sync_and_compare_by_source() {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Pattern>();
    assert_eq!(Pattern::new("a").unwrap(), Pattern::new("a").unwrap());
    assert_ne!(
        Pattern::new("a").unwrap(),
        Pattern::with_flags("a", "i").unwrap()
    );
    assert_eq!(
        format!("{:?}", Pattern::with_flags("a+", "i").unwrap()),
        "/a+/i"
    );
}
