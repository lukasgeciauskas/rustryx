//! BACKTICK_CODE and TILDE_CODE: fenced code blocks opened with backticks
//! and with tildes, reading the opening line as core Markdown does and
//! keeping the fence and info string as written (spec AST-062).
//!
//! Upstream: packages/richtext/src/markdownCodeFence.ts.

use std::rc::Rc;

use serde_json::Value;

use super::js::{self, JsRegex, js_regex};
use super::lexical_markdown::{
    AfterStartMatch, ExportCx, ImportAfterStartMatch, MdNode, MultilineElementTransformer,
    RegExpEnd, Transformer, code,
};
use crate::lexical::{Cx, NodeKey, NodeType, StateConfig};

fn optional_string_state(key: &str, test: fn(&str) -> bool) -> Rc<StateConfig<Option<String>>> {
    StateConfig::new(
        key,
        move |v| match v {
            Some(Value::String(s)) if test(s) => Some(s.clone()),
            _ => None,
        },
        |v: &Option<String>| v.clone().map_or(Value::Null, Value::String),
    )
}

struct FenceStates {
    tilde: Rc<StateConfig<Option<String>>>,
    backtick: Rc<StateConfig<Option<String>>>,
    info: Rc<StateConfig<Option<String>>>,
}

thread_local! {
    static STATES: FenceStates = FenceStates {
        tilde: optional_string_state("astryxTildeFence", |s| s.len() >= 3 && s.bytes().all(|b| b == b'~')),
        backtick: optional_string_state("astryxBacktickFence", |s| s.len() >= 4 && s.bytes().all(|b| b == b'\x60')),
        info: optional_string_state("astryxFenceInfo", |s| !s.is_empty()),
    };
}

/// tildeFence ('astryxTildeFence'): the tilde fence a block was opened with.
pub fn tilde_fence_state() -> Rc<StateConfig<Option<String>>> {
    STATES.with(|s| s.tilde.clone())
}

/// backtickFence ('astryxBacktickFence'): a backtick fence longer than three.
pub fn backtick_fence_state() -> Rc<StateConfig<Option<String>>> {
    STATES.with(|s| s.backtick.clone())
}

/// fenceInfo ('astryxFenceInfo'): the info string as written.
pub fn fence_info_state() -> Rc<StateConfig<Option<String>>> {
    STATES.with(|s| s.info.clone())
}

/// languageOf: the info string's first word, as core Markdown reads it.
fn language_of(info: &str) -> Option<&str> {
    let trimmed = js::trim_start(info);
    let end = trimmed.find(js::is_js_whitespace).unwrap_or(trimmed.len());
    (end > 0).then(|| &trimmed[..end])
}

struct Opening {
    indentation: usize,
    fence: String,
    info: String,
}

js_regex!(OPENING, r"^( {0,3})(\x60{3,}|~{3,})(.*)$");

fn read_opening(line: &str) -> Option<Opening> {
    let m = OPENING.exec(line)?;
    let fence = m.at(2).to_string();
    let info = m.at(3).to_string();
    if fence.starts_with('\x60') && info.contains('\x60') {
        return None;
    }
    Some(Opening {
        indentation: m.at(1).len(),
        fence,
        info,
    })
}

fn longest_fence_run(text: &str, character: u8) -> usize {
    let mut longest = 0;
    let mut run = 0;
    for b in text.bytes() {
        if b == character {
            run += 1;
        } else {
            if run >= 3 {
                longest = longest.max(run);
            }
            run = 0;
        }
    }
    if run >= 3 {
        longest = longest.max(run);
    }
    longest
}

fn import_fenced_code(
    cx: &mut Cx,
    root: NodeKey,
    lines: &[String],
    start: usize,
    opening: &Opening,
) -> usize {
    let marker = &opening.fence[..1];
    let closing = js::cached(&format!(
        r"^ {{0,3}}{marker}{{{},}}[ \t]*$",
        opening.fence.len()
    ));
    let mut end = start + 1;
    while end < lines.len() && !closing.test(&lines[end]) {
        end += 1;
    }
    let code_end = if end == lines.len() && end > start + 1 && lines[end - 1].is_empty() {
        end - 1
    } else {
        end
    };
    let strip = |line: &str| -> String {
        let spaces = line
            .bytes()
            .take(opening.indentation)
            .take_while(|&b| b == b' ')
            .count();
        line[spaces..].to_string()
    };
    let text = lines
        .get(start + 1..code_end)
        .unwrap_or(&[])
        .iter()
        .map(|l| strip(l))
        .collect::<Vec<_>>()
        .join("\n");
    let block = cx.create_code_node(language_of(&opening.info));
    let text_node = cx.create_text_node(&text);
    cx.append(block, &[text_node]);
    cx.append(root, &[block]);
    if opening.fence.starts_with('~') {
        cx.set_state(block, &tilde_fence_state(), Some(opening.fence.clone()));
    } else if opening.fence.len() > 3 {
        cx.set_state(block, &backtick_fence_state(), Some(opening.fence.clone()));
    }
    // Set as written, even when empty: the state then holds "" (not its
    // default), as upstream's does.
    let info = js::trim_end(&opening.info);
    cx.set_state(block, &fence_info_state(), Some(info.to_string()));
    end.min(lines.len() - 1)
}

