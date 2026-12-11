//! The command line every Rustryx app takes for headless runs, after rune's flags.

use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};

use crate::overlay::{Corner, KeysTheme};
use crate::presets::Presets;

/// Whether a flag takes a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagValue {
    /// A switch.
    None,
    /// A value, named for the help text.
    Required(&'static str),
    /// A value the flag can do without.
    Optional(&'static str),
}

/// One command-line flag, for help text and for apps that parse their own command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flag {
    /// Its long name, `--snap`.
    pub name: &'static str,
    /// Its value.
    pub value: FlagValue,
    /// What it does, in a line.
    pub description: &'static str,
    /// Whether it may be given more than once.
    pub repeatable: bool,
}

const fn flag(name: &'static str, value: FlagValue, description: &'static str) -> Flag {
    Flag {
        name,
        value,
        description,
        repeatable: false,
    }
}

const FLAGS: &[Flag] = &[
    flag(
        "--snap",
        FlagValue::Required("OUT.png"),
        "write a picture of the frame at --at",
    ),
    flag(
        "--at",
        FlagValue::Required("T|mark:NAME[+/-S]"),
        "the time --snap, --tree and --a11y capture (default 0)",
    ),
    flag(
        "--settle",
        FlagValue::None,
        "draw again until layout settles before --snap, --tree and --a11y",
    ),
    flag(
        "--tree",
        FlagValue::Required("OUT.json|-"),
        "write the element tree at --at: each element's path, role, name, text, bounds, \
         opacity, colors, radii, shadows, blurs, text style and state",
    ),
    flag(
        "--a11y",
        FlagValue::Required("OUT.json|-"),
        "write the accessibility tree and debug selectors at --at",
    ),
    flag(
        "--size",
        FlagValue::Required("WxH"),
        "the window's size in logical pixels",
    ),
    flag(
        "--scale",
        FlagValue::Required("S"),
        "device pixels per logical pixel (default 1)",
    ),
    flag(
        "--scene",
        FlagValue::Required("NAME"),
        "the app's start scene (the gallery: a page, or Page/Section)",
    ),
    flag(
        "--list-scenes",
        FlagValue::None,
        "print the app's scenes and exit",
    ),
    flag(
        "--scroll",
        FlagValue::Required("Y"),
        "scroll the scene this many pixels down first",
    ),
    flag("--theme", FlagValue::Required("NAME"), "the app's theme"),
    flag("--mode", FlagValue::Required("light|dark"), "light or dark"),
    flag(
        "--contrast",
        FlagValue::Required("more|less|no-preference"),
        "simulate the contrast preference",
    ),
    flag(
        "--motion",
        FlagValue::Required("reduce|no-preference"),
        "simulate the motion preference",
    ),
    flag(
        "--forced-colors",
        FlagValue::Required("off|on|night-sky|aquatic|desert|dusk"),
        "simulate forced colors",
    ),
    flag(
        "--dir",
        FlagValue::Required("ltr|rtl"),
        "the reading direction",
    ),
    flag(
        "--scroll-bars",
        FlagValue::Required("auto|always"),
        "scrollbars hide until scrolling (auto, the default) or always show",
    ),
    flag(
        "--script",
        FlagValue::Required("SCRIPT.json"),
        "timed input events (see Script)",
    ),
    flag(
        "--net-replay",
        FlagValue::Required("TAPE.json"),
        "answer the app's HTTP requests and WebSockets from a recorded tape, with no backend (\"match_request_bodies\": true at its top compares the bodies its exchanges name)",
    ),
    flag(
        "--fps",
        FlagValue::Required("F"),
        "frames per second on the virtual clock (default 60)",
    ),
    flag(
        "--frames",
        FlagValue::Required("N"),
        "how many frames --out, --strip and --video take",
    ),
    flag(
        "--duration",
        FlagValue::Required("S|auto"),
        "how long --out, --strip and --video run (auto: to the end mark)",
    ),
    flag(
        "--start",
        FlagValue::Required("T|mark:NAME[+/-S]"),
        "when --out, --strip and --video start",
    ),
    flag(
        "--every",
        FlagValue::Required("K"),
        "keep every K-th frame for --out and --strip",
    ),
    flag(
        "--out",
        FlagValue::Required("DIR"),
        "write frames as DIR/frame_0000.png",
    ),
    flag(
        "--strip",
        FlagValue::Required("OUT.png"),
        "write the frames as a contact sheet",
    ),
    flag(
        "--cols",
        FlagValue::Required("N"),
        "columns of --strip (default 10)",
    ),
    Flag {
        name: "--crop",
        value: FlagValue::Required("X,Y,W,H"),
        description: "crop frames to this rectangle (logical pixels); repeat to stack crops",
        repeatable: true,
    },
    flag(
        "--video",
        FlagValue::Required("OUT.mp4|.mov|.webm"),
        "stream the frames into ffmpeg (on PATH)",
    ),
    flag(
        "--keys",
        FlagValue::Optional("CORNER"),
        "draw the script's keys over the frames as screencast keycaps, in bottom-left (default), bottom, bottom-right, top-left, top or top-right",
    ),
    flag(
        "--keys-theme",
        FlagValue::Required("auto|light|dark"),
        "the keycaps' colors (auto: dark or light as the frame is where they go)",
    ),
    flag(
        "--pointer",
        FlagValue::None,
        "draw a ripple where the script presses",
    ),
    flag(
        "--help-headless",
        FlagValue::None,
        "print these flags and exit",
    ),
];

