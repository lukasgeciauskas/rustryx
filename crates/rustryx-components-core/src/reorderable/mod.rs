//! Reordering a collection's items (upstream `createReorderable`,
//! `spec:AST-103`). One object carries the behavior; a collection takes it
//! through its `reorderable` prop (List's [`List::reorderable`]), and each
//! row's key comes from the data (ListItem's `item_key`).
//!
//! Every collection drags the same way: a drag from a row's handle, the
//! source dimmed in place, a preview following the pointer, an accent
//! insertion line at the candidate and edge autoscroll; one report at the
//! drop, after which the rows glide to their places under every pointer. The
//! handle is also a toggle: reorder mode moves the row a place per arrow key,
//! each move reported and announced, with a hint of the moves.
//!
//! The object's `handle` option ([`ReorderHandleOptions`]) places each handle at
//! its item's end or start, and has it always show or, with
//! [`HandleRevealBehavior::Adaptive`], show while its item is hovered or holds the
//! focus where the primary pointer is fine (always where it is coarse), hanging
//! outside the item's content. The handle is its grip alone: the theme's
//! `list-reorder-handle` icon, else `drag` at the `sm` size (DEC-8), in a 1rem box
//! with a target of at least 24 px.
//!
//! [`List::reorderable`]: crate::list::List::reorderable

pub mod examples;
pub(crate) mod model;
pub(crate) mod session;
mod slide;

#[cfg(test)]
mod handle_tests;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, ElementId, IntoElement, ParentElement, Pixels, Point, RenderOnce,
    SharedString, Styled, WeakEntity, Window, div, prelude::*, px,
};

use crate::doc::{ComponentDoc, PropMapping, RustApi};

pub use rustryx_primitives::ListWindowKey as ItemKey;

/// A committed move: the item that moved and where it went.
#[derive(Clone, Debug, PartialEq)]
pub struct ReorderMove {
    /// The moved item's key: its ListItem's `item_key`.
    pub key: ItemKey,
    /// Its index after the move, in the full order of the collection's items.
    pub to: usize,
}

/// How a drag previews its landing place (FR9).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FeedbackBehavior {
    /// The source dims in place, a preview follows the pointer and an accent
    /// line marks the candidate.
    #[default]
    InsertionLine,
    /// The neighbours slide aside to open the gap where the item will land;
    /// the dragged item itself rides the pointer.
    Shift,
}

/// The item edge each handle sits at (upstream `ReorderHandleOptions.placement`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HandlePlacement {
    /// Before the item's content.
    Start,
    /// After the item's content. The default.
    #[default]
    End,
}

/// How each handle reveals itself (upstream `ReorderHandleOptions.revealBehavior`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleRevealBehavior {
    /// The handle takes its own place in its item, and its grip always shows.
    Always,
    /// Where the primary pointer is fine, the handle shows while its item is hovered or
    /// holds the focus; where it is coarse, it always shows. Where it shows only on hover
    /// or focus, it takes no space and hangs outside the item's content, so the content
    /// keeps its place, and the collection takes that room from its container's padding.
    Adaptive,
}

/// Where each item's reorder handle sits and when it shows (upstream
/// `ReorderHandleOptions`, FR1's `handle`). Without a reveal behavior each collection
/// keeps its own default: List and TransferList use [`HandleRevealBehavior::Always`],
/// ListInput [`HandleRevealBehavior::Adaptive`].
///
/// ```
/// # use gpui::{App, Window};
/// # use rustryx_components_core::reorderable::{HandlePlacement, HandleRevealBehavior, ReorderHandleOptions, ReorderMove, ReorderableOptions};
/// # fn on_reorder(m: &ReorderMove, window: &mut Window, cx: &mut App) {}
/// # fn example() -> ReorderableOptions {
/// ReorderableOptions::new(on_reorder).handle(
///     ReorderHandleOptions::default()
///         .placement(HandlePlacement::Start)
///         .reveal_behavior(HandleRevealBehavior::Adaptive),
/// )
/// # }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReorderHandleOptions {
    /// Upstream `placement`: the item edge the handle sits at, the end by default.
    pub placement: HandlePlacement,
    /// Upstream `revealBehavior`; `None` leaves it to the collection.
    pub reveal_behavior: Option<HandleRevealBehavior>,
}

