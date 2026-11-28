//! Tests for block direction: upstream's `firstStrongDirection.test.ts` cases,
//! the classifier against upstream for every code point, and the block rules.

use rustryx_i18n::Direction::{Ltr, Rtl};

use super::*;
use crate::surface::tree::{Block, Inline, List, ListItem, ListKind, NodeId, Quote, TextFormat};

fn d(text: &str) -> Option<&'static str> {
    first_strong_direction(text).map(|d| match d {
        Ltr => "ltr",
        Rtl => "rtl",
    })
}

#[test]
fn reads_the_first_strongly_directional_character() {
    assert_eq!(d("hello"), Some("ltr"));
    assert_eq!(d("\u{05e9}\u{05dc}\u{05d5}\u{05dd}"), Some("rtl"));
    assert_eq!(d("\u{0645}\u{0631}\u{062d}\u{0628}\u{0627}"), Some("rtl"));
    assert_eq!(d("\u{65e5}\u{672c}\u{8a9e}"), Some("ltr"));
}

#[test]
fn has_no_direction_when_the_text_has_no_strong_character() {
    assert_eq!(d(""), None);
    assert_eq!(d("123 456"), None);
    assert_eq!(d("\u{2014} \u{2026} !"), None);
    assert_eq!(d("\u{1f389}\u{1f44d}"), None);
}

#[test]
fn skips_the_weak_characters_before_a_strong_one() {
    assert_eq!(d("\u{1f389} \u{05de}\u{05d6}\u{05dc}"), Some("rtl"));
    assert_eq!(d("123 \u{2014} \u{05de}\u{05d6}\u{05dc}"), Some("rtl"));
    assert_eq!(
        d("\u{06f1}\u{06f4}\u{06f0}\u{06f3} Annual report"),
        Some("ltr")
    );
    assert_eq!(d("\u{0661}\u{0662}\u{0663} Annual report"), Some("ltr"));
    assert_eq!(d("\u{066a}50 off"), Some("ltr"));
    assert_eq!(d("\u{066a}50 \u{062e}\u{0635}\u{0645}"), Some("rtl"));
    assert_eq!(d("\u{060c} Annual"), Some("ltr"));
}

#[test]
fn treats_a_combining_mark_as_weak_whatever_script_it_carries() {
    assert_eq!(d("\u{05b0}Annual report"), Some("ltr"));
    assert_eq!(d("\u{05b0}"), None);
    assert_eq!(d("\u{064e}Annual report"), Some("ltr"));
    assert_eq!(
        d("\u{05e9}\u{05b8}\u{05dc}\u{05d5}\u{05b9}\u{05dd}"),
        Some("rtl")
    );
}

#[test]
fn reads_the_arabic_marks_whose_script_is_common_as_strong() {
    assert_eq!(
        d("\u{0640}\u{0647}\u{0627} \u{0636}\u{0645}\u{064a}\u{0631}"),
        Some("rtl")
    );
    assert_eq!(d("\u{0640}"), Some("rtl"));
    assert_eq!(d("\u{061b} Annual"), Some("rtl"));
    assert_eq!(d("\u{061f} Annual"), Some("rtl"));
}

#[test]
fn reads_letter_numbers_as_strong_and_tells_rumi_from_the_siyaq_numerals() {
    assert_eq!(d("\u{2160}"), Some("ltr"));
    assert_eq!(d("\u{2160}\u{05e9}\u{05dc}\u{05d5}\u{05dd}"), Some("ltr"));
    assert_eq!(d("\u{10E60}\u{10E61} Annual report"), Some("ltr"));
    assert_eq!(d("\u{10E60}"), None);
    assert_eq!(d("\u{1EC71} Annual"), Some("rtl"));
    assert_eq!(d("\u{1ED01} Annual"), Some("rtl"));
    assert_eq!(d("\u{1E802}"), Some("rtl"));
    assert_eq!(d("\u{1EE01}"), Some("rtl"));
}

