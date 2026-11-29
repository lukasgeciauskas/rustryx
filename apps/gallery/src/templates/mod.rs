//! Upstream's page templates (`packages/cli/assets/templates/pages`), one module
//! each: whole pages composed from the components, shown one at a time on the
//! gallery's Templates page.
//!
//! Each template draws inside a [`frame`]: a box of a fixed height that stands in for the
//! browser viewport upstream's previews run in. The frame measures its width and provides
//! it as a [`Viewport`], which the templates' media queries read ([`max_width`]).

// The whole placeholder package is generated; the templates draw a part of it, and the
// gallery's asset source serves the files.
#[allow(dead_code)]
pub mod icons;
#[rustfmt::skip]
#[allow(dead_code)]
mod generated {
    pub mod icons;
}

mod ai_chat;
mod ai_chat_landing;
mod blank;
mod canvas_editor;
mod centered_hero;
mod checkout_wizard;
mod classic_gallery;
mod contact_form;
mod course_detail;
mod dashboard;
mod dashboard_alert_rail;
mod dashboard_cohort_funnel;
mod dashboard_comparison;
mod dashboard_composition;
mod dashboard_progress;
mod dashboard_scorecard;
mod detail_page;
mod documentation;
mod documentation_design;
mod documentation_technical;
mod editor;
mod file_explorer;
mod form_two_column;
mod form_wizard;
mod form_wizard_dialog;
mod form_wizard_inline;
mod form_wizard_vertical;
mod gallery_hero;
mod ide;
mod incident_console;
mod kanban_board;
mod kit;
mod library;
mod login;
mod login_card;
mod login_split;
mod login_sso;
mod messaging_shell;
mod mixed_gallery;
mod payment_form;
mod product_detail;
mod product_gallery;
mod settings;
mod settings_dialog;
mod settings_sidebar;
mod shell_nav;
mod shell_side_nav;
mod shell_top_nav;
mod side_gallery;
mod table;
mod table_collapsible;
mod table_comparison;
mod table_filter;
mod table_grouped;
mod table_inbox;
mod table_page;
mod table_tree;
mod theme_showcase;
mod work_item_detail;

use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, Hsla, IntoElement, ObjectFit, ParentElement, Pixels, RenderOnce,
    ScrollHandle, SharedString, StyleRefinement, Styled, Window, canvas, div, img, prelude::*, px,
};
use rustryx::lab::examples::Section;
use rustryx::primitives::{ScrollHost, provide, use_context};
use rustryx::theme::ThemeStyled;

/// A template as a gallery section: its display name, and its page drawn in a [`frame`].
macro_rules! template {
    ($title:literal, $slug:literal, $module:ident) => {
        ($title, |window, cx| {
            frame($slug, $module::page(window, cx), window, cx)
        })
    };
}

