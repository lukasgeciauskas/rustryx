//! Containers: Card, Section and EmptyState.
//! Upstream: `Card/`, `Section/`, `EmptyState/`.

mod cards;
#[cfg(test)]
mod cards_tests;
pub mod examples;

pub use cards::{
    CLICKABLE_CARD_DOC, ClickableCard, SELECTABLE_CARD_DOC, SelectableCard, SelectableCardInput,
    SelectableCardInputType, provide_selectable_card_input,
};

use gpui::{
    AbsoluteLength, AnyElement, App, DefiniteLength, Div, ElementId, Hsla, IntoElement,
    ParentElement, Pixels, RenderOnce, SharedString, StyleRefinement, Styled, Window, div,
    prelude::*, px,
};
use rustryx_i18n::{Direction, LogicalStyled, use_direction};
use rustryx_theme::{ResolvedTheme, ThemeStyled, Tokens, current, scope};
use smallvec::SmallVec;

use crate::doc::{ComponentDoc, PropMapping, RustApi};
use crate::layout::{ContainerCorners, ContainerPadding, Padding, Sizing, SpacingStep};
use crate::text::{Heading, HeadingLevel};

/// The padding a container's style ended with, as `ContainerPadding` for
/// the full-bleed children inside (upstream `--container-padding-*`),
/// adding back the border the padding was reduced by.
fn container_padding(
    style: &mut StyleRefinement,
    border: Pixels,
    rem: Pixels,
    dir: Direction,
) -> ContainerPadding {
    let edge = |length: Option<DefiniteLength>| match length {
        Some(DefiniteLength::Absolute(length)) => length.to_pixels(rem) + border,
        _ => border,
    };
    let padding = &style.padding;
    let (left, right) = (edge(padding.left), edge(padding.right));
    let (start, end) = if dir.is_rtl() {
        (right, left)
    } else {
        (left, right)
    };
    ContainerPadding {
        inline_start: start,
        inline_end: end,
        block_start: edge(padding.top),
        block_end: edge(padding.bottom),
    }
}

/// A card's corners inside its border, which a bleeding List follows.
fn corners_of(el: &mut Div, theme: &ResolvedTheme, rem: Pixels) -> ContainerCorners {
    let border = theme.tokens().border.width.to_pixels(rem);
    let radius = el
        .style()
        .corner_radii
        .top_left
        .map_or(px(0.), |r| r.to_pixels(rem));
    ContainerCorners::all((radius - border).max(px(0.)))
}

/// Children wrapped in the container's context: its padding, and the
/// token re-definitions its theme rule gives its parts.
fn container_children(
    children: SmallVec<[AnyElement; 2]>,
    padding: ContainerPadding,
    corners: ContainerCorners,
    part_theme: Option<ResolvedTheme>,
    kind: Option<crate::layout::LayoutContainerKind>,
    cx: &App,
) -> AnyElement {
    // A padding container: a Layout inside insets its regions by its padding.
    let content = crate::layout::padding_container(
        padding,
        kind,
        crate::layout::host_children(children, padding, corners),
        cx,
    );
    match part_theme {
        Some(theme) => scope(theme, content).into_any_element(),
        None => content,
    }
}

// ----------------------------------------------------------------------------
// Card

/// Upstream `Card` `variant`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardVariant {
    /// The card background. The default.
    #[default]
    Default,
    /// No background: only the border shows.
    Transparent,
    /// The muted background.
    Muted,
    /// A blue tint (the `background-blue` token).
    Blue,
    /// A cyan tint (the `background-cyan` token).
    Cyan,
    /// A gray tint (the `background-gray` token).
    Gray,
    /// A green tint (the `background-green` token).
    Green,
    /// A orange tint (the `background-orange` token).
    Orange,
    /// A pink tint (the `background-pink` token).
    Pink,
    /// A purple tint (the `background-purple` token).
    Purple,
    /// A red tint (the `background-red` token).
    Red,
    /// A teal tint (the `background-teal` token).
    Teal,
    /// A yellow tint (the `background-yellow` token).
    Yellow,
}