impl ReorderHandleOptions {
    /// Upstream `placement`.
    #[must_use]
    pub fn placement(mut self, placement: HandlePlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Upstream `revealBehavior`.
    #[must_use]
    pub fn reveal_behavior(mut self, reveal: HandleRevealBehavior) -> Self {
        self.reveal_behavior = Some(reveal);
        self
    }

    /// The handle starts its item.
    pub fn is_at_start(self) -> bool {
        self.placement == HandlePlacement::Start
    }

    /// The handle always shows: its reveal behavior, or the collection's `default`.
    pub fn is_always_visible(self, default: HandleRevealBehavior) -> bool {
        self.reveal_behavior.unwrap_or(default) == HandleRevealBehavior::Always
    }
}

/// The reorder handle's sizes (upstream's internal `reorderHandle.stylex`), which List,
/// ListInput and TransferList share: the grip's box, and how far its target reaches past
/// the grip for a fine pointer and for a finger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReorderHandleSizes {
    /// The grip's box, 1rem. A theme's icon size changes only the icon inside it.
    pub grip: Pixels,
    /// How far a fine pointer's target reaches past the grip: to 24 px, and at least 4 px.
    pub target_reach: Pixels,
    /// How far a finger's target reaches past the grip: half of what the grip leaves of
    /// the 44 px touch target (`MIN_TOUCH_TARGET`).
    pub touch_reach: Pixels,
}

impl ReorderHandleSizes {
    /// The sizes at a root font size of `rem`.
    pub fn at(rem: Pixels) -> Self {
        let min_touch = rustryx_primitives::gestures::hit_area::MIN_TOUCH_TARGET;
        ReorderHandleSizes {
            grip: rem,
            target_reach: ((px(24.) - rem) / 2.).max(px(4.)),
            touch_reach: (px(min_touch) - rem) / 2.,
        }
    }

    /// The sizes in `window`.
    pub fn of(window: &Window) -> Self {
        Self::at(window.rem_size())
    }

    /// How far the target reaches past the grip for the window's primary pointer.
    pub fn reach(self, coarse: bool) -> Pixels {
        if coarse {
            self.touch_reach
        } else {
            self.target_reach
        }
    }
}

/// Every string the object announces or shows (FR1 `labels`). An absent key
/// falls back to the catalog; a given one replaces it, taking the catalog
/// message's ICU arguments.
#[derive(Clone, Debug, Default)]
pub struct ReorderableLabels {
    /// `{position}`, `{total}`.
    pub picked_up: Option<SharedString>,
    /// `{position}`, `{total}`.
    pub dropped: Option<SharedString>,
    /// `{position}`, `{total}`.
    pub cancelled: Option<SharedString>,
    /// `{label}`, `{position}`, `{total}`, `{previous}`, `{next}`.
    pub place: Option<SharedString>,
    /// `{label}`, `{position}`, `{total}`, `{next}`.
    pub place_at_top: Option<SharedString>,
    /// `{label}`, `{position}`, `{total}`, `{previous}`.
    pub place_at_end: Option<SharedString>,
    /// `{label}`, `{row}`, `{column}`, `{position}`, `{total}`.
    pub place_in_grid: Option<SharedString>,
    /// `{label}`, `{parent}`, `{position}`, `{total}`.
    pub place_in_tree: Option<SharedString>,
    /// `{label}`.
    pub refused: Option<SharedString>,
    /// `{label}`.
    pub not_moved: Option<SharedString>,
    /// `{label}`, `{position}`, `{total}`.
    pub mode_done: Option<SharedString>,
    /// `{position}`.
    pub unnamed_item: Option<SharedString>,
    /// `{label}`.
    pub handle: Option<SharedString>,
    /// The handle's action, named with it.
    pub handle_verb: Option<SharedString>,
    /// `{position}`.
    pub unnamed_handle: Option<SharedString>,
    /// The handle's description: how to move the item by pointer and by keyboard.
    pub handle_hint: Option<SharedString>,
    /// The move-up button's label ("Move up").
    pub move_up: Option<SharedString>,
    /// The move-down button's label ("Move down").
    pub move_down: Option<SharedString>,
    /// The move-left button's label ("Move left").
    pub move_left: Option<SharedString>,
    /// The move-right button's label ("Move right").
    pub move_right: Option<SharedString>,
    /// The button that ends keyboard moving ("Done").
    pub done: Option<SharedString>,
}

