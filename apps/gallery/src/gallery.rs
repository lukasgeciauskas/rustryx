//! The gallery shell: a toolbar to switch theme and mode, the contrast and motion
//! preferences and forced colors (each following the system, or simulating a setting,
//! so every page can be checked in each state), a page list, and the selected page.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, ElementId, Hsla, ScrollHandle, SharedString, Subscription, Window,
    div, point, prelude::*, px,
};
use rustryx::prelude::*;
use rustryx::primitives::route::{self, Router};
use rustryx::primitives::system::{self, ContrastPreference, SystemColors};
use rustryx::theme::{self, ResolvedTheme, Theme};

use crate::dev_state::DevState;
use crate::pages::Page;

/// A palette the toolbar simulates forced colors with: its start-state key, its label
/// and the palette.
type ForcedPalette = (&'static str, &'static str, fn() -> SystemColors);

/// Windows 11's contrast themes, which the Forced colors chips simulate.
const FORCED_PALETTES: [ForcedPalette; 4] = [
    ("night-sky", "Night sky", SystemColors::night_sky),
    ("aquatic", "Aquatic", SystemColors::aquatic),
    ("desert", "Desert", SystemColors::desert),
    ("dusk", "Dusk", SystemColors::dusk),
];

/// Applies the start state's contrast preference, motion preference and forced colors
/// (`GALLERY_CONTRAST`, `GALLERY_MOTION`, `GALLERY_FORCED_COLORS`; in the browser the
/// query's `contrast`, `motion` and `forced_colors`). `contrast` is a CSS keyword
/// (`more`, `less`, `no-preference`, `custom`), `motion` is `reduce` or
/// `no-preference`, and `forced` is `off`, `on` (Night sky) or a palette's key
/// (`night-sky`, `aquatic`, `desert`, `dusk`). A missing value, `system` or one not
/// understood follows the system.
pub fn apply_accessibility_start(
    contrast: Option<&str>,
    motion: Option<&str>,
    forced: Option<&str>,
    cx: &mut App,
) {
    if let Some(contrast) = contrast.and_then(ContrastPreference::from_css_name) {
        system::set_contrast(contrast, cx);
    }
    match motion.map(str::trim) {
        Some("reduce") => system::set_reduced_motion(true, cx),
        Some("no-preference") => system::set_reduced_motion(false, cx),
        _ => {}
    }
    match forced.map(|f| f.trim().to_ascii_lowercase()).as_deref() {
        Some("off" | "none" | "0" | "false") => system::set_forced_colors(None, cx),
        Some("on" | "active" | "1" | "true") => {
            system::set_forced_colors(Some(SystemColors::night_sky()), cx)
        }
        Some(key) => {
            if let Some((_, _, palette)) = FORCED_PALETTES.iter().find(|(k, _, _)| *k == key) {
                system::set_forced_colors(Some(palette()), cx);
            }
        }
        None => {}
    }
}

/// Lays the pages out in `direction`: the app's locale with that text direction.
pub fn set_direction(direction: rustryx::i18n::Direction, cx: &mut App) {
    let i18n = rustryx::i18n::current(cx).dir(direction);
    rustryx::i18n::set_i18n(i18n, cx);
}

/// Applies the start state's direction (`GALLERY_DIR`, in the browser the query's `dir`):
/// `rtl` or `ltr`.
pub fn apply_direction_start(direction: Option<&str>, cx: &mut App) {
    match direction.map(|d| d.trim().to_ascii_lowercase()).as_deref() {
        Some("rtl") => set_direction(rustryx::i18n::Direction::Rtl, cx),
        Some("ltr") => set_direction(rustryx::i18n::Direction::Ltr, cx),
        _ => {}
    }
}

/// Core's defaults plus every theme compiled into the gallery.
pub fn available_themes() -> Vec<Arc<Theme>> {
    let mut themes = vec![Arc::new(Theme::default())];
    themes.extend(rustryx::themes::all().into_iter().map(Arc::new));
    themes
}

pub struct Gallery {
    themes: Vec<Arc<Theme>>,
    page: Page,
    /// The shown section of a page that has sections ([`Page::sections`]).
    section: usize,
    scroll: ScrollHandle,
    restore_scroll: Option<f32>,
    saved: Option<DevState>,
    /// Follows the router: in the browser Back and Forward move between pages.
    route_watch: Option<Subscription>,
}