/// Every ported template, in upstream's order (by slug), as a gallery section titled
/// with the template's display name.
pub const SECTIONS: &[Section] = &[
    template!("AI Chat Conversation", "ai-chat", ai_chat),
    template!("AI Chat Landing", "ai-chat-landing", ai_chat_landing),
    template!("Blank", "blank", blank),
    template!("Canvas Editor", "canvas-editor", canvas_editor),
    template!("Centered Hero", "centered-hero", centered_hero),
    template!("Checkout Wizard", "checkout-wizard", checkout_wizard),
    template!("Classic Gallery", "classic-gallery", classic_gallery),
    template!("Contact Form", "contact-form", contact_form),
    template!("Course Detail", "course-detail", course_detail),
    template!("Analytics Dashboard", "dashboard", dashboard),
    template!(
        "Service Monitoring Dashboard",
        "dashboard-alert-rail",
        dashboard_alert_rail
    ),
    template!(
        "Funnel & Cohort Dashboard",
        "dashboard-cohort-funnel",
        dashboard_cohort_funnel
    ),
    template!(
        "Data Dashboard",
        "dashboard-comparison",
        dashboard_comparison
    ),
    template!(
        "Portfolio Dashboard",
        "dashboard-composition",
        dashboard_composition
    ),
    template!(
        "Project Status Dashboard",
        "dashboard-progress",
        dashboard_progress
    ),
    template!(
        "Executive Summary Dashboard",
        "dashboard-scorecard",
        dashboard_scorecard
    ),
    template!("Order Detail", "detail-page", detail_page),
    template!("Documentation Catalog", "documentation", documentation),
    template!(
        "Documentation Design",
        "documentation-design",
        documentation_design
    ),
    template!(
        "Documentation Technical",
        "documentation-technical",
        documentation_technical
    ),
    template!("Page Editor", "editor", editor),
    template!("File Explorer", "file-explorer", file_explorer),
    template!("Two-column Form", "form-two-column", form_two_column),
    template!("Form Wizard", "form-wizard", form_wizard),
    template!("Dialog Wizard", "form-wizard-dialog", form_wizard_dialog),
    template!("Inline Wizard", "form-wizard-inline", form_wizard_inline),
    template!(
        "Vertical Wizard",
        "form-wizard-vertical",
        form_wizard_vertical
    ),
    template!("Gallery Hero", "gallery-hero", gallery_hero),
    template!("IDE", "ide", ide),
    template!("Incident Console", "incident-console", incident_console),
    template!("Kanban Board", "kanban-board", kanban_board),
    template!("Card Grid", "library", library),
    template!("Basic Login", "login", login),
    template!("Login Card", "login-card", login_card),
    template!("Login Split", "login-split", login_split),
    template!("Login SSO", "login-sso", login_sso),
    template!("Messaging Shell", "messaging-shell", messaging_shell),
    template!("Mixed Gallery", "mixed-gallery", mixed_gallery),
    template!("Checkout Form", "payment-form", payment_form),
    template!("Product Detail", "product-detail", product_detail),
    template!("Product Gallery", "product-gallery", product_gallery),
    template!("Settings Form", "settings", settings),
    template!("Settings Dialog", "settings-dialog", settings_dialog),
    template!("Settings Panels", "settings-sidebar", settings_sidebar),
    template!("Shell Nav", "shell-nav", shell_nav),
    template!("Side Nav", "shell-side-nav", shell_side_nav),
    template!("Top Nav", "shell-top-nav", shell_top_nav),
    template!("Side Gallery", "side-gallery", side_gallery),
    template!("Simple Table", "table", table),
    template!("Collapsible Table", "table-collapsible", table_collapsible),
    template!("Comparison Table", "table-comparison", table_comparison),
    template!("Filterable Table", "table-filter", table_filter),
    template!("Grouped Table", "table-grouped", table_grouped),
    template!("Inbox Table", "table-inbox", table_inbox),
    template!("Searchable Table", "table-page", table_page),
    template!("Tree Table", "table-tree", table_tree),
    ("Theme Showcase", theme_showcase::section),
    template!("Work Item Detail", "work-item-detail", work_item_detail),
];

/// The Templates page before any template is ported.
pub fn render(_window: &mut Window, _cx: &mut App) -> AnyElement {
    div().child("No templates yet.").into_any_element()
}

/// The height of the box a template draws in, a laptop browser's viewport.
const FRAME_HEIGHT: f32 = 760.;

/// The size of the viewport a template draws in: its frame's width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    /// The frame's width in pixels.
    pub width: f32,
    /// The frame's height in pixels.
    pub height: f32,
}

/// The template's viewport width; the gallery's page width before the frame is measured.
pub fn viewport_width(cx: &App) -> f32 {
    use_context::<Viewport>(cx).map_or(1016., |v| v.width)
}

/// The template's viewport height (upstream `100dvh`): the frame's.
pub fn viewport_height(cx: &App) -> f32 {
    use_context::<Viewport>(cx).map_or(FRAME_HEIGHT, |v| v.height)
}

/// Upstream `useMediaQuery('(max-width: <width>px)')`: whether the viewport is at most
/// `width` wide.
pub fn max_width(width: f32, cx: &App) -> bool {
    viewport_width(cx) <= width
}

/// Draws a template page in a viewport-sized box, measuring its width for [`Viewport`].
pub fn frame(
    slug: &'static str,
    page: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = rustryx::theme::current(window, cx);
    let t = theme.tokens();
    let (measured, probe) = container_width(
        ElementId::Name(format!("template-frame-{slug}").into()),
        window,
        cx,
    );
    let width = measured.unwrap_or(1016.);
    let scroll = window
        .use_keyed_state(
            ElementId::Name(format!("template-{slug}-scroll").into()),
            cx,
            |_, _| ScrollHandle::new(),
        )
        .read(cx)
        .clone();
    div()
        .id(ElementId::Name(format!("template-{slug}").into()))
        .relative()
        .w_full()
        .h(px(FRAME_HEIGHT))
        .flex()
        .flex_col()
        .overflow_hidden()
        .border_1()
        .border_color(t.color.border)
        .rounded(t.radius.container)
        .bg(t.color.background_body)
        .text_color(t.color.text_primary)
        .font_stack(&t.font.family.body)
        .text_style(&t.text.body)
        .child(probe)
        // The viewport scrolls a page taller than itself, as a browser does; a page that
        // fills it (a Layout) scrolls its own regions instead.
        .child(
            div()
                .id(ElementId::Name(format!("template-{slug}-viewport").into()))
                .track_scroll(&scroll)
                .size_full()
                .overflow_y_scroll()
                .child(provide(
                    ScrollHost(scroll.clone()),
                    provide(
                        Viewport {
                            width,
                            height: FRAME_HEIGHT,
                        },
                        div().size_full().flex().flex_col().child(page),
                    ),
                )),
        )
        .into_any_element()
}

