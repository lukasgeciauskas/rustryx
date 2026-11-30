//! Theme and MediaTheme tests.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{Hsla, IntoElement, ParentElement, RenderOnce, TestAppContext, div, hsla};
use rustryx_theme::{Appearance, ThemeMode};

use super::examples::seeded_theme;
use super::*;
use crate::segmented::tests::host;

type Seen = Rc<RefCell<Vec<(Appearance, Hsla)>>>;

/// Records the theme it draws with: its appearance and accent.
#[derive(IntoElement)]
struct Probe(Seen);

impl RenderOnce for Probe {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let theme = rustryx_theme::current(window, cx);
        self.0
            .borrow_mut()
            .push((theme.appearance, theme.tokens().color.accent));
        div()
    }
}

#[gpui::test]
fn a_theme_provider_draws_its_subtree_with_its_theme_and_mode(cx: &mut TestAppContext) {
    let seen = Seen::default();
    let violet = seeded_theme("violet-test", "#5B3CC4");
    let expected = violet.tokens(Appearance::Dark).color.accent;
    let _cx = host(cx, {
        let seen = seen.clone();
        move || {
            div()
                .child(Probe(seen.clone()))
                .child(theme_provider(violet.clone(), Probe(seen.clone())).mode(ThemeMode::Dark))
                .into_any_element()
        }
    });
    let seen = seen.borrow();
    let (outer, inner) = (seen[seen.len() - 2], seen[seen.len() - 1]);
    assert_eq!(inner, (Appearance::Dark, expected));
    assert_ne!(outer.1, inner.1, "the app's theme keeps its own accent");
}

#[gpui::test]
fn system_mode_keeps_the_surrounding_appearance(cx: &mut TestAppContext) {
    let seen = Seen::default();
    let violet = seeded_theme("violet-test", "#5B3CC4");
    let _cx = host(cx, {
        let seen = seen.clone();
        move || {
            div()
                .child(Probe(seen.clone()))
                .child(theme_provider(violet.clone(), Probe(seen.clone())))
                .into_any_element()
        }
    });
    let seen = seen.borrow();
    assert_eq!(seen[seen.len() - 2].0, seen[seen.len() - 1].0);
}

#[gpui::test]
fn media_theme_takes_the_surface_side(cx: &mut TestAppContext) {
    let seen = Seen::default();
    let _cx = host(cx, {
        let seen = seen.clone();
        move || {
            div()
                .child(media_theme(MediaThemeMode::Dark, Probe(seen.clone())))
                .child(media_theme(MediaThemeMode::Light, Probe(seen.clone())))
                .child(media_theme(MediaThemeMode::Off, Probe(seen.clone())))
                // An unknown surface takes the fallback.
                .child(
                    media_theme(MediaThemeMode::Auto, Probe(seen.clone()))
                        .fallback(Appearance::Light),
                )
                .into_any_element()
        }
    });
    let seen = seen.borrow();
    let last: Vec<Appearance> = seen[seen.len() - 4..].iter().map(|(a, _)| *a).collect();
    assert_eq!(last[0], Appearance::Dark);
    assert_eq!(last[1], Appearance::Light);
    assert_eq!(last[3], Appearance::Light);
}

#[test]
fn auto_picks_the_side_that_reads_or_none() {
    let black = hsla(0., 0., 0., 1.);
    let white = hsla(0., 0., 1., 1.);
    let near_black_text = hsla(0., 0., 0.05, 1.);
    // A dark surface with dark page text: the light on-color reads, so dark side.
    assert_eq!(
        pick_media_mode(hsla(0., 0., 0.1, 1.), Some(near_black_text), white, black),
        Some(Appearance::Dark)
    );
    // A pale surface the page text already reads on: no media context.
    assert_eq!(
        pick_media_mode(hsla(0., 0., 0.9, 1.), Some(near_black_text), white, black),
        None
    );
    // Without the page text, a pale surface takes the light side.
    assert_eq!(
        pick_media_mode(hsla(0., 0., 0.9, 1.), None, white, black),
        Some(Appearance::Light)
    );
}

#[gpui::test]
fn a_themes_component_icons_reach_the_slots(cx: &mut TestAppContext) {
    use rustryx_theme::authoring::define::{
        DefineThemeInput, ThemeComponentIcon, ThemeComponentIconRequest, define_theme,
    };

    use crate::icon::{IconSource, TABLE_ROW_EXPAND, TABLE_SORT_INDICATOR, component_icon};

    let input = DefineThemeInput {
        component_icons: Some(
            [
                (TABLE_SORT_INDICATOR, ThemeComponentIcon::Hidden),
                (
                    TABLE_ROW_EXPAND,
                    ThemeComponentIcon::ByState(
                        [(
                            "expanded",
                            Some(ThemeComponentIconRequest {
                                icon: Some(Some("arrowUp".into())),
                                variant: None,
                                size: None,
                            }),
                        )]
                        .into(),
                    ),
                ),
            ]
            .into(),
        ),
        ..DefineThemeInput::new("slots")
    };
    let theme = define_theme(&input).unwrap();
    cx.update(|cx| {
        apply_component_icons(&theme, cx);
        let fallback = || IconSource::Named("chevronDown".into());
        assert_eq!(
            component_icon(TABLE_SORT_INDICATOR, "none", fallback(), cx),
            None
        );
        assert_eq!(
            component_icon(TABLE_ROW_EXPAND, "expanded", fallback(), cx),
            Some(IconSource::Named("arrowUp".into()))
        );
        // A state the theme does not list keeps the component's own icon.
        assert_eq!(
            component_icon(TABLE_ROW_EXPAND, "collapsed", fallback(), cx),
            Some(fallback())
        );
    });
}

