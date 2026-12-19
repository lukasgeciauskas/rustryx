//! The harness: an app in GPUI's headless context, with one window drawn by the platform's
//! renderer into an offscreen texture, on a virtual clock.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow};
use gpui::{
    AnyWindowHandle, App, AppContext as _, AssetSource, Bounds, Entity, HeadlessAppContext,
    Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, Render, ScrollDelta, ScrollEvent, ScrollSource, Size, TouchPhase, Window,
    point, px,
};
use image::RgbaImage;

use crate::elements::Elements;
use crate::overlay::{
    HarnessRoot, KeysTheme, Overlay, OverlayLayer, caps_are_dark, corner_luminance, keystroke_cap,
    modifier_glyphs,
};
use crate::tree::Tree;

/// Where an input goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A point in the window, in logical pixels.
    Point(Point<Pixels>),
    /// An element, by its debug selector, its accessible name (what a screen reader
    /// announces), else its text or the last id of its path ([`Headless::find`]).
    Element(String),
}

impl From<&str> for Target {
    fn from(name: &str) -> Self {
        Target::Element(name.to_string())
    }
}

impl From<String> for Target {
    fn from(name: String) -> Self {
        Target::Element(name)
    }
}

impl From<Point<Pixels>> for Target {
    fn from(point: Point<Pixels>) -> Self {
        Target::Point(point)
    }
}

impl From<(f32, f32)> for Target {
    fn from((x, y): (f32, f32)) -> Self {
        Target::Point(point(px(x), px(y)))
    }
}

/// A Rustryx app with no window: GPUI's headless context with the platform's text system
/// and renderer, one window, a virtual clock, and input the way the platform delivers it.
pub struct Headless {
    cx: HeadlessAppContext,
    /// Why the platform's renderer couldn't start (no GPU adapter, say), if it couldn't:
    /// the app still runs, takes input and builds its tree, but draws no pictures.
    renderer_error: std::rc::Rc<std::cell::RefCell<Option<String>>>,
    window: Option<AnyWindowHandle>,
    /// Seconds on the virtual clock since the window opened.
    time: f64,
    pointer: Point<Pixels>,
    pressed: Option<MouseButton>,
    modifiers: Modifiers,
    accessibility: bool,
    /// What the run draws over the app's frames.
    overlay: Overlay,
    /// The overlay's layer in the window, once it opened.
    layer: Option<Entity<OverlayLayer>>,
}

impl Headless {
    /// A headless app whose assets (icons, fonts, images) come from `assets`.
    pub fn new(assets: impl AssetSource) -> Self {
        Self::with_renderer(assets, true)
    }

    /// A headless app that draws no pictures: layout, the element and accessibility
    /// trees, input and scripts work as in [`Headless::new`], with no GPU or software
    /// renderer started (`snapshot` returns nothing). It starts faster, and runs where
    /// the platform's renderer cannot start (a GPU driver that fails, such as Mesa's
    /// software Vulkan under WSL 1).
    pub fn without_pictures(assets: impl AssetSource) -> Self {
        Self::with_renderer(assets, false)
    }

    fn with_renderer(assets: impl AssetSource, pictures: bool) -> Self {
        let renderer_error = std::rc::Rc::new(std::cell::RefCell::new(None));
        let failed = renderer_error.clone();
        let cx = HeadlessAppContext::with_platform(
            gpui_platform::headless_text_system(),
            Arc::new(assets),
            move || {
                if !pictures {
                    *failed.borrow_mut() = Some("this run draws no pictures".to_string());
                    return Ok(None);
                }
                match gpui_platform::current_headless_renderer() {
                    Ok(renderer) => Ok(renderer),
                    Err(error) => {
                        *failed.borrow_mut() = Some(format!("{error:#}"));
                        Ok(None)
                    }
                }
            },
        );
        // Scrollbars hide until their element scrolls, as most desktops have them.
        cx.set_auto_hide_scrollbars(true);
        Headless {
            cx,
            renderer_error,
            window: None,
            time: 0.0,
            pointer: point(px(-1.), px(-1.)),
            pressed: None,
            modifiers: Modifiers::default(),
            accessibility: false,
            overlay: Overlay::default(),
            layer: None,
        }
    }

