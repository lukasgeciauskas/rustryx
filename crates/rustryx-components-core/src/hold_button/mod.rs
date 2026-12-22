//! HoldButton: a Rustryx extension (Astryx has no press-and-hold confirmation) for an action
//! that can't be undone, as LAM ASM's third safety tier asks (its `ConfirmAction`'s
//! `HoldButton`): it acts only once it has been held for its duration, by the pointer, a
//! finger, or Space or Enter held down.
//!
//! Built in Astryx's conventions on Button's look (its variants, sizes, hover, focus ring
//! and forced colors): while it is held the button takes its pressed shade and a darker fill
//! sweeps from its start edge to show how long is left, and the label says to keep holding;
//! letting go, leaving it or pressing Escape early cancels and does nothing. Screen readers
//! are told what to do (its description) and hear when it was cancelled and when it was
//! done (polite announcements). Under reduced motion the fill doesn't sweep: the button
//! holds its pressed shade until the hold is done. A theme styles the button while it is
//! held through the `hold-button-held` target (`variant`, `size`), on top of `button`'s rules.

#[cfg(test)]
mod tests;

pub mod examples;

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, ElementId, Hsla, IntoElement, Length, MouseButton, ParentElement as _, RenderOnce,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Task, Window, div,
    prelude::*, relative,
};
use rustryx_i18n::{LogicalStyled as _, use_direction};
use rustryx_primitives::{
    ElementSize, Politeness, announce, control_focus, prefers_reduced_motion, resolve_size,
};
use rustryx_theme::color::composite;
use rustryx_theme::current;
use web_time::Instant;

use crate::button::{Button, ButtonVariant};
use crate::doc::{ComponentDoc, PropMapping, RustApi};
use crate::press::{Press, apply_press};

type ConfirmFn = Rc<dyn Fn(&mut Window, &mut App)>;

/// What started a hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Pointer,
    Keyboard,
}

/// A hold button's state between frames.
#[derive(Default)]
struct HoldState {
    /// When the hold under way began, and what holds it.
    held: Option<(Instant, Source)>,
    /// Ends the hold when its time is up; dropped (cancelled) when it is let go early.
    timer: Option<Task<()>>,
    /// The latest render's callback and message, for the timer.
    on_confirm: Option<ConfirmFn>,
    confirmed_message: SharedString,
}

/// The default hold: a second and a half, as LAM ASM's third safety tier holds.
pub const DEFAULT_HOLD: Duration = Duration::from_millis(1500);

/// A button that acts only once held for its duration (1.5 s unless set), a Rustryx
/// extension for an action that can't be undone.
///
/// ```
/// # use rustryx_components_core::hold_button::HoldButton;
/// # fn example() -> impl gpui::IntoElement {
/// HoldButton::new("close-all", "Hold to close all trades").on_confirm(|_, _| {})
/// # }
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct HoldButton {
    id: ElementId,
    label: SharedString,
    holding_label: SharedString,
    description: Option<SharedString>,
    cancelled_message: SharedString,
    confirmed_message: SharedString,
    duration: Duration,
    variant: ButtonVariant,
    size: Option<ElementSize>,
    disabled: bool,
    loading: bool,
    width: Option<Length>,
    on_confirm: Option<ConfirmFn>,
    style: StyleRefinement,
}

impl HoldButton {
    /// A destructive hold button named `label` ("Hold to delete account").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        HoldButton {
            id: id.into(),
            label: label.into(),
            holding_label: "Keep holding…".into(),
            description: None,
            cancelled_message: "Let go too early. Nothing was done.".into(),
            confirmed_message: "Done.".into(),
            duration: DEFAULT_HOLD,
            variant: ButtonVariant::Destructive,
            size: None,
            disabled: false,
            loading: false,
            width: None,
            on_confirm: None,
            style: StyleRefinement::default(),
        }
    }

    /// Called once the button has been held for its whole duration.
    pub fn on_confirm(mut self, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_confirm = Some(Rc::new(f));
        self
    }

    rustryx_primitives::setters! {
        /// How long it must be held: 1.5 s unless set.
        duration: Duration,
        /// Button's variant: destructive unless set.
        variant: ButtonVariant,
        /// Button's size: explicit, else the nearest size provider, else `md`.
        ?size: ElementSize,
        /// Dimmed and inert, but still a tab stop (Button's `isDisabled`).
        !disabled,
        /// Busy: inert at full opacity (an action already running).
        !loading,
        /// The button's width.
        ?width: Length,
    }

    /// The label while it is held ("Keep holding…" unless set).
    pub fn holding_label(mut self, label: impl Into<SharedString>) -> Self {
        self.holding_label = label.into();
        self
    }

    /// What screen readers are told to do; unset, "Press and hold for 1.5 seconds…" with
    /// the button's duration.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Announced when it is let go early ("Let go too early. Nothing was done." unless set).
    pub fn cancelled_message(mut self, message: impl Into<SharedString>) -> Self {
        self.cancelled_message = message.into();
        self
    }

    /// Announced when the hold is done ("Done." unless set).
    pub fn confirmed_message(mut self, message: impl Into<SharedString>) -> Self {
        self.confirmed_message = message.into();
        self
    }

    /// The default description: what to do, and for how long.
    pub fn instructions(duration: Duration) -> SharedString {
        let seconds = duration.as_secs_f32();
        let amount = if (seconds - seconds.round()).abs() < 0.05 {
            let whole = seconds.round() as u32;
            if whole == 1 {
                "1 second".to_string()
            } else {
                format!("{whole} seconds")
            }
        } else {
            format!("{seconds:.1} seconds")
        };
        format!(
            "Press and hold for {amount}, with the pointer or with Space or Enter held down. Letting go early does nothing."
        )
        .into()
    }
}