type MoveFn = Rc<dyn Fn(&ReorderMove, &mut Window, &mut App)>;
type KeyFn = Rc<dyn Fn(&ItemKey) -> bool>;
type PositionsFn = Rc<dyn Fn() -> Vec<Point<Pixels>>>;

/// What [`create_reorderable`] takes.
#[derive(Clone)]
pub struct ReorderableOptions {
    pub(crate) on_reorder: MoveFn,
    pub(crate) is_reorderable: Option<KeyFn>,
    pub(crate) positions: Option<PositionsFn>,
    pub(crate) feedback: FeedbackBehavior,
    pub(crate) labels: ReorderableLabels,
    pub(crate) handle: Option<ReorderHandleOptions>,
}

impl ReorderableOptions {
    /// `on_reorder` is called once per committed move: a drop, or each move
    /// in reorder mode. Apply it by rendering the items in their new order;
    /// a cancelled move calls nothing.
    pub fn new(on_reorder: impl Fn(&ReorderMove, &mut Window, &mut App) + 'static) -> Self {
        Self {
            on_reorder: Rc::new(on_reorder),
            is_reorderable: None,
            positions: None,
            feedback: FeedbackBehavior::InsertionLine,
            labels: ReorderableLabels::default(),
            handle: None,
        }
    }

    /// Whether the item with `key` can move. One it rejects shows no handle;
    /// one at either end bounds the others.
    #[must_use]
    pub fn is_reorderable(mut self, f: impl Fn(&ItemKey) -> bool + 'static) -> Self {
        self.is_reorderable = Some(Rc::new(f));
        self
    }

    /// Drop positions for a layout the measured one does not place (a fanned
    /// hand): one slot centre per item, in item order, from the top-left of
    /// the collection's box. An array of another length is ignored.
    #[must_use]
    pub fn positions(mut self, f: impl Fn() -> Vec<Point<Pixels>> + 'static) -> Self {
        self.positions = Some(Rc::new(f));
        self
    }

    /// How a drag previews its landing place.
    #[must_use]
    pub fn feedback_behavior(mut self, feedback: FeedbackBehavior) -> Self {
        self.feedback = feedback;
        self
    }

    /// The strings it announces and shows.
    #[must_use]
    pub fn labels(mut self, labels: ReorderableLabels) -> Self {
        self.labels = labels;
        self
    }

    /// Upstream `handle`: where each item's handle sits and when it shows. Without it
    /// the handle ends each item, and the collection decides when it shows.
    #[must_use]
    pub fn handle(mut self, handle: ReorderHandleOptions) -> Self {
        self.handle = Some(handle);
        self
    }
}

/// A collection's reorder behavior: pass it as the collection's
/// `reorderable`. Made once per collection, or again on each render: the
/// collection uses the latest callbacks.
#[derive(Clone)]
pub struct Reorderable(pub(crate) Rc<ReorderableInner>);

