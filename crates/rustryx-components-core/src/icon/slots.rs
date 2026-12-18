//! A theme's component icons (upstream `ComponentIcon`, `resolveComponentIcon` and
//! `defineTheme({componentIcons})`): a component's themeable icon, named by why it is
//! there (`table-sort-indicator`), which a theme may draw with another icon, at another
//! size or in another variant, or hide, for each of the component's states.
//!
//! ```
//! # use rustryx_components_core::icon::{ComponentIconChoice, ComponentIconRequest, IconSize, LIST_REORDER_HANDLE, TABLE_SORT_INDICATOR, set_component_icon};
//! # fn example(cx: &mut gpui::App) {
//! set_component_icon(TABLE_SORT_INDICATOR, |state| match state {
//!     "none" => ComponentIconChoice::Hidden,
//!     _ => ComponentIconChoice::Fallback,
//! }, cx);
//! set_component_icon(LIST_REORDER_HANDLE, |_| ComponentIconChoice::Request(
//!     ComponentIconRequest { size: Some(IconSize::Md), ..ComponentIconRequest::default() },
//! ), cx);
//! # }
//! ```

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{App, Global, SharedString};

use super::{Icon, IconSize, IconSource};

/// A sortable Table column's indicator; states `ascending`, `descending`
/// and `none`.
pub const TABLE_SORT_INDICATOR: &str = "table-sort-indicator";

/// Row expansion's chevron; states `expanded` and `collapsed`.
pub const TABLE_ROW_EXPAND: &str = "table-row-expand";

/// The grip on a reorderable List row's reorder handle (AST-103 DEC-8); one state. With
/// no entry it is the `drag` icon at the `sm` size. A size changes only the icon,
/// centred on the handle's 1rem box: the handle's target and the room rows keep for it
/// stay the same. Hidden, the handle draws no grip but keeps its name, its place, its
/// target and its drag.
pub const LIST_REORDER_HANDLE: &str = "list-reorder-handle";
/// A Timestamp hover card row's copy button, by whether the copied feedback shows
/// (`copied` or `idle`).
pub const TIMESTAMP_COPY: &str = "timestamp-copy";

/// A theme's partial request for a slot's icon (upstream `ComponentIconRequest`). A field
/// it leaves `None` keeps what the component would otherwise draw: its own icon, variant
/// and size. `size` changes only the icon, never the control around it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentIconRequest {
    /// Another icon (`Some(Some(icon))`), or none (`Some(None)`, upstream `icon: null`).
    pub icon: Option<Option<IconSource>>,
    /// The theme's alternate artwork, such as `filled`.
    pub variant: Option<SharedString>,
    /// The icon's size.
    pub size: Option<IconSize>,
}

/// What a theme draws for a slot in a state.
#[derive(Clone, Debug, PartialEq)]
pub enum ComponentIconChoice {
    /// The component's own icon.
    Fallback,
    /// Another icon (upstream a shared icon name).
    Icon(IconSource),
    /// Nothing.
    Hidden,
    /// A partial request, applied field by field over the component's own icon.
    Request(ComponentIconRequest),
}

/// A slot's icon: what a component draws when the theme maps nothing (upstream
/// `ComponentIconFallback`), and what it draws once the theme's choice applies (upstream
/// `ResolvedComponentIcon`). An unset variant or size leaves it to [`Icon`]: the
/// container's icon size, else `md`.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedComponentIcon {
    /// The icon; `None` draws none.
    pub icon: Option<IconSource>,
    /// The theme's alternate artwork, such as `filled`.
    pub variant: Option<SharedString>,
    /// The icon's size.
    pub size: Option<IconSize>,
}

impl ResolvedComponentIcon {
    /// `icon`, with no variant or size of its own.
    pub fn new(icon: impl Into<IconSource>) -> Self {
        ResolvedComponentIcon {
            icon: Some(icon.into()),
            variant: None,
            size: None,
        }
    }

    /// No icon (upstream a `null` fallback).
    pub fn none() -> Self {
        ResolvedComponentIcon {
            icon: None,
            variant: None,
            size: None,
        }
    }

    /// The icon's own size.
    #[must_use]
    pub fn size(mut self, size: IconSize) -> Self {
        self.size = Some(size);
        self
    }

    /// The icon's own variant.
    #[must_use]
    pub fn variant(mut self, variant: impl Into<SharedString>) -> Self {
        self.variant = Some(variant.into());
        self
    }

    /// The [`Icon`] it draws, decoration in the surrounding text color (upstream
    /// `ComponentIcon` renders it through `Icon`); `None` when it draws none.
    pub fn into_icon(self) -> Option<Icon> {
        let icon = Icon::new(self.icon?);
        let icon = match self.size {
            Some(size) => icon.size(size),
            None => icon,
        };
        Some(match self.variant {
            Some(variant) => icon.variant(variant),
            None => icon,
        })
    }

    /// The theme's `choice` over this icon (upstream `applyComponentIconRequest`): a
    /// field the choice leaves unset keeps this icon's.
    fn apply(self, choice: ComponentIconChoice) -> Self {
        match choice {
            ComponentIconChoice::Fallback => self,
            ComponentIconChoice::Icon(icon) => ResolvedComponentIcon {
                icon: Some(icon),
                ..self
            },
            ComponentIconChoice::Hidden => ResolvedComponentIcon { icon: None, ..self },
            ComponentIconChoice::Request(request) => ResolvedComponentIcon {
                icon: request.icon.unwrap_or(self.icon),
                variant: request.variant.or(self.variant),
                size: request.size.or(self.size),
            },
        }
    }
}

