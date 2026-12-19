//! A headless run from the command line: open the app's scene, play the script on the
//! virtual clock, and write what the arguments ask for.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context as _, Result};
use gpui::{App, AssetSource, point, px, size};

use crate::args::Args;
use crate::harness::{Headless, Target};
use crate::output::{Video, crop, save_png, strip};
use crate::overlay::Overlay;
use crate::script::{Script, ScriptEvent, ScriptStep, ScriptTarget};

/// What a headless run knows, for the app to read while it runs (`headless_run()`).
#[derive(Clone, Debug, Default)]
pub struct HeadlessRun {
    /// The script's path.
    pub script: Option<PathBuf>,
    /// The script's steps, as the run feeds them (a click as its press and release).
    pub steps: Vec<ScriptStep>,
    /// Frames per second on the virtual clock.
    pub fps: f64,
    /// The window's size, logical pixels.
    pub size: (f32, f32),
    /// Device pixels per logical pixel.
    pub scale: f32,
    /// The time the first written frame shows, seconds.
    pub start: f64,
    /// How many frames are written.
    pub frames: usize,
    /// The time the run ends, seconds.
    pub end: f64,
}

impl HeadlessRun {
    /// A mark's time.
    pub fn mark(&self, name: &str) -> Option<f64> {
        self.steps.iter().find_map(|step| match &step.event {
            ScriptEvent::Mark(mark) if mark == name => Some(step.t),
            _ => None,
        })
    }
}

thread_local! {
    static RUN: RefCell<Option<HeadlessRun>> = const { RefCell::new(None) };
}

/// The headless run in progress on this thread, or `None` with a window.
pub fn headless_run() -> Option<HeadlessRun> {
    RUN.with(|run| run.borrow().clone())
}

/// What an app gives a headless run.
pub trait HeadlessApp {
    /// Sets the app up as its `main` does before opening a window: initializes libraries,
    /// registers fonts, picks the theme `--theme` names.
    fn setup(&mut self, cx: &mut App, args: &Args) -> Result<()>;

    /// Opens the window on the scene `--scene` names (`Headless::open`), at `size` and
    /// `args.scale`, scrolled by `--scroll`.
    fn open(&mut self, headless: &mut Headless, size: (f32, f32), args: &Args) -> Result<()>;

    /// The app's scenes, for `--list-scenes`.
    fn scenes(&self) -> Vec<String> {
        Vec::new()
    }

    /// The window's size when `--size` isn't given, logical pixels.
    fn default_size(&self) -> (f32, f32) {
        (1280.0, 860.0)
    }
}