pub(crate) struct ReorderableInner {
    pub options: ReorderableOptions,
    /// The collections it was rendered with, in the order they mounted. An adapted
    /// object shares its source's, so the source's `start` finds the adapter's list.
    pub sessions: Rc<RefCell<Vec<WeakEntity<session::Session>>>>,
}

/// Makes a collection's items reorderable (FR1).
///
/// ```
/// # use std::cell::RefCell;
/// # use std::rc::Rc;
/// # use gpui::{IntoElement, ParentElement};
/// # use rustryx_components_core::list::{List, ListItem};
/// # use rustryx_components_core::reorderable::{ReorderableOptions, create_reorderable};
/// # struct Tasks;
/// # impl Tasks { fn move_item(&mut self, key: &rustryx_components_core::reorderable::ItemKey, to: usize) {} }
/// # fn example(tasks: Rc<RefCell<Tasks>>, rows: Vec<ListItem>) -> impl IntoElement {
/// let reorderable = create_reorderable(ReorderableOptions::new(move |m, window, _| {
///     tasks.borrow_mut().move_item(&m.key, m.to);
///     window.refresh();
/// }));
/// List::new("tasks").reorderable(reorderable).children(rows)
/// # }
/// ```
pub fn create_reorderable(options: ReorderableOptions) -> Reorderable {
    Reorderable(Rc::new(ReorderableInner {
        options,
        sessions: Rc::new(RefCell::new(Vec::new())),
    }))
}

impl Reorderable {
    /// Enters reorder mode for the item with `key` from the app's own UI
    /// (FR4a): its handle takes the focus and scrolls into view, and the
    /// mode's keys, hint, announcements and exits follow. A key that cannot
    /// move or is not mounted does nothing.
    pub fn start(&self, key: impl Into<ItemKey>, window: &mut Window, cx: &mut App) {
        session::start(self, key.into(), window, cx);
    }

    /// FR4b: reorders an app's own elements, with no collection component.
    /// Call it once a frame while they render; stop calling it to detach,
    /// which ends a drag or reorder mode in progress and reports nothing.
    ///
    /// The container takes the items as its children, in order
    /// ([`ReorderAttachment::container`]); each item is wrapped with
    /// [`ReorderAttachment::item`], and its handle, an element of the app's,
    /// with [`ReorderAttachment::handle`]. A move the app does not apply is
    /// refused and announced ("Can't move King of hearts").
    pub fn attach(
        &self,
        id: impl Into<ElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> ReorderAttachment {
        ReorderAttachment {
            rc: session::begin(&id.into(), self, true, window, cx),
        }
    }

    /// Whether the item with `key` can move: the object's `is_reorderable`, or every
    /// item without one.
    pub fn can_move(&self, key: &ItemKey) -> bool {
        self.0
            .options
            .is_reorderable
            .as_ref()
            .is_none_or(|f| f(key))
    }

    /// The object's `handle` option (upstream `reorderableOptions(reorderable).handle`):
    /// a collection places and reveals its handles by it. The end, with the collection's
    /// own reveal, without one.
    pub fn handle_options(&self) -> ReorderHandleOptions {
        self.0.options.handle.unwrap_or_default()
    }

    /// Hands a move to the object's `on_reorder` (upstream
    /// `reorderableOptions(reorderable).onReorder(move)`): a collection that adapts the
    /// owner's object reports the owner's moves through it.
    pub fn on_reorder(&self, m: &ReorderMove, window: &mut Window, cx: &mut App) {
        (self.0.options.on_reorder)(m, window, cx);
    }

    /// An object that reorders with this one's collections but `options`' moves and
    /// `is_reorderable` (upstream's internal `adaptReorderable`): a collection's
    /// adapter of the owner's object, such as one that maps the moves among its shown
    /// rows into the owner's order, or a staged selector that aims them at its draft.
    /// This object's `start(key)` still finds the adapter's collection, and the
    /// adapter's `start` is this one's.
    #[must_use]
    pub fn adapt(&self, mut options: ReorderableOptions) -> Reorderable {
        // An adapted list places its handles as the owner's list does.
        options.handle = options.handle.or(self.0.options.handle);
        Reorderable(Rc::new(ReorderableInner {
            options,
            sessions: self.0.sessions.clone(),
        }))
    }
}

/// A frame of [`Reorderable::attach`]: wraps an app's container, items and
/// handles.
#[derive(Clone)]
pub struct ReorderAttachment {
    rc: session::ReorderCx,
}

impl ReorderAttachment {
    /// The container, laid out as the app likes (a column, a row, a
    /// wrapping grid): its children are the `count` items, in order.
    #[must_use]
    pub fn container(&self, container: Div, count: usize) -> AnyElement {
        let session = self.rc.session.clone();
        container
            .relative()
            .on_children_prepainted(move |bounds, window, cx| {
                session::finalize(&session, &bounds, count, window, cx)
            })
            .child(session::overlay(&self.rc))
            .into_any_element()
    }

