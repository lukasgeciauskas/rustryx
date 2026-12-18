//! ListItem, upstream `List/ListItem.tsx`: one row of a List, on Item.
//!
//! - Inside a List it takes the list's density, dividers (a rule under every
//!   row but the last, square corners), marker and edge treatment (FR2);
//!   outside one, balanced density, no dividers, no marker (FR3).
//! - Markers sit on the label's first line: a dot, a ring or a number in the
//!   list's shared number column; a task row shows a read-only checkbox
//!   (FR4).
//! - Under a finger an interactive row's hit target reaches 44px where its
//!   neighbors leave room (List FR10).
//! - A row menu (List FR13) opens on the row's context request; a row with
//!   no focusable part of its own shows a "More actions" button as its
//!   keyboard path to the menu.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, IntoElement, ParentElement, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, div, prelude::*, px, relative,
};
use rustryx_i18n::{LogicalStyled, current as i18n, use_direction};
use rustryx_primitives::use_context;
use rustryx_theme::current;

use super::list::{ListContext, ListEdge, ListMarker, ListRow, ListStyle, counter_text, row_inset};
use crate::choice::CheckboxInput;
use crate::container_reveal::{
    ContainerRevealOptions, ContentRevealOptions, RevealState, UseContainerRevealOptions,
    use_container_reveal,
};
use crate::indicator::ChoiceSize;
use crate::item::{Item, ItemAlign, ItemDensity};
use crate::overlay::MenuEntry;
use crate::reorderable::session::{self as reorder, Registration, RowRoom};
use crate::reorderable::{HandlePlacement, ItemKey, ReorderHandleSizes};
use crate::swipe::{
    ItemSwipeActions, ItemSwipeBehavior, Swipe, SwipeHost, SwipeId, swipe_with_item_key,
};

type ClickFn = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type ActivateFn = Rc<dyn Fn(&mut Window, &mut App)>;

/// One row of a List, upstream `ListItem`.
///
/// ```
/// # use rustryx_components_core::list::ListItem;
/// # fn open_profile() {}
/// # fn example() -> impl gpui::IntoElement {
/// ListItem::new("profile", "Profile").on_click(|_, _, _| open_profile())
/// # }
/// ```
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct ListItem {
    id: ElementId,
    label: AnyElement,
    label_text: Option<SharedString>,
    description: Option<AnyElement>,
    description_text: bool,
    /// The description's text, for the dragged row's place.
    description_string: Option<SharedString>,
    start_content: Option<AnyElement>,
    end_content: Option<AnyElement>,
    on_click: Option<ClickFn>,
    delegate: Option<(FocusHandle, ActivateFn)>,
    href: Option<SharedString>,
    target: Option<SharedString>,
    align: ItemAlign,
    disabled: bool,
    selected: bool,
    item_key: Option<ItemKey>,
    reorder_label: Option<SharedString>,
    reorder_tooltip: Option<SharedString>,
    menu: Option<Vec<MenuEntry>>,
    swipe: Option<Rc<SwipeHost>>,
    swipe_actions: Option<ItemSwipeActions>,
    swipe_behavior: Option<ItemSwipeBehavior>,
    style: StyleRefinement,
}