impl CardVariant {
    fn background(self, t: &Tokens) -> Option<Hsla> {
        let c = &t.color;
        Some(match self {
            CardVariant::Default => c.background_card,
            CardVariant::Transparent => return None,
            CardVariant::Muted => c.background_muted,
            CardVariant::Blue => c.background_blue,
            CardVariant::Cyan => c.background_cyan,
            CardVariant::Gray => c.background_gray,
            CardVariant::Green => c.background_green,
            CardVariant::Orange => c.background_orange,
            CardVariant::Pink => c.background_pink,
            CardVariant::Purple => c.background_purple,
            CardVariant::Red => c.background_red,
            CardVariant::Teal => c.background_teal,
            CardVariant::Yellow => c.background_yellow,
        })
    }

    fn as_str(self) -> &'static str {
        match self {
            CardVariant::Default => "default",
            CardVariant::Transparent => "transparent",
            CardVariant::Muted => "muted",
            CardVariant::Blue => "blue",
            CardVariant::Cyan => "cyan",
            CardVariant::Gray => "gray",
            CardVariant::Green => "green",
            CardVariant::Orange => "orange",
            CardVariant::Pink => "pink",
            CardVariant::Purple => "purple",
            CardVariant::Red => "red",
            CardVariant::Teal => "teal",
            CardVariant::Yellow => "yellow",
        }
    }
}

/// Upstream `elevation`: a resting shadow from the shadow scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Elevation {
    /// No shadow. The default.
    #[default]
    None,
    /// The low shadow.
    Low,
    /// The medium shadow.
    Med,
    /// The high shadow.
    High,
}

impl Elevation {
    pub(crate) fn apply<E: Styled>(self, el: E, t: &Tokens) -> E {
        match self {
            Elevation::None => el,
            Elevation::Low => el.shadow_token(&t.shadow.low),
            Elevation::Med => el.shadow_token(&t.shadow.med),
            Elevation::High => el.shadow_token(&t.shadow.high),
        }
    }

    #[doc(hidden)]
    pub fn as_str(self) -> &'static str {
        match self {
            Elevation::None => "none",
            Elevation::Low => "low",
            Elevation::Med => "med",
            Elevation::High => "high",
        }
    }
}

/// A bordered container for one discrete item, upstream `Card`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Card {
    size: Sizing,
    padding: Option<SpacingStep>,
    variant: CardVariant,
    elevation: Elevation,
    style: StyleRefinement,
    children: SmallVec<[AnyElement; 2]>,
}