#[test]
fn tells_a_digit_that_is_strong_from_one_that_is_weak() {
    assert_eq!(
        d("\u{0966}\u{0967} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Some("ltr")
    );
    assert_eq!(
        d("\u{09E6}\u{09E7} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Some("ltr")
    );
    assert_eq!(
        d("\u{0BE6}\u{0BE7} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Some("ltr")
    );
    assert_eq!(
        d("\u{0E50}\u{0E51} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Some("ltr")
    );
    assert_eq!(d("\u{0966}"), Some("ltr"));
    assert_eq!(d("12 \u{05e9}\u{05dc}\u{05d5}\u{05dd}"), Some("rtl"));
    assert_eq!(
        d("\u{FF11}\u{FF12} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Some("rtl")
    );
    assert_eq!(
        d("\u{0661}\u{0662} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Some("rtl")
    );
    assert_eq!(d("\u{1D7CE} \u{05e9}\u{05dc}\u{05d5}\u{05dd}"), Some("rtl"));
    assert_eq!(d("\u{07c0}\u{07c1} Annual"), Some("rtl"));
    assert_eq!(d("\u{1E950}\u{1E951} Annual"), Some("rtl"));
}

#[test]
fn passes_over_the_weak_characters_inside_the_right_to_left_planes() {
    assert_eq!(d("\u{10D30}\u{10D31} Annual"), Some("ltr"));
    assert_eq!(d("\u{10D40}\u{10D41} Annual"), Some("ltr"));
    assert_eq!(d("\u{10ED0}\u{10ED1} Annual"), Some("ltr"));
    assert_eq!(d("\u{1091F} Annual"), Some("ltr"));
    assert_eq!(d("\u{10B39} Annual"), Some("ltr"));
    assert_eq!(d("\u{10D6E} Annual"), Some("ltr"));
    assert_eq!(d("\u{1EEF0} Annual"), Some("ltr"));
    assert_eq!(d("\u{10D30}"), None);
    assert_eq!(d("\u{10D00} Annual"), Some("rtl"));
    assert_eq!(d("\u{10900} Annual"), Some("rtl"));
    assert_eq!(d("\u{10B00} Annual"), Some("rtl"));
}

#[test]
fn reads_right_to_left_digits_that_are_bidi_class_r_as_strong() {
    assert_eq!(d("\u{07c0}\u{07c1}\u{07c2}"), Some("rtl"));
    assert_eq!(d("\u{1E950}\u{1E951}"), Some("rtl"));
}

#[test]
fn classifies_a_character_outside_the_basic_multilingual_plane_by_what_it_is() {
    assert_eq!(d("\u{1E900}\u{1E921}"), Some("rtl"));
    assert_eq!(d("\u{0800}\u{0801}"), Some("rtl"));
    assert_eq!(d("\u{0840}\u{0841}"), Some("rtl"));
}

/// Every code point, one at a time, against upstream's answers under Node
/// (fixtures/first_strong.txt). A scan of a longer text follows from them: a
/// character decides (l, r) or is passed over (n).
#[test]
fn first_strong_matches_upstream_for_every_code_point() {
    let golden = include_str!("../fixtures/first_strong.txt");
    let mut checked = 0usize;
    let mut newer = 0usize;
    let mut mismatches = Vec::new();
    for line in golden
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut parts = line.split(' ');
        let start = u32::from_str_radix(parts.next().unwrap(), 16).unwrap();
        let end = u32::from_str_radix(parts.next().unwrap(), 16).unwrap();
        let class = parts.next().unwrap();
        for cp in start..=end {
            let Some(c) = char::from_u32(cp) else {
                continue;
            };
            let got = match first_strong_direction(c.encode_utf8(&mut [0; 4])) {
                Some(Ltr) => "l",
                Some(Rtl) => "r",
                None => "n",
            };
            checked += 1;
            // Unassigned in the golden's Unicode: ICU4X's newer data may assign it.
            if class == "u" {
                newer += usize::from(got != "n");
                continue;
            }
            if got != class && mismatches.len() < 20 {
                mismatches.push(format!("U+{cp:04X}: upstream {class}, here {got}"));
            }
        }
    }
    assert_eq!(checked, 0x110000 - 0x800);
    assert!(mismatches.is_empty(), "{mismatches:#?}");
    // Characters Unicode 17 added since the golden's Unicode 16 (Armenian,
    // Telugu, Kannada, Latin and Arabic letters among them) read as their
    // newer properties say.
    assert!(newer < 30_000, "{newer}");
}

fn text(t: &str) -> Inline {
    Inline::text(0, t, TextFormat::empty())
}

fn para(t: &str) -> Block {
    Block::paragraph(1, [text(t)])
}

#[test]
fn a_prose_block_reads_its_own_text_and_skips_code_and_boxes() {
    // Inline code decides nothing; the text after it does.
    let p = Block::paragraph(
        1,
        [
            Inline::text(2, "const x", TextFormat::CODE),
            text(" \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        ],
    );
    assert_eq!(block_own_direction(&p), Some(Rtl));
    // A link's text counts.
    let p = Block::paragraph(
        1,
        [text("12 "), Inline::link(3, "https://a.b", [text("hello")])],
    );
    assert_eq!(block_own_direction(&p), Some(Ltr));
    // Digits, punctuation and an image decide nothing.
    let image = Inline::Box(
        crate::surface::tree::AtomicBox::new(4, |_, _| {
            gpui::IntoElement::into_any_element(gpui::div())
        })
        .text("An English caption"),
    );
    let p = Block::paragraph(
        1,
        [text("42 \u{2014} "), image, Inline::LineBreak(NodeId(5))],
    );
    assert_eq!(block_own_direction(&p), None);
}

#[test]
fn a_quote_and_an_item_read_all_the_text_under_them() {
    let quote = Block::Quote(Quote {
        id: NodeId(1),
        blocks: vec![
            para("123"),
            para("\u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
            para("hello"),
        ],
        direction: None,
        layout: Default::default(),
    });
    assert_eq!(block_own_direction(&quote), Some(Rtl));
    // An item holding a neutral paragraph and a nested Hebrew list reads the list.
    let nested = Block::List(List {
        id: NodeId(2),
        kind: ListKind::Bullet,
        start: 1,
        items: vec![ListItem {
            id: NodeId(3),
            checked: None,
            blocks: vec![para("\u{05e9}\u{05dc}\u{05d5}\u{05dd}")],
            direction: None,
            layout: Default::default(),
        }],
    });
    let item = ListItem {
        id: NodeId(4),
        checked: None,
        blocks: vec![para("123"), nested.clone()],
        direction: None,
        layout: Default::default(),
    };
    assert_eq!(item_own_direction(&item), Some(Rtl));
    // A list is a container: it has no direction of its own.
    assert_eq!(block_own_direction(&nested), None);
    // A stored direction wins.
    let item = ListItem {
        direction: Some(Ltr),
        ..item
    };
    assert_eq!(item_own_direction(&item), Some(Ltr));
}

#[test]
fn neutral_blocks_follow_the_provider_and_containers_their_parent() {
    let scope = DirectionScope::root(Rtl);
    // A neutral block reads the provider's way, at any depth.
    assert_eq!(scope.prose(None), Rtl);
    let inner = scope.inner(Some(Ltr));
    assert_eq!(inner.prose(None), Rtl);
    // A container inside an English item in a Hebrew document reads English.
    assert_eq!(inner.container(), Ltr);
    assert!(inner.needs_own(None));
    assert!(!scope.needs_own(None));
    assert_eq!(scope.container(), Rtl);
}

#[test]
fn a_code_line_reads_its_own_way() {
    assert_eq!(code_line_direction("const x = 1;"), Ltr);
    assert_eq!(
        code_line_direction("// \u{05e9}\u{05dc}\u{05d5}\u{05dd}"),
        Rtl
    );
    assert_eq!(code_line_direction("123;"), Ltr);
}
