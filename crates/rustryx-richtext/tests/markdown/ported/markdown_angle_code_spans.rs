//! Upstream: markdownAngleCodeSpans.test.ts.

use super::support::*;
use rustryx_richtext::lexical::LinkAttributes;

fn rich_urls(markdown: &str) -> Vec<String> {
    urls_in(&[state_json(markdown)["root"].clone()])
}

fn core_urls(markdown: &str) -> Vec<String> {
    urls_in(&core_inline(markdown))
}

fn export_link_to(url: &str) -> String {
    let url = url.to_string();
    export_built(move |cx| {
        let root = cx.get_root();
        cx.clear(root);
        let p = cx.create_paragraph_node();
        let link = cx.create_link_node(&url, LinkAttributes::default());
        let t = cx.create_text_node("x");
        cx.append(link, &[t]);
        cx.append(p, &[link]);
        cx.append(root, &[p]);
    })
}

/// backticks inside an angle-bracket destination with a parenthesis: stay
/// in the address, as core reads it.
#[test]
fn stay_in_the_address_as_core_reads_it() {
    for markdown in [
        "[x](<https://e.com/* ([b\x60\\<\x60>)",
        "[a](<b ([c\x60d\x60>)",
        "\x60x\x60 [a](<b (\x60c\x60>)",
    ] {
        assert_eq!(rich_urls(markdown), core_urls(markdown), "{markdown:?}");
        assert_eq!(rich_urls(markdown).len(), 1, "{markdown:?}");
    }
}

#[test]
fn read_back_from_a_link_made_in_the_editor() {
    let url = "https://e.com/* ([b\x60<\x60";
    assert_eq!(rich_urls(&export_link_to(url)), vec![url.to_string()]);
}

#[test]
fn read_back_across_4000_addresses_made_in_the_editor() {
    let mut state: u64 = 7050;
    let mut random = || {
        state = (state * 1103515245 + 12345) % 2147483648;
        state as f64 / 2147483648.0
    };
    let alphabet: Vec<char> = "ab/. ()<>\"'#:_*[]&;\x60".chars().collect();
    let mut lost = Vec::new();
    for _ in 0..4000 {
        let length = 1 + (random() * 8.0).floor() as usize;
        let tail: String = (0..length)
            .map(|_| alphabet[(random() * alphabet.len() as f64).floor() as usize])
            .collect();
        let url = format!("https://e.com/{tail}");
        let read = rich_urls(&export_link_to(&url));
        if read.len() != 1 || read[0] != url {
            lost.push(url);
        }
    }
    assert_eq!(lost, Vec::<String>::new());
}