// Upstream's ComponentIconSlotMap: a theme's `code-block-copy` and `timestamp-copy`
// entries reach CodeBlock's and Timestamp's copy buttons.
#[gpui::test]
fn a_themes_copy_slots_reach_codeblock_and_timestamp(cx: &mut TestAppContext) {
    use rustryx_theme::authoring::define::{DefineThemeInput, ThemeComponentIcon, define_theme};

    use crate::icon::{IconSource, TIMESTAMP_COPY, component_icon};

    let input = DefineThemeInput {
        component_icons: Some(
            [
                (
                    crate::code_block::CODE_BLOCK_COPY,
                    ThemeComponentIcon::Icon("checkDouble".into()),
                ),
                (TIMESTAMP_COPY, ThemeComponentIcon::Hidden),
            ]
            .into(),
        ),
        ..DefineThemeInput::new("copy-slots")
    };
    let theme = define_theme(&input).unwrap();
    cx.update(|cx| {
        apply_component_icons(&theme, cx);
        let fallback = || IconSource::Named("copy".into());
        assert_eq!(
            component_icon(crate::code_block::CODE_BLOCK_COPY, "idle", fallback(), cx),
            Some(IconSource::Named("checkDouble".into()))
        );
        assert_eq!(
            component_icon(TIMESTAMP_COPY, "copied", fallback(), cx),
            None
        );
    });
}

#[gpui::test]
fn a_themes_slot_request_carries_its_size_and_variant(cx: &mut TestAppContext) {
    use rustryx_theme::authoring::define::{
        DefineThemeInput, ThemeComponentIcon, ThemeComponentIconRequest, define_theme,
    };

    use crate::icon::{
        IconSize, LIST_REORDER_HANDLE, ResolvedComponentIcon, TABLE_ROW_EXPAND,
        TABLE_SORT_INDICATOR, resolve_component_icon,
    };

    let request = |icon: Option<Option<&str>>, variant: Option<&str>, size: Option<&str>| {
        ThemeComponentIconRequest {
            icon: icon.map(|icon| icon.map(String::from)),
            variant: variant.map(String::from),
            size: size.map(String::from),
        }
    };
    let input = DefineThemeInput {
        icon_variants: Some(vec!["filled".into()]),
        component_icons: Some(
            [
                // A size alone keeps the component's icon.
                (
                    LIST_REORDER_HANDLE,
                    ThemeComponentIcon::Request(request(None, None, Some("lg"))),
                ),
                // Every field, the variant one the theme lists.
                (
                    TABLE_ROW_EXPAND,
                    ThemeComponentIcon::ByState(
                        [(
                            "expanded",
                            Some(request(Some(Some("arrowUp")), Some("filled"), Some("md"))),
                        )]
                        .into(),
                    ),
                ),
                // An unknown icon, an unlisted variant and an unsupported size are left
                // out: the component keeps its own value for each.
                (
                    TABLE_SORT_INDICATOR,
                    ThemeComponentIcon::Request(request(
                        Some(Some("noSuchIcon")),
                        Some("outlined"),
                        Some("xl"),
                    )),
                ),
            ]
            .into(),
        ),
        ..DefineThemeInput::new("sized-slots")
    };
    let theme = define_theme(&input).unwrap();
    cx.update(|cx| {
        apply_component_icons(&theme, cx);
        let grip = || ResolvedComponentIcon::new("drag").size(IconSize::Sm);
        assert_eq!(
            resolve_component_icon(LIST_REORDER_HANDLE, "", grip(), cx),
            ResolvedComponentIcon::new("drag").size(IconSize::Lg)
        );
        let chevron = || ResolvedComponentIcon::new("chevronRight").size(IconSize::Xsm);
        assert_eq!(
            resolve_component_icon(TABLE_ROW_EXPAND, "expanded", chevron(), cx),
            ResolvedComponentIcon::new("arrowUp")
                .size(IconSize::Md)
                .variant("filled")
        );
        assert_eq!(
            resolve_component_icon(TABLE_ROW_EXPAND, "collapsed", chevron(), cx),
            chevron()
        );
        let sort = || ResolvedComponentIcon::new("arrowsUpDown").size(IconSize::Xsm);
        assert_eq!(
            resolve_component_icon(TABLE_SORT_INDICATOR, "none", sort(), cx),
            sort()
        );
    });
}