/// Runs the app headless as `args` say: open its scene, play `--script` on the virtual
/// clock, and write `--snap`, `--tree`, `--out`, `--strip` and `--video`.
pub fn run(args: &Args, assets: impl AssetSource, app: &mut impl HeadlessApp) -> Result<()> {
    if args.help {
        print!("{}", Args::help_text());
        return Ok(());
    }
    if args.list_scenes {
        for scene in app.scenes() {
            println!("{scene}");
        }
        return Ok(());
    }
    let script = match &args.script {
        Some(path) => Script::load(path)?,
        None => Script::default(),
    };
    let fps = args.fps;
    let dt = 1.0 / fps;
    let at = match &args.at {
        Some(spec) => script.resolve_time(spec)?,
        None => 0.0,
    };
    let wants_frames = args.out.is_some() || args.strip.is_some() || args.video.is_some();
    let start = match &args.start {
        Some(spec) => script.resolve_time(spec)?,
        None => 0.0,
    };
    let frames = if !wants_frames {
        0
    } else if let Some(frames) = args.frames {
        frames
    } else {
        let end = args
            .duration
            .map(|duration| start + duration)
            .or_else(|| script.marks.get("end").copied())
            .unwrap_or_else(|| script.end() + 1.0);
        (((end - start) * fps).round() as usize).max(1)
    };
    let capture_at =
        (args.snap.is_some() || args.tree.is_some() || args.a11y.is_some()).then_some(at);
    let end = start + frames.saturating_sub(1) as f64 * dt;
    let end = capture_at.map_or(end, |at| at.max(end)).max(script.end());
    let window_size = args.size.unwrap_or_else(|| app.default_size());

    RUN.with(|run| {
        *run.borrow_mut() = Some(HeadlessRun {
            script: args.script.clone(),
            steps: script.steps.clone(),
            fps,
            size: window_size,
            scale: args.scale,
            start,
            frames,
            end,
        })
    });

    let launched = Instant::now();
    // The renderer starts only for a run that writes pictures: a tree, an accessibility
    // tree or a script alone needs none.
    let mut h = if args.snap.is_some() || wants_frames {
        Headless::new(assets)
    } else {
        Headless::without_pictures(assets)
    };
    h.always_show_scrollbars(args.always_show_scrollbars);
    // Keycaps and ripples draw over every frame written, never in the tree.
    h.set_overlay(Overlay {
        keys: args.keys,
        keys_theme: args.keys_theme,
        pointer: args.pointer,
    });
    // A tape is the run's network: in place before the app sets itself up, so the client
    // the app installs and the sockets it opens are the tape's.
    let replay = match &args.net_replay {
        Some(path) => {
            let tape = rustryx_primitives::net::tape::Tape::load(path)?;
            let match_bodies = std::fs::read_to_string(path)
                .map(|json| matches_request_bodies(&json))
                .unwrap_or(false);
            let replay = h.update(|cx| rustryx_primitives::net::tape::replay(tape, cx));
            replay.match_request_bodies(match_bodies);
            Some(replay)
        }
        None => None,
    };
    h.update(|cx| app.setup(cx, args))?;
    h.update(|cx| args.presets.apply(cx))?;
    app.open(&mut h, window_size, args)?;
    let opened_ms = launched.elapsed().as_secs_f64() * 1000.0;
    let scale = h.scale_factor();

    let mut video: Option<Video> = None;
    let mut kept: Vec<image::RgbaImage> = Vec::new();
    let mut written = 0usize;
    let mut next_step = 0usize;
    let mut captured = capture_at.is_none();
    let start_frame = (start * fps).round() as i64;
    let last_frame = (end * fps).ceil() as i64;
    let mut frame_ms = Vec::new();
    for index in 0..=last_frame.max(0) {
        let t = index as f64 * dt;
        let began = Instant::now();
        while next_step < script.steps.len() && script.steps[next_step].t <= t + 1e-9 {
            apply(&mut h, &script.steps[next_step].event, t)?;
            next_step += 1;
        }
        if index > 0 {
            h.frame(dt);
        } else {
            h.frame(0.0);
        }
        frame_ms.push(began.elapsed().as_secs_f64() * 1000.0);

        if !captured && t + 1e-9 >= at {
            captured = true;
            if args.settle {
                h.settle(10);
            }
            if let Some(path) = &args.snap {
                let image = crop(&h.snapshot()?, &args.crops, scale);
                save_png(&image, path)?;
                eprintln!(
                    "rustryx: snap {} ({}x{}) at {at:.3} s",
                    path.display(),
                    image.width(),
                    image.height()
                );
            }
            if let Some(path) = &args.tree {
                write_json(path, &h.elements().to_json(), "tree")?;
            }
            if let Some(path) = &args.a11y {
                write_json(path, &h.tree().to_json(), "a11y")?;
            }
        }

        let frame_index = index - start_frame;
        if wants_frames && frame_index >= 0 && (frame_index as usize) < frames {
            let image = crop(&h.snapshot()?, &args.crops, scale);
            if let Some(path) = &args.video {
                if video.is_none() {
                    video = Some(Video::start(path, image.width(), image.height(), fps)?);
                }
                if let Some(video) = video.as_mut() {
                    video.push(&image)?;
                }
            }
            if (frame_index as usize).is_multiple_of(args.every) {
                if let Some(dir) = &args.out {
                    save_png(&image, &dir.join(format!("frame_{written:04}.png")))?;
                }
                if args.strip.is_some() {
                    kept.push(image);
                }
                written += 1;
            }
        }
    }
    if let Some(video) = video.take() {
        video.finish()?;
        if let Some(path) = &args.video {
            eprintln!("rustryx: video {}", path.display());
        }
    }
    if let Some(dir) = &args.out {
        eprintln!("rustryx: {written} frames in {}", dir.display());
    }
    if let Some(path) = &args.strip {
        save_png(&strip(&kept, args.cols, scale), path)?;
        eprintln!("rustryx: strip {} ({} frames)", path.display(), kept.len());
    }
    if !frame_ms.is_empty() {
        let mut sorted = frame_ms.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median = sorted[sorted.len() / 2];
        let max = sorted.last().copied().unwrap_or(0.0);
        eprintln!(
            "rustryx: opened in {opened_ms:.0} ms; {} frames on the virtual clock at {fps} fps, CPU per frame median {median:.1} ms, max {max:.1} ms",
            frame_ms.len()
        );
    }
    RUN.with(|run| run.borrow_mut().take());
    if let Some(replay) = replay {
        rustryx_primitives::net::tape::stop();
        let (answered, missed) = (replay.requests().len(), replay.misses());
        eprintln!("rustryx: the tape answered {answered} requests");
        // A request the tape has nothing for is a screen that was not what was recorded.
        anyhow::ensure!(
            missed.is_empty(),
            "the tape has no answer for: {}",
            missed.join(", ")
        );
    }
    Ok(())
}