/// Upstream's container queries (`@container (max-width: ..)`): the width of a box, measured
/// by the returned probe, which the box draws over itself (the box must be `relative()`).
/// `None` before the first frame measured it.
pub fn container_width(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> (Option<f32>, AnyElement) {
    let measured = window.use_keyed_state(id, cx, |_, _| None::<Pixels>);
    let width = measured.read(cx).map(f32::from);
    let probe = canvas(
        move |bounds, window, cx| {
            if *measured.read(cx) != Some(bounds.size.width) {
                measured.update(cx, |w, _| *w = Some(bounds.size.width));
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element();
    (width, probe)
}

/// A page as tall as its content (upstream `height="auto"`), scrolled as a browser scrolls
/// a document: the frame gives a page its height, so a taller one scrolls here.
pub fn scrolling_page(
    id: &'static str,
    page: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let scroll = window
        .use_keyed_state(
            ElementId::Name(format!("{id}-page-scroll").into()),
            cx,
            |_, _| ScrollHandle::new(),
        )
        .read(cx)
        .clone();
    div()
        .id(ElementId::Name(format!("{id}-page").into()))
        .size_full()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .child(div().w_full().flex_shrink_0().child(page))
        .into_any_element()
}

/// Upstream `setTimeout(f, ms)`: runs `f` after `ms` milliseconds.
pub fn after(
    ms: u64,
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    let timer = cx.background_executor().timer(Duration::from_millis(ms));
    window
        .spawn(cx, async move |cx| {
            timer.await;
            cx.update(f).ok();
        })
        .detach();
}

/// An `<img>` of upstream's template photos (`/template-assets/<name>`), covering its box.
///
/// The photos (120 MB of PNGs in upstream's docs site) are not bundled, so the image
/// draws from the `template-assets/<name>` asset when an app serves one, and otherwise
/// as a muted placeholder that names what the photo shows.
#[derive(IntoElement)]
pub struct TemplateImage {
    src: &'static str,
    alt: SharedString,
    fit: ObjectFit,
    style: StyleRefinement,
}

impl TemplateImage {
    /// The photo `/template-assets/<src>` with its alternative text.
    pub fn new(src: &'static str, alt: impl Into<SharedString>) -> Self {
        TemplateImage {
            src,
            alt: alt.into(),
            fit: ObjectFit::Cover,
            style: StyleRefinement::default(),
        }
    }
}

impl Styled for TemplateImage {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for TemplateImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = rustryx::theme::current(window, cx);
        let t = theme.tokens();
        let (bg, fg): (Hsla, Hsla) = (t.color.background_gray, t.color.text_secondary);
        let label = t.text.supporting;
        let alt = self.alt.clone();
        // The placeholder keeps the image's corners: GPUI clips to a rectangle only.
        let radii = self.style.corner_radii.clone();
        let mut el = img(SharedString::from(format!("template-assets/{}", self.src)))
            .object_fit(self.fit)
            .size_full()
            .with_fallback(move || {
                let mut placeholder = div();
                placeholder.style().corner_radii = radii.clone();
                placeholder
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(12.))
                    .bg(bg)
                    .text_color(fg)
                    .text_style(&label)
                    .text_center()
                    // A block of the box's width, so a long name wraps instead of
                    // overflowing a narrow image.
                    .child(div().w_full().child(alt.clone()))
                    .into_any_element()
            });
        el.style().refine(&self.style);
        el
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div};

    use super::SECTIONS;

    struct SectionView(usize);

    impl Render for SectionView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child((SECTIONS[self.0].1)(window, cx))
        }
    }

    /// Every template renders, and renders again after its first frame measured the frame,
    /// without panicking.
    #[gpui::test]
    fn every_template_renders(cx: &mut TestAppContext) {
        cx.update(rustryx::init);
        for i in 0..SECTIONS.len() {
            let (_, cx) = cx.add_window_view(move |_, _| SectionView(i));
            cx.run_until_parked();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    }
}
