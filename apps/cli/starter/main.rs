//! A Rustryx app, as `rustryx new` writes one.
//!
//! - `cargo run` opens its window.
//! - `cargo run -- --snap shot.png` draws the same window headless, with nothing on screen
//!   (`--help-headless` lists the other flags: `--tree`, `--a11y`, `--script`, `--mode`, …).
//! - `cargo test` presses its button with no window.
//! - `cargo build --target wasm32-unknown-unknown` builds it for the browser, and `rustryx web
//!   serve` with its page (`web/app.json`: the name, colors and icons, a service worker for an
//!   offline start), on http://127.0.0.1:8080 (`rustryx web help`).
//!
//! GPUI comes through Rustryx (`rustryx::gpui`), at the revision Rustryx is built on: never
//! name `gpui` in Cargo.toml. GPUI's derive macros and `actions!` write `gpui::` paths, which
//! `use rustryx::gpui;` resolves in the module that uses them. Rustryx's guides: `rustryx docs`;
//! its components: `rustryx component --list`.

use rustryx::components::button::{Button, ButtonVariant};
use rustryx::components::layout::{Center, CenterAxis, SpacingStep, Stack, StackAlign};
use rustryx::components::text::{Heading, HeadingLevel, Text, TextColor};
use rustryx::gpui::{
    App, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};

/// The window's size, logical pixels.
const SIZE: (f32, f32) = (640.0, 420.0);

/// The app's one view: a heading, a line of text and a button that counts its presses.
#[derive(Default)]
struct Home {
    presses: usize,
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Components read the theme themselves; the page's own colors come from its tokens.
        let theme = rustryx::theme::current(window, cx);
        let presses = match self.presses {
            0 => "Not pressed yet".to_string(),
            1 => "Pressed once".to_string(),
            n => format!("Pressed {n} times"),
        };
        div()
            .size_full()
            .bg(theme.tokens().color.background_body)
            .child(
                Center::new().axis(CenterAxis::Both).size_full().child(
                    Stack::vertical()
                        .gap(SpacingStep::S4)
                        .h_align(StackAlign::Center)
                        .child(Heading::new(HeadingLevel::H1, "Hello from Rustryx"))
                        .child(Text::new(presses).color(TextColor::Secondary))
                        .child(
                            Button::new("press", "Press me")
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.presses += 1;
                                    cx.notify();
                                })),
                        ),
                ),
            )
    }
}

/// Sets Rustryx up before a window opens, in the app and in a headless run: the system's
/// settings, focus and editing keys, then the theme and its light or dark mode.
fn setup(cx: &mut App) {
    rustryx::init(cx);
    rustryx::theme::set_theme(rustryx::themes::neutral::theme(), cx);
    rustryx::theme::set_mode(rustryx::theme::ThemeMode::System, cx);
}

fn main() {
    // `--snap shot.png` and the other headless flags draw with no window, then exit.
    #[cfg(not(target_family = "wasm"))]
    if let Some(code) = headless::main() {
        std::process::exit(code);
    }
    // In a browser: panics and GPUI's log go to the console.
    #[cfg(target_family = "wasm")]
    rustryx::gpui_platform::web_init();

    rustryx::gpui_platform::application()
        // Serves Rustryx's icons; wrap the app's own assets with `Assets::with_fallback`.
        .with_assets(rustryx::Assets::new())
        .run(|cx: &mut App| {
            setup(cx);
            let bounds = Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |window, cx| {
                    // In a browser the page shows its shell until this frame is drawn; natively
                    // it does nothing.
                    rustryx::primitives::web_start::announce_first_frame(window);
                    cx.new(|_| Home::default())
                },
            )
            .expect("failed to open the window");
            cx.activate(true);
        });
}

/// Headless runs (`rustryx docs headless`): `--snap`, `--tree`, `--a11y`, `--script` and the
/// rest draw the window with nothing on screen, on a virtual clock.
#[cfg(not(target_family = "wasm"))]
mod headless {
    use rustryx::gpui::{self, App, AppContext as _, px, size};
    use rustryx::headless::{Args, Headless, HeadlessApp};

    /// Runs headless when the command line asks for it: `Some(exit code)` then, `None` to
    /// open the window.
    pub fn main() -> Option<i32> {
        let name = env!("CARGO_PKG_NAME");
        let args = match Args::from_env() {
            Ok(args) => args,
            Err(error) => {
                eprintln!("{name}: {error:#}");
                return Some(2);
            }
        };
        if !args.is_headless() {
            return None;
        }
        match rustryx::headless::run(&args, rustryx::Assets::new(), &mut HomeHeadless) {
            Ok(()) => Some(0),
            Err(error) => {
                eprintln!("{name}: {error:#}");
                Some(1)
            }
        }
    }

    /// What a headless run opens: the window `main` opens.
    struct HomeHeadless;

    impl HeadlessApp for HomeHeadless {
        fn setup(&mut self, cx: &mut App, _args: &Args) -> gpui::Result<()> {
            super::setup(cx);
            Ok(())
        }

        fn open(
            &mut self,
            headless: &mut Headless,
            window: (f32, f32),
            args: &Args,
        ) -> gpui::Result<()> {
            headless.open(size(px(window.0), px(window.1)), args.scale, |_, cx| {
                cx.new(|_| super::Home::default())
            })
        }

        fn default_size(&self) -> (f32, f32) {
            super::SIZE
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use rustryx::gpui::{AppContext as _, px, size};
    use rustryx::headless::Headless;

    use super::{Home, SIZE, setup};

    /// The button counts its presses, with no window: the platform's renderer and a virtual
    /// clock (`rustryx docs headless`).
    #[test]
    fn the_button_counts_presses() -> rustryx::gpui::Result<()> {
        let mut app = Headless::new(rustryx::Assets::new());
        app.update(setup);
        app.open(size(px(SIZE.0), px(SIZE.1)), 1.0, |_, cx| {
            cx.new(|_| Home::default())
        })?;
        assert!(app.elements().find("Not pressed yet").is_some());
        app.click("Press me")?;
        app.frame(1.0 / 60.0);
        assert!(app.elements().find("Pressed once").is_some());
        Ok(())
    }
}
