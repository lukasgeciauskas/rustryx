//! NavIcon, upstream `NavIcon/` (component spec `NavIcon.spec.md`): a circular accent
//! badge around an icon, for navigation headers. Display only: no role, name or stop.

use gpui::{
    AnyElement, App, IntoElement, ParentElement, Refineable, RenderOnce, StyleRefinement, Styled,
    Window, div,
};
use rustryx_theme::current;

use crate::icon::{Icon, IconColor, IconDefaultSize, IconSize, IconSource};

/// A navigation item's icon, upstream `icon: ReactNode | IconType`: a built-in name or
/// an [`IconSource`] drawn as an Icon at the item's size and color, or any element
/// (an app's own icon component), drawn as given with the item's icon size as its
/// default ([`IconDefaultSize`]) and the item's icon color as its text color.
pub enum NavItemIcon {
    /// A built-in name or an SVG path (upstream `IconType`).
    Source(IconSource),
    /// Any element (upstream `ReactNode`).
    Element(AnyElement),
}

impl NavItemIcon {
    /// An element as the icon, upstream's `ReactNode` form.
    pub fn element(icon: impl IntoElement) -> Self {
        NavItemIcon::Element(icon.into_any_element())
    }

    /// Draws the icon at `size` in `color`.
    pub(crate) fn render(
        self,
        size: IconSize,
        color: IconColor,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        match self {
            NavItemIcon::Source(source) => {
                Icon::new(source).size(size).color(color).into_any_element()
            }
            NavItemIcon::Element(element) => {
                let mut wrap = div().flex().flex_none().items_center().justify_center();
                if let Some(c) = color.token(current(window, cx).tokens()) {
                    wrap = wrap.text_color(c);
                }
                wrap.child(rustryx_primitives::provide(IconDefaultSize(size), element))
                    .into_any_element()
            }
        }
    }
}

impl From<&'static str> for NavItemIcon {
    fn from(name: &'static str) -> Self {
        NavItemIcon::Source(name.into())
    }
}

impl From<IconSource> for NavItemIcon {
    fn from(source: IconSource) -> Self {
        NavItemIcon::Source(source)
    }
}

impl From<AnyElement> for NavItemIcon {
    fn from(element: AnyElement) -> Self {
        NavItemIcon::Element(element)
    }
}

impl From<Icon> for NavItemIcon {
    fn from(icon: Icon) -> Self {
        NavItemIcon::Element(icon.into_any_element())
    }
}

impl From<gpui::Svg> for NavItemIcon {
    fn from(svg: gpui::Svg) -> Self {
        NavItemIcon::Element(svg.into_any_element())
    }
}

impl From<gpui::Img> for NavItemIcon {
    fn from(img: gpui::Img) -> Self {
        NavItemIcon::Element(img.into_any_element())
    }
}

/// Upstream `NavIcon`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct NavIcon {
    icon: AnyElement,
    style: StyleRefinement,
}

impl NavIcon {
    /// Upstream `icon`: a built-in name, an [`IconSource`] or any element
    /// ([`NavItemIcon`]), drawn on the accent color.
    pub fn new(icon: impl Into<NavItemIcon>) -> Self {
        NavIcon {
            icon: match icon.into() {
                NavItemIcon::Source(source) => Icon::new(source)
                    .size(IconSize::Sm)
                    .color(IconColor::Inherit)
                    .into_any_element(),
                NavItemIcon::Element(element) => {
                    rustryx_primitives::provide(IconDefaultSize(IconSize::Sm), element)
                        .into_any_element()
                }
            },
            style: StyleRefinement::default(),
        }
    }

    /// Upstream `icon` as an element.
    pub fn element(icon: impl IntoElement) -> Self {
        NavIcon {
            icon: icon.into_any_element(),
            style: StyleRefinement::default(),
        }
    }
}

impl Styled for NavIcon {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for NavIcon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let size = t.size.element_md;
        let mut el = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(size)
            .rounded_full()
            .bg(t.color.accent)
            .text_color(t.color.on_accent);
        theme.refine(el.style(), "nav-icon", &[], None);
        el.style().refine(&self.style);
        el.child(self.icon)
    }
}