/// Every flag [`Args::parse`] takes.
pub const fn flags() -> &'static [Flag] {
    FLAGS
}

/// A headless run's arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct Args {
    /// `--snap`: a picture of the frame at [`Self::at`].
    pub snap: Option<PathBuf>,
    /// `--at`: seconds, or `mark:NAME[+/-S]`.
    pub at: Option<String>,
    /// `--settle`.
    pub settle: bool,
    /// `--tree`, the element tree: `-` for standard output.
    pub tree: Option<PathBuf>,
    /// `--a11y`, the accessibility tree: `-` for standard output.
    pub a11y: Option<PathBuf>,
    /// `--size`, logical pixels.
    pub size: Option<(f32, f32)>,
    /// `--scale`.
    pub scale: f32,
    /// `--scene`.
    pub scene: Option<String>,
    /// `--list-scenes`.
    pub list_scenes: bool,
    /// `--scroll`.
    pub scroll: Option<f32>,
    /// `--theme`.
    pub theme: Option<String>,
    /// `--mode`, `--contrast`, `--motion`, `--forced-colors` and `--dir`.
    pub presets: Presets,
    /// `--scroll-bars always`.
    pub always_show_scrollbars: bool,
    /// `--script`.
    pub script: Option<PathBuf>,
    /// `--net-replay`: a tape of recorded traffic (`rustryx_primitives::net::tape`) that
    /// answers the app's HTTP requests and WebSocket connections during the run.
    pub net_replay: Option<PathBuf>,
    /// `--fps`.
    pub fps: f64,
    /// `--frames`.
    pub frames: Option<usize>,
    /// `--duration`: seconds; `None` with `auto` (or unset) runs to the script's `end`
    /// mark, or a second past its last event.
    pub duration: Option<f64>,
    /// `--start`.
    pub start: Option<String>,
    /// `--every`.
    pub every: usize,
    /// `--out`.
    pub out: Option<PathBuf>,
    /// `--strip`.
    pub strip: Option<PathBuf>,
    /// `--cols`.
    pub cols: usize,
    /// `--crop`, each `[x, y, w, h]` in logical pixels.
    pub crops: Vec<[f32; 4]>,
    /// `--video`.
    pub video: Option<PathBuf>,
    /// `--keys`: the corner keycaps draw in.
    pub keys: Option<Corner>,
    /// `--keys-theme`.
    pub keys_theme: KeysTheme,
    /// `--pointer`.
    pub pointer: bool,
    /// `--help-headless`.
    pub help: bool,
    /// Arguments that aren't headless flags, left for the app.
    pub extra: Vec<String>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            snap: None,
            at: None,
            settle: false,
            tree: None,
            a11y: None,
            size: None,
            scale: 1.0,
            scene: None,
            list_scenes: false,
            scroll: None,
            theme: None,
            presets: Presets::default(),
            always_show_scrollbars: false,
            script: None,
            net_replay: None,
            fps: 60.0,
            frames: None,
            duration: None,
            start: None,
            every: 1,
            out: None,
            strip: None,
            cols: 10,
            crops: Vec::new(),
            video: None,
            keys: None,
            keys_theme: KeysTheme::Auto,
            pointer: false,
            help: false,
            extra: Vec::new(),
        }
    }
}

