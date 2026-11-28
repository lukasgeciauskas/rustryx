//! Upstream `codeLineTokens.test.ts`, ported: every edit leaves the cache equal to
//! a whole `tokenize`, and edits re-read only the lines they can change.

use rustryx_syntax::{CodeLanguageInput, tokenize};

use super::*;

fn input(language: &str) -> CodeLanguageInput {
    CodeLanguageInput::Name(language.to_string().into())
}

/// What the cache must always hold: a full `tokenize` of its code.
fn expect_whole(lines: &CodeLineTokens, language: &str) {
    let text = lines.text();
    let mut start = 0;
    let starts: Vec<usize> = text
        .split('\n')
        .map(|line| {
            let here = start;
            start += line.len() + 1;
            here
        })
        .collect();
    assert_eq!(
        lines.tokens(),
        tokenize(&text, &input(language)).as_slice(),
        "{text:?}"
    );
    assert_eq!(lines.starts(), starts.as_slice(), "{text:?}");
}

/// The bytes the tokenizer read since the last check.
fn characters_tokenized() -> usize {
    TOKENIZED.with(|n| n.replace(0))
}

const DELIMITERS: [&str; 18] = [
    "\"", "'", "`", "\"\"\"", "/*", "*/", "//", "#", "$", "}", "<<-", "\r\n", "\\", "\n", "(", ")",
    " ", "x",
];

fn delimiters() -> Vec<String> {
    DELIMITERS
        .iter()
        .map(|d| {
            if *d == "$" {
                "$\u{7b}".to_string()
            } else {
                d.to_string()
            }
        })
        .collect()
}

#[test]
fn matches_a_whole_tokenize_through_delimiters_typed_and_deleted_anywhere() {
    let cases: [(&str, &str); 18] = [
        (
            "typescript",
            "function run() {\n  const a = call(1, \"row\"); // line\n  return a;\n}",
        ),
        ("ts", "const a = call(1); // line\nresult"),
        (
            "ts",
            "/* first\n\nlast */\nconst a = `one\ntwo`;\ncall\n  (a);",
        ),
        ("js", "const a = 1;\n+// \"open\nclose\";\nconst b = 2;"),
        ("ts", "const a = 1; /* note\nstill note */\nconst b = 2;"),
        (
            "tsx",
            "const view = list\n\n  .map(item => item);\nrender\n\n(view)",
        ),
        ("hack", "<?hh\n$x->call();\n/* first\nlast */"),
        (
            "python",
            "def run():\n  x = \"\"\"first\nlast\"\"\"\n  return x",
        ),
        (
            "python",
            "def run():\n  x = call(1, \"row\") # note\n  return 1\nresult",
        ),
        ("py", "x = 1\npass\n@decorator\ncall\n (1)"),
        ("python", "x = \"a\nb\"\nreturn 1"),
        ("bash", "echo \"row\"; # note\nprintf 1\nresult"),
        ("sh", "echo $\u{7b}value\n}\necho \"row\";"),
        ("shell", "cat <<EOF\necho \"body\"\nEOF\necho \"after\";"),
        ("zsh", "echo $(printf \"row\")\necho `printf row`;"),
        ("markdown", "# Heading\n```ts\nconst a = 1;\n```\n**bold**"),
        ("yaml", "name: first\nvalue: |\n  next line\nend: true"),
        ("json", "{\n  \"name\"\n  : \"first\",\n  \"value\": 1\n}"),
    ];
    let delimiters = delimiters();
    for (language, text) in cases {
        let mut lines = CodeLineTokens::new(text, input(language));
        expect_whole(&lines, language);
        for i in 0..=text.len() {
            for inserted in &delimiters {
                lines.replace(i, 0, inserted);
                expect_whole(&lines, language);
                lines.replace(i, inserted.len(), "");
                assert_eq!(lines.text(), text);
                expect_whole(&lines, language);
            }
            if i < text.len() {
                lines.replace(i, 1, "");
                expect_whole(&lines, language);
                lines.replace(i, 0, &text[i..i + 1]);
                expect_whole(&lines, language);
            }
        }
    }
}