fn target(at: &ScriptTarget) -> Target {
    match at {
        ScriptTarget::Point(x, y) => Target::Point(point(px(*x), px(*y))),
        ScriptTarget::Element(name) => Target::Element(name.clone()),
    }
}

fn apply(h: &mut Headless, event: &ScriptEvent, t: f64) -> Result<()> {
    match event {
        ScriptEvent::Move(at) => h.move_to(target(at))?,
        ScriptEvent::Down(at, button) => h.mouse_down(target(at), *button, 1)?,
        ScriptEvent::Up(at, button) => h.mouse_up(target(at), *button, 1)?,
        ScriptEvent::Wheel(at, dx, dy) => h.wheel(target(at), *dx, *dy)?,
        ScriptEvent::Notch(at, n) => h.notch(target(at), *n)?,
        ScriptEvent::Keys(keys) => h.keys(keys),
        ScriptEvent::Type(text) => h.type_text(text),
        ScriptEvent::Hold(modifiers) => h.hold(modifiers),
        ScriptEvent::Resize(w, hgt) => h.resize(size(px(*w), px(*hgt))),
        ScriptEvent::ResizeBy(dw, dh) => {
            let current = h.size();
            h.resize(size(current.width + px(*dw), current.height + px(*dh)));
        }
        ScriptEvent::Press(name) => h.press(name)?,
        ScriptEvent::Reveal(name) => h.reveal(name)?,
        ScriptEvent::Mark(name) => eprintln!("rustryx-mark {name} {t:.3}"),
    }
    Ok(())
}

/// Writes `value` to `path`, or to standard output for `-`.
fn write_json(path: &std::path::Path, value: &serde_json::Value, what: &str) -> Result<()> {
    let json = serde_json::to_string_pretty(value)?;
    if path.as_os_str() == "-" {
        println!("{json}");
        return Ok(());
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, json).with_context(|| format!("writing {}", path.display()))?;
    eprintln!("rustryx: {what} {}", path.display());
    Ok(())
}

/// Whether a tape asks its replay to match request bodies: `"match_request_bodies": true`
/// at its top (`Replay::match_request_bodies`). A tape without it replays by method and
/// address alone.
fn matches_request_bodies(tape_json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(tape_json)
        .ok()
        .and_then(|json| json.get("match_request_bodies").and_then(|on| on.as_bool()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tape_tests {
    #[test]
    fn a_tape_asks_for_its_bodies_to_be_matched_at_its_top() {
        assert!(super::matches_request_bodies(
            r#"{"match_request_bodies": true, "http": []}"#
        ));
        assert!(!super::matches_request_bodies(r#"{"http": []}"#));
        assert!(!super::matches_request_bodies(
            r#"{"match_request_bodies": "yes"}"#
        ));
        // The tape itself still reads: the key is not one of its fields.
        let tape = rustryx_primitives::net::tape::Tape::from_json(
            r#"{"match_request_bodies": true, "http": []}"#,
        )
        .unwrap();
        assert!(tape.http.is_empty());
    }
}
