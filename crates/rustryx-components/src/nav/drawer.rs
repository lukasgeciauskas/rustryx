//! What every row in AppShell's mobile drawer shares: upstream
//! `useCloseMobileDrawerOnActivate` (a row's activation closes the drawer) and
//! `navItemStyles` (the drawer row's look).

use rustryx_i18n::LogicalStyled;
use std::rc::Rc;

use rustryx_primitives::{ElementSize, use_context};
use rustryx_theme::{ThemeStyled, Tokens};

use crate::app_shell::AppShellMobile;
use gpui::{App, Div, FontWeight, Modifiers, ParentElement, Stateful, Styled, Window};

type Action = Rc<dyn Fn(&mut Window, &mut App)>;

/// The AppShell drawer's close (upstream `closeMobileNav`), read while rendering a row;
/// None outside an AppShell.
pub(crate) fn drawer_close(cx: &App) -> Option<Action> {
    use_context::<AppShellMobile>(cx).map(|shell| {
        let set = shell.set_open.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| set(false, window, cx)) as Action
    })
}

/// Upstream `isModifiedClick`: Ctrl, Cmd, Shift or Alt held.
pub(crate) fn is_modified(modifiers: &Modifiers) -> bool {
    modifiers.control || modifiers.platform || modifiers.shift || modifiers.alt
}

/// Upstream `useCloseMobileDrawerOnActivate`, after a row's own activation: the drawer
/// closes, except after a modified click on a link, which leaves it open for the next.
pub(crate) fn close_drawer_after(
    close: &Option<Action>,
    is_link: bool,
    modifiers: &Modifiers,
    window: &mut Window,
    cx: &mut App,
) {
    if is_link && is_modified(modifiers) {
        return;
    }
    if let Some(close) = close {
        close(window, cx);
    }
}

/// Upstream `navItemStyles`: a full-width row of the drawer, by size, selected and
/// disabled.
pub(crate) fn nav_item_row(
    el: Stateful<Div>,
    t: &Tokens,
    size: ElementSize,
    selected: bool,
    disabled: bool,
    dir: rustryx_i18n::Direction,
) -> Stateful<Div> {
    // The Highlight fill goes in a layer (see `crate::status::forced_fill`); `forced_bg`
    // paints only while forced colors are on, so the layer is harmless otherwise.
    let forced_highlight = true;
    let (min_h, pad) = match size {
        ElementSize::Sm => (t.size.element_sm, t.spacing.s1),
        ElementSize::Md => (t.size.element_md, t.spacing.s2),
        ElementSize::Lg => (t.size.element_lg, t.spacing.s2),
    };
    let mut el = el
        .flex_row_logical(dir)
        .items_center()
        .gap(t.spacing.s2)
        .w_full()
        .min_h(min_h)
        .px(pad)
        .rounded(t.radius.element)
        .font_stack(&t.font.family.body)
        .text_style(&t.text.label)
        .font_weight(FontWeight::NORMAL)
        .text_color(t.color.text_primary);
    if selected {
        // Forced colors mark the current page with Highlight and HighlightText, without
        // opting out (a Badge in the row keeps its own forced colors).
        el = el
            .bg(t.color.neutral)
            .forced_text_color(gpui::SystemColor::HighlightText)
            .font_weight(FontWeight::MEDIUM)
            .relative()
            .children(forced_highlight.then(|| {
                gpui::div()
                    .absolute()
                    .inset_0()
                    .rounded(t.radius.element)
                    .forced_color_adjust_none()
                    .forced_bg(gpui::SystemColor::Highlight)
            }));
    }
    if disabled {
        el = el.text_color(t.color.text_disabled);
    }
    el
}
