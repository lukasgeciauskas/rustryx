//! Upstream: markdownAngleDestinations.test.ts.

use super::support::*;
use rustryx_richtext::lexical::Cx;
use rustryx_richtext::markdown::character_references::core_refuses_url;
use rustryx_richtext::markdown::util::NodeKinds;

fn urls(markdown: &str) -> Vec<String> {
    rich_links(markdown).into_iter().map(|(u, _)| u).collect()
}

/// angle-bracket link destinations (CommonMark 0.31 §6.3).
#[test]
fn reads_with_the_address_core_reads_and_round_trips_it() {
    for markdown in [
        "See [c](<https://e.com/a b>) here",
        "See [c](<https://e.com/a b> \"t\") here",
        "See [c](<https://e.com/x>) here",
        "See [c](<a b>) and [d](https://e.com) here",
    ] {
        assert_eq!(urls(markdown), core_urls(markdown), "{markdown:?}");
        let md = format!("{markdown}\n");
        assert_eq!(round_trip(&md), md);
    }
}

#[test]
fn keeps_the_title_of_an_angle_bracket_destination() {
    assert_eq!(
        rich_links("[c](<a b> \"t\")"),
        vec![("a b".to_string(), Some("t".to_string()))]
    );
}

#[test]
fn writes_an_address_holding_a_space_in_angle_brackets_after_an_edit_so_it_reads_back() {
    let exported = edit_and_export("See [c](<https://e.com/a b>) here\n", |cx: &mut Cx| {
        let last = *cx.get_all_text_nodes(cx.get_root()).last().expect("text");
        assert!(cx.is_text_node(Some(last)));
        cx.set_text_content(last, " there");
    });
    assert_eq!(exported, "See [c](<https://e.com/a b>) there\n");
    assert_eq!(
        rich_links(&exported),
        vec![("https://e.com/a b".to_string(), None)]
    );
}

#[test]
fn writes_a_link_made_in_the_editor_with_a_space_in_its_address_so_it_reads_back() {
    let exported = export_link("https://e.com/a b", None, "c");
    assert_eq!(exported, "[c](<https://e.com/a b>)");
    assert_eq!(
        rich_links(&exported),
        vec![("https://e.com/a b".to_string(), None)]
    );
}

#[test]
fn still_refuses_an_unsafe_address_in_angle_brackets() {
    assert!(rich_links("[x](<javascript:alert(1)>)").is_empty());
    assert!(rich_links("[x](<data: text/html,hi>)").is_empty());
}

/// angle-bracket destination edges.
#[test]
fn does_not_link_which_is_no_angle_bracket_destination_as_core_does() {
    for markdown in ["[a](<b>c>)", "[link](<foo\\>)", "[a](<b)", "[a](<b<c>)"] {
        assert!(rich_links(markdown).is_empty(), "{markdown:?}");
        assert!(core_urls(markdown).is_empty(), "{markdown:?}");
    }
}

#[test]
fn writes_a_link_made_in_the_editor_whose_address_opens_with_lt_so_it_reads_back() {
    let exported = export_link("<b", None, "x");
    assert_eq!(exported, "[x](<\\<b>)");
    assert_eq!(rich_links(&exported), vec![("<b".to_string(), None)]);
}

#[test]
fn writes_a_reference_like_ampersand_in_an_angle_destination_and_its_title_so_it_reads_back() {
    let exported = export_link("https://e.com/a b&amp;c", Some("x &copy; y"), "x");
    assert_eq!(
        exported,
        "[x](<https://e.com/a b&#38;amp;c> \"x &#38;copy; y\")"
    );
    assert_eq!(
        rich_links(&exported),
        vec![(
            "https://e.com/a b&amp;c".to_string(),
            Some("x &copy; y".to_string())
        )]
    );
}

#[test]
fn stores_no_unsafe_address_however_an_angle_destination_is_written() {
    let mut random = Lcg(40);
    let schemes = [
        "javascript:",
        "JaVaScRiPt:",
        "&#106;avascript:",
        "&#x6A;avascript:",
        "java\\script:",
        "vbscript:",
        "data:text/html,",
        "data: text/html,",
    ];
    for _ in 0..300 {
        let body = *random.pick(&["x", "a(b)", "a\\>b", "a>b", "a<b", " x ", "a\\", ""]);
        let title = *random.pick(&["", " \"t\""]);
        let scheme = *random.pick(&schemes);
        let markdown = format!("[a](<{scheme}{body}>{title})");
        for (url, _) in rich_links(&markdown) {
            assert!(!core_refuses_url(&url), "{markdown}");
        }
    }
}

#[test]
fn reads_an_escaped_bracket_inside_the_angle_brackets_as_part_of_the_address() {
    assert_eq!(
        rich_links("[a](<a \\<b>)"),
        vec![("a <b".to_string(), None)]
    );
}

#[test]
fn writes_an_address_holding_a_space_and_brackets_so_it_reads_back() {
    let exported = export_link("a <b c>", None, "x");
    assert_eq!(exported, "[x](<a \\<b c\\>>)");
    assert_eq!(rich_links(&exported), vec![("a <b c>".to_string(), None)]);
}

#[test]
fn still_refuses_the_unsafe_address() {
    for markdown in [
        "[x](<javascript:x \\<y>)",
        "[x](<data: text/html \\<b\\>>)",
        "[x](<JavaScript:a b>)",
    ] {
        assert!(rich_links(markdown).is_empty(), "{markdown:?}");
    }
}

/// angle-bracket destinations holding parentheses and backslashes.
#[test]
fn links_a_b_c_to_b_c_as_core_does() {
    let markdown = "[a](<b)c>)";
    assert_eq!(rich_links(markdown), vec![("b)c".to_string(), None)]);
    assert_eq!(core_urls(markdown), vec!["b)c".to_string()]);
}

#[test]
fn writes_a_link_made_in_the_editor_so_it_reads_back() {
    for url in [
        "https://example.com/a b)",
        "https://example.com/a (b",
        "https://e.com/a\\b c",
        "https://e.com/a\\> b",
        "https://e.com/a b\\",
    ] {
        assert_eq!(
            rich_links(&export_link(url, None, "x")),
            vec![(url.to_string(), None)],
            "{url:?}"
        );
    }
}

#[test]
fn writes_a_link_made_in_the_editor_backslashes_and_all_so_it_reads_back() {
    for url in [
        "https://e.com/a\\*b",
        "https://e.com/a\\",
        "https://e.com/a\\(b",
        "https://e.com/a\\b",
        "https://e.com/a\\\\b",
    ] {
        assert_eq!(
            rich_links(&export_link(url, None, "x")),
            vec![(url.to_string(), None)],
            "{url:?}"
        );
    }
}

#[test]
fn reads_back_every_link_made_in_the_editor_across_4000_addresses() {
    let mut random = Lcg(4000);
    let alphabet: Vec<char> = "ab/. ()<>\"'#:_*[]&;\\".chars().collect();
    let mut lost = Vec::new();
    for _ in 0..4000 {
        let length = 1 + (random.next() * 8.0).floor() as usize;
        let tail: String = (0..length).map(|_| *random.pick(&alphabet)).collect();
        let url = format!("https://e.com/{tail}");
        let read = rich_links(&export_link(&url, None, "x"));
        if read.len() != 1 || read[0].0 != url {
            lost.push(url);
        }
    }
    assert_eq!(lost, Vec::<String>::new());
}
