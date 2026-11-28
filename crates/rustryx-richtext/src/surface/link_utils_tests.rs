//! Tests for the link rules: upstream's `linkUtils` tests (RichTextEditor.test.tsx)
//! and `linkEditing.test.ts`, ported, and a comparison with upstream's own code
//! under Node on generated addresses and texts (fixtures/link_utils.json).

use super::*;

#[test]
fn sanitize_url_passes_through_http_and_https_urls() {
    assert_eq!(sanitize_url("https://example.com"), "https://example.com/");
    assert_eq!(sanitize_url("http://example.com/x"), "http://example.com/x");
}

#[test]
fn sanitize_url_defaults_a_scheme_less_host_to_https() {
    assert_eq!(sanitize_url("example.com"), "https://example.com/");
}

#[test]
fn sanitize_url_defaults_a_scheme_less_host_with_a_port_to_https() {
    assert_eq!(
        sanitize_url("example.com:8080"),
        "https://example.com:8080/"
    );
    assert_eq!(
        sanitize_url("example.com:8080/docs?q=1"),
        "https://example.com:8080/docs?q=1"
    );
    assert_eq!(
        sanitize_url("www.example.com:8080"),
        "https://www.example.com:8080/"
    );
    assert_eq!(sanitize_url("localhost:3000"), "https://localhost:3000/");
}

#[test]
fn sanitize_url_preserves_mailto_and_tel_schemes() {
    assert_eq!(sanitize_url("mailto:a@b.com"), "mailto:a@b.com");
    assert_eq!(sanitize_url("tel:+15551234"), "tel:+15551234");
    assert_eq!(sanitize_url("tel:911"), "tel:911");
}

#[test]
fn sanitize_url_rejects_javascript_and_other_unsafe_schemes_as_about_blank() {
    assert_eq!(sanitize_url("javascript:alert(1)"), "about:blank");
    assert_eq!(sanitize_url("data:text/html,<script>"), "about:blank");
    assert_eq!(sanitize_url("vbscript:msgbox"), "about:blank");
}

#[test]
fn sanitize_url_rejects_empty_and_whitespace_input_as_about_blank() {
    assert_eq!(sanitize_url(""), "about:blank");
    assert_eq!(sanitize_url("   "), "about:blank");
}

#[test]
fn validate_url_accepts_safe_urls_with_or_without_scheme() {
    assert!(validate_url("https://example.com"));
    assert!(validate_url("example.com"));
    assert!(validate_url("mailto:a@b.com"));
    assert!(validate_url("example.com:8080"));
    assert!(validate_url("localhost:3000"));
    assert!(validate_url("tel:911"));
}

#[test]
fn validate_url_rejects_unsafe_schemes_and_empty_input() {
    assert!(!validate_url("javascript:alert(1)"));
    assert!(!validate_url(""));
}

#[test]
fn to_link_href_keeps_an_allowed_address_without_the_spaces_around_it() {
    assert_eq!(
        to_link_href("  https://example.com/a  ").as_deref(),
        Some("https://example.com/a")
    );
    assert_eq!(
        to_link_href("mailto:team@example.com").as_deref(),
        Some("mailto:team@example.com")
    );
}

#[test]
fn to_link_href_refuses_an_address_the_link_rules_do_not_allow() {
    assert_eq!(to_link_href("javascript:alert(1)"), None);
}

/// A UTF-16 offset as a byte offset into `text`.
fn byte_offset(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// The one known difference: WHATWG's URL standard runs IDNA with CheckBidi, so a
/// host label of Arabic-Indic digits alone (Bidi_Class AN, which RFC 5893's first
/// rule refuses as a label's first character) fails to parse, as the `url` crate
/// parses it, while Node's parser (Ada) skips the rule and writes `xn--9hbcd`.
/// Such an address is refused here.
fn bidi_rule_host(input: &str, upstream: &str, here: &str) -> bool {
    here == "about:blank"
        && upstream.contains("xn--")
        && input
            .chars()
            .any(|c| matches!(c, '\u{0660}'..='\u{0669}' | '\u{06f0}'..='\u{06f9}'))
}

fn compare(golden: &serde_json::Value) -> (usize, usize, Vec<String>) {
    let mut failures = Vec::new();
    let cases = golden["cases"].as_array().expect("cases");
    for case in cases {
        let input = case[0].as_str().unwrap();
        let expected = case
            .get(1)
            .and_then(|v| v.as_str())
            .unwrap_or("about:blank");
        let got = sanitize_url(input);
        let valid = validate_url(input);
        let href = to_link_href(input);
        // Upstream's validateUrl and toLinkHref agree with sanitizeUrl on every
        // generated input (checked under Node), so the golden keeps one answer.
        let expected_href = (expected != "about:blank").then(|| expected.to_string());
        if bidi_rule_host(input, expected, &got) {
            continue;
        }
        if got != expected || valid != (expected != "about:blank") || href != expected_href {
            failures.push(format!("{input:?}: upstream {expected:?}, here {got:?}"));
        }
    }
    let matchers = golden["matchers"].as_array().expect("matchers");
    for case in matchers {
        let text = case[0].as_str().unwrap();
        let span = |start: i64, len: i64| {
            (start >= 0).then(|| {
                let from = byte_offset(text, start as usize);
                let to = byte_offset(text, start as usize + len as usize);
                from..to
            })
        };
        let url = span(case[1].as_i64().unwrap(), case[2].as_i64().unwrap());
        let email = span(case[3].as_i64().unwrap(), case[4].as_i64().unwrap());
        let got_url = match_url(text).map(|m| m.range);
        let got_email = match_email(text).map(|m| m.range);
        if got_url != url {
            failures.push(format!(
                "URL in {text:?}: upstream {url:?}, here {got_url:?}"
            ));
        }
        if got_email != email {
            failures.push(format!(
                "email in {text:?}: upstream {email:?}, here {got_email:?}"
            ));
        }
    }
    (cases.len(), matchers.len(), failures)
}

#[test]
fn link_rules_match_upstream_under_node() {
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/link_utils.json")).expect("golden");
    let (cases, matchers, failures) = compare(&golden);
    assert_eq!((cases, matchers), (2000, 1000));
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}

/// The full generated set (8,000 addresses and 4,000 texts), when the Node
/// script's output is at `RICHTEXT_LINK_GOLDEN`.
#[test]
#[ignore = "needs the full golden from the Node script"]
fn link_rules_match_upstream_under_node_in_full() {
    let path = std::env::var("RICHTEXT_LINK_GOLDEN").expect("RICHTEXT_LINK_GOLDEN");
    let golden: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("golden");
    let (cases, matchers, failures) = compare(&golden);
    assert!(failures.is_empty(), "{cases} + {matchers}: {failures:#?}");
}

#[test]
fn matchers_report_where_and_what_they_matched() {
    let found = match_url("see https://example.com/x, then").unwrap();
    assert_eq!(found.text, "https://example.com/x");
    assert_eq!(found.range, 4..25);
    assert_eq!(found.url, "https://example.com/x");
    let found = match_email("mail first.last@example.co.uk now").unwrap();
    assert_eq!(found.text, "first.last@example.co.uk");
    assert_eq!(found.url, "mailto:first.last@example.co.uk");
    assert!(match_email("a@b").is_none());
}
