//! Scripts: timed input events read from JSON, after rune's format.
//!
//! A script is an array of events (or `{"events": [...]}`), each with a time `t` in seconds
//! on the run's virtual clock:
//!
//! ```json
//! [
//!   {"t": 0.2, "type": "click", "target": "Save"},
//!   {"t": 0.5, "type": "type", "text": "hello"},
//!   {"t": 0.8, "type": "key", "keys": "secondary-a backspace"},
//!   {"t": 1.0, "type": "wheel", "x": 400, "y": 300, "dy": 240},
//!   {"t": 1.4, "type": "drag", "target": "slider/knob", "dx": 120, "dur": 0.4},
//!   {"t": 2.0, "type": "mark", "name": "end"}
//! ]
//! ```
//!
//! A pointer event lands at `x`, `y` (logical pixels) or at the center of `target`, an
//! element's accessible name or debug selector. Types: `move`, `down`, `up`, `click` (or
//! `tap`, with `hold` seconds between press and release, 0.06 by default), `double-click`
//! (`gap`, 0.12 s), `right-click`, `drag` (`dx`, `dy` or `to`/`to_x`/`to_y`, over
//! `dur` seconds), `wheel` (`dx`, `dy`; positive `dy` scrolls towards the content's end),
//! `notch` (`n` notches of a mouse wheel that clicks, 1 by default, negative up: Windows'
//! `WM_MOUSEWHEEL`, three lines a notch, which a scroller glides over),
//! `key` (`keys` in GPUI's notation, `"secondary-s enter"`, or rune's `name` with `cmd`
//! (GPUI's `secondary`: Command on macOS, Control elsewhere), `ctrl`, `alt`, `shift`), `type` (`text`), `hold` (`keys`: modifiers held for the
//! pointer events after it; empty lets go), `resize` (`w`, `h`, or `dw`, `dh`),
//! `press` and `reveal` (`target`, an accessible name: a screen reader's press, which
//! scrolls a control out of sight into view first, and its "scroll into view") and `mark`
//! (`name`: a time `--at mark:NAME` and `--start mark:NAME` can name).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result, anyhow, bail};
use gpui::MouseButton;
use serde_json::Value;

/// Where a script's pointer event lands.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptTarget {
    /// A point in the window, in logical pixels.
    Point(f32, f32),
    /// An element's accessible name or debug selector.
    Element(String),
}

/// One input event of a script.
#[derive(Clone, Debug, PartialEq)]
pub enum ScriptEvent {
    /// The pointer moves to the target.
    Move(ScriptTarget),
    /// A button goes down at the target.
    Down(ScriptTarget, MouseButton),
    /// A button comes up at the target.
    Up(ScriptTarget, MouseButton),
    /// A wheel or trackpad scroll at the target, in pixels.
    Wheel(ScriptTarget, f32, f32),
    /// A mouse wheel's notches at the target (positive towards the content's end), as
    /// Windows reports a wheel that clicks: a scroller glides over them.
    Notch(ScriptTarget, f32),
    /// Keystrokes in GPUI's notation, separated by spaces.
    Keys(String),
    /// Typed text.
    Type(String),
    /// Modifiers held for the pointer events that follow.
    Hold(String),
    /// The window resizes to this size, in logical pixels.
    Resize(f32, f32),
    /// The window's size changes by this much, in logical pixels.
    ResizeBy(f32, f32),
    /// The element with this accessible name pressed as a screen reader does (the
    /// accessibility tree's Click).
    Press(String),
    /// The element with this accessible name scrolled into view, as a screen reader asks.
    Reveal(String),
    /// A named time.
    Mark(String),
}

/// An event at its time.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptStep {
    /// Seconds on the run's virtual clock.
    pub t: f64,
    /// What happens then.
    pub event: ScriptEvent,
}

/// A script: steps in time order, and its marks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    /// Every step, in time order (a `click` or a `drag` becomes its moves, presses and
    /// releases).
    pub steps: Vec<ScriptStep>,
    /// Each mark's time.
    pub marks: BTreeMap<String, f64>,
}