impl ListItem {
    /// Upstream `label` as text, which truncates to one line.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        let label: SharedString = label.into();
        let mut item = Self::new_element(id, label.clone());
        item.label_text = Some(label);
        item
    }

    /// Upstream `label` as any element, drawn as given.
    pub fn new_element(id: impl Into<ElementId>, label: impl IntoElement) -> Self {
        ListItem {
            id: id.into(),
            label: label.into_any_element(),
            label_text: None,
            description: None,
            description_text: false,
            description_string: None,
            start_content: None,
            end_content: None,
            on_click: None,
            delegate: None,
            href: None,
            target: None,
            align: ItemAlign::Center,
            disabled: false,
            selected: false,
            item_key: None,
            reorder_label: None,
            reorder_tooltip: None,
            menu: None,
            swipe: None,
            swipe_actions: None,
            swipe_behavior: None,
            style: StyleRefinement::default(),
        }
    }

    /// Upstream `swipe`: the row's swipe actions (see [`Item::swipe`]), handed to its
    /// Item with only the row's `item_key` added, which each action's `on_activate`
    /// receives. The same value and key hand the row the same value.
    pub fn swipe<Id: SwipeId>(mut self, swipe: Swipe<Id>) -> Self {
        self.swipe = Some(swipe.host);
        self
    }

    /// Deprecated upstream `swipeActions`, passed to the Item unchanged.
    pub fn swipe_actions(mut self, actions: ItemSwipeActions) -> Self {
        self.swipe_actions = Some(actions);
        self
    }

    /// Deprecated upstream `swipeBehavior`, passed to the Item unchanged.
    pub fn swipe_behavior(mut self, behavior: ItemSwipeBehavior) -> Self {
        self.swipe_behavior = Some(behavior);
        self
    }

    rustryx_primitives::setters! {
        /// Upstream `align`: how start and end content sit against the text.
        align: ItemAlign,
        /// Upstream `isDisabled`: an interactive row stays reachable but
        /// never activates.
        !disabled,
        /// Upstream `isSelected`: the selected tint, and `aria-current` on
        /// an interactive row.
        !selected,
        /// Upstream `href`: the row is a link through the link handler.
        ?href: SharedString,
        /// Upstream `target`, with `href`.
        ?target: SharedString,
    }

    /// Upstream `itemKey`: the row's identity for a reorderable List, a
    /// string or a number from the data; `on_reorder` reports it as given.
    pub fn item_key(mut self, key: impl Into<ItemKey>) -> Self {
        self.item_key = Some(key.into());
        self
    }

    /// The row's name in its reorder handle's label and the reorder announcements, for
    /// a row whose label is an element (upstream reads the label's text).
    pub fn reorder_label(mut self, label: impl Into<SharedString>) -> Self {
        self.reorder_label = Some(label.into());
        self
    }

    /// A tooltip on the row's reorder handle: why the row does not move, for a disabled
    /// row (upstream TransferList's `DisabledHandleTooltip`).
    pub fn reorder_tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.reorder_tooltip = Some(tooltip.into());
        self
    }

    /// Upstream `description` as text: one line, ellipsized.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        let description: SharedString = description.into();
        self.description_string = Some(description.clone());
        self.description = Some(description.into_any_element());
        self.description_text = true;
        self
    }

    /// Upstream `description` as any element, for its full text.
    pub fn description_element(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self.description_text = false;
        self
    }

    /// Upstream `startContent`: an icon or avatar before the label.
    pub fn start_content(mut self, content: impl IntoElement) -> Self {
        self.start_content = Some(content.into_any_element());
        self
    }

    /// Upstream `endContent`: a badge or chevron after the label.
    pub fn end_content(mut self, content: impl IntoElement) -> Self {
        self.end_content = Some(content.into_any_element());
        self
    }

    /// Upstream `onClick`: the whole row is a button.
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    /// Upstream `interactiveRef`: a control inside the row owns its keys
    /// and action; a press on the row's surface focuses it and runs
    /// `activate` (see `Item::interactive`).
    pub fn interactive(
        mut self,
        focus: FocusHandle,
        activate: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.delegate = Some((focus, Rc::new(activate)));
        self
    }

    /// A row menu (List FR13; upstream passes the row to `useContextMenu`):
    /// a right press, a long press, Shift+F10 or the Menu key open it.
    pub fn context_menu(mut self, entries: impl IntoIterator<Item = MenuEntry>) -> Self {
        self.menu = Some(entries.into_iter().collect());
        self
    }
}

/// What a List keeps of a keyed row to draw its exit once it is gone (List FR12), where
/// the renderer keeps no snapshot of the row's last frame (a renderer without fork
/// patch R3's offscreen layers): its text and selection; its start and end content are
/// not kept.
#[derive(Clone, Default)]
pub(super) struct RowGhost {
    label: Option<SharedString>,
    description: Option<SharedString>,
    align: ItemAlign,
    selected: bool,
    /// It was the list's last row: no divider under it.
    pub last: bool,
}