#[test]
fn matches_a_whole_tokenize_through_edits_at_the_end_of_the_code() {
    for language in ["ts", "python", "bash"] {
        let mut lines = CodeLineTokens::new("call(1);\nresult", input(language));
        for suffix in [
            "Value",
            "(",
            "  ",
            "\n(1);",
            "\n\n  (1);",
            "\n/* next\nline */",
        ] {
            let at = lines.text().len();
            lines.replace(at, 0, suffix);
            expect_whole(&lines, language);
            lines.replace(at, suffix.len(), "");
            expect_whole(&lines, language);
        }
    }
}

#[test]
fn keeps_python_triple_quotes_first_behind_a_prefix() {
    for prefix in ["", "r", "b", "u", "f", "fr", "rf"] {
        let mut spellings = vec![prefix.to_string()];
        if prefix.to_uppercase() != prefix {
            spellings.push(prefix.to_uppercase());
        }
        for spelling in spellings {
            for quote in ["\"", "'"] {
                let text = format!(
                    "x = {spelling}{quote}{quote}\ny = {q3}ok{q3}",
                    q3 = quote.repeat(3)
                );
                let mut lines = CodeLineTokens::new(&text, input("python"));
                let at = text.find(quote).unwrap();
                for inserted in [quote.to_string(), quote.repeat(2), quote.repeat(3)] {
                    lines.replace(at, 0, &inserted);
                    expect_whole(&lines, "python");
                    lines.replace(at, inserted.len(), "");
                    expect_whole(&lines, "python");
                }
            }
        }
    }
}

#[test]
fn recolors_a_name_ending_an_earlier_line_when_the_next_visible_character_becomes_a_paren() {
    let text = "const a = call\n\n  \n  value;\nnext();";
    let mut lines = CodeLineTokens::new(text, input("ts"));
    let at = text.find("value").unwrap();
    let types = |lines: &CodeLineTokens| -> Vec<String> {
        lines.tokens()[0].iter().map(|t| t.ty.to_string()).collect()
    };
    assert!(!types(&lines).contains(&"function".to_string()));
    characters_tokenized();
    assert_eq!(lines.replace(at, 0, "("), Some(vec![0, 3]));
    expect_whole(&lines, "ts");
    assert!(types(&lines).contains(&"function".to_string()));
    assert_eq!(lines.replace(at, 1, ""), Some(vec![0, 3]));
    expect_whole(&lines, "ts");
    assert!(!types(&lines).contains(&"function".to_string()));
    // Typing elsewhere on the line leaves the name above alone.
    assert_eq!(lines.replace(at + 2, 0, "x"), Some(vec![3]));
}

#[test]
fn tokenizes_all_of_a_block_whose_tokens_may_reach_other_lines() {
    let cases = [
        ("python", "value = \"\"\"closed\"\"\""),
        ("bash", "echo $\u{7b}value};"),
        ("sh", "cat <<-EOF"),
        ("shell", "echo `date`;"),
        ("zsh", "echo $(date);"),
        ("ts", "const a = /* open"),
        ("notalanguage", "value"),
    ];
    for (language, unsafe_line) in cases {
        let ordinary = if language == "python" {
            "value = call(1)"
        } else {
            "echo \"row\";"
        };
        let text = format!("{unsafe_line}\n{ordinary}\nresult");
        let mut lines = CodeLineTokens::new(&text, input(language));
        characters_tokenized();
        assert_eq!(
            lines.replace(text.find(ordinary).unwrap(), 0, "x"),
            None,
            "{language}"
        );
        assert_eq!(characters_tokenized(), text.len() + 1, "{language}");
        expect_whole(&lines, language);
    }
}

#[test]
fn tokenizes_only_the_edited_line_in_a_long_block() {
    for count in [200usize, 2000] {
        for (language, line) in [
            ("ts", "const value = call(1, \"row\"); // note"),
            ("python", "value = call(1) # note"),
            ("bash", "echo \"row\" $value # note"),
        ] {
            let text = vec![line; count].join("\n");
            let mut lines = CodeLineTokens::new(&text, input(language));
            let middle = lines.starts()[count / 2];
            characters_tokenized();
            for at in [middle, middle + line.len()] {
                assert_eq!(lines.replace(at, 0, "x"), Some(vec![count / 2]));
                assert!(characters_tokenized() < 2 * line.len());
                expect_whole(&lines, language);
                lines.replace(at, 1, "");
                expect_whole(&lines, language);
                characters_tokenized();
            }
        }
    }
}