    /// The item at `index` with `key`, named `name` in announcements and
    /// its handle's name. A rejected key moves nothing.
    #[must_use]
    pub fn item(
        &self,
        index: usize,
        key: impl Into<ItemKey>,
        name: impl Into<SharedString>,
        element: impl IntoElement,
        cx: &mut App,
    ) -> AnyElement {
        self.item_with_inset(index, key, name, element, px(0.), cx)
    }

    /// [`item`](Self::item) for an item whose own layout changes with its place: its
    /// content (its handle) starts `inset` below its top (ListInput's first record
    /// carries the column labels above its fields). A landing glides it by its content's
    /// travel, so the content starts where it was shown.
    #[must_use]
    pub fn item_with_inset(
        &self,
        index: usize,
        key: impl Into<ItemKey>,
        name: impl Into<SharedString>,
        element: impl IntoElement,
        inset: Pixels,
        cx: &mut App,
    ) -> AnyElement {
        let key = key.into();
        let movable = self.rc.reorderable.can_move(&key);
        session::register(
            &self.rc,
            session::Registration {
                index,
                key: key.clone(),
                name: Some(name.into()),
                movable,
            },
            cx,
        );
        session::place_item(
            &self.rc,
            &key,
            index,
            element.into_any_element(),
            || None,
            inset,
            cx,
        )
    }

    /// The item's handle: the app's `element`, given the handle's role,
    /// name ("Reorder" and the item's name), toggle state, Tab stop, drag
    /// and keys. A rejected item's handle stays as it was.
    #[must_use]
    pub fn handle(&self, key: impl Into<ItemKey>, element: impl IntoElement) -> AnyElement {
        self.handle_disabled(key, element, false)
    }

    /// Core List's own handle for the item `key` (upstream the session's `Handle`, which
    /// Lab's ListInput renders beside its records' own controls): the theme's grip in its
    /// 1rem box with its target, named "Reorder" and the item's name, at `options`'
    /// edge, shown always or only while the item is hovered or holds the focus. A
    /// rejected item has none.
    #[must_use]
    pub fn list_handle(&self, key: impl Into<ItemKey>, options: ListHandleOptions) -> AnyElement {
        AttachedListHandle {
            rc: self.rc.clone(),
            key: key.into(),
            options,
        }
        .into_any_element()
    }

    /// Whether the item `key`'s handle shows whatever the pointer does on its item: the
    /// item is in reorder mode or dragged, or the pointer is on the handle, which may hang
    /// outside the item. A collection that reveals its handles pins its reveal with it.
    pub fn holds_handle_shown(&self, key: &ItemKey, cx: &App) -> bool {
        session::handle_held_shown(&self.rc, key, cx)
    }