impl Styled for HoldButton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Starts a hold.
fn start(
    state: &gpui::Entity<HoldState>,
    source: Source,
    duration: Duration,
    window: &mut Window,
    cx: &mut App,
) {
    if state.read(cx).held.is_some() {
        return;
    }
    let now = cx.background_executor().now();
    let finish = state.clone();
    let timer = window.spawn(cx, async move |cx| {
        cx.background_executor().timer(duration).await;
        cx.update(|window, cx| complete(&finish, window, cx)).ok();
    });
    state.update(cx, |s, _| {
        s.held = Some((now, source));
        s.timer = Some(timer);
    });
    window.refresh();
}

/// The hold lasted: it is done.
fn complete(state: &gpui::Entity<HoldState>, window: &mut Window, cx: &mut App) {
    let (on_confirm, message) = state.update(cx, |s, _| {
        s.held = None;
        s.timer = None;
        (s.on_confirm.clone(), s.confirmed_message.clone())
    });
    announce(message, Politeness::Polite, window, cx);
    if let Some(f) = on_confirm {
        f(window, cx);
    }
    window.refresh();
}

/// The hold was let go (or the pointer left, or Escape): before its time it is cancelled.
/// `source` is what let go; `None` ends a hold of either kind.
fn release(
    state: &gpui::Entity<HoldState>,
    source: Option<Source>,
    cancelled: &SharedString,
    window: &mut Window,
    cx: &mut App,
) {
    let early = state.update(cx, |s, _| match s.held {
        Some((_, held)) if source.is_none_or(|source| source == held) => {
            s.held = None;
            s.timer = None;
            true
        }
        _ => false,
    });
    if early {
        announce(cancelled.clone(), Politeness::Polite, window, cx);
        window.refresh();
    }
}