impl Args {
    /// The process's arguments (without the program name).
    pub fn from_env() -> Result<Args> {
        Args::parse(std::env::args().skip(1))
    }

    /// Parses arguments; anything that isn't a headless flag goes to [`Self::extra`].
    pub fn parse(argv: impl IntoIterator<Item = String>) -> Result<Args> {
        let argv: Vec<String> = argv.into_iter().collect();
        let mut args = Args::default();
        let mut i = 0;
        while i < argv.len() {
            let arg = argv[i].as_str();
            let (name, inline) = match arg.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
                _ => (arg, None),
            };
            let Some(flag) = FLAGS.iter().find(|flag| flag.name == name) else {
                args.extra.push(argv[i].clone());
                i += 1;
                continue;
            };
            let mut value = || -> Result<String> {
                if let Some(value) = inline.clone() {
                    return Ok(value);
                }
                i += 1;
                argv.get(i)
                    .cloned()
                    .ok_or_else(|| anyhow!("{} needs a value", flag.name))
            };
            match name {
                "--snap" => args.snap = Some(value()?.into()),
                "--at" => args.at = Some(value()?),
                "--settle" => args.settle = true,
                "--tree" => args.tree = Some(value()?.into()),
                "--a11y" => args.a11y = Some(value()?.into()),
                "--size" => args.size = Some(parse_size(&value()?)?),
                "--scale" => args.scale = parse_positive(&value()?, "--scale")? as f32,
                "--scene" => args.scene = Some(value()?),
                "--list-scenes" => args.list_scenes = true,
                "--scroll" => {
                    args.scroll = Some(
                        value()?
                            .parse()
                            .map_err(|_| anyhow!("--scroll takes pixels"))?,
                    )
                }
                "--theme" => args.theme = Some(value()?),
                "--mode" => args.presets.mode = Some(value()?),
                "--contrast" => args.presets.contrast = Some(value()?),
                "--motion" => args.presets.motion = Some(value()?),
                "--forced-colors" => args.presets.forced_colors = Some(value()?),
                "--dir" => args.presets.dir = Some(value()?),
                "--scroll-bars" => {
                    args.always_show_scrollbars = match value()?.as_str() {
                        "always" => true,
                        "auto" => false,
                        other => bail!("--scroll-bars takes auto or always, not {other:?}"),
                    }
                }
                "--script" => args.script = Some(value()?.into()),
                "--net-replay" => args.net_replay = Some(value()?.into()),
                "--fps" => args.fps = parse_positive(&value()?, "--fps")?,
                "--frames" => {
                    args.frames = Some(
                        value()?
                            .parse()
                            .map_err(|_| anyhow!("--frames takes a count"))?,
                    )
                }
                "--duration" => {
                    let duration = value()?;
                    args.duration = if duration == "auto" {
                        None
                    } else {
                        Some(parse_positive(&duration, "--duration")?)
                    };
                }
                "--start" => args.start = Some(value()?),
                "--every" => {
                    args.every = value()?
                        .parse::<usize>()
                        .map_err(|_| anyhow!("--every takes a count"))?
                        .max(1)
                }
                "--out" => args.out = Some(value()?.into()),
                "--strip" => args.strip = Some(value()?.into()),
                "--cols" => {
                    args.cols = value()?
                        .parse::<usize>()
                        .map_err(|_| anyhow!("--cols takes a count"))?
                        .max(1)
                }
                "--crop" => args.crops.push(parse_rect(&value()?)?),
                "--video" => args.video = Some(value()?.into()),
                "--keys" => {
                    let corner = inline.clone().or_else(|| {
                        argv.get(i + 1)
                            .filter(|next| !next.starts_with("--"))
                            .cloned()
                            .inspect(|_| i += 1)
                    });
                    args.keys = Some(match corner {
                        Some(corner) => corner.parse()?,
                        None => Corner::default(),
                    });
                }
                "--keys-theme" => args.keys_theme = value()?.parse()?,
                "--pointer" => args.pointer = true,
                "--help-headless" => args.help = true,
                _ => {}
            }
            i += 1;
        }
        Ok(args)
    }

    /// Whether the arguments ask for a headless run: an output, a scene list or help.
    pub fn is_headless(&self) -> bool {
        self.snap.is_some()
            || self.tree.is_some()
            || self.a11y.is_some()
            || self.out.is_some()
            || self.strip.is_some()
            || self.video.is_some()
            || self.list_scenes
            || self.help
    }

    /// The flags as help text.
    pub fn help_text() -> String {
        let mut text = String::from(
            "Headless flags (no window; the platform's renderer on a virtual clock):\n",
        );
        for flag in FLAGS {
            let value = match flag.value {
                FlagValue::None => String::new(),
                FlagValue::Required(v) => format!(" {v}"),
                FlagValue::Optional(v) => format!(" [{v}]"),
            };
            text.push_str(&format!(
                "  {}{value}\n      {}\n",
                flag.name, flag.description
            ));
        }
        text
    }
}