impl Card {
    /// An empty card: the default variant, no elevation, the default padding.
    pub fn new() -> Self {
        Card {
            size: Sizing::default(),
            padding: None,
            variant: CardVariant::Default,
            elevation: Elevation::None,
            style: StyleRefinement::default(),
            children: SmallVec::new(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `padding`. Defaults to the theme's card padding (step 4 without one).
        ?padding: SpacingStep,
        /// Upstream `variant`: the background.
        variant: CardVariant,
        /// Upstream `elevation`.
        elevation: Elevation,
    }

    crate::layout::size_setters!();

    pub(crate) fn root(
        &self,
        theme: &ResolvedTheme,
        dir: Direction,
        rem: Pixels,
    ) -> (Div, ContainerPadding) {
        let t = theme.tokens();
        let border = t.border.width.to_pixels(rem);
        let inset = |step: SpacingStep| (step.token(t).to_pixels(rem) - border).max(px(0.));
        let mut el = div()
            .flex()
            .flex_col()
            .rounded(t.radius.container)
            .overflow_hidden()
            .border(t.border.width)
            .border_color(t.color.border)
            .p(inset(SpacingStep::S4));
        if let Some(bg) = self.variant.background(t) {
            el = el.bg(bg);
        }
        el = self.elevation.apply(el, t);
        el = self.size.apply(el);
        theme.refine(
            el.style(),
            "card",
            &[
                ("variant", self.variant.as_str()),
                ("elevation", self.elevation.as_str()),
            ],
            None,
        );
        if let Some(step) = self.padding {
            el = el.p(inset(step));
        }
        el.style().refine(&self.style);
        let padding = container_padding(el.style(), border, rem, dir);
        (el, padding)
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let rem = window.rem_size();
        let (mut el, padding) = self.root(&theme, use_direction(cx), rem);
        let corners = corners_of(&mut el, &theme, rem);
        let part = theme.for_part("card", &[("variant", self.variant.as_str())]);
        el.child(container_children(
            self.children,
            padding,
            corners,
            part,
            Some(crate::layout::LayoutContainerKind::Card),
            cx,
        ))
    }
}

// ----------------------------------------------------------------------------
// Section

/// Upstream `Section` `variant`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionVariant {
    /// The surface background. The default.
    #[default]
    Section,
    /// No background.
    Transparent,
    /// The muted background.
    Muted,
}

impl SectionVariant {
    fn as_str(self) -> &'static str {
        match self {
            SectionVariant::Section => "section",
            SectionVariant::Transparent => "transparent",
            SectionVariant::Muted => "muted",
        }
    }
}

/// Upstream `dividers`: a side with a border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionSide {
    /// A border along the top edge.
    Top,
    /// A border along the bottom edge.
    Bottom,
    /// A border along the inline start edge (the right, right to left).
    Start,
    /// A border along the inline end edge (the left, right to left).
    End,
}

/// A page region for grouping content, upstream `Section`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Section {
    variant: SectionVariant,
    size: Sizing,
    dividers: SmallVec<[SectionSide; 4]>,
    padding: Padding,
    style: StyleRefinement,
    children: SmallVec<[AnyElement; 2]>,
}