impl RenderOnce for HoldButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        let dir = use_direction(cx);
        let size = resolve_size(self.size, ElementSize::Md, cx);
        let inert = self.disabled || self.loading;
        let state = window.use_keyed_state(
            ElementId::Name(format!("{}-hold", self.id).into()),
            cx,
            |_, _| HoldState::default(),
        );
        state.update(cx, |s, _| {
            s.on_confirm = self.on_confirm.clone();
            s.confirmed_message = self.confirmed_message.clone();
        });
        let focus = control_focus(&self.id, window, cx);

        // A hold ends without a release when the button turns inert or a key hold loses
        // the focus.
        let held = state.read(cx).held;
        if let Some((_, source)) = held
            && (inert || (source == Source::Keyboard && !focus.is_focused(window)))
        {
            let (state, cancelled) = (state.clone(), self.cancelled_message.clone());
            window.defer(cx, move |window, cx| {
                release(&state, None, &cancelled, window, cx)
            });
        }
        let reduced = prefers_reduced_motion(cx);
        let progress = held.map(|(since, _)| {
            let now = cx.background_executor().now();
            (now.saturating_duration_since(since).as_secs_f32() / self.duration.as_secs_f32())
                .clamp(0., 1.)
        });
        if progress.is_some() && !reduced {
            window.request_animation_frame();
        }

        let mut button = Button::new(self.id.clone(), self.label.clone()).variant(self.variant);
        if let Some(width) = self.width {
            button = button.width(width);
        }
        let forced = rustryx_primitives::forced_colors(cx).is_some();
        let (fill, _) = self.variant.colors(t);
        let base = fill.unwrap_or(Hsla::transparent_black());
        let pressed = composite(base, t.color.overlay_pressed);
        let mut el = button.root(&theme, size, None, dir, rem, None, forced);
        el.style().refine(&self.style);
        let props = [("variant", self.variant.as_str()), ("size", size.as_str())];
        let ring = (self.variant == ButtonVariant::Destructive).then_some(t.color.error);
        let mut el = apply_press(
            el.id(self.id.clone()),
            &focus,
            Press {
                feedback: None,
                fill,
                scale: Some(0.98),
                disabled: self.disabled,
                busy: self.loading,
                ring: Some((t.radius.element.to_pixels(rem), ring)),
                raise_ring: false,
                theme_target: Some(("button", &props)),
            },
            None,
            &theme,
            window,
            cx,
        );
        if progress.is_some() {
            // Held, by any means: the pressed shade, as the pointer's press gives.
            el = el.bg(pressed);
            // That is the variant's own fill, whatever the theme draws at rest: a theme says
            // here how the words are read on it.
            theme.refine(el.style(), "hold-button-held", &props, None);
        }
        // The sweep: from the start edge, a shade darker than the press.
        let sweep = progress.filter(|_| !reduced).map(|progress| {
            let id = self.id.clone();
            div()
                .debug_selector(move || format!("{id}-progress"))
                .absolute()
                .top_0()
                .bottom_0()
                .inset_start(dir, gpui::px(0.))
                .w(relative(progress))
                .bg(composite(pressed, t.color.overlay_pressed))
                .aria_hidden(true)
        });
        let label = if held.is_some() {
            self.holding_label.clone()
        } else {
            self.label.clone()
        };
        let content = div()
            .relative()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(label)
            .aria_hidden(true);

        if !inert {
            let duration = self.duration;
            let cancelled = self.cancelled_message.clone();
            let (down, up, out, leave, keys, key_up) = (
                state.clone(),
                state.clone(),
                state.clone(),
                state.clone(),
                state.clone(),
                state.clone(),
            );
            let (up_msg, out_msg, leave_msg, key_msg, key_up_msg) = (
                cancelled.clone(),
                cancelled.clone(),
                cancelled.clone(),
                cancelled.clone(),
                cancelled,
            );
            el = el
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    start(&down, Source::Pointer, duration, window, cx)
                })
                .on_mouse_up(MouseButton::Left, move |_, window, cx| {
                    release(&up, Some(Source::Pointer), &up_msg, window, cx)
                })
                .on_mouse_up_out(MouseButton::Left, move |_, window, cx| {
                    release(&out, Some(Source::Pointer), &out_msg, window, cx)
                })
                .on_hover(move |hovered, window, cx| {
                    if !*hovered {
                        release(&leave, Some(Source::Pointer), &leave_msg, window, cx)
                    }
                })
                .on_key_down(
                    move |event, window, cx| match event.keystroke.key.as_str() {
                        "space" | "enter" => {
                            cx.stop_propagation();
                            if !event.is_held {
                                start(&keys, Source::Keyboard, duration, window, cx);
                            }
                        }
                        "escape" if keys.read(cx).held.is_some() => {
                            cx.stop_propagation();
                            release(&keys, None, &key_msg, window, cx);
                        }
                        _ => {}
                    },
                )
                .on_key_up(move |event, window, cx| {
                    if matches!(event.keystroke.key.as_str(), "space" | "enter") {
                        release(&key_up, Some(Source::Keyboard), &key_up_msg, window, cx);
                    }
                });
        }
        let description = self
            .description
            .clone()
            .unwrap_or_else(|| HoldButton::instructions(self.duration));
        el.children(sweep)
            .child(content)
            .role(gpui::Role::Button)
            .aria_label(self.label)
            .aria_description(description)
            .aria_disabled(self.disabled)
            .aria_busy(self.loading)
    }
}

// ----------------------------------------------------------------------------
// Docs

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `HoldButton`, a Rustryx extension: its props and its example.
pub const HOLD_BUTTON_DOC: ComponentDoc = ComponentDoc {
    name: "HoldButton",
    rust_type: "rustryx::components::hold_button::HoldButton",
    props: &[
        p("label", RustApi::Argument("label")),
        p("onConfirm", RustApi::Method("on_confirm")),
        p("duration", RustApi::Method("duration")),
        p("variant", RustApi::Method("variant")),
        p("size", RustApi::Method("size")),
        p("isDisabled", RustApi::Method("disabled")),
        p("isLoading", RustApi::Method("loading")),
        p("width", RustApi::Method("width")),
        p("holdingLabel", RustApi::Method("holding_label")),
        p("description", RustApi::Method("description")),
        p("cancelledMessage", RustApi::Method("cancelled_message")),
        p("confirmedMessage", RustApi::Method("confirmed_message")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};