impl Script {
    /// Reads a script from a JSON file.
    pub fn load(path: &Path) -> Result<Script> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("reading the script {}", path.display()))?;
        Script::parse(&text).with_context(|| format!("in the script {}", path.display()))
    }

    /// Parses a script's JSON.
    pub fn parse(json: &str) -> Result<Script> {
        let value: Value = serde_json::from_str(json).context("the script is not JSON")?;
        let events = match value {
            Value::Array(events) => events,
            Value::Object(mut object) => match object.remove("events") {
                Some(Value::Array(events)) => events,
                _ => bail!("a script is an array of events, or {{\"events\": [...]}}"),
            },
            _ => bail!("a script is an array of events, or {{\"events\": [...]}}"),
        };
        let mut script = Script::default();
        for (index, event) in events.iter().enumerate() {
            parse_event(event, &mut script).with_context(|| format!("event {index}: {event}"))?;
        }
        script
            .steps
            .sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        Ok(script)
    }

    /// The time of the last step, or 0 for an empty script.
    pub fn end(&self) -> f64 {
        self.steps.last().map_or(0.0, |step| step.t)
    }

    /// Resolves a time: seconds (`"1.5"`), or a mark with an optional offset
    /// (`"mark:end"`, `"mark:intro-0.2"`, `"mark:end+0.5"`).
    pub fn resolve_time(&self, spec: &str) -> Result<f64> {
        let spec = spec.trim();
        let Some(mark) = spec.strip_prefix("mark:") else {
            return spec
                .parse::<f64>()
                .map_err(|_| anyhow!("{spec:?} is neither seconds nor mark:NAME[+/-S]"));
        };
        if let Some(t) = self.marks.get(mark) {
            return Ok(*t);
        }
        for (index, c) in mark.char_indices().rev() {
            if c == '+' || c == '-' {
                let (name, offset) = mark.split_at(index);
                if let (Some(t), Ok(offset)) = (self.marks.get(name), offset.parse::<f64>()) {
                    return Ok(t + offset);
                }
            }
        }
        bail!("the script has no mark named in {spec:?}")
    }
}

fn number(event: &Value, key: &str) -> Option<f64> {
    event.get(key).and_then(Value::as_f64)
}

fn target(event: &Value, prefix: &str) -> Result<ScriptTarget> {
    let key = |name: &str| format!("{prefix}{name}");
    if let Some(name) = event.get(key("target")).and_then(Value::as_str) {
        return Ok(ScriptTarget::Element(name.to_string()));
    }
    if let Some(name) = event.get(key("key")).and_then(Value::as_str) {
        return Ok(ScriptTarget::Element(name.to_string()));
    }
    match (number(event, &key("x")), number(event, &key("y"))) {
        (Some(x), Some(y)) => Ok(ScriptTarget::Point(x as f32, y as f32)),
        _ => bail!(
            "needs \"{}target\" or \"{}x\" and \"{}y\"",
            prefix,
            prefix,
            prefix
        ),
    }
}

fn button(event: &Value) -> Result<MouseButton> {
    Ok(match event.get("button").and_then(Value::as_str) {
        None | Some("left" | "primary") => MouseButton::Left,
        Some("right" | "secondary") => MouseButton::Right,
        Some("middle") => MouseButton::Middle,
        Some(other) => bail!("unknown button {other:?}"),
    })
}

/// Rune's key names (and the DOM's) in GPUI's notation.
fn key_name(name: &str) -> String {
    match name {
        "Enter" | "Return" => "enter".into(),
        "Escape" | "Esc" => "escape".into(),
        "Tab" => "tab".into(),
        "Backspace" => "backspace".into(),
        "Delete" => "delete".into(),
        " " | "Space" => "space".into(),
        "ArrowUp" | "Up" => "up".into(),
        "ArrowDown" | "Down" => "down".into(),
        "ArrowLeft" | "Left" => "left".into(),
        "ArrowRight" | "Right" => "right".into(),
        "Home" => "home".into(),
        "End" => "end".into(),
        "PageUp" => "pageup".into(),
        "PageDown" => "pagedown".into(),
        other => other.to_lowercase(),
    }
}