impl Section {
    /// An empty section: the section variant, no dividers, the default padding.
    pub fn new() -> Self {
        Section {
            variant: SectionVariant::Section,
            size: Sizing::default(),
            dividers: SmallVec::new(),
            padding: Padding::default(),
            style: StyleRefinement::default(),
            children: SmallVec::new(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `variant`.
        variant: SectionVariant,
    }

    /// Upstream `dividers`: the sides with a border.
    pub fn dividers(mut self, sides: impl IntoIterator<Item = SectionSide>) -> Self {
        self.dividers = sides.into_iter().collect();
        self
    }

    crate::layout::size_setters!();
    crate::layout::padding_setters!();
}

impl Default for Section {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for Section {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Section {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Section {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let dir = use_direction(cx);
        let rem = window.rem_size();
        let mut el = div().flex().flex_col().border_color(t.color.border);
        el = match self.variant {
            SectionVariant::Section => el.bg(t.color.background_surface),
            SectionVariant::Muted => el.bg(t.color.background_muted),
            SectionVariant::Transparent => el,
        };
        let one: AbsoluteLength = px(1.).into();
        for side in &self.dividers {
            el = match side {
                SectionSide::Top => el.border_t_1(),
                SectionSide::Bottom => el.border_b_1(),
                SectionSide::Start => el.border_start(dir, one),
                SectionSide::End => el.border_end(dir, one),
            };
        }
        el = self.size.apply(el);
        // Padding without a `padding` prop, per edge (upstream's section padding chain,
        // `Layout/container.stylex.ts`): the theme's per-edge or per-axis section padding,
        // then the nearest ancestor Section's explicit `padding` (not across a layer or a
        // layout root), then the theme's section padding, then step 4.
        el = el.p(t.spacing.s4);
        let variant = [("variant", self.variant.as_str())];
        let mut axes = Vec::new();
        for declaration in theme.declarations("section", &variant, None) {
            if let rustryx_theme::Declaration::Style(prop) = declaration {
                match prop {
                    rustryx_theme::StyleProp::PaddingInline(..)
                    | rustryx_theme::StyleProp::PaddingBlock(..) => axes.push(prop.clone()),
                    prop => rustryx_theme::apply_style(el.style(), prop),
                }
            }
        }
        if let Some(step) =
            rustryx_primitives::context::use_layer_context::<SectionPaddingPropagated>(cx)
                .and_then(|p| p.0)
        {
            el = el.p(step.token(t));
        }
        for prop in &axes {
            rustryx_theme::apply_style(el.style(), prop);
        }
        el = self.padding.apply(el, t, dir);
        // Inside a container it escapes the container's padding for an edge-to-edge
        // fill: the inline sides always, the top as the first child and the bottom
        // as the last (upstream `nestedStyles.outer`).
        if let Some(host) = rustryx_primitives::use_context::<ContainerPadding>(cx) {
            let place = rustryx_primitives::use_context::<crate::layout::ContainerChild>(cx)
                .unwrap_or_default();
            el = el
                .margin_start(dir, -host.inline_start)
                .margin_end(dir, -host.inline_end);
            if place.first {
                el = el.mt(-host.block_start);
            }
            if place.last {
                el = el.mb(-host.block_end);
            }
        }
        el.style().refine(&self.style);
        let padding = container_padding(el.style(), px(0.), rem, dir);
        // Its children lay out as its own, so one sized at 100% fills it (upstream's
        // children sit straight in the section's box).
        let children = crate::layout::host_children_contents(
            self.children,
            padding,
            ContainerCorners::default(),
        );
        // A Section with an explicit `padding` hands it to the Sections inside that have
        // none (upstream `sectionPaddingPropagationStyles`).
        let children = match self.padding.all {
            Some(step) => rustryx_primitives::provide_in_layer(
                SectionPaddingPropagated(Some(step)),
                children,
                cx,
            )
            .into_any_element(),
            None => children.into_any_element(),
        };
        el.child(crate::layout::padding_container(
            padding, None, children, cx,
        ))
    }
}

/// The explicit `padding` of the nearest Section above, which a Section without one
/// takes ahead of the theme's section padding (upstream `--_section-padding-propagated`).
/// It holds in its own layer only, and a layout root unsets it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SectionPaddingPropagated(pub Option<SpacingStep>);

// ----------------------------------------------------------------------------
// EmptyState

/// A placeholder for an area with no data, upstream `EmptyState`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct EmptyState {
    /// Where it was built: its announcement state is keyed by it.
    source: &'static std::panic::Location<'static>,
    title: SharedString,
    description: Option<SharedString>,
    icon: Option<AnyElement>,
    actions: Option<AnyElement>,
    heading_level: HeadingLevel,
    compact: bool,
    style: StyleRefinement,
}

impl EmptyState {
    /// Upstream `title`.
    #[track_caller]
    pub fn new(title: impl Into<SharedString>) -> Self {
        EmptyState {
            source: std::panic::Location::caller(),
            title: title.into(),
            description: None,
            icon: None,
            actions: None,
            heading_level: HeadingLevel::H3,
            compact: false,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `description`.
        ?description: SharedString,
        /// Upstream `headingLevel`: the title's level for the outline; not its size.
        heading_level: HeadingLevel,
        /// Upstream `isCompact`: less spacing, stacked actions.
        !compact,
    }

    /// Upstream `icon`: decorative art above the title.
    pub fn icon(mut self, icon: impl IntoElement) -> Self {
        self.icon = Some(icon.into_any_element());
        self
    }

    /// Upstream `actions`: buttons below the description.
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }
}

impl Styled for EmptyState {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for EmptyState {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dir = rustryx_i18n::use_direction(cx);
        let theme = current(window, cx);
        let t = theme.tokens();
        let compact = self.compact;
        // Not a live region: its title and description are announced once when they appear
        // or change after the window's first frame (AST-086 FR2), and not at all inside a
        // live container, which speaks its own content (AST-086 FR4).
        let text: SharedString = match &self.description {
            Some(description) => format!("{} {description}", self.title).into(),
            None => self.title.clone(),
        };
        let seen = window.use_keyed_state(ElementId::CodeLocation(*self.source), cx, |_, _| {
            None::<SharedString>
        });
        let previous = seen.read(cx).clone();
        if previous.as_ref() != Some(&text) {
            seen.update(cx, |s, _| *s = Some(text.clone()));
            let appears_later = previous.is_some() || rustryx_primitives::page_loaded(window, cx);
            if appears_later && !rustryx_primitives::in_live_container(cx) {
                window.defer(cx, move |window, cx| {
                    rustryx_primitives::announce(
                        text,
                        rustryx_primitives::Politeness::Polite,
                        window,
                        cx,
                    );
                });
            }
        }
        let mut el = div()
            .flex()
            .flex_col()
            .items_center()
            .text_center()
            .gap(if compact { t.spacing.s2 } else { t.spacing.s4 })
            .py(if compact { t.spacing.s4 } else { t.spacing.s8 })
            .px(if compact { t.spacing.s4 } else { t.spacing.s6 });
        let props: Vec<(&str, &str)> = compact
            .then_some(("variant", "compact"))
            .into_iter()
            .collect();
        theme.refine(el.style(), "empty-state", &props, None);
        el.style().refine(&self.style);
        let title_style = if compact {
            &t.text.label
        } else {
            &t.text.large
        };
        let title = Heading::new(self.heading_level, self.title)
            .text_style(title_style)
            .font_weight(t.font.weight.semibold)
            .text_color(t.color.text_primary);
        let description = self.description.map(|text| {
            div()
                .text_style(if compact {
                    &t.text.supporting
                } else {
                    &t.text.body
                })
                .text_color(t.color.text_secondary)
                .child(text)
        });
        let actions = self.actions.map(|actions| {
            let row = div()
                .flex_row_logical(dir)
                .items_center()
                .gap(t.spacing.s2)
                .mt(t.spacing.s1);
            if compact { row.flex_col() } else { row }.child(actions)
        });
        // Upstream's `aria-hidden` icon wrapper: decoration above the title.
        el.children(self.icon.map(|icon| div().aria_hidden(true).child(icon)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .max_w(px(360.))
                    .child(title)
                    .children(description),
            )
            .children(actions)
    }
}

// ----------------------------------------------------------------------------
// Docs

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

/// The docs entry of `Card`: its upstream props mapped to the Rust API, and its example.
pub const CARD_DOC: ComponentDoc = ComponentDoc {
    name: "Card",
    rust_type: "rustryx::components::containers::Card",
    props: &[
        p("width", RustApi::Method("width")),
        p("height", RustApi::Method("height")),
        p("maxWidth", RustApi::Method("max_width")),
        p("minHeight", RustApi::Method("min_height")),
        p("children", RustApi::Trait("ParentElement")),
        p("padding", RustApi::Method("padding")),
        p("variant", RustApi::Method("variant")),
        p("elevation", RustApi::Method("elevation")),
    ],
    example: include_str!("examples.rs"),
};

/// The docs entry of `Section`: its upstream props mapped to the Rust API, and its example.
pub const SECTION_DOC: ComponentDoc = ComponentDoc {
    name: "Section",
    rust_type: "rustryx::components::containers::Section",
    props: &[
        p("variant", RustApi::Method("variant")),
        p("width", RustApi::Method("width")),
        p("height", RustApi::Method("height")),
        p("maxWidth", RustApi::Method("max_width")),
        p("minHeight", RustApi::Method("min_height")),
        p("children", RustApi::Trait("ParentElement")),
        p("dividers", RustApi::Method("dividers")),
        p("padding", RustApi::Method("padding")),
        p("paddingInline", RustApi::Method("padding_inline")),
        p(
            "paddingInlineStart",
            RustApi::Method("padding_inline_start"),
        ),
        p("paddingInlineEnd", RustApi::Method("padding_inline_end")),
        p("paddingBlock", RustApi::Method("padding_block")),
        p("paddingBlockStart", RustApi::Method("padding_block_start")),
        p("paddingBlockEnd", RustApi::Method("padding_block_end")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};

/// The docs entry of `EmptyState`: its upstream props mapped to the Rust API, and its example.
pub const EMPTY_STATE_DOC: ComponentDoc = ComponentDoc {
    name: "EmptyState",
    rust_type: "rustryx::components::containers::EmptyState",
    props: &[
        p("title", RustApi::Argument("title")),
        p("description", RustApi::Method("description")),
        p("icon", RustApi::Method("icon")),
        p("actions", RustApi::Method("actions")),
        p("headingLevel", RustApi::Method("heading_level")),
        p("isCompact", RustApi::Method("compact")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("examples.rs"),
};

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> ResolvedTheme {
        ResolvedTheme::new(
            std::sync::Arc::new(rustryx_themes::neutral::theme()),
            rustryx_theme::Appearance::Light,
            1280.,
            rustryx_theme::Pointer::Fine,
        )
    }

    #[test]
    fn card_padding_comes_back_as_container_padding() {
        let theme = theme();
        let rem = px(16.);
        let border = theme.tokens().border.width.to_pixels(rem);
        let (_, padding) = Card::new()
            .padding(SpacingStep::S6)
            .root(&theme, Direction::Ltr, rem);
        let six = theme.tokens().spacing.s6.to_pixels(rem);
        // The padding is reduced by the border; the container padding adds it back.
        assert_eq!(padding.inline_start, six);
        assert!(border > px(0.));
    }
}

#[cfg(test)]
mod context_tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        AppContext as _, Context, IntoElement, ParentElement, Render, RenderOnce, TestAppContext,
        Window, div,
    };
    use rustryx_primitives::use_context;

    use super::Card;
    use crate::layout::{ContainerPadding, SpacingStep};

    #[derive(IntoElement)]
    struct Probe(Rc<RefCell<Option<ContainerPadding>>>);

    impl RenderOnce for Probe {
        fn render(self, _: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
            *self.0.borrow_mut() = use_context::<ContainerPadding>(cx);
            div()
        }
    }

    struct Root(Rc<RefCell<Option<ContainerPadding>>>);

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Card::new()
                .padding(SpacingStep::S4)
                .child(Probe(self.0.clone()))
        }
    }

    #[gpui::test]
    fn card_children_see_its_padding(cx: &mut TestAppContext) {
        cx.update(rustryx_theme::init);
        let seen = Rc::new(RefCell::new(None));
        let window = cx.add_window({
            let seen = seen.clone();
            move |_, _| Root(seen)
        });
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();
        let padding = seen.borrow().expect("the card provides its padding");
        assert!(padding.inline_start > gpui::px(0.), "{padding:?}");
    }
}

#[cfg(test)]
mod bleed_tests {
    use gpui::{
        Context, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div, px,
    };

    use super::Card;
    use crate::layout::{Divider, SpacingStep};

    struct Root;

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().p(px(50.)).child(
                Card::new()
                    .padding(SpacingStep::S4)
                    .width(px(300.))
                    .child(Divider::new().full_bleed(true)),
            )
        }
    }

    #[gpui::test]
    fn full_bleed_dividers_reach_the_card_edges(cx: &mut TestAppContext) {
        cx.update(rustryx_theme::init);
        let (_, cx) = cx.add_window_view(|_, _| Root);
        cx.run_until_parked();
        let quads = cx.update(|window, _| window.painted_quads());
        let scale = cx.update(|window, _| window.scale_factor());
        // The line: the thinnest quad.
        let line = quads
            .iter()
            .min_by(|a, b| a.bounds.size.height.0.total_cmp(&b.bounds.size.height.0))
            .unwrap();
        let left = line.bounds.origin.x.0 / scale;
        let width = line.bounds.size.width.0 / scale;
        // The card's whole box, 50..350, as CSS's `calc(100% + padding)`
        // with margins of minus the container padding gives.
        assert!((left - 50.).abs() < 0.5, "left {left}");
        assert!((width - 300.).abs() < 0.5, "width {width}");
    }
}

#[cfg(test)]
mod padding_propagation_tests {
    use gpui::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, TestAppContext,
        Window, div, px,
    };