#[test]
fn keeps_offsets_exact_through_edits_in_a_2000_line_block() {
    let text = (0..2000)
        .map(|i| format!("const value_{i} = call({i}, \"row\"); // line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut lines = CodeLineTokens::new(&text, input("ts"));
    let offset = text.find("value_1000").unwrap();
    for inserted in ["x", ""] {
        lines.replace(offset, if inserted.is_empty() { 1 } else { 0 }, inserted);
        expect_whole(&lines, "ts");
    }
    lines.replace(offset, 0, "\"");
    expect_whole(&lines, "ts");
    lines.replace(offset, 1, "");
    expect_whole(&lines, "ts");
    assert_eq!(lines.text(), text);
}

#[test]
fn lists_and_labels_languages_as_upstream() {
    let module = rustryx_syntax::create_code_language(
        "GraphQL",
        ["graphql", "gql"],
        Vec::<&str>::new(),
        Vec::<&str>::new(),
        |_, _| Vec::new(),
    );
    let later = rustryx_syntax::create_code_language(
        "GQL",
        ["gql"],
        Vec::<&str>::new(),
        Vec::<&str>::new(),
        |_, _| Vec::new(),
    );
    let list = vec![module.clone(), later.clone()];
    // A later entry wins.
    assert_eq!(
        listed_language(&list, "gql").map(|l| l.name.as_ref()),
        Some("GQL")
    );
    assert_eq!(
        listed_language(&list, "graphql").map(|l| l.name.as_ref()),
        Some("GraphQL")
    );
    assert!(listed_language(&list, "ts").is_none());
    assert!(same_languages(None, None));
    assert!(!same_languages(Some(&list), None));
    assert!(same_languages(Some(&list), Some(&list.clone())));
    assert!(!same_languages(Some(&list), Some(&[later, module])));
    // The header names a listed value by its name, a word by itself, and none
    // for plaintext or no language.
    assert_eq!(
        header_label(&list, Some("graphql")).as_deref(),
        Some("GraphQL")
    );
    assert_eq!(header_label(&list, Some("c++")).as_deref(), Some("c++"));
    assert_eq!(header_label(&list, Some("plaintext")), None);
    assert_eq!(header_label(&list, Some("")), None);
    assert_eq!(header_label(&list, None), None);
    assert!(matches!(
        paint_language(&list, "gql"),
        CodeLanguageInput::Language(_)
    ));
    assert_eq!(paint_language(&list, "ts"), input("ts"));
}

/// Upstream's own `CodeLineTokens` under Node (fixtures/code_line_tokens.json): 220
/// generated blocks in fourteen languages, ten random edits each. Every edit
/// re-tokenizes the same lines (or all of them) and ends with the same tokens.
#[test]
fn edits_match_upstream_under_node() {
    let golden: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/code_line_tokens.json")).expect("golden");
    let sequences = golden["sequences"].as_array().expect("sequences");
    assert_eq!(sequences.len(), 220);
    let mut failures = Vec::new();
    for (s, sequence) in sequences.iter().enumerate() {
        let language = sequence[0].as_str().unwrap();
        let text = sequence[1].as_str().unwrap();
        let mut lines = CodeLineTokens::new(text, input(language));
        for (k, step) in sequence[2].as_array().unwrap().iter().enumerate() {
            let offset = step[0].as_u64().unwrap() as usize;
            let removed = step[1].as_u64().unwrap() as usize;
            let inserted = step[2].as_str().unwrap();
            let expected: Option<Vec<usize>> = step[3]
                .as_array()
                .map(|a| a.iter().map(|v| v.as_u64().unwrap() as usize).collect());
            let got = lines.replace(offset, removed, inserted);
            if got != expected {
                failures.push(format!(
                    "{s}.{k} ({language}): upstream {expected:?}, here {got:?}"
                ));
            }
        }
        let tokens = lines
            .tokens()
            .iter()
            .map(|line| {
                line.iter()
                    .map(|t| format!("{}:{}:{}", t.ty, t.start, t.end))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect::<Vec<_>>()
            .join("|");
        if tokens != sequence[3].as_str().unwrap() {
            failures.push(format!(
                "{s} ({language}) tokens: upstream {}, here {tokens}",
                sequence[3]
            ));
        }
        assert_eq!(lines.text(), sequence[4].as_str().unwrap());
    }
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}