fn parse_size(value: &str) -> Result<(f32, f32)> {
    let (w, h) = value
        .split_once(['x', 'X'])
        .ok_or_else(|| anyhow!("--size takes WIDTHxHEIGHT, like 1280x860"))?;
    Ok((
        parse_positive(w, "--size")? as f32,
        parse_positive(h, "--size")? as f32,
    ))
}

fn parse_positive(value: &str, flag: &str) -> Result<f64> {
    match value.trim().parse::<f64>() {
        Ok(v) if v > 0.0 && v.is_finite() => Ok(v),
        _ => bail!("{flag} takes a positive number, not {value:?}"),
    }
}

fn parse_rect(value: &str) -> Result<[f32; 4]> {
    let parts: Vec<f32> = value
        .split(',')
        .map(|part| part.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .map_err(|_| anyhow!("--crop takes X,Y,W,H"))?;
    match parts.as_slice() {
        [x, y, w, h] if *w > 0.0 && *h > 0.0 => Ok([*x, *y, *w, *h]),
        _ => bail!("--crop takes X,Y,W,H with a positive size"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &str) -> Args {
        Args::parse(args.split_whitespace().map(str::to_string)).unwrap()
    }

    #[test]
    fn flags_parse_and_the_rest_is_left_for_the_app() {
        let args = parse(
            "--snap a.png --size 800x600 --scale 2 --dir rtl --crop 1,2,3,4 --crop 5,6,7,8 --app-flag x",
        );
        assert_eq!(args.snap, Some("a.png".into()));
        assert_eq!(args.size, Some((800., 600.)));
        assert_eq!(args.scale, 2.0);
        assert_eq!(args.presets.dir.as_deref(), Some("rtl"));
        assert_eq!(args.crops.len(), 2);
        assert_eq!(args.extra, vec!["--app-flag".to_string(), "x".to_string()]);
        assert!(args.is_headless());
    }

    #[test]
    fn keys_takes_an_optional_corner() {
        assert_eq!(parse("--keys --pointer").keys, Some(Corner::BottomLeft));
        assert_eq!(parse("--keys top-right").keys, Some(Corner::TopRight));
        assert_eq!(parse("--keys=bottom").keys, Some(Corner::Bottom));
        assert_eq!(parse("--keys").keys, Some(Corner::BottomLeft));
        assert!(parse("--keys top-right --pointer").pointer);
        assert_eq!(parse("--snap a.png").keys, None);
        assert!(Args::parse(["--keys".to_string(), "middle".to_string()]).is_err());
    }

    #[test]
    fn keys_theme_is_auto_light_or_dark() {
        assert_eq!(parse("--keys").keys_theme, KeysTheme::Auto);
        assert_eq!(
            parse("--keys --keys-theme light").keys_theme,
            KeysTheme::Light
        );
        assert_eq!(parse("--keys-theme=dark").keys_theme, KeysTheme::Dark);
        assert!(Args::parse(["--keys-theme".to_string(), "blue".to_string()]).is_err());
    }

    #[test]
    fn values_are_checked() {
        assert!(Args::parse(["--size".to_string(), "800".to_string()]).is_err());
        assert!(Args::parse(["--fps".to_string(), "0".to_string()]).is_err());
        assert!(Args::parse(["--snap".to_string()]).is_err());
        assert!(!parse("--theme butter").is_headless());
    }
}