fn parse_event(event: &Value, script: &mut Script) -> Result<()> {
    let t = number(event, "t").unwrap_or(0.0);
    let kind = event
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("needs a \"type\""))?;
    let mut push = |t: f64, event: ScriptEvent| script.steps.push(ScriptStep { t, event });
    match kind {
        "move" => push(t, ScriptEvent::Move(target(event, "")?)),
        "press" | "reveal" => {
            let name = event
                .get("target")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("\"{kind}\" needs a \"target\": an accessible name"))?
                .to_string();
            push(
                t,
                if kind == "press" {
                    ScriptEvent::Press(name)
                } else {
                    ScriptEvent::Reveal(name)
                },
            );
        }
        "down" => push(t, ScriptEvent::Down(target(event, "")?, button(event)?)),
        "up" => push(t, ScriptEvent::Up(target(event, "")?, button(event)?)),
        "click" | "tap" => {
            let at = target(event, "")?;
            let button = button(event)?;
            let hold = number(event, "hold").unwrap_or(0.06);
            push(t, ScriptEvent::Down(at.clone(), button));
            push(t + hold, ScriptEvent::Up(at, button));
        }
        "right-click" => {
            let at = target(event, "")?;
            push(t, ScriptEvent::Down(at.clone(), MouseButton::Right));
            push(t + 0.06, ScriptEvent::Up(at, MouseButton::Right));
        }
        "double-click" => {
            let at = target(event, "")?;
            let gap = number(event, "gap").unwrap_or(0.12);
            for (offset, _) in [(0.0, 1), (gap, 2)] {
                push(t + offset, ScriptEvent::Down(at.clone(), MouseButton::Left));
                push(
                    t + offset + 0.04,
                    ScriptEvent::Up(at.clone(), MouseButton::Left),
                );
            }
        }
        "drag" => {
            let from = target(event, "")?;
            let dur = number(event, "dur").unwrap_or(0.3).max(0.0);
            let to = if let Ok(to) = target(event, "to_") {
                to
            } else if let Some(to) = event.get("to").and_then(Value::as_str) {
                ScriptTarget::Element(to.to_string())
            } else {
                let dx = number(event, "dx").unwrap_or(0.0) as f32;
                let dy = number(event, "dy").unwrap_or(0.0) as f32;
                match &from {
                    ScriptTarget::Point(x, y) => ScriptTarget::Point(x + dx, y + dy),
                    ScriptTarget::Element(name) => {
                        // Resolved against the element's center when the run reaches it.
                        ScriptTarget::Element(format!("{name}@{dx},{dy}"))
                    }
                }
            };
            push(t, ScriptEvent::Down(from.clone(), MouseButton::Left));
            let steps = ((dur * 60.0).round() as usize).max(1);
            for step in 1..=steps {
                let f = step as f64 / steps as f64;
                push(t + dur * f, ScriptEvent::Move(lerp(&from, &to, f as f32)));
            }
            push(t + dur, ScriptEvent::Up(to, MouseButton::Left));
        }
        "wheel" | "scroll" => push(
            t,
            ScriptEvent::Wheel(
                target(event, "")?,
                number(event, "dx").unwrap_or(0.0) as f32,
                number(event, "dy").unwrap_or(0.0) as f32,
            ),
        ),
        "notch" => push(
            t,
            ScriptEvent::Notch(target(event, "")?, number(event, "n").unwrap_or(1.0) as f32),
        ),
        "key" => {
            let keys = if let Some(keys) = event.get("keys").and_then(Value::as_str) {
                keys.to_string()
            } else {
                let name = event
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("a key needs \"keys\" or \"name\""))?;
                let mut keys = String::new();
                // Rune's `cmd` is the platform's command key: Command on macOS, Control
                // elsewhere, as GPUI's `secondary`.
                for (flag, prefix) in [
                    ("ctrl", "ctrl-"),
                    ("alt", "alt-"),
                    ("shift", "shift-"),
                    ("cmd", "secondary-"),
                ] {
                    if event.get(flag).and_then(Value::as_bool) == Some(true) {
                        keys.push_str(prefix);
                    }
                }
                keys.push_str(&key_name(name));
                keys
            };
            push(t, ScriptEvent::Keys(keys));
        }
        "type" => push(
            t,
            ScriptEvent::Type(
                event
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| anyhow!("type needs \"text\""))?
                    .to_string(),
            ),
        ),
        "hold" => push(
            t,
            ScriptEvent::Hold(
                event
                    .get("keys")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ),
        ),
        "resize" => match (number(event, "w"), number(event, "h")) {
            (Some(w), Some(h)) => push(t, ScriptEvent::Resize(w as f32, h as f32)),
            _ => push(
                t,
                ScriptEvent::ResizeBy(
                    number(event, "dw").unwrap_or(0.0) as f32,
                    number(event, "dh").unwrap_or(0.0) as f32,
                ),
            ),
        },
        "mark" => {
            let name = event
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("a mark needs a \"name\""))?
                .to_string();
            script.marks.insert(name.clone(), t);
            script.steps.push(ScriptStep {
                t,
                event: ScriptEvent::Mark(name),
            });
        }
        other => bail!("unknown event type {other:?}"),
    }
    Ok(())
}