impl Gallery {
    /// `page` names the start page and `section` its section (both case-insensitive;
    /// a section may also be its number from 0); `scroll_y` restores the page's scroll
    /// after a `cargo xtask dev` relaunch.
    pub fn new(
        themes: Vec<Arc<Theme>>,
        page: Option<&str>,
        section: Option<&str>,
        scroll_y: f32,
    ) -> Self {
        let page = page
            .map(|name| name.replace("%20", " "))
            .and_then(|name| {
                Page::ALL
                    .iter()
                    .copied()
                    .find(|p| p.title().eq_ignore_ascii_case(&name))
            })
            .unwrap_or(Page::Tokens);
        let sections = page.sections();
        let section = section
            .map(|name| name.replace("%20", " "))
            .and_then(|name| {
                sections
                    .iter()
                    .position(|(title, _)| title.eq_ignore_ascii_case(&name))
                    .or_else(|| name.parse().ok().filter(|&i| i < sections.len()))
            })
            .unwrap_or(0);
        Gallery {
            themes,
            page,
            section,
            scroll: ScrollHandle::new(),
            restore_scroll: (scroll_y > 0.0).then_some(scroll_y),
            saved: None,
            route_watch: None,
        }
    }

    /// The page and section a route's `page` and `section` name, if it names a page.
    fn named_by(route: &route::Route) -> Option<(Page, usize)> {
        let wanted = route.query("page")?;
        let page = Page::ALL
            .iter()
            .copied()
            .find(|p| p.title().eq_ignore_ascii_case(wanted))?;
        let section = route
            .query("section")
            .and_then(|name| {
                page.sections()
                    .iter()
                    .position(|(title, _)| title.eq_ignore_ascii_case(name))
                    .or_else(|| name.parse().ok().filter(|&i| i < page.sections().len()))
            })
            .unwrap_or(0);
        Some((page, section))
    }

    /// Records the shown page and section in the route: in the browser the address bar
    /// shows `?page=..&section=..` and Back returns to the page before.
    fn push_route(&self, cx: &mut App) {
        let mut next = route::route(cx)
            .with_query("page", self.page.title())
            .without_query("scroll");
        next = match self.page.sections().get(self.section) {
            Some((title, _)) if self.section > 0 => next.with_query("section", *title),
            _ => next.without_query("section"),
        };
        route::navigate(next, cx);
    }