    use super::Section;
    use crate::layout::SpacingStep;

    struct Root(Option<SpacingStep>);

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let outer = match self.0 {
                Some(step) => Section::new().padding(step),
                None => Section::new(),
            };
            outer.child(Section::new().child(div().debug_selector(|| "probe".into()).size(px(10.))))
        }
    }

    fn probe_left(step: Option<SpacingStep>, cx: &mut TestAppContext) -> f32 {
        let (_, cx) = cx.add_window_view(move |_, _| Root(step));
        cx.run_until_parked();
        f32::from(cx.debug_bounds("probe").expect("the probe draws").origin.x)
    }

    #[gpui::test]
    fn a_section_without_padding_takes_its_ancestors_explicit_padding(cx: &mut TestAppContext) {
        cx.update(rustryx_theme::init);
        // The nested Section escapes its parent's padding, so its content starts at its
        // own padding: the parent's explicit step 8 (32px) rather than the default 4.
        let left = probe_left(Some(SpacingStep::S8), cx);
        assert!((left - 32.).abs() < 0.5, "left {left}");
    }

    #[gpui::test]
    fn a_section_without_padding_under_a_default_section_keeps_the_default(
        cx: &mut TestAppContext,
    ) {
        cx.update(rustryx_theme::init);
        let left = probe_left(None, cx);
        assert!((left - 16.).abs() < 0.5, "left {left}");
    }
}