fn lerp(from: &ScriptTarget, to: &ScriptTarget, f: f32) -> ScriptTarget {
    match (from, to) {
        (ScriptTarget::Point(x0, y0), ScriptTarget::Point(x1, y1)) => {
            ScriptTarget::Point(x0 + (x1 - x0) * f, y0 + (y1 - y0) * f)
        }
        (ScriptTarget::Element(name), ScriptTarget::Element(target)) if target.contains('@') => {
            // An element and an offset from it: the offset grows along the drag.
            let (_, offset) = target.split_once('@').unwrap_or((name, "0,0"));
            let (dx, dy) = offset.split_once(',').unwrap_or(("0", "0"));
            let dx: f32 = dx.parse().unwrap_or(0.0);
            let dy: f32 = dy.parse().unwrap_or(0.0);
            ScriptTarget::Element(format!("{name}@{},{}", dx * f, dy * f))
        }
        (_, to) if f >= 1.0 => to.clone(),
        (from, _) => from.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_readers_press_and_reveal_name_their_target() {
        let script = Script::parse(
            r#"[{"t": 0.1, "type": "press", "target": "Save"}, {"t": 0.2, "type": "reveal", "target": "Bio"}]"#,
        )
        .unwrap();
        assert_eq!(script.steps[0].event, ScriptEvent::Press("Save".into()));
        assert_eq!(script.steps[1].event, ScriptEvent::Reveal("Bio".into()));
        assert!(Script::parse(r#"[{"type": "press", "x": 1, "y": 2}]"#).is_err());
    }

    #[test]
    fn a_click_becomes_a_press_and_a_release() {
        let script = Script::parse(r#"[{"t": 0.5, "type": "click", "target": "Save"}]"#).unwrap();
        assert_eq!(script.steps.len(), 2);
        assert_eq!(
            script.steps[0].event,
            ScriptEvent::Down(ScriptTarget::Element("Save".into()), MouseButton::Left)
        );
        assert!((script.steps[1].t - 0.56).abs() < 1e-9);
    }

    #[test]
    fn marks_name_times_with_offsets() {
        let script = Script::parse(
            r#"{"events": [{"t": 1, "type": "mark", "name": "step-1"}, {"t": 2, "type": "mark", "name": "end"}]}"#,
        )
        .unwrap();
        assert_eq!(script.resolve_time("mark:end").unwrap(), 2.0);
        assert_eq!(script.resolve_time("mark:end+0.5").unwrap(), 2.5);
        assert_eq!(script.resolve_time("mark:step-1").unwrap(), 1.0);
        assert_eq!(script.resolve_time("mark:step-1-0.25").unwrap(), 0.75);
        assert_eq!(script.resolve_time("0.4").unwrap(), 0.4);
        assert!(script.resolve_time("mark:nope").is_err());
    }

    #[test]
    fn rune_key_names_become_gpui_keystrokes() {
        let script =
            Script::parse(r#"[{"t": 0, "type": "key", "name": "ArrowDown", "shift": true}]"#)
                .unwrap();
        assert_eq!(
            script.steps[0].event,
            ScriptEvent::Keys("shift-down".into())
        );
    }

    #[test]
    fn a_notch_is_one_by_default_and_names_its_count() {
        let script = Script::parse(
            r#"[{"t": 0, "type": "notch", "x": 400, "y": 300}, {"t": 0.06, "type": "notch", "target": "list", "n": -2}]"#,
        )
        .unwrap();
        assert_eq!(
            script.steps[0].event,
            ScriptEvent::Notch(ScriptTarget::Point(400., 300.), 1.)
        );
        assert_eq!(
            script.steps[1].event,
            ScriptEvent::Notch(ScriptTarget::Element("list".into()), -2.)
        );
    }

    #[test]
    fn a_drag_moves_in_steps_to_its_end() {
        let script =
            Script::parse(r#"[{"t": 0, "type": "drag", "x": 10, "y": 10, "dx": 100, "dur": 0.1}]"#)
                .unwrap();
        assert_eq!(
            script.steps.first().unwrap().event,
            ScriptEvent::Down(ScriptTarget::Point(10., 10.), MouseButton::Left)
        );
        assert_eq!(
            script.steps.last().unwrap().event,
            ScriptEvent::Up(ScriptTarget::Point(110., 10.), MouseButton::Left)
        );
        assert!(script.steps.len() > 4);
    }
}