    /// [`handle`](Self::handle) for an item whose collection is disabled or busy: with
    /// `disabled`, the handle stays a focusable Tab stop, named and described, but
    /// starts no drag and no reorder mode (upstream's `Handle` with `isDisabled`).
    #[must_use]
    pub fn handle_disabled(
        &self,
        key: impl Into<ItemKey>,
        element: impl IntoElement,
        disabled: bool,
    ) -> AnyElement {
        AttachedHandle {
            rc: self.rc.clone(),
            key: key.into(),
            element: element.into_any_element(),
            disabled,
        }
        .into_any_element()
    }
}

/// How [`ReorderAttachment::list_handle`] draws Core List's handle (upstream
/// `ListReorderHandleProps`).
#[derive(Clone, Copy, Debug)]
pub struct ListHandleOptions {
    /// The item edge it sits at.
    pub placement: HandlePlacement,
    /// It always shows, in a place of its own; otherwise it shows with `reveal` and, where
    /// the primary pointer is fine, hangs outside the item's content, taking no space.
    pub always_visible: bool,
    /// The collection is disabled or busy: the handle stays a focusable Tab stop, named
    /// and described and dimmed to half, but starts no drag and no reorder mode.
    pub disabled: bool,
    /// The reveal's opacity, for a handle that does not always show.
    pub reveal: Option<f32>,
    /// The item's own inline inset: the handle stays clear of the item's edge by its
    /// target's reach, less this.
    pub inset: Pixels,
}

impl Default for ListHandleOptions {
    fn default() -> Self {
        ListHandleOptions {
            placement: HandlePlacement::End,
            always_visible: true,
            disabled: false,
            reveal: None,
            inset: px(0.),
        }
    }
}

/// Core List's handle on an attached item, named once its item has registered.
#[derive(IntoElement)]
struct AttachedListHandle {
    rc: session::ReorderCx,
    key: ItemKey,
    options: ListHandleOptions,
}

impl RenderOnce for AttachedListHandle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.rc.reorderable.can_move(&self.key) {
            return div().into_any_element();
        }
        let (name, position) = session::registered(&self.rc, &self.key, cx);
        let o = self.options;
        session::handle(
            &self.rc,
            &self.key,
            name,
            position,
            o.disabled,
            session::HandleLayout {
                placement: o.placement,
                always_visible: o.always_visible,
                in_row: false,
                inset: o.inset,
                reveal: (!o.always_visible).then_some(o.reveal.unwrap_or(1.)),
                self_dims: true,
            },
            window,
            cx,
        )
    }
}

/// An attached handle, named once its item has registered.
#[derive(IntoElement)]
struct AttachedHandle {
    rc: session::ReorderCx,
    key: ItemKey,
    element: AnyElement,
    disabled: bool,
}

impl RenderOnce for AttachedHandle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.rc.reorderable.can_move(&self.key) {
            return self.element;
        }
        let (name, position) = session::registered(&self.rc, &self.key, cx);
        let body = div()
            .id(ElementId::Name(
                format!("{:?}-reorder-{}", self.rc.id, session::key_text(&self.key)).into(),
            ))
            .child(self.element);
        session::handle_on(
            &self.rc,
            &self.key,
            name,
            position,
            self.disabled,
            body,
            window,
            cx,
        )
    }
}

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `createReorderable`: its upstream params mapped to the Rust API, and its
/// example.
pub const CREATE_REORDERABLE_DOC: ComponentDoc = ComponentDoc {
    name: "createReorderable",
    rust_type: "rustryx::components::reorderable::create_reorderable",
    props: &[
        p(
            "onReorder",
            RustApi::Argument("ReorderableOptions::new(on_reorder)"),
        ),
        p(
            "isReorderable",
            RustApi::Method("ReorderableOptions::is_reorderable"),
        ),
        p(
            "handle",
            RustApi::Method("ReorderableOptions::handle (a ReorderHandleOptions)"),
        ),
        p("reorderable", RustApi::Method("List::reorderable")),
    ],
    example: include_str!("examples.rs"),
};