    /// Whether scrollbars show always (as with Windows' "Always show scrollbars") or hide
    /// until their element scrolls (the default here).
    pub fn always_show_scrollbars(&mut self, always: bool) {
        self.cx.set_auto_hide_scrollbars(!always);
    }

    /// Runs `f` with the app: initialize libraries, register fonts, pick a theme.
    pub fn update<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> R {
        let result = self.cx.update(f);
        self.cx.run_until_parked();
        result
    }

    /// Opens the window at `size` (logical pixels) and `scale` (device pixels per logical
    /// pixel), builds its root view, and draws its first frame.
    ///
    /// The app's root view is laid out as the window's root, as with no harness; the
    /// window's root view itself is the harness's, which draws [`Self::set_overlay`]'s
    /// keycaps and ripples over the app.
    pub fn open<V: Render + 'static>(
        &mut self,
        size: Size<Pixels>,
        scale: f32,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    ) -> Result<()> {
        let overlay = self.overlay;
        let mut layer = None;
        let window: AnyWindowHandle = self
            .cx
            .open_window(size, |window, cx| {
                let app = build(window, cx).into();
                let overlay = cx.new(|_| OverlayLayer::new(overlay));
                layer = Some(overlay.clone());
                cx.new(|_| HarnessRoot {
                    app,
                    layer: overlay,
                })
            })?
            .into();
        self.layer = layer;
        self.cx.simulate_window_scale_factor_change(window, scale);
        self.cx
            .update_window(window, |_, window, _| window.activate_window())?;
        self.window = Some(window);
        self.time = 0.0;
        self.cx.run_until_parked();
        self.redraw();
        self.settle(3);
        Ok(())
    }

    /// The window, once [`Self::open`] has opened it.
    pub fn window(&self) -> AnyWindowHandle {
        self.window.expect("Headless::open opens the window first")
    }

    /// Seconds on the virtual clock since the window opened.
    pub fn time(&self) -> f64 {
        self.time
    }

    /// The window's scale factor.
    pub fn scale_factor(&mut self) -> f32 {
        let window = self.window();
        self.cx
            .update_window(window, |_, window, _| window.scale_factor())
            .unwrap_or(1.0)
    }

    /// The window's size in logical pixels.
    pub fn size(&mut self) -> Size<Pixels> {
        let window = self.window();
        self.cx
            .update_window(window, |_, window, _| window.viewport_size())
            .unwrap_or_default()
    }

    /// Runs `f` with the window and the app, as a handler would.
    pub fn update_window<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R> {
        let window = self.window();
        let result = self.cx.update_window(window, |_, window, cx| f(window, cx));
        self.cx.run_until_parked();
        result
    }

    /// Moves the virtual clock on by `dt` seconds (timers that come due fire), then draws
    /// the frame the window asked for, if it asked for one.
    pub fn frame(&mut self, dt: f64) {
        if dt > 0.0 {
            self.cx.advance_clock(Duration::from_secs_f64(dt));
            self.time += dt;
        }
        self.sync_overlay();
        self.cx.run_until_parked();
        let window = self.window();
        if self.cx.simulate_scheduled_frame(window) {
            self.cx.run_until_parked();
        }
    }

    /// Runs `frames` frames of `1 / fps` seconds each.
    pub fn advance(&mut self, seconds: f64, fps: f64) {
        let dt = 1.0 / fps.max(1.0);
        let mut left = seconds;
        while left > 1e-9 {
            let step = dt.min(left);
            self.frame(step);
            left -= step;
        }
    }

    /// Draws again without moving the clock, until the window asks for no more frames or
    /// `passes` frames have drawn: layout that measures itself and settles (a list that
    /// reads its height, a field that sizes to its text) lands before a capture. Returns
    /// whether it settled.
    pub fn settle(&mut self, passes: usize) -> bool {
        let window = self.window();
        for _ in 0..passes {
            self.cx.run_until_parked();
            if !self.cx.simulate_scheduled_frame(window) {
                return true;
            }
        }
        self.cx.run_until_parked();
        !self.cx.simulate_scheduled_frame(window)
    }

    /// Draws a frame now, whether or not one was asked for.
    pub fn redraw(&mut self) {
        let window = self.window();
        self.cx
            .update_window(window, |_, window, _| window.refresh())
            .ok();
        self.cx.run_until_parked();
        self.cx.simulate_scheduled_frame(window);
        self.cx.run_until_parked();
    }

    /// Whether this machine's renderer started, so [`Self::snapshot`] can draw.
    pub fn can_draw(&self) -> bool {
        self.renderer_error.borrow().is_none()
    }

    /// The last frame as an image, in device pixels.
    pub fn snapshot(&mut self) -> Result<RgbaImage> {
        if let Some(error) = self.renderer_error.borrow().as_ref() {
            return Err(anyhow!(
                "this machine's renderer didn't start, so there are no pictures: {error}"
            ));
        }
        let window = self.window();
        self.cx
            .capture_screenshot(window)
            .context("rendering the window headless")
    }

    /// The accessibility tree, with every debug selector's bounds. The first call connects
    /// a screen reader to the window, which then builds its tree on every frame.
    pub fn tree(&mut self) -> Tree {
        let window = self.window();
        if !self.accessibility {
            self.accessibility = self.cx.activate_accessibility(window);
            self.redraw();
        }
        let update = self.cx.accessibility_tree(window);
        let selectors = self.cx.all_debug_bounds(window);
        let scale = self.scale_factor();
        Tree::new(update, selectors, scale)
    }

    /// Every element the frame paints, with what it paints (bounds, colors, opacity, blur,
    /// text and its style) and what it declares (id path, role, name): rune's `--tree`.
    /// It draws the frame again, on the same clock, with GPUI recording (fork patch R26).
    pub fn elements(&mut self) -> Elements {
        let window = self.window();
        self.cx
            .update_window(window, |_, window, cx| {
                window.set_record_painted_elements(true);
                // And the text the components that paint their own report (Markdown's).
                rustryx_primitives::painted_text::set_recording(true, cx);
            })
            .ok();
        self.redraw();
        let (painted, runs) = self
            .cx
            .update_window(window, |_, window, cx| {
                let painted = window.painted_elements().to_vec();
                window.set_record_painted_elements(false);
                let runs = rustryx_primitives::painted_text::take(cx);
                rustryx_primitives::painted_text::set_recording(false, cx);
                (painted, runs)
            })
            .unwrap_or_default();
        // The keycaps and ripples are the harness's, not the app's.
        let overlay = self
            .layer
            .as_ref()
            .map(|layer| format!("view-{}", layer.entity_id()));
        Elements::new(&painted, overlay.as_deref(), &runs)
    }

    /// The bounds of the element `name` names, in logical pixels: its debug selector, its
    /// accessible name, else the element tree's (its text, or the last id of its path).
    pub fn find(&mut self, name: &str) -> Option<Bounds<Pixels>> {
        let window = self.window();
        if let Some(bounds) = self.cx.debug_bounds(window, name) {
            return Some(bounds);
        }
        if let Some(node) = self.tree().find(name) {
            return Some(node.bounds);
        }
        let elements = self.elements();
        let element = elements.find(name)?;
        Some(element.visible.unwrap_or(element.bounds))
    }

    /// Where `target` is, in window coordinates: a point, or an element's center. An
    /// element's name may end in `@dx,dy`, an offset from its center.
    pub fn locate(&mut self, target: impl Into<Target>) -> Result<Point<Pixels>> {
        match target.into() {
            Target::Point(point) => Ok(point),
            Target::Element(name) => {
                if let Some(bounds) = self.find(&name) {
                    return Ok(bounds.center());
                }
                if let Some((element, offset)) = name.rsplit_once('@')
                    && let Some((dx, dy)) = offset.split_once(',')
                    && let (Ok(dx), Ok(dy)) = (dx.parse::<f32>(), dy.parse::<f32>())
                    && let Some(bounds) = self.find(element)
                {
                    let center = bounds.center();
                    return Ok(point(center.x + px(dx), center.y + px(dy)));
                }
                Err(anyhow!(
                    "no element named {name:?} (a debug selector, an accessible name, an \
                     element's text or the last id of its path)"
                ))
            }
        }
    }

    fn send(&mut self, event: PlatformInput) -> bool {
        let window = self.window();
        let handled = self.cx.simulate_event(window, event);
        self.cx.run_until_parked();
        handled
    }

    /// Holds these modifiers for the pointer events that follow (`cmd`, `ctrl`, `alt`,
    /// `shift`, `platform` joined by `-` or `+`; empty lets them go). With keycaps on
    /// ([`Self::set_overlay`]), held modifiers show as a cap (`⇧`).
    pub fn hold(&mut self, modifiers: &str) {
        let mut held = Modifiers::default();
        for part in modifiers.split(['-', '+']).map(str::trim) {
            match part {
                "ctrl" | "control" => held.control = true,
                "alt" | "option" => held.alt = true,
                "shift" => held.shift = true,
                "cmd" | "super" | "win" | "platform" => held.platform = true,
                "fn" | "function" => held.function = true,
                _ => {}
            }
        }
        self.modifiers = held;
        let glyphs = modifier_glyphs(&held);
        if !glyphs.is_empty() {
            self.record_keys(vec![(glyphs, false)]);
        }
    }

    /// Moves the pointer to `target`.
    pub fn move_to(&mut self, target: impl Into<Target>) -> Result<()> {
        let position = self.locate(target)?;
        self.pointer = position;
        self.send(PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: self.pressed,
            modifiers: self.modifiers,
        }));
        Ok(())
    }

    /// Presses `button` at `target` (`click_count` 1 for a single press).
    pub fn mouse_down(
        &mut self,
        target: impl Into<Target>,
        button: MouseButton,
        click_count: usize,
    ) -> Result<()> {
        self.move_to(target)?;
        self.record_press(self.pointer);
        self.pressed = Some(button);
        self.send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position: self.pointer,
            modifiers: self.modifiers,
            click_count,
            first_mouse: false,
        }));
        Ok(())
    }

    /// Releases `button` at `target`.
    pub fn mouse_up(
        &mut self,
        target: impl Into<Target>,
        button: MouseButton,
        click_count: usize,
    ) -> Result<()> {
        self.move_to(target)?;
        self.pressed = None;
        self.send(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position: self.pointer,
            modifiers: self.modifiers,
            click_count,
        }));
        Ok(())
    }

    /// Presses the element with this accessible name as a screen reader does: the
    /// accessibility tree's default action (Click), not the mouse. GPUI first scrolls a node
    /// out of sight into view and presses it on the frame after (fork patch R70), so the
    /// frames that follow show the scroll and what the press did.
    pub fn press(&mut self, name: &str) -> Result<()> {
        self.accessibility_action(name, gpui::accesskit::Action::Click)
    }

    /// Asks the element with this accessible name to scroll into view, as a screen reader's
    /// "scroll into view" does (fork patch R70); nothing is pressed.
    pub fn reveal(&mut self, name: &str) -> Result<()> {
        self.accessibility_action(name, gpui::accesskit::Action::ScrollIntoView)
    }

    fn accessibility_action(&mut self, name: &str, action: gpui::accesskit::Action) -> Result<()> {
        let id = self
            .tree()
            .find(name)
            .map(|node| node.id)
            .ok_or_else(|| anyhow!("no element with the accessible name {name:?}"))?;
        let window = self.window();
        let sent = self.cx.simulate_accessibility_action(
            window,
            gpui::accesskit::ActionRequest {
                action,
                target_tree: gpui::accesskit::TreeId::ROOT,
                target_node: gpui::accesskit::NodeId(id),
                data: None,
            },
        );
        anyhow::ensure!(sent, "the window has no screen reader connected");
        Ok(())
    }

    /// Clicks `target` with the primary button.
    pub fn click(&mut self, target: impl Into<Target>) -> Result<()> {
        let position = self.locate(target)?;
        self.mouse_down(position, MouseButton::Left, 1)?;
        self.mouse_up(position, MouseButton::Left, 1)
    }

    /// Clicks `target` with the secondary button (a context menu).
    pub fn right_click(&mut self, target: impl Into<Target>) -> Result<()> {
        let position = self.locate(target)?;
        self.mouse_down(position, MouseButton::Right, 1)?;
        self.mouse_up(position, MouseButton::Right, 1)
    }

    /// Double-clicks `target`.
    pub fn double_click(&mut self, target: impl Into<Target>) -> Result<()> {
        let position = self.locate(target)?;
        self.mouse_down(position, MouseButton::Left, 1)?;
        self.mouse_up(position, MouseButton::Left, 1)?;
        self.mouse_down(position, MouseButton::Left, 2)?;
        self.mouse_up(position, MouseButton::Left, 2)
    }

    /// Drags from `from` to `to` with the primary button, in `steps` moves of
    /// `frame_seconds` each, so pointer-driven motion can follow.
    pub fn drag(
        &mut self,
        from: impl Into<Target>,
        to: impl Into<Target>,
        steps: usize,
        frame_seconds: f64,
    ) -> Result<()> {
        let start = self.locate(from)?;
        let end = self.locate(to)?;
        self.mouse_down(start, MouseButton::Left, 1)?;
        let steps = steps.max(1);
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let at = point(
                start.x + (end.x - start.x) * t,
                start.y + (end.y - start.y) * t,
            );
            self.move_to(at)?;
            self.frame(frame_seconds);
        }
        self.mouse_up(end, MouseButton::Left, 1)
    }

    /// Scrolls by `(dx, dy)` pixels at `target`, as a precise trackpad or a wheel does
    /// (positive `dy` scrolls content up, towards its end).
    pub fn wheel(&mut self, target: impl Into<Target>, dx: f32, dy: f32) -> Result<()> {
        self.move_to(target)?;
        self.send(PlatformInput::Scroll(ScrollEvent {
            position: self.pointer,
            delta: ScrollDelta::Pixels(point(px(-dx), px(-dy))),
            modifiers: self.modifiers,
            touch_phase: TouchPhase::Moved,
            ..Default::default()
        }));
        Ok(())
    }

    /// Turns a mouse wheel that clicks by `notches` at `target` (positive towards the
    /// content's end), as Windows reports a `WM_MOUSEWHEEL` of whole notches with its default
    /// three lines a notch: [`ScrollDelta::Lines`] from [`ScrollSource::Wheel`], which a
    /// scroller glides over (fork patch R79), where [`Self::wheel`] is a trackpad's precise
    /// pixels, applied at once. Run frames on the virtual clock to see the glide.
    pub fn notch(&mut self, target: impl Into<Target>, notches: f32) -> Result<()> {
        self.move_to(target)?;
        self.send(PlatformInput::Scroll(ScrollEvent {
            position: self.pointer,
            delta: ScrollDelta::Lines(point(0., -3. * notches)),
            modifiers: self.modifiers,
            touch_phase: TouchPhase::Moved,
            source: ScrollSource::Wheel,
        }));
        Ok(())
    }

    /// Presses and releases keystrokes separated by spaces, in GPUI's notation (`"cmd-s"`,
    /// `"shift-tab enter"`, `"down down space"`): Enter or Space on a focused control clicks
    /// it, as on a keyboard. With keycaps on ([`Self::set_overlay`]), they show as caps.
    pub fn keys(&mut self, keystrokes: &str) {
        if self.overlay.keys.is_some() {
            let os = self.cx.update(|cx| cx.platform_info().os);
            let caps = keystrokes
                .split(' ')
                .filter(|source| !source.is_empty())
                .filter_map(|source| Keystroke::parse_with_os(source, os).ok())
                .map(|keystroke| keystroke_cap(&keystroke))
                .collect();
            self.record_keys(caps);
        }
        // Each key is pressed and released, as a keyboard does: GPUI clicks a focused
        // control (a button, a menu's row) on Enter's or Space's release.
        let window = self.window();
        let os = self.cx.update(|cx| cx.platform_info().os);
        for source in keystrokes.split(' ').filter(|source| !source.is_empty()) {
            let Ok(keystroke) = Keystroke::parse_with_os(source, os) else {
                continue;
            };
            self.cx.simulate_keystrokes(window, source);
            self.send(PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }));
        }
    }

    /// Types `text` into whatever has focus. With keycaps on ([`Self::set_overlay`]), it
    /// shows in a cap.
    pub fn type_text(&mut self, text: &str) {
        if !text.is_empty() {
            self.record_keys(vec![(text.to_string(), true)]);
        }
        let window = self.window();
        self.cx.simulate_input(window, text);
    }

    /// Draws `overlay` over the app's frames from now on: keycaps for the keys pressed and
    /// the text typed through the harness ([`Self::keys`], [`Self::type_text`],
    /// [`Self::hold`]) and a ripple at each press ([`Self::mouse_down`] and the clicks and
    /// drags built on it). They show in [`Self::snapshot`]'s pictures but never in
    /// [`Self::tree`], take no input, and move on the virtual clock. May be called before or
    /// after [`Self::open`].
    pub fn set_overlay(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        if let Some(layer) = self.layer.clone() {
            self.cx.update(|cx| {
                layer.update(cx, |layer, cx| {
                    layer.set_options(overlay);
                    cx.notify();
                })
            });
            self.cx.run_until_parked();
        }
    }

    /// What the run draws over the app's frames ([`Self::set_overlay`]).
    pub fn overlay(&self) -> Overlay {
        self.overlay
    }

    /// The keycaps showing now, oldest first, as they read (`"hello"`, `"↓ ×3"`, `"⌘K"`);
    /// caps on their way out aren't counted. Empty while keycaps are off.
    pub fn keycaps(&mut self) -> Vec<String> {
        let (Some(layer), Some(_)) = (self.layer.clone(), self.overlay.keys) else {
            return Vec::new();
        };
        let time = self.time;
        self.cx.update(|cx| layer.read(cx).labels(time))
    }

    /// Adds caps (each its text and whether it is typing) at the clock's time, picking the
    /// caps' colors from the frame when they are the first on screen.
    fn record_keys(&mut self, caps: Vec<(String, bool)>) {
        let (Some(layer), Some(corner)) = (self.layer.clone(), self.overlay.keys) else {
            return;
        };
        if caps.is_empty() {
            return;
        }
        let time = self.time;
        let first = !self.cx.update(|cx| layer.read(cx).caps_drawn(time));
        let dark = first.then(|| {
            let luminance = if self.overlay.keys_theme == KeysTheme::Auto && self.can_draw() {
                let window = self.size();
                let scale = self.scale_factor();
                self.snapshot()
                    .ok()
                    .and_then(|frame| corner_luminance(&frame, corner, window, scale))
            } else {
                None
            };
            caps_are_dark(self.overlay.keys_theme, luminance)
        });
        self.cx.update(|cx| {
            layer.update(cx, |layer, cx| {
                if let Some(dark) = dark {
                    layer.set_dark(dark);
                }
                for (label, typing) in caps {
                    layer.push_key(time, label, typing);
                }
                cx.notify();
            })
        });
    }

    /// Adds a ripple at `at` at the clock's time.
    fn record_press(&mut self, at: Point<Pixels>) {
        let Some(layer) = self.layer.clone().filter(|_| self.overlay.pointer) else {
            return;
        };
        let time = self.time;
        self.cx.update(|cx| {
            layer.update(cx, |layer, cx| {
                layer.press(time, at);
                cx.notify();
            })
        });
    }

    /// Moves the overlay to the clock's time, and asks for a frame while it moves.
    fn sync_overlay(&mut self) {
        let Some(layer) = self.layer.clone() else {
            return;
        };
        let time = self.time;
        self.cx.update(|cx| {
            layer.update(cx, |layer, cx| {
                if layer.advance(time) {
                    cx.notify();
                }
            })
        });
    }

    /// Resizes the window to `size` (logical pixels), as a person dragging its corner does.
    pub fn resize(&mut self, size: Size<Pixels>) {
        let window = self.window();
        self.cx.simulate_window_resize(window, size);
        self.cx.run_until_parked();
    }

    /// The headless app context, for anything this harness doesn't wrap.
    pub fn context(&mut self) -> &mut HeadlessAppContext {
        &mut self.cx
    }
}