#[cfg(test)]
mod empty_state_announce_tests {
    use gpui::{Context, IntoElement, ParentElement, Render, TestAppContext, Window, div};
    use rustryx_primitives::{Politeness, announce::announcement, announcer};

    use super::EmptyState;

    struct Host {
        later: bool,
        live: bool,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let later = self
                .later
                .then(|| EmptyState::new("No messages").description("All caught up"));
            let content = div().child(EmptyState::new("Nothing yet")).children(later);
            let content = if self.live {
                rustryx_primitives::provide_live_container(content, cx).into_any_element()
            } else {
                content.into_any_element()
            };
            div().child(announcer()).child(content)
        }
    }

    fn polite(cx: &mut gpui::VisualTestContext) -> String {
        cx.update(|window, cx| announcement(Politeness::Polite, window, cx).to_string())
    }

    // AST-086 FR2: present at the first frame, it says nothing; appearing later, it is
    // announced once.
    #[gpui::test]
    fn an_empty_state_that_appears_later_is_announced(cx: &mut TestAppContext) {
        cx.update(rustryx_theme::init);
        let (host, cx) = cx.add_window_view(|_, _| Host {
            later: false,
            live: false,
        });
        cx.run_until_parked();
        assert_eq!(polite(cx), "");
        host.update(cx, |h, cx| {
            h.later = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(polite(cx), "No messages All caught up");
    }

    // AST-086 FR4: inside a live container, the container speaks its content.
    #[gpui::test]
    fn an_empty_state_inside_a_live_container_says_nothing(cx: &mut TestAppContext) {
        cx.update(rustryx_theme::init);
        let (host, cx) = cx.add_window_view(|_, _| Host {
            later: false,
            live: true,
        });
        cx.run_until_parked();
        host.update(cx, |h, cx| {
            h.later = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(polite(cx), "");
    }
}