/// The export of a code block that keeps its fence or info string; None
/// otherwise.
pub fn export_fenced_code(ecx: &ExportCx<'_>, node: MdNode) -> Option<String> {
    if !ecx.is_type(node, NodeType::Code) {
        return None;
    }
    let cx = ecx.cx();
    let key = ecx.key(node);
    let tilde = cx.get_state(key, &tilde_fence_state());
    let backticks = cx.get_state(key, &backtick_fence_state());
    let info = cx.get_state(key, &fence_info_state());
    if tilde.is_none() && backticks.is_none() && info.is_none() {
        return None;
    }
    let text = ecx.text_content(node);
    let language = cx.code_get_language(key).unwrap_or("").to_string();
    let mut written = info.unwrap_or_default();
    if language_of(&written).unwrap_or("") != language {
        let previous = language_of(&written).map(str::to_string);
        let rest = match &previous {
            None => String::new(),
            Some(p) => js::trim(&js::trim_start(&written)[p.len()..]).to_string(),
        };
        written = if rest.is_empty() {
            language.clone()
        } else {
            format!("{language} {rest}")
        };
    }
    let fence = match &tilde {
        Some(t) => "~".repeat(t.len().max(longest_fence_run(&text, b'~') + 1)),
        None => {
            let base = backticks.as_ref().map_or(3, |b| b.len());
            "\x60".repeat(base.max(longest_fence_run(&text, b'\x60') + 1))
        }
    };
    let body = if text.is_empty() {
        String::new()
    } else {
        format!("\n{text}")
    };
    Some(format!("{fence}{written}{body}\n{fence}"))
}

struct Fences {
    backtick: Transformer,
    tilde: Transformer,
}

thread_local! {
    static FENCES: Fences = {
        let base = code().multiline_element().expect("CODE is multiline");
        let lexical_handle = base.handle_import_after_start_match.clone();
        let lexical_export = base.export.clone();
        let backtick = MultilineElementTransformer {
            handle_import_after_start_match: Some(Rc::new(move |cx: &mut Cx, args: &ImportAfterStartMatch<'_>| {
                match read_opening(&args.lines[args.start_line_index]) {
                    None => match &lexical_handle {
                        Some(h) => match h(cx, args) {
                            AfterStartMatch::Default => AfterStartMatch::Skip,
                            other => other,
                        },
                        None => AfterStartMatch::Skip,
                    },
                    Some(opening) => AfterStartMatch::Handled(
                        true,
                        import_fenced_code(cx, args.root_node, args.lines, args.start_line_index, &opening),
                    ),
                }
            })),
            export: Some(Rc::new(move |ecx: &ExportCx<'_>, node: MdNode, children: &dyn Fn(MdNode) -> String| {
                export_fenced_code(ecx, node).or_else(|| lexical_export.as_ref().and_then(|e| e(ecx, node, children)))
            })),
            ..base.clone()
        };
        let tilde = MultilineElementTransformer {
            reg_exp_start: JsRegex::new(r"^( {0,3}~{3,})(.*)$"),
            reg_exp_end: Some(RegExpEnd {
                optional: true,
                reg_exp: JsRegex::new(r"^ {0,3}~{3,}[ \t]*$"),
            }),
            handle_import_after_start_match: Some(Rc::new(|cx: &mut Cx, args: &ImportAfterStartMatch<'_>| {
                match read_opening(&args.lines[args.start_line_index]) {
                    None => AfterStartMatch::Skip,
                    Some(opening) => AfterStartMatch::Handled(
                        true,
                        import_fenced_code(cx, args.root_node, args.lines, args.start_line_index, &opening),
                    ),
                }
            })),
            export: Some(Rc::new(|ecx: &ExportCx<'_>, node: MdNode, _: &dyn Fn(MdNode) -> String| {
                export_fenced_code(ecx, node)
            })),
            ..base
        };
        Fences {
            backtick: Transformer::from(backtick),
            tilde: Transformer::from(tilde),
        }
    };
}

/// BACKTICK_CODE: Lexical's CODE, reading the opening line as core does and
/// keeping fence and info string.
pub fn backtick_code() -> Transformer {
    FENCES.with(|f| f.backtick.clone())
}

/// TILDE_CODE: ~~~ fenced code blocks.
pub fn tilde_code() -> Transformer {
    FENCES.with(|f| f.tilde.clone())
}