#[gpui::test]
fn a_shared_name_that_is_no_built_in_meaning_keeps_the_components_icon(cx: &mut TestAppContext) {
    use rustryx_theme::authoring::define::{DefineThemeInput, ThemeComponentIcon, define_theme};

    use crate::icon::{IconSource, TABLE_ROW_EXPAND, TABLE_SORT_INDICATOR, component_icon};

    let input = DefineThemeInput {
        component_icons: Some(
            [
                (
                    TABLE_ROW_EXPAND,
                    ThemeComponentIcon::Icon("chevronDown".into()),
                ),
                // A namespaced key is a component's or a library's, not a shared meaning.
                (
                    TABLE_SORT_INDICATOR,
                    ThemeComponentIcon::Icon("numberInput:stepperDown".into()),
                ),
            ]
            .into(),
        ),
        ..DefineThemeInput::new("named-slots")
    };
    let theme = define_theme(&input).unwrap();
    cx.update(|cx| {
        apply_component_icons(&theme, cx);
        let fallback = || IconSource::Named("arrowUp".into());
        assert_eq!(
            component_icon(TABLE_ROW_EXPAND, "expanded", fallback(), cx),
            Some(IconSource::Named("chevronDown".into()))
        );
        assert_eq!(
            component_icon(TABLE_SORT_INDICATOR, "none", fallback(), cx),
            Some(fallback())
        );
    });
}

/// A reorderable list of two rows, painted with their elements recorded.
struct GripHost;

impl gpui::Render for GripHost {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        use gpui::Styled as _;

        use crate::list::{List, ListItem};
        use crate::reorderable::{ReorderableOptions, create_reorderable};

        let list = List::new("mail")
            .aria_label("Mail")
            .reorderable(create_reorderable(ReorderableOptions::new(|_, _, _| {})))
            .children(
                ["Inbox", "Sent"]
                    .into_iter()
                    .map(|name| ListItem::new(name, name).item_key(name)),
            );
        div()
            .pt(gpui::px(40.))
            .pl(gpui::px(40.))
            .w(gpui::px(360.))
            .child(list)
    }
}

#[gpui::test]
fn dec8_a_themes_grip_size_changes_only_the_icon_centred_on_the_handle(cx: &mut TestAppContext) {
    use gpui::{Bounds, PaintedElement, Pixels, VisualTestContext, px};
    use rustryx_theme::authoring::define::{
        DefineThemeInput, ThemeComponentIcon, ThemeComponentIconRequest, define_theme,
    };

    use crate::icon::LIST_REORDER_HANDLE;

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..4 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    }
    fn painted(cx: &mut VisualTestContext, selector: &str) -> PaintedElement {
        cx.update(|window, _| window.painted_elements().to_vec())
            .into_iter()
            .find(|e| e.selector.as_deref() == Some(selector))
            .unwrap_or_else(|| panic!("{selector} was not painted"))
    }
    fn grip(cx: &mut VisualTestContext) -> Bounds<Pixels> {
        let drag = rustryx_icons::core_icon_path("drag").expect("a core icon");
        let all = cx.update(|window, _| window.painted_elements().to_vec());
        let grips: Vec<_> = all
            .iter()
            .filter(|e| e.kind == "svg" && e.source.as_deref() == Some(drag.as_str()))
            .collect();
        assert_eq!(grips.len(), 2, "one grip in each row");
        grips[0].bounds
    }
    let size = |name: &str| {
        let input = DefineThemeInput {
            component_icons: Some(
                [(
                    LIST_REORDER_HANDLE,
                    ThemeComponentIcon::Request(ThemeComponentIconRequest {
                        size: Some(name.into()),
                        ..ThemeComponentIconRequest::default()
                    }),
                )]
                .into(),
            ),
            ..DefineThemeInput::new(format!("grip-{name}"))
        };
        define_theme(&input).unwrap()
    };

    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_primitives::focus::init(cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| GripHost);
    cx.update(|window, _| {
        window.activate_window();
        window.set_record_painted_elements(true);
    });
    settle(cx);
    let handle = painted(cx, "mail-reorder-Inbox").bounds;
    let row = painted(cx, "Inbox").bounds;
    let own = grip(cx);
    assert_eq!(
        own.size,
        gpui::size(px(16.), px(16.)),
        "drag at the sm size"
    );
    for (name, edge) in [("lg", 24.), ("md", 20.), ("xsm", 12.)] {
        let theme = size(name);
        cx.update(|_, cx| apply_component_icons(&theme, cx));
        settle(cx);
        let sized = grip(cx);
        assert_eq!(
            sized.size,
            gpui::size(px(edge), px(edge)),
            "the {name} size"
        );
        assert_eq!(sized.center(), own.center(), "centred on the grip's box");
        assert_eq!(
            painted(cx, "mail-reorder-Inbox").bounds,
            handle,
            "the handle's target stays"
        );
        assert_eq!(painted(cx, "Inbox").bounds, row, "the row keeps its room");
    }
}
