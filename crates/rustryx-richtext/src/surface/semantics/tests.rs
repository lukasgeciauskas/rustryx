//! The semantics parts of upstream `textSemantics.test.tsx`, ported: which
//! elements each run's formats put it inside, outermost first.

use gpui::accesskit::Role;

use super::*;

const B: TextFormat = TextFormat::BOLD;
const I: TextFormat = TextFormat::ITALIC;
const S: TextFormat = TextFormat::STRIKETHROUGH;
const C: TextFormat = TextFormat::CODE;
const H: TextFormat = TextFormat::HIGHLIGHT;
const SUB: TextFormat = TextFormat::SUBSCRIPT;
const SUP: TextFormat = TextFormat::SUPERSCRIPT;

/// The tags inside a run's deletion, as upstream's `deletions` reads them; `None`
/// for a run that is no deletion.
fn deletion(format: TextFormat) -> Option<String> {
    let s = RunSemantics::of(format);
    s.chain
        .contains(&SemanticTag::Deletion)
        .then(|| s.tags_inside(SemanticTag::Deletion))
}

fn emphasis(format: TextFormat) -> Option<String> {
    let s = RunSemantics::of(format);
    s.chain
        .contains(&SemanticTag::Emphasis)
        .then(|| s.tags_inside(SemanticTag::Emphasis))
}

fn outermost(format: TextFormat) -> &'static str {
    RunSemantics::of(format)
        .chain
        .first()
        .map_or("span", |t| t.tag())
}

#[test]
fn struck_text_is_a_deletion_around_the_strong_emphasis_and_link_text_lexical_draws() {
    // 'Keep ~~plain~~, **~~bold~~**, *~~italic~~*, [~~link~~](…), and `~~literal~~`.'
    assert_eq!(deletion(S).as_deref(), Some("span"));
    assert_eq!(deletion(S | B).as_deref(), Some("strong"));
    assert_eq!(deletion(S | I).as_deref(), Some("em"));
    // Inside a link the run's own chain starts with the deletion: the link is
    // outside it, never inside (no `del a`).
    assert_eq!(deletion(S).as_deref(), Some("span"));
    // Text that only looks struck inside code is code.
    assert_eq!(deletion(C), None);
    assert_eq!(outermost(C), "code");
    // No element gives up its own role for the deletion: the run keeps its
    // chain and the deletion is its outermost element.
    assert_eq!(RunSemantics::of(S | B).role(), Role::ContentDeletion);
}

#[test]
fn adds_and_removes_the_deletion_as_the_mark_changes() {
    assert_eq!(deletion(B | S).as_deref(), Some("strong"));
    assert_eq!(deletion(B), None);
    // Struck code is a deletion around Lexical's code element.
    assert_eq!(deletion(C | S).as_deref(), Some("code>span"));
}

#[test]
fn bold_italic_text_is_emphasis_around_the_strong_lexical_draws_struck_or_not() {
    assert_eq!(emphasis(B | I).as_deref(), Some("strong"));
    assert_eq!(emphasis(B | I | S).as_deref(), Some("strong"));
    assert_eq!(emphasis(I).as_deref(), Some(""));
    assert_eq!(emphasis(B), None);
    assert_eq!(deletion(B | I | S).as_deref(), Some("em>strong"));
}

#[test]
fn adds_and_removes_the_emphasis_as_italic_changes_on_bold_text() {
    assert_eq!(emphasis(B | I).as_deref(), Some("strong"));
    // Striking it puts the deletion outside the emphasis.
    assert_eq!(deletion(B | I | S).as_deref(), Some("em>strong"));
    assert_eq!(emphasis(B), None);
    assert_eq!(deletion(B), None);
}

#[test]
fn wraps_lexicals_code_highlight_subscript_and_superscript_elements_and_leaves_single_marks_alone()
{
    let formats = [
        B | I | C,
        B | I | H,
        B | I | SUB,
        B | I | SUP,
        B | I | S | C,
        I,
        B,
        C,
    ];
    let emphases: Vec<Option<String>> = formats.iter().map(|f| emphasis(*f)).collect();
    assert_eq!(
        emphases,
        [
            Some("code>strong".to_string()),
            Some("mark>strong".to_string()),
            Some("sub>strong".to_string()),
            Some("sup>strong".to_string()),
            Some("code>strong".to_string()),
            Some(String::new()),
            None,
            None,
        ]
    );
    let deletions: Vec<Option<String>> = formats.iter().map(|f| deletion(*f)).collect();
    assert_eq!(
        deletions.iter().flatten().collect::<Vec<_>>(),
        ["em>code>strong"]
    );
    let outer: Vec<&str> = formats.iter().map(|f| outermost(*f)).collect();
    assert_eq!(
        outer,
        ["em", "em", "em", "em", "del", "em", "strong", "code"]
    );
}

#[test]
fn exposes_each_run_as_its_outermost_role_with_the_rest_as_attributes() {
    let node = RunSemantics::of(B | I | S).accesskit_node("both");
    assert_eq!(node.role(), Role::ContentDeletion);
    assert!(node.is_italic());
    assert_eq!(node.font_weight(), Some(600.));
    assert!(node.strikethrough().is_some());
    assert_eq!(RunSemantics::of(TextFormat::empty()).role(), Role::TextRun);
    assert_eq!(RunSemantics::of(H).role(), Role::Mark);
    let sub = RunSemantics::of(SUB).accesskit_node("2");
    assert_eq!(sub.role(), Role::TextRun);
    assert_eq!(sub.description(), Some("subscript"));
}
