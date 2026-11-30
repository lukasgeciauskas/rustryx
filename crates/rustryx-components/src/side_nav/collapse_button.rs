//! SideNavCollapseButton, upstream `SideNav/SideNavCollapseButton.tsx`: the ghost
//! icon button that collapses and expands the rail. Inside a SideNav it reads the
//! nav's state; outside, it takes the same controlled config the SideNav gets.

use std::rc::Rc;

use gpui::{
    AnyElement, App, IntoElement, RenderOnce, SharedString, Styled, Window, div, prelude::*,
};
use rustryx_i18n::{current as i18n, use_direction};
use rustryx_primitives::{ElementSize, resolve_size, use_context};

use super::{SideNavCollapse, SideNavCollapseConfig};
use crate::button::{ButtonVariant, IconButton};
use crate::icon::{Icon, IconColor, IconSize};

/// Upstream `SideNavCollapseButton`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct SideNavCollapseButton {
    collapsible: Option<SideNavCollapseConfig>,
    label: Option<SharedString>,
    size: Option<ElementSize>,
    content: Option<AnyElement>,
}

impl Default for SideNavCollapseButton {
    fn default() -> Self {
        Self::new()
    }
}

impl SideNavCollapseButton {
    /// A button that collapses the nearest SideNav, with the catalog's labels.
    pub fn new() -> Self {
        SideNavCollapseButton {
            collapsible: None,
            label: None,
            size: None,
            content: None,
        }
    }

    /// Upstream `collapsible`: the controlled config, for a button outside the SideNav.
    pub fn collapsible(mut self, config: SideNavCollapseConfig) -> Self {
        self.collapsible = Some(config);
        self
    }

    /// Upstream `label`: the button's name.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Upstream `size`: from the container (small in a SideNav footer), else medium.
    pub fn size(mut self, size: ElementSize) -> Self {
        self.size = Some(size);
        self
    }

    /// Upstream `children`: replaces the chevron.
    pub fn content(mut self, content: impl IntoElement) -> Self {
        self.content = Some(content.into_any_element());
        self
    }
}

impl RenderOnce for SideNavCollapseButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let i18n = i18n(cx);
        let rtl = use_direction(cx).is_rtl();
        let state = match &self.collapsible {
            Some(config) => {
                let collapsed = config.is_collapsed.unwrap_or(false);
                let report = config.on_collapsed_change.clone();
                SideNavCollapse {
                    labels: 1.,
                    collapsed,
                    collapsible: true,
                    toggle: Rc::new(move |window, cx| {
                        if let Some(f) = &report {
                            f(!collapsed, window, cx);
                        }
                    }),
                }
            }
            None => use_context::<SideNavCollapse>(cx).unwrap_or_else(SideNavCollapse::expanded),
        };
        if !state.collapsible {
            return div().into_any_element();
        }
        let size = resolve_size(self.size, ElementSize::Md, cx);
        let label = self.label.unwrap_or_else(|| {
            if state.collapsed {
                i18n.t("@astryx.sideNavCollapseButton.expandSidebar")
            } else {
                i18n.t("@astryx.sideNavCollapseButton.collapseSidebar")
            }
        });
        // The chevron points toward the start edge, mirrored in RTL, and turns half a turn
        // as the rail collapses, over `--duration-fast` (at once under reduced motion;
        // upstream `chevron`, `chevronCollapsed`, `chevronMirror`).
        let theme = rustryx_theme::current(window, cx);
        let t = theme.tokens();
        let turn = crate::motion::transition(
            "side-nav-collapse-chevron",
            state.collapsed,
            t.duration.fast,
            t.ease.standard,
            window,
            cx,
        );
        let icon = self.content.unwrap_or_else(|| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .when(rtl, |el| el.scale_xy(-1., 1.))
                .child(
                    Icon::new("chevronLeft")
                        .size(IconSize::Sm)
                        .color(IconColor::Inherit)
                        .rotation(std::f32::consts::PI * turn),
                )
                .into_any_element()
        });
        let toggle = state.toggle.clone();
        IconButton::new("side-nav-collapse", label, icon)
            .variant(ButtonVariant::Ghost)
            .size(size)
            .on_click(move |_, window, cx| toggle(window, cx))
            .into_any_element()
    }
}