impl From<IconSource> for ResolvedComponentIcon {
    fn from(icon: IconSource) -> Self {
        ResolvedComponentIcon::new(icon)
    }
}

impl From<&'static str> for ResolvedComponentIcon {
    fn from(name: &'static str) -> Self {
        ResolvedComponentIcon::new(name)
    }
}

type SlotFn = Rc<dyn Fn(&str) -> ComponentIconChoice>;

#[derive(Default)]
struct ComponentIcons(HashMap<&'static str, SlotFn>);

impl Global for ComponentIcons {}

/// Gives `slot` the theme's choice, by the component's state.
pub fn set_component_icon(
    slot: &'static str,
    choose: impl Fn(&str) -> ComponentIconChoice + 'static,
    cx: &mut App,
) {
    cx.default_global::<ComponentIcons>()
        .0
        .insert(slot, Rc::new(choose));
    cx.refresh_windows();
}

/// Removes the theme's choice for `slot`.
pub fn clear_component_icon(slot: &'static str, cx: &mut App) {
    if cx
        .try_global::<ComponentIcons>()
        .is_some_and(|i| i.0.contains_key(slot))
    {
        cx.global_mut::<ComponentIcons>().0.remove(slot);
        cx.refresh_windows();
    }
}

/// What a component draws in `slot` and `state` (upstream `resolveComponentIcon`): the
/// theme's choice applied to the component's own `fallback`, field by field.
pub fn resolve_component_icon(
    slot: &str,
    state: &str,
    fallback: impl Into<ResolvedComponentIcon>,
    cx: &App,
) -> ResolvedComponentIcon {
    let choice = cx
        .try_global::<ComponentIcons>()
        .and_then(|i| i.0.get(slot).cloned())
        .map_or(ComponentIconChoice::Fallback, |f| f(state));
    fallback.into().apply(choice)
}

/// The icon a component draws in `slot` and `state`: the theme's, else its
/// `fallback`; `None` when the theme hides it (upstream `useComponentIcon`'s `icon`).
/// [`component_slot_icon`] also takes the theme's size and variant.
pub fn component_icon(
    slot: &str,
    state: &str,
    fallback: IconSource,
    cx: &App,
) -> Option<IconSource> {
    resolve_component_icon(slot, state, fallback, cx).icon
}

/// The [`Icon`] a component draws in `slot` and `state` (upstream `ComponentIcon`): the
/// theme's choice applied to `fallback`, at the resolved size and variant; `None` when
/// it draws none.
pub fn component_slot_icon(
    slot: &str,
    state: &str,
    fallback: impl Into<ResolvedComponentIcon>,
    cx: &App,
) -> Option<Icon> {
    resolve_component_icon(slot, state, fallback, cx).into_icon()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> ResolvedComponentIcon {
        ResolvedComponentIcon::new("drag").size(IconSize::Sm)
    }

    #[gpui::test]
    fn no_entry_keeps_the_components_own_icon_size_and_variant(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            let own = own().variant("filled");
            assert_eq!(
                resolve_component_icon("unset-slot", "", own.clone(), cx),
                own
            );
        });
    }

    #[gpui::test]
    fn a_request_applies_field_by_field(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            // A size alone keeps the component's icon.
            set_component_icon(
                "test-size",
                |_| {
                    ComponentIconChoice::Request(ComponentIconRequest {
                        size: Some(IconSize::Lg),
                        ..ComponentIconRequest::default()
                    })
                },
                cx,
            );
            assert_eq!(
                resolve_component_icon("test-size", "", own(), cx),
                ResolvedComponentIcon::new("drag").size(IconSize::Lg)
            );
            // An icon alone keeps the component's size.
            set_component_icon(
                "test-icon",
                |_| {
                    ComponentIconChoice::Request(ComponentIconRequest {
                        icon: Some(Some("menu".into())),
                        variant: Some("filled".into()),
                        ..ComponentIconRequest::default()
                    })
                },
                cx,
            );
            assert_eq!(
                resolve_component_icon("test-icon", "", own(), cx),
                ResolvedComponentIcon::new("menu")
                    .size(IconSize::Sm)
                    .variant("filled")
            );
            // `icon: null` hides it; `component_slot_icon` then draws nothing.
            set_component_icon(
                "test-hide",
                |_| {
                    ComponentIconChoice::Request(ComponentIconRequest {
                        icon: Some(None),
                        size: Some(IconSize::Lg),
                        ..ComponentIconRequest::default()
                    })
                },
                cx,
            );
            assert_eq!(
                resolve_component_icon("test-hide", "", own(), cx).icon,
                None
            );
            assert!(component_slot_icon("test-hide", "", own(), cx).is_none());
            assert_eq!(component_icon("test-hide", "", "drag".into(), cx), None);
        });
    }

    #[gpui::test]
    fn a_name_or_null_replaces_only_the_icon(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            set_component_icon(
                "test-name",
                |_| ComponentIconChoice::Icon("menu".into()),
                cx,
            );
            assert_eq!(
                resolve_component_icon("test-name", "", own(), cx),
                ResolvedComponentIcon::new("menu").size(IconSize::Sm)
            );
            set_component_icon("test-null", |_| ComponentIconChoice::Hidden, cx);
            assert_eq!(
                resolve_component_icon("test-null", "", own(), cx),
                ResolvedComponentIcon::none().size(IconSize::Sm)
            );
            clear_component_icon("test-name", cx);
            assert_eq!(resolve_component_icon("test-name", "", own(), cx), own());
        });
    }
}