    /// Moves to the page the route names after Back or Forward.
    fn follow_route(&mut self, cx: &mut Context<Self>) {
        let Some((page, section)) = Self::named_by(&route::route(cx)) else {
            return;
        };
        if (page, section) != (self.page, self.section) {
            self.page = page;
            self.section = section;
            self.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    /// Saves where the gallery is when it changed, for `cargo xtask dev`.
    fn save_state(&mut self, theme: &str, mode: ThemeMode, window: &Window, cx: &App) {
        let b = window.bounds();
        let overrides = system::overrides(cx);
        let state = DevState {
            page: self.page.title().to_string(),
            section: self
                .page
                .sections()
                .get(self.section)
                .map(|(title, _)| title.to_string())
                .unwrap_or_default(),
            theme: theme.to_string(),
            mode: match mode {
                ThemeMode::System => "system",
                ThemeMode::Light => "light",
                ThemeMode::Dark => "dark",
            }
            .to_string(),
            dir: match rustryx::i18n::use_direction(cx) {
                rustryx::i18n::Direction::Rtl => "rtl",
                rustryx::i18n::Direction::Ltr => "ltr",
            }
            .to_string(),
            contrast: overrides
                .contrast
                .map(|c| c.css_name().to_string())
                .unwrap_or_default(),
            motion: match overrides.reduced_motion {
                Some(true) => "reduce",
                Some(false) => "no-preference",
                None => "",
            }
            .to_string(),
            forced: match &overrides.forced_colors {
                Some(None) => "off".to_string(),
                Some(Some(palette)) => FORCED_PALETTES
                    .iter()
                    .find(|(_, _, make)| make() == *palette)
                    .map_or("on", |(key, _, _)| key)
                    .to_string(),
                None => String::new(),
            },
            bounds: Some([
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.width),
                f32::from(b.size.height),
            ]),
            scroll_y: -f32::from(self.scroll.offset().y),
        };
        if self.saved.as_ref() != Some(&state) {
            state.save();
            self.saved = Some(state);
        }
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.route_watch.is_none() {
            self.route_watch = Some(cx.observe_global::<Router>(|this, cx| this.follow_route(cx)));
        }
        let resolved = theme::current(window, cx);
        let t = resolved.tokens();
        let (active, mode) = theme::active(cx);
        if let Some(y) = self.restore_scroll.take() {
            self.scroll.set_offset(point(px(0.), px(-y)));
        }
        self.save_state(&active.name, mode, window, cx);
        // Under forced colors the shell draws with the palette, as a page does in the
        // browser's forced colors mode.
        let forced = system::forced_colors(cx).copied();
        let shell = ShellColors::new(t, forced.as_ref());

        let theme_chips = self.themes.iter().map(|candidate| {
            let selected = candidate.name == active.name;
            let candidate = candidate.clone();
            chip(
                ElementId::Name(format!("theme-{}", candidate.name).into()),
                candidate.name.to_string().into(),
                selected,
                &resolved,
                forced.as_ref(),
            )
            .on_click(move |_, _, cx| theme::set_theme(candidate.clone(), cx))
        });
        let mode_chips = [
            (ThemeMode::System, "System"),
            (ThemeMode::Light, "Light"),
            (ThemeMode::Dark, "Dark"),
        ]
        .map(|(value, label)| {
            chip(
                ElementId::Name(format!("mode-{label}").into()),
                label.into(),
                mode == value,
                &resolved,
                forced.as_ref(),
            )
            .on_click(move |_, _, cx| theme::set_mode(value, cx))
        });

        // The reader's preferences: System follows the system's setting; the others
        // simulate one.
        let overrides = system::overrides(cx);
        let contrast_chips = [
            (None, "System"),
            (Some(ContrastPreference::More), "More"),
            (Some(ContrastPreference::Less), "Less"),
        ]
        .map(|(value, label)| {
            setting_chip(
                format!("contrast-{label}"),
                label,
                overrides.contrast == value,
                &resolved,
                forced.as_ref(),
            )
            .on_click(move |_, _, cx| match value {
                Some(contrast) => system::set_contrast(contrast, cx),
                None => system::follow_system_contrast(cx),
            })
        });
        let motion_chips = [
            (None, "System"),
            (Some(true), "Reduce"),
            (Some(false), "No preference"),
        ]
        .map(|(value, label)| {
            setting_chip(
                format!("motion-{label}"),
                label,
                overrides.reduced_motion == value,
                &resolved,
                forced.as_ref(),
            )
            .on_click(move |_, _, cx| match value {
                Some(reduced) => system::set_reduced_motion(reduced, cx),
                None => system::follow_system_reduced_motion(cx),
            })
        });
        let forced_choices: Vec<(Option<Option<SystemColors>>, &'static str)> =
            [(None, "System"), (Some(None), "Off")]
                .into_iter()
                .chain(
                    FORCED_PALETTES
                        .iter()
                        .map(|(_, label, palette)| (Some(Some(palette())), *label)),
                )
                .collect();
        // The text direction pages lay out in, as the app's InternationalizationProvider
        // sets it, so layers (popovers, dialogs, toasts) follow it too.
        let direction = rustryx::i18n::use_direction(cx);
        let rtl = direction.is_rtl();
        let direction_chips = [
            (rustryx::i18n::Direction::Ltr, "LTR"),
            (rustryx::i18n::Direction::Rtl, "RTL"),
        ]
        .map(|(value, label)| {
            chip(
                ElementId::Name(format!("dir-{label}").into()),
                label.into(),
                direction == value,
                &resolved,
                forced.as_ref(),
            )
            .on_click(move |_, _, cx| set_direction(value, cx))
        });
        let forced_chips = forced_choices.into_iter().map(|(value, label)| {
            setting_chip(
                format!("forced-{label}"),
                label,
                overrides.forced_colors == value,
                &resolved,
                forced.as_ref(),
            )
            .on_click(move |_, _, cx| match value {
                Some(palette) => system::set_forced_colors(palette, cx),
                None => system::follow_system_forced_colors(cx),
            })
        });

        let pages = Page::ALL
            .iter()
            .map(|&page| {
                let selected = page == self.page;
                div()
                    .id(ElementId::Name(format!("page-{}", page.title()).into()))
                    .px(t.spacing.s3)
                    .py(t.spacing.s2)
                    .rounded(t.radius.element)
                    .when(selected, |d| {
                        d.bg(shell.selected).text_color(shell.selected_text)
                    })
                    .when(!selected, |d| d.text_color(shell.secondary_text))
                    .hover(|d| d.bg(shell.hover))
                    .cursor_pointer()
                    .child(page.title())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.page != page {
                            this.page = page;
                            this.section = 0;
                            this.scroll.set_offset(point(px(0.), px(0.)));
                            this.push_route(cx);
                        }
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();

        // A page with sections shows one at a time, picked from a row of chips.
        let sections = self.page.sections();
        let section = self.section.min(sections.len().saturating_sub(1));
        let page_body = match sections.get(section) {
            Some((_, render)) => div()
                .flex()
                .flex_col()
                .gap(t.spacing.s6)
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .when(rtl, |d| d.flex_row_reverse())
                        .gap(t.spacing.s2)
                        .children(sections.iter().enumerate().map(|(i, (title, _))| {
                            chip(
                                ElementId::Name(format!("section-{title}").into()),
                                (*title).into(),
                                i == section,
                                &resolved,
                                forced.as_ref(),
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.section = i;
                                    this.scroll.set_offset(point(px(0.), px(0.)));
                                    this.push_route(cx);
                                    cx.notify();
                                },
                            ))
                        })),
                )
                .child(render(window, cx))
                .into_any_element(),
            None => self.page.render(&resolved, window, cx),
        };

        // Right to left the whole shell mirrors, as a page with `dir="rtl"` does: the
        // toolbar's and the section picker's rows start on the right, and the page list
        // moves to the right edge.
        div()
            .size_full()
            // Right to left, every scroller's vertical bar runs on the left (R17), and text
            // starts on the right, as CSS's default `text-align: start` does there.
            .when(direction.is_rtl(), |d| {
                d.text_direction(gpui::TextDirection::Rtl).text_right()
            })
            .flex()
            .flex_col()
            .bg(shell.body)
            .text_color(shell.text)
            .font_stack(&t.font.family.body)
            .text_style(&t.text.body)
            .child(
                div()
                    // The shell paints forced colors itself (ShellColors), as a browser
                    // forces a page; the page below is forced by GPUI (fork patch R25).
                    .forced_color_adjust_none()
                    .flex()
                    .flex_wrap()
                    .when(rtl, |d| d.flex_row_reverse())
                    .items_center()
                    .gap(t.spacing.s2)
                    .px(t.spacing.s4)
                    .py(t.spacing.s3)
                    .border_b_1()
                    .border_color(shell.border)
                    .bg(shell.surface)
                    .child(div().text_style(&t.text.label).child("Theme"))
                    .children(theme_chips)
                    .child(div().w(px(16.)))
                    .child(div().text_style(&t.text.label).child("Mode"))
                    .children(mode_chips)
                    .child(div().w(px(16.)))
                    .child(div().text_style(&t.text.label).child("Contrast"))
                    .children(contrast_chips)
                    .child(div().w(px(16.)))
                    .child(div().text_style(&t.text.label).child("Motion"))
                    .children(motion_chips)
                    .child(div().w(px(16.)))
                    .child(div().text_style(&t.text.label).child("Forced colors"))
                    .children(forced_chips)
                    .child(div().w(px(16.)))
                    .child(div().text_style(&t.text.label).child("Direction"))
                    .children(direction_chips),
            )
            .child(
                div()
                    .flex()
                    .when(rtl, |d| d.flex_row_reverse())
                    .flex_1()
                    .min_h_0()
                    .child(
                        // The page list scrolls when the window is too short for it.
                        div()
                            .id("pages")
                            .forced_color_adjust_none()
                            .w(px(200.))
                            .flex_none()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(t.spacing.s1)
                            .p(t.spacing.s3)
                            .map(|d| if rtl { d.border_l_1() } else { d.border_r_1() })
                            .border_color(shell.border)
                            .bg(shell.surface)
                            .children(pages),
                    )
                    .child(
                        div()
                            .id("page")
                            .track_scroll(&self.scroll)
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .p(t.spacing.s8)
                            // The page's scroller, for windowed lists on it.
                            // And its text can be selected and copied, as a page's in a
                            // browser.
                            .child(rustryx::primitives::provide(
                                rustryx::primitives::ScrollHost(self.scroll.clone()),
                                rustryx::components::selectable::SelectableText::new(
                                    "gallery-text",
                                )
                                .child(page_body),
                            )),
                    ),
            )
            // Toasts shown from any page.
            .child(rustryx::components::overlay::ToastViewport::new())
    }
}

/// The shell's colors: the theme's, or under forced colors the palette's, as the
/// browser forces a page's (backgrounds `Canvas`, text and borders `CanvasText`, the
/// selected item `Highlight` and `HighlightText`, no hover tint).
#[derive(Clone, Copy)]
struct ShellColors {
    body: Hsla,
    surface: Hsla,
    text: Hsla,
    secondary_text: Hsla,
    border: Hsla,
    selected: Hsla,
    selected_text: Hsla,
    hover: Hsla,
}

impl ShellColors {
    fn new(t: &rustryx::theme::Tokens, forced: Option<&SystemColors>) -> Self {
        match forced {
            Some(colors) => ShellColors {
                body: colors.canvas,
                surface: colors.canvas,
                text: colors.canvas_text,
                secondary_text: colors.canvas_text,
                border: colors.canvas_text,
                selected: colors.highlight,
                selected_text: colors.highlight_text,
                hover: colors.forced_background(t.color.overlay_hover),
            },
            None => ShellColors {
                body: t.color.background_body,
                surface: t.color.background_surface,
                text: t.color.text_primary,
                secondary_text: t.color.text_secondary,
                border: t.color.border,
                selected: t.color.background_muted,
                selected_text: t.color.text_primary,
                hover: t.color.overlay_hover,
            },
        }
    }
}

/// A toolbar chip. Under forced colors it draws as the browser draws a button there: a
/// selected chip in `Highlight` and `HighlightText`, the others in `ButtonFace` and
/// `ButtonText` with a `ButtonBorder` edge, and no hover tint.
fn chip(
    id: ElementId,
    label: SharedString,
    selected: bool,
    theme: &ResolvedTheme,
    forced: Option<&SystemColors>,
) -> gpui::Stateful<gpui::Div> {
    let t = theme.tokens();
    let (bg, fg): (Hsla, Hsla) = match (forced, selected) {
        (Some(colors), true) => (colors.highlight, colors.highlight_text),
        (Some(colors), false) => (colors.button_face, colors.button_text),
        (None, true) => (t.color.accent, t.color.on_accent),
        (None, false) => (t.color.background_muted, t.color.text_primary),
    };
    let hover_bg = match forced {
        Some(_) => bg,
        None => rustryx::theme::color::composite(bg, t.color.overlay_hover),
    };
    // A button by its label to assistive technology, and so to headless scripts and trees.
    div()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .aria_selected(selected)
        .px(t.spacing.s3)
        .h(t.size.element_sm)
        .flex()
        .items_center()
        .rounded(t.radius.full)
        .bg(bg)
        .when_some(forced.filter(|_| !selected), |d, colors| {
            d.border_1().border_color(colors.button_border)
        })
        .text_color(fg)
        .text_style(&t.text.label)
        .cursor_pointer()
        .hover(move |d| d.bg(hover_bg))
        .child(label)
}

/// A toolbar chip for a reader setting, found by tests as `setting-<id>`.
fn setting_chip(
    id: String,
    label: &'static str,
    selected: bool,
    theme: &ResolvedTheme,
    forced: Option<&SystemColors>,
) -> gpui::Stateful<gpui::Div> {
    let selector = format!("setting-{id}");
    chip(
        ElementId::Name(id.into()),
        label.into(),
        selected,
        theme,
        forced,
    )
    .debug_selector(move || selector)
}

/// A titled section of a page.
pub fn section(title: &str, theme: &ResolvedTheme, body: impl IntoElement) -> AnyElement {
    let t = theme.tokens();
    div()
        .flex()
        .flex_col()
        .gap(t.spacing.s4)
        .child(
            div()
                .font_stack(&t.font.family.heading)
                .text_style(&t.text.heading_3)
                .child(title.to_string()),
        )
        .child(body)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    fn click(cx: &mut VisualTestContext, id: &str) {
        let bounds = cx
            .debug_bounds(Box::leak(format!("setting-{id}").into_boxed_str()))
            .unwrap_or_else(|| panic!("no chip setting-{id}"));
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_setting_chips_simulate_and_release_each_setting(cx: &mut TestAppContext) {
        cx.update(rustryx::init);
        let (_, cx) = cx.add_window_view(|_, _| Gallery::new(available_themes(), None, None, 0.0));
        cx.run_until_parked();
        let overrides = |cx: &mut VisualTestContext| cx.update(|_, cx| system::overrides(cx));
        assert_eq!(overrides(cx), system::SystemOverrides::default());

        click(cx, "contrast-More");
        assert_eq!(overrides(cx).contrast, Some(ContrastPreference::More));
        click(cx, "contrast-Less");
        assert_eq!(
            cx.update(|_, cx| system::prefers_contrast(cx)),
            ContrastPreference::Less
        );
        click(cx, "contrast-System");
        assert_eq!(overrides(cx).contrast, None);

        click(cx, "motion-Reduce");
        assert!(cx.update(|_, cx| system::prefers_reduced_motion(cx)));
        assert!(cx.update(|_, cx| cx.reduce_motion()), "GPUI's flag follows");
        click(cx, "motion-No preference");
        assert_eq!(overrides(cx).reduced_motion, Some(false));
        click(cx, "motion-System");
        assert_eq!(overrides(cx).reduced_motion, None);

        click(cx, "forced-Night sky");
        assert_eq!(
            cx.update(|_, cx| system::forced_colors(cx).copied()),
            Some(SystemColors::night_sky())
        );
        // A simulated contrast theme implies the contrast it has.
        assert_eq!(
            cx.update(|_, cx| system::prefers_contrast(cx)),
            ContrastPreference::More
        );
        click(cx, "forced-Desert");
        assert_eq!(
            overrides(cx).forced_colors,
            Some(Some(SystemColors::desert()))
        );
        click(cx, "forced-Off");
        assert_eq!(overrides(cx).forced_colors, Some(None));
        assert!(cx.update(|_, cx| system::forced_colors(cx).is_none()));
        click(cx, "forced-System");
        assert_eq!(overrides(cx), system::SystemOverrides::default());
    }

    #[gpui::test]
    fn the_start_state_reads_contrast_motion_and_forced_colors(cx: &mut TestAppContext) {
        cx.update(|cx| {
            rustryx::init(cx);
            apply_accessibility_start(Some("more"), Some("reduce"), Some("aquatic"), cx);
            let overrides = system::overrides(cx);
            assert_eq!(overrides.contrast, Some(ContrastPreference::More));
            assert_eq!(overrides.reduced_motion, Some(true));
            assert_eq!(overrides.forced_colors, Some(Some(SystemColors::aquatic())));
            apply_accessibility_start(Some("less"), Some("no-preference"), Some("off"), cx);
            let overrides = system::overrides(cx);
            assert_eq!(overrides.contrast, Some(ContrastPreference::Less));
            assert_eq!(overrides.reduced_motion, Some(false));
            assert_eq!(overrides.forced_colors, Some(None));
            apply_accessibility_start(None, None, Some("on"), cx);
            assert_eq!(
                system::forced_colors(cx).copied(),
                Some(SystemColors::night_sky())
            );
        });
        cx.update(|cx| {
            // Nothing set, or "system": the system holds.
            system::follow_system_contrast(cx);
            apply_accessibility_start(Some("system"), Some("system"), None, cx);
            assert_eq!(system::overrides(cx).contrast, None);
        });
    }
}