impl RowGhost {
    /// The row as its exit draws it: static, its text and selection.
    pub(super) fn row(&self, id: ElementId) -> ListItem {
        let mut item = ListItem::new(id, self.label.clone().unwrap_or_default())
            .align(self.align)
            .selected(self.selected);
        if let Some(d) = &self.description {
            item = item.description(d.clone());
        }
        item
    }
}

impl ListItem {
    /// The row's identity for a List's update motion (FR12): its `item_key`.
    pub(super) fn motion_key(&self) -> Option<ItemKey> {
        self.item_key.clone()
    }

    pub(super) fn is_selected(&self) -> bool {
        self.selected
    }

    /// What the List keeps of the row for its exit.
    pub(super) fn ghost(&self, last: bool) -> RowGhost {
        RowGhost {
            label: self.label_text.clone(),
            description: self.description_string.clone(),
            align: self.align,
            selected: self.selected,
            last,
        }
    }
}

impl Styled for ListItem {
    /// Upstream `xstyle`, `className` and `style`: after the row's own.
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ListItem {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();
        let dir = use_direction(cx);
        let ctx = use_context::<ListContext>(cx);
        let row = use_context::<ListRow>(cx).unwrap_or(ListRow {
            first: true,
            last: true,
            number: 1,
            corners: Default::default(),
            index: 0,
        });
        let in_list = ctx.is_some();
        let density = ctx.as_ref().map_or(ItemDensity::Balanced, |c| c.density);
        let dividers = ctx.as_ref().is_some_and(|c| c.dividers);
        let edge = ctx.as_ref().map_or(ListEdge::Padded, |c| c.edge);
        let list_style = ctx.as_ref().map_or(ListStyle::None, |c| c.list_style);
        let host = ctx.as_ref().map(|c| c.host).unwrap_or_default();
        let (inset, themed) = row_inset(&theme, density, rem);
        let interactive = self.on_click.is_some() || self.href.is_some() || self.delegate.is_some();
        let menu_button = self.menu.is_some() && !interactive;

        let mut item = Item::new(self.id.clone(), self.label)
            .density(density)
            .align(self.align)
            .disabled(self.disabled)
            .selected(self.selected);
        if self.label_text.is_some() {
            item = item.label_lines(1usize);
        }
        if let Some(description) = self.description {
            item = item.description(description);
            if self.description_text {
                item = item.description_lines(1usize);
            }
        }
        // FR13: a row with no focusable part shows its menu's keyboard path.
        let more = menu_button.then(|| {
            let label = i18n(cx).format(
                "@astryx.listItem.moreActions",
                &[(
                    "label",
                    self.label_text.clone().unwrap_or_default().as_ref().into(),
                )],
            );
            crate::overlay::context_menu_button(
                ElementId::Name(format!("{}-more", self.id).into()),
                ElementId::Name(format!("{}-menu", self.id).into()),
                label,
                window,
                cx,
            )
        });
        // AST-103: a reorderable List's row joins its order, and one that can move
        // gets the handle (FR5: the one control reordering adds), at its end or its
        // start (the object's `handle.placement`), always shown or revealed while the row
        // is hovered or holds the focus (`handle.revealBehavior`).
        let reorder = ctx.as_ref().and_then(|c| c.reorder.clone());
        let reorder_key = reorder.as_ref().and(self.item_key.clone());
        let coarse = rustryx_primitives::coarse_primary_pointer(window, cx);
        let sizes = ReorderHandleSizes::at(rem);
        let gap = t.spacing.s2.to_pixels(rem);
        // The row's own inset (upstream `--_item-inset-inline`): none for a flush row.
        let own_inset = if edge == ListEdge::Flush && !themed {
            px(0.)
        } else {
            inset
        };
        let reaches_padding = matches!(edge, ListEdge::Outset | ListEdge::Bleed);
        let has_marker = list_style != ListStyle::None;
        let mut layout = None;
        let mut reveal_box = None;
        let mut handle = None;
        let mut hangs = false;
        if let (Some(rc), Some(key)) = (&reorder, &reorder_key) {
            let movable = rc.reorderable.can_move(key);
            let name = self
                .reorder_label
                .clone()
                .or_else(|| self.label_text.clone());
            reorder::register(
                rc,
                Registration {
                    index: row.index,
                    key: key.clone(),
                    name: name.clone(),
                    movable,
                },
                cx,
            );
            let rows = reorder::row_layout(
                rc.reorderable.handle_options(),
                reaches_padding,
                movable,
                has_marker,
                self.end_content.is_some(),
            );
            layout = Some(rows);
            // A handle that shows only on hover or focus: the row is its reveal
            // container, kept revealed while the pointer is on the handle (which may
            // hang outside the row's box), in reorder mode and while dragged.
            let reveal = (rows.room == RowRoom::Reveal).then(|| {
                // Focus in the row: on its handle, on the row itself, or on the
                // control that owns the row's keys.
                let handle_focus = reorder::handle_focus(rc, key, cx);
                let row_focused = if let Some((focus, _)) = &self.delegate {
                    focus.contains_focused(window, cx)
                } else if self.on_click.is_some() || self.href.is_some() {
                    // The Item's own focus (`control_focus`), read without taking a
                    // focus request meant for the Item.
                    window
                        .use_keyed_state(
                            ElementId::Name(format!("{:?}-focus", self.id).into()),
                            cx,
                            |_, cx| cx.focus_handle().tab_stop(true),
                        )
                        .read(cx)
                        .contains_focused(window, cx)
                } else {
                    false
                };
                let reveal = use_container_reveal(
                    ElementId::Name(format!("{}-reorder-reveal", self.id).into()),
                    UseContainerRevealOptions::default(),
                    window,
                    cx,
                )
                .with_focus(&handle_focus, window, cx);
                let held = row_focused || reorder::handle_held_shown(rc, key, cx);
                reveal_box = Some(reveal.container(ContainerRevealOptions {
                    force_state: held.then_some(RevealState::Active),
                    ..ContainerRevealOptions::default()
                }));
                let mut probe = reveal.content(ContentRevealOptions {
                    layout_preserved: true,
                    ..ContentRevealOptions::default()
                });
                probe.style().opacity.unwrap_or(1.)
            });
            if movable {
                let handle_layout = reorder::HandleLayout {
                    placement: rows.placement,
                    always_visible: rows.always_visible,
                    in_row: rows.in_row,
                    inset: own_inset,
                    reveal,
                    // A hanging handle is outside the row's slots, which dim with a
                    // disabled row: it dims itself to match.
                    self_dims: !rows.always_visible && !rows.in_row && !coarse,
                };
                hangs = handle_layout.hangs(coarse);
                let el = reorder::handle(
                    rc,
                    key,
                    name,
                    row.index + 1,
                    self.disabled,
                    handle_layout,
                    window,
                    cx,
                );
                handle = Some(match self.reorder_tooltip.clone() {
                    Some(text) => crate::overlay::Tooltip::new(
                        ElementId::Name(format!("{}-reorder-tooltip", self.id).into()),
                        text,
                    )
                    .child(el)
                    .into_any_element(),
                    None => el,
                });
            }
        }
        let handle_at_start = layout.is_some_and(|l| l.placement == HandlePlacement::Start);
        // A handle that shows only on hover or focus, where the primary pointer is fine,
        // hangs outside the row's content and takes no space: its target stops at the
        // content, so the content keeps its place. It sits at the row's alignment.
        let hanging = if hangs {
            let at_left = handle_at_start != dir.is_rtl();
            let offset = own_inset - reorder::hang_offset(sizes);
            let block = match density {
                ItemDensity::Compact => t.spacing.s1,
                ItemDensity::Balanced => t.spacing.s2,
                ItemDensity::Spacious => t.spacing.s3,
            }
            .to_pixels(rem);
            let line = t.text.body.size.to_pixels(rem) * t.text.body.leading;
            let lane = div().absolute().top_0().bottom_0().flex().flex_col();
            let lane = match self.align {
                ItemAlign::Center => lane.justify_center(),
                ItemAlign::Start => lane.pt(block - sizes.target_reach),
                ItemAlign::FirstLine => {
                    lane.pt(block + (line - sizes.grip) / 2. - sizes.target_reach)
                }
            };
            let lane = if at_left {
                lane.left(offset)
            } else {
                lane.right(offset)
            };
            handle.take().map(|h| lane.child(h))
        } else {
            None
        };
        let (start_handle, end_handle) = if handle_at_start {
            (handle, None)
        } else {
            (None, handle)
        };
        // At the start, the handle comes before the start content, after the marker.
        match (start_handle, self.start_content.take()) {
            (Some(h), Some(start)) => {
                let slot = div().flex().gap(t.spacing.s2).child(h).child(start);
                item = item.start_content(match self.align {
                    ItemAlign::Start => slot.items_start(),
                    _ => slot.items_center(),
                });
            }
            (Some(h), None) => item = item.start_content(h),
            (None, Some(start)) => item = item.start_content(start),
            (None, None) => {}
        }
        // The row's own end content, then the handle: in the end slot it sits against the
        // end content; as the row's own child, past the row's gap.
        let in_end_slot = layout.is_some_and(|l| l.in_end_slot);
        let mut content_ends: Vec<AnyElement> =
            [self.end_content, more.map(IntoElement::into_any_element)]
                .into_iter()
                .flatten()
                .collect();
        let end_group = match content_ends.len() {
            0 => None,
            1 => content_ends.pop(),
            _ => Some(
                div()
                    .flex()
                    .items_center()
                    .gap(t.spacing.s2)
                    .children(content_ends)
                    .into_any_element(),
            ),
        };
        match (end_group, end_handle) {
            (None, None) => {}
            (Some(end), None) => item = item.end_content(end),
            (None, Some(handle)) => item = item.end_content(handle),
            (Some(end), Some(handle)) => {
                item = item.end_content(
                    div()
                        .flex()
                        .items_center()
                        .when(!in_end_slot, |d| d.gap(t.spacing.s2))
                        .child(end)
                        .child(handle),
                )
            }
        }
        if let Some(f) = self.on_click {
            item = item.on_click(move |event, window, cx| f(event, window, cx));
        }
        if let Some(href) = self.href {
            item = item.href(href);
            if let Some(target) = self.target {
                item = item.target(target);
            }
        }
        if let Some((focus, activate)) = self.delegate {
            item = item.interactive(focus, move |window, cx| activate(window, cx));
        }
        // FR1: `swipe` with only the row's key added, keyed once per value and key.
        if let Some(host) = self.swipe.take() {
            let keyed = window.use_keyed_state(
                ElementId::Name(format!("{}-swipe-key", self.id).into()),
                cx,
                |_, _| None::<(Rc<SwipeHost>, Option<ItemKey>, Rc<SwipeHost>)>,
            );
            let reuse = keyed.read(cx).as_ref().and_then(|(from, key, value)| {
                (Rc::ptr_eq(from, &host) && *key == self.item_key).then(|| value.clone())
            });
            let value = match reuse {
                Some(value) => value,
                None => {
                    let value = swipe_with_item_key(&host, self.item_key.as_ref());
                    let stored = (host.clone(), self.item_key.clone(), value.clone());
                    keyed.update(cx, |k, _| *k = Some(stored));
                    value
                }
            };
            item = item.swipe_host(Some(value));
        }
        if let Some(actions) = self.swipe_actions.take() {
            item = item.swipe_actions(actions);
        }
        if let Some(behavior) = self.swipe_behavior {
            item = item.swipe_behavior(behavior);
        }

        // FR4: the marker, on the label's first line.
        let marker_kind = match list_style {
            ListStyle::None => None,
            ListStyle::Disc => Some(ListMarker::Disc),
            ListStyle::Circle => Some(ListMarker::Circle),
            ListStyle::Decimal => Some(ListMarker::Decimal),
        }
        .map(|kind| ctx.as_ref().and_then(|c| c.marker).unwrap_or(kind));
        let first_line = t.text.body.size.to_pixels(rem) * t.text.body.leading;
        if let Some(kind) = marker_kind {
            let task = ctx.as_ref().and_then(|c| c.task.clone());
            let toggle = use_context::<super::list::ListTaskToggle>(cx);
            let marker = match (task, kind) {
                (Some(task), _) => {
                    let mut checkbox = CheckboxInput::new(
                        ElementId::Name(format!("{}-task", self.id).into()),
                        task.label,
                        task.checked,
                    )
                    .size(ChoiceSize::Sm)
                    .label_hidden(true)
                    .read_only(toggle.is_none());
                    if let Some(toggle) = toggle {
                        checkbox = checkbox
                            .on_change(move |checked, window, cx| (toggle.0)(checked, window, cx));
                    }
                    let selector = format!("{}-task-box", self.id);
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .self_start()
                        .h(first_line)
                        .debug_selector(move || selector)
                        .child(checkbox)
                        .into_any_element()
                }
                (None, ListMarker::Disc | ListMarker::Circle | ListMarker::Square) => {
                    let dot = div().size(px(6.));
                    let dot = match kind {
                        ListMarker::Disc => dot.rounded_full().bg(t.color.text_primary),
                        ListMarker::Circle => dot
                            .rounded_full()
                            .border_1()
                            .border_color(t.color.text_primary),
                        _ => dot.bg(t.color.text_primary),
                    };
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .self_start()
                        .w(t.spacing.s4)
                        .h(first_line)
                        .child(dot)
                        .into_any_element()
                }
                (None, kind) => {
                    // A row in a counter group of its own measures its column
                    // from its group (AST-061 FR11).
                    let group = use_context::<super::list::ListCounterGroup>(cx);
                    let width = match (group, ctx.as_ref()) {
                        (Some(group), Some(c)) => Some(super::list::number_column_width(
                            group.0.iter().copied(),
                            c.density,
                            window,
                            cx,
                        )),
                        _ => None,
                    }
                    // Outside the shared columns its counter sits beside its own text.
                    .or_else(|| {
                        ctx.as_ref()
                            .filter(|c| !c.outside_number_columns)
                            .and_then(|c| c.number_column)
                    })
                    .unwrap_or_else(|| t.spacing.s4.to_pixels(rem));
                    div()
                        .flex()
                        .flex_none()
                        .justify_end()
                        .self_start()
                        .w(width)
                        .whitespace_nowrap()
                        .text_color(t.color.text_primary)
                        .text_size(t.text.body.size)
                        .line_height(relative(t.text.body.leading))
                        .child(counter_text(row.number, kind))
                        .into_any_element()
                }
            };
            // A row that stays put keeps its neighbours' handle room after the marker.
            let marker = match layout {
                Some(l) if l.room == RowRoom::AfterMarker => div()
                    .flex()
                    .flex_none()
                    .self_start()
                    .margin_end(dir, reorder::row_room(sizes, own_inset, gap, coarse))
                    .child(marker)
                    .into_any_element(),
                _ => marker,
            };
            item = item.marker(marker);
        }

        // FR2: dividers, and square corners with them.
        if dividers {
            item = item.rounded(px(0.));
            if !row.last {
                item = item.border_b(t.border.width).border_color(t.color.border);
            }
        }
        // FR3-FR7: the edge treatment. A theme's inline padding on the row
        // wins over the treatment's padding.
        match edge {
            ListEdge::Padded => {}
            ListEdge::Flush => {
                if !themed {
                    item = item.px(px(0.));
                }
            }
            ListEdge::Outset => {
                item = item
                    .margin_start(dir, (host.inline_start - inset).max(px(0.)))
                    .margin_end(dir, (host.inline_end - inset).max(px(0.)));
            }
            ListEdge::Bleed => {
                if !themed {
                    item = item
                        .padding_start(dir, host.inline_start.max(inset))
                        .padding_end(dir, host.inline_end.max(inset));
                }
                let c = row.corners;
                let (left_top, right_top, left_bottom, right_bottom) = if dir.is_rtl() {
                    (c.start_end, c.start_start, c.end_end, c.end_start)
                } else {
                    (c.start_start, c.start_end, c.end_start, c.end_end)
                };
                item = item
                    .rounded_tl(left_top)
                    .rounded_tr(right_top)
                    .rounded_bl(left_bottom)
                    .rounded_br(right_bottom);
            }
        }
        // A row that stays put keeps the place its neighbours' handles take at their
        // start, while they take one, so the labels line up.
        if let (Some(l), Some(rc)) = (layout, &reorder)
            && l.room == RowRoom::AtStart
            && reorder::handles_shown(rc.reorderable.handle_options(), reaches_padding, coarse)
        {
            let base = if edge == ListEdge::Bleed && !themed {
                host.inline_start.max(inset)
            } else {
                own_inset
            };
            item = item.padding_start(dir, base + reorder::row_room(sizes, own_inset, gap, coarse));
        }
        // FR10: the touch band reaches past the list's outer edges freely,
        // and between rows by half their gap.
        if interactive && !self.disabled {
            let half = ctx.as_ref().map_or(px(0.), |c| c.gap / 2.);
            let up = (in_list && !row.first).then_some(half);
            let down = (in_list && !row.last).then_some(half);
            item = item.touch_band(up, down);
        }
        theme.refine(item.style(), "list-item", &[], None);
        item.style().refine(&self.style);

        // While the row is dragged it dims in place and a copy of it, its kept
        // frame (fork patch R3), follows the pointer; under shift feedback its
        // place opens as the gap. A renderer without offscreen layers draws the
        // row itself at the pointer, and its place keeps this dimmed copy of its
        // text, grip and divider. Rows a shifting drag passes slide aside.
        let copy = {
            let (label, description) = (self.label_text.clone(), self.description_string.clone());
            let (id, align, selected) = (self.id.clone(), self.align, self.selected);
            let divider = (dividers && !row.last).then_some((t.border.width, t.color.border));
            // The grip, where the handle sits.
            let grip = div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(sizes.grip)
                .text_color(t.color.icon_secondary)
                .children(reorder::grip_icon(cx));
            move || {
                let copy = Item::new(
                    ElementId::Name(format!("{id}-reorder-source").into()),
                    label.unwrap_or_default(),
                )
                .density(density)
                .align(align)
                .selected(selected)
                .label_lines(1usize);
                let mut copy = if handle_at_start {
                    copy.start_content(grip)
                } else {
                    copy.end_content(grip)
                };
                if let Some(d) = description {
                    copy = copy.description(d).description_lines(1usize);
                }
                if let Some((width, color)) = divider {
                    copy = copy.rounded(px(0.)).border_b(width).border_color(color);
                }
                Some(copy.into_any_element())
            }
        };
        let element = match self.menu {
            None => item.into_any_element(),
            // FR13: the row's menu, on the row itself.
            Some(entries) => crate::overlay::with_row_menu(
                div()
                    .id(ElementId::Name(format!("{}-row", self.id).into()))
                    .relative()
                    .flex()
                    .flex_col()
                    .child(item),
                ElementId::Name(format!("{}-menu", self.id).into()),
                entries,
                self.label_text,
                window,
                cx,
            )
            .into_any_element(),
        };
        // A row whose handle shows only on hover or focus is its reveal container.
        let element = match reveal_box {
            Some(container) => container
                .relative()
                .flex()
                .flex_col()
                .child(element)
                .children(hanging)
                .into_any_element(),
            None => element,
        };
        match (&reorder, &reorder_key) {
            (Some(rc), Some(key)) => {
                reorder::place_item(rc, key, row.index, element, copy, px(0.), cx)
            }
            _ => element,
        }
    }
}
