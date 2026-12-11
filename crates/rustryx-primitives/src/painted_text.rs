//! Text a component paints itself, reported to the tools that read a frame's elements.
//!
//! GPUI's text element tells a tool that records a frame (rustryx-headless's element tree,
//! `--tree`) what it painted. A component that shapes and paints its text itself (Text's
//! inline flow: a paragraph with links, Markdown's headings and paragraphs) reports each run
//! here while a tool records, so its text is in that tree as well. Nothing is kept
//! otherwise: [`is_recording`] is false, and [`record`] does nothing.

use gpui::{App, Bounds, FontStyle, Global, Hsla, Pixels, SharedString, Window};

/// A run of text a component painted itself.
#[derive(Clone, Debug, PartialEq)]
pub struct PaintedRun {
    /// The text.
    pub text: SharedString,
    /// Where it was painted, in the window's logical pixels.
    pub bounds: Bounds<Pixels>,
    /// Its colour.
    pub color: Hsla,
    /// Its font family.
    pub font_family: SharedString,
    /// Its font size.
    pub font_size: Pixels,
    /// Its weight, 100 to 900.
    pub font_weight: f32,
    /// Italic or oblique.
    pub italic: bool,
    /// Its line height.
    pub line_height: Pixels,
}

impl PaintedRun {
    /// `text` painted at `bounds` in the window's text style of the moment.
    pub fn in_text_style(
        text: impl Into<SharedString>,
        bounds: Bounds<Pixels>,
        window: &Window,
    ) -> Self {
        let style = window.text_style();
        let rem = window.rem_size();
        let font_size = style.font_size.to_pixels(rem);
        PaintedRun {
            text: text.into(),
            bounds,
            color: style.color,
            font_family: style.font_family.clone(),
            font_size,
            font_weight: style.font_weight.0,
            italic: style.font_style != FontStyle::Normal,
            line_height: style.line_height.to_pixels(font_size.into(), rem),
        }
    }
}

#[derive(Default)]
struct Recorder {
    on: bool,
    runs: Vec<PaintedRun>,
}

impl Global for Recorder {}

/// Starts keeping the runs components report (`true`) or stops (`false`); either way it
/// forgets the runs kept so far.
pub fn set_recording(on: bool, cx: &mut App) {
    let recorder = cx.default_global::<Recorder>();
    recorder.on = on;
    recorder.runs.clear();
}

/// Whether a tool is recording: a component reports its runs only then.
pub fn is_recording(cx: &App) -> bool {
    cx.try_global::<Recorder>()
        .is_some_and(|recorder| recorder.on)
}

/// Reports a run a component painted, while a tool records.
pub fn record(run: PaintedRun, cx: &mut App) {
    if is_recording(cx) {
        cx.global_mut::<Recorder>().runs.push(run);
    }
}

/// The runs reported since recording started or they were last taken.
pub fn take(cx: &mut App) -> Vec<PaintedRun> {
    if cx.has_global::<Recorder>() {
        std::mem::take(&mut cx.global_mut::<Recorder>().runs)
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn runs_are_kept_only_while_a_tool_records(cx: &mut gpui::TestAppContext) {
        let run = PaintedRun {
            text: "Some bold text".into(),
            bounds: Bounds::default(),
            color: Hsla::default(),
            font_family: "Inter".into(),
            font_size: gpui::px(14.),
            font_weight: 400.,
            italic: false,
            line_height: gpui::px(20.),
        };
        cx.update(|cx| {
            assert!(!is_recording(cx));
            record(run.clone(), cx);
            assert!(take(cx).is_empty(), "nothing is kept while nobody records");
            set_recording(true, cx);
            record(run.clone(), cx);
            assert_eq!(take(cx), std::slice::from_ref(&run));
            assert!(take(cx).is_empty(), "taken once");
            record(run.clone(), cx);
            set_recording(false, cx);
            record(run.clone(), cx);
            assert!(take(cx).is_empty(), "stopping forgets them");
        });
    }
}
