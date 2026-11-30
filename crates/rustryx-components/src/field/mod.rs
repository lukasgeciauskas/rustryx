//! Field parts shared by form controls: FieldLabel, FieldStatus and the
//! Field container, and FormLayout. Upstream: `Field/`, `FieldStatus/`,
//! `FormLayout/`.

pub(crate) mod entry_report;
mod form_layout;
#[cfg(test)]
mod label_tests;

#[cfg(test)]
pub(crate) use form_layout::resolved;
pub use form_layout::{EntryErrorBehavior, FormDirection, FormLayout, Optionality};
pub(crate) use form_layout::{entry_error_behavior, form_context, resolve};

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, Hsla, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, StyleRefinement, Styled, Window, canvas, div, prelude::*, relative,
};
use rustryx_i18n::{LogicalStyled, current as i18n};
use rustryx_primitives::{Politeness, announce};
use rustryx_theme::{ThemeStyled, Tokens, current};

use crate::doc::{ComponentDoc, PropMapping, RustApi};
use crate::icon::{Icon, IconDefaultSize, IconSize};
use crate::layout::VisuallyHidden;

/// Upstream `InputStatusType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusType {
    /// The value is invalid: the error colors, and the field is marked invalid.
    Error,
    /// A warning: the warning colors.
    Warning,
    /// The value passed: the success colors.
    Success,
}

impl StatusType {
    /// The upstream name of the status: `error`, `warning` or `success`.
    pub fn as_str(self) -> &'static str {
        match self {
            StatusType::Error => "error",
            StatusType::Warning => "warning",
            StatusType::Success => "success",
        }
    }

    /// (background, foreground): the status's muted pair.
    pub fn colors(self, t: &Tokens) -> (Hsla, Hsla) {
        let c = &t.color;
        match self {
            StatusType::Error => (c.error_muted, c.on_error_muted),
            StatusType::Warning => (c.warning_muted, c.on_warning_muted),
            StatusType::Success => (c.success_muted, c.on_success_muted),
        }
    }

    fn icon(self) -> &'static str {
        self.as_str()
    }
}

/// Upstream `InputStatus`: a field's validation state, `{type, message}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputStatus {
    /// Upstream `type`: which status.
    pub status: StatusType,
    /// Upstream `message`: the text under the field; `None` marks the field and shows nothing.
    pub message: Option<SharedString>,
}

impl InputStatus {
    /// An error with this message.
    pub fn error(message: impl Into<SharedString>) -> Self {
        InputStatus {
            status: StatusType::Error,
            message: Some(message.into()),
        }
    }

    /// A warning with this message.
    pub fn warning(message: impl Into<SharedString>) -> Self {
        InputStatus {
            status: StatusType::Warning,
            message: Some(message.into()),
        }
    }

    /// A success with this message.
    pub fn success(message: impl Into<SharedString>) -> Self {
        InputStatus {
            status: StatusType::Success,
            message: Some(message.into()),
        }
    }

    /// A status with no message: it still marks the field (an error sets
    /// it invalid) but shows nothing.
    pub fn bare(status: StatusType) -> Self {
        InputStatus {
            status,
            message: None,
        }
    }
}

// ----------------------------------------------------------------------------
// The label's control

/// The control a field's label names, upstream's `inputID` and the label's `htmlFor`: where
/// the field's control was painted last frame, so a press on the label (or its description)
/// reaches the control as a browser's `<label for>` does.
#[derive(Clone, Default)]
pub struct LabelTarget(Rc<Cell<Option<Bounds<Pixels>>>>);

impl LabelTarget {
    /// A probe filling its parent (absolutely placed) that records where the control is.
    fn probe(&self) -> impl IntoElement {
        let cell = self.0.clone();
        canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }

    /// The browser's label activation: focuses the control the label names (the first tab
    /// stop painted in the field's control, in document order: a text field's input, a
    /// select's trigger, a slider's thumb), then clicks it, as a `<label>`'s simulated click
    /// does, which opens a popup trigger (a Selector, a DateInput's calendar, a FileInput's
    /// picker) and does nothing more to a text field. False when the field has no focusable
    /// control.
    pub fn activate(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(bounds) = self.0.get() else {
            return false;
        };
        let handles = window.focus_handles_within(bounds, cx);
        let Some(control) = handles
            .iter()
            .find(|handle| handle.tab_stop)
            .or(handles.first())
            .cloned()
        else {
            return false;
        };
        window.focus(&control, cx);
        window.click(&control, cx);
        true
    }
}

// ----------------------------------------------------------------------------
// FieldLabel

/// A field's label, optional/required marker and description, upstream
/// `FieldLabel`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct FieldLabel {
    label: SharedString,
    /// Upstream `labelID`: names the label's node for a group to point at.
    label_id: Option<SharedString>,
    /// Upstream `isGroupLabel`: the label names a group of controls, not one.
    group_label: bool,
    description: Option<SharedString>,
    label_hidden: bool,
    disabled: bool,
    optional: bool,
    required: bool,
    label_icon: Option<AnyElement>,
    label_tooltip: Option<SharedString>,
    target: Option<LabelTarget>,
    style: StyleRefinement,
}

impl FieldLabel {
    /// A label with this text: no description, marker, icon or tooltip.
    pub fn new(label: impl Into<SharedString>) -> Self {
        FieldLabel {
            label: label.into(),
            label_id: None,
            group_label: false,
            description: None,
            label_hidden: false,
            disabled: false,
            optional: false,
            required: false,
            label_icon: None,
            label_tooltip: None,
            target: None,
            style: StyleRefinement::default(),
        }
    }

    /// Upstream `inputID` (the label's `htmlFor`): the control a press on the label (or its
    /// description) focuses and clicks, as a browser's `<label for>` does. A group label
    /// names no single control and takes none.
    pub fn target(mut self, target: LabelTarget) -> Self {
        self.target = Some(target);
        self
    }

    rustryx_primitives::setters! {
        /// Upstream `labelTooltip`: help in an InfoTip after the label.
        ?label_tooltip: SharedString,
        /// Upstream `labelID`: the label's own node name (fork patch R15's
        /// `aria_id`), for a grouping control to take as its name.
        ?label_id: SharedString,
        /// Upstream `isGroupLabel`: the label names a group of controls (a radio group,
        /// a checkbox group) rather than one control: it is not a `<label>` (no label
        /// role) and is reached through `label_id`.
        !group_label,
        /// Upstream `description`: supporting text under the label.
        ?description: SharedString,
        /// Upstream `isLabelHidden`: kept for assistive technology only.
        !label_hidden,
        /// Upstream `isDisabled`: the label greys out.
        !disabled,
        /// Upstream `isOptional`: "∙ Optional" after the label.
        !optional,
        /// Upstream `isRequired`: "∙ Required" after the label.
        !required,
    }

    /// Upstream `labelIcon`: before the label, `sm` unless sized.
    pub fn label_icon(mut self, icon: impl IntoElement) -> Self {
        self.label_icon = Some(icon.into_any_element());
        self
    }

    /// Takes an optional icon, for controls that forward theirs.
    pub(crate) fn label_icon_opt(mut self, icon: Option<AnyElement>) -> Self {
        self.label_icon = icon;
        self
    }

    /// Takes an optional description, for controls that forward theirs.
    pub(crate) fn description_opt(mut self, description: Option<SharedString>) -> Self {
        self.description = description;
        self
    }

    /// Takes an optional label tooltip, for controls that forward theirs.
    pub(crate) fn label_tooltip_opt(mut self, tooltip: Option<SharedString>) -> Self {
        self.label_tooltip = tooltip;
        self
    }
}

impl Styled for FieldLabel {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for FieldLabel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let i18n = i18n(cx);
        let node_id = ElementId::Name(
            format!(
                "field-label-{}",
                self.label_id.clone().unwrap_or_else(|| self.label.clone())
            )
            .into(),
        );
        // Upstream labelTooltip: an InfoTip named "About <label>" after the
        // label. Under a hidden label it takes no room until keyboard focus
        // reaches it.
        let info = self.label_tooltip.clone().map(|help| {
            crate::overlay::InfoTip::new(
                ElementId::Name(format!("{}-label-tooltip", self.label).into()),
                help,
            )
            .label(i18n.format(
                "@astryx.field.labelTooltip",
                &[("label", self.label.as_ref().into())],
            ))
            .hidden_until_focus(self.label_hidden)
        });
        if self.label_hidden {
            let text = match &self.description {
                Some(d) => format!("{}, {d}", self.label),
                None => self.label.to_string(),
            };
            return div()
                .flex()
                .flex_col()
                .child(VisuallyHidden::new().child(text))
                .children(info)
                .into_any_element();
        }
        // FR5 of FormLayout: the marker that restates the form's default
        // is left out; an optional marker wins over a required one.
        let resolved = resolve(self.required, self.optional, cx);
        let marker = if resolved.shows_optional {
            Some(i18n.t("@astryx.field.optional"))
        } else if resolved.shows_required {
            Some(i18n.t("@astryx.field.required"))
        } else {
            None
        };
        let color = if self.disabled {
            t.color.text_disabled
        } else {
            t.color.text_primary
        };
        let label_text = self.label.clone();
        let mut label = div()
            .flex_row_logical(rustryx_i18n::use_direction(cx))
            .items_center()
            .gap(t.spacing.s1)
            .text_size(t.text.label.size)
            .line_height(relative(t.text.label.leading))
            .font_weight(t.font.weight.semibold)
            .text_color(color)
            .children(
                self.label_icon
                    .map(|icon| rustryx_primitives::provide(IconDefaultSize(IconSize::Sm), icon)),
            )
            .child(self.label)
            .children(marker.map(|marker| {
                // Upstream's `aria-hidden` dot: the label reads "… Optional", not the
                // separator.
                div()
                    .flex()
                    .flex_row_logical(rustryx_i18n::use_direction(cx))
                    .text_size(t.text.supporting.size)
                    .line_height(relative(t.text.supporting.leading))
                    .font_weight(t.font.weight.normal)
                    .text_color(t.color.text_secondary)
                    .child(div().aria_hidden(true).child("∙\u{a0}"))
                    .child(marker)
            }));
        theme.refine(label.style(), "field-label", &[], None);
        label.style().refine(&self.style);
        // A `<label for>`: a press on it focuses and clicks the control it names; a group's
        // label names no one control, and a disabled control takes nothing.
        let activation = self
            .target
            .clone()
            .filter(|_| !self.group_label && !self.disabled);
        let label = match activation.clone() {
            Some(target) => label
                .id(ElementId::Name(
                    format!(
                        "field-label-text-{}",
                        self.label_id.clone().unwrap_or_else(|| label_text.clone())
                    )
                    .into(),
                ))
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    target.activate(window, cx);
                })
                .into_any_element(),
            None => label.into_any_element(),
        };
        let label = match info {
            Some(info) => div()
                .flex_row_logical(rustryx_i18n::use_direction(cx))
                .items_center()
                .gap(t.spacing.s1)
                .child(label)
                .child(info)
                .into_any_element(),
            None => label.into_any_element(),
        };
        // Right to left the label and its description align to the right, as text
        // starts there.
        let mut root = div()
            .flex()
            .flex_col()
            .min_w_0()
            .when(rustryx_i18n::use_direction(cx).is_rtl(), |d| {
                d.with_direction(rustryx_i18n::Direction::Rtl).items_start()
            });
        if let Some(name) = self.label_id.clone() {
            root = root.debug_selector(move || name.to_string());
        }
        let root = root.id(node_id);
        // A `<label>` names one control; a group's label is plain text the group is
        // labelled by.
        // A `<label>`'s name is its text, for the control its `labelID` labels.
        let root = if self.group_label {
            root
        } else {
            root.role(gpui::Role::Label).aria_label(label_text.clone())
        };
        let root = match self.label_id.clone() {
            Some(name) => root.aria_id(name),
            None => root,
        };
        let label_id = self.label_id.clone();
        root.child(label)
            .children(self.description.map(|description| {
                let el = div()
                    .text_style(&t.text.supporting)
                    .font_weight(t.font.weight.normal)
                    .text_color(t.color.text_secondary)
                    .child(description.clone());
                if activation.is_none() && label_id.is_none() {
                    return el.into_any_element();
                }
                let id = match &label_id {
                    Some(name) => format!("{name}-description"),
                    None => format!("field-description-{label_text}"),
                };
                let mut el = el.id(ElementId::Name(id.into()));
                // A press on the description reaches the control too, so the label and its
                // description are one target (upstream forwards the description's clicks).
                if let Some(target) = activation {
                    el = el.cursor_pointer().on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        target.activate(window, cx);
                    });
                }
                // Upstream `descriptionID`, for the control's `aria-describedby`.
                if let Some(name) = label_id {
                    el = el
                        .role(gpui::Role::Paragraph)
                        .aria_label(description)
                        .aria_id(Field::description_name(&name));
                }
                el.into_any_element()
            }))
            .into_any_element()
    }
}

// ----------------------------------------------------------------------------
// FieldStatus

/// Upstream FieldStatus `variant`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldStatusVariant {
    /// Tucked under a bordered input, overlapping its bottom edge.
    #[default]
    Attached,
    /// Its own box with a status icon, for checkboxes, switches and custom
    /// controls.
    Detached,
}

impl FieldStatusVariant {
    fn as_str(self) -> &'static str {
        match self {
            FieldStatusVariant::Attached => "attached",
            FieldStatusVariant::Detached => "detached",
        }
    }
}

#[derive(Default)]
struct Announced(Option<(StatusType, SharedString)>);

/// A field's validation message, upstream `FieldStatus`. It announces
/// itself when it appears and whenever its message or type changes:
/// assertively for errors, politely otherwise.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct FieldStatus {
    id: ElementId,
    status: StatusType,
    message: SharedString,
    variant: FieldStatusVariant,
    /// Announces without drawing a box (`tooltip` placement).
    announce_only: bool,
    /// Upstream `statusMessageID`: the message's node name (fork patch R15), for a
    /// control's `aria-describedby`.
    message_id: Option<SharedString>,
    style: StyleRefinement,
}

impl FieldStatus {
    /// Upstream `id`, `type` and `message`.
    pub fn new(
        id: impl Into<ElementId>,
        status: StatusType,
        message: impl Into<SharedString>,
    ) -> Self {
        FieldStatus {
            id: id.into(),
            status,
            message: message.into(),
            variant: FieldStatusVariant::Attached,
            announce_only: false,
            message_id: None,
            style: StyleRefinement::default(),
        }
    }

    pub(crate) fn announce_only(mut self) -> Self {
        self.announce_only = true;
        self
    }

    /// Names the message's node (fork patch R15), upstream `statusMessageID`, so a
    /// control can be described by it.
    pub fn message_id(mut self, name: impl Into<SharedString>) -> Self {
        self.message_id = Some(name.into());
        self
    }

    rustryx_primitives::setters! {
        /// Upstream `variant`.
        variant: FieldStatusVariant,
    }
}

impl Styled for FieldStatus {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for FieldStatus {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dir = rustryx_i18n::use_direction(cx);
        let theme = current(window, cx);
        let t = theme.tokens();
        let rem = window.rem_size();

        let announced = window.use_keyed_state(
            ElementId::Name(format!("{:?}-announced", self.id).into()),
            cx,
            |_, _| Announced::default(),
        );
        let now = (self.status, self.message.clone());
        if announced.read(cx).0.as_ref() != Some(&now) {
            announced.update(cx, |a, _| a.0 = Some(now));
            let politeness = if self.status == StatusType::Error {
                Politeness::Assertive
            } else {
                Politeness::Polite
            };
            announce(self.message.clone(), politeness, window, cx);
        }
        if self.announce_only {
            return div().id(self.id).into_any_element();
        }

        let (bg, fg) = self.status.colors(t);
        // Forced colors drop the status fill; a 1px CanvasText edge keeps its shape
        // (upstream `base`'s forced-colors outline).
        let edge = crate::focus::forced_edge(cx);
        let mut el = div()
            .relative()
            .text_start(dir)
            .text_size(t.text.supporting.size)
            .line_height(relative(t.text.supporting.leading))
            .bg(bg)
            .text_color(fg)
            .px(t.spacing.s2);
        el = match self.variant {
            FieldStatusVariant::Attached => {
                // It slides under the input's bottom edge by the overlap.
                let overlap = t.spacing.s1_5.to_pixels(rem);
                el.mt(-overlap)
                    .pt(overlap + t.spacing.s2.to_pixels(rem))
                    .pb(t.spacing.s2)
                    .rounded_b(t.radius.element)
                    .child(self.message.clone())
                    .children(edge.map(|e| e.rounded_b(t.radius.element)))
            }
            FieldStatusVariant::Detached => {
                let line = t.text.supporting.size.to_pixels(rem) * t.text.supporting.leading;
                let mut icon = Icon::new(self.status.icon()).size(IconSize::Sm);
                theme.refine(
                    icon.style(),
                    "field-status-icon",
                    &[("type", self.status.as_str())],
                    None,
                );
                el.mt(t.spacing.s1)
                    .py(t.spacing.s2)
                    .rounded(t.radius.element)
                    .child(
                        div()
                            .flex_row_logical(dir)
                            .items_start()
                            .gap(t.spacing.s1)
                            .child(div().flex().flex_none().items_center().h(line).child(icon))
                            .child(div().min_w_0().child(self.message.clone())),
                    )
                    .children(edge.map(|e| e.rounded(t.radius.element)))
            }
        };
        theme.refine(
            el.style(),
            "field-status",
            &[
                ("type", self.status.as_str()),
                ("variant", self.variant.as_str()),
            ],
            None,
        );
        el.style().refine(&self.style);
        let el = el.id(self.id);
        match self.message_id {
            Some(name) => el
                .role(gpui::Role::Paragraph)
                .aria_label(self.message)
                .aria_id(name)
                .into_any_element(),
            None => el.into_any_element(),
        }
    }
}

// ----------------------------------------------------------------------------
// Field

/// Upstream Field `statusVariant`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StatusPlacement {
    /// Tucked under a bordered, fixed-height control.
    #[default]
    Attached,
    /// Its own box below the control.
    Detached,
    /// No message box: the control's status icon carries it, and the
    /// message describes the field and announces itself, and the icon's
    /// tooltip shows it.
    Tooltip,
}

/// The shell of a custom control: a label above, the control, and a status
/// below, upstream `Field`.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct Field {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    label_hidden: bool,
    label_id: Option<SharedString>,
    group_label: bool,
    disabled: bool,
    optional: bool,
    required: bool,
    label_icon: Option<AnyElement>,
    label_tooltip: Option<SharedString>,
    status: Option<InputStatus>,
    status_placement: StatusPlacement,
    width: Option<gpui::Length>,
    style: StyleRefinement,
    children: smallvec::SmallVec<[AnyElement; 1]>,
}

impl Field {
    /// The node name of the description of a field whose `label_id` is `label_id`
    /// (upstream `descriptionID`), for its control's `aria-describedby`.
    pub fn description_name(label_id: &str) -> SharedString {
        format!("{label_id}-description").into()
    }

    /// The node name of the status message of a field whose `label_id` is `label_id`
    /// (upstream `statusMessageID`), for its control's `aria-describedby`.
    pub fn status_name(label_id: &str) -> SharedString {
        format!("{label_id}-status").into()
    }

    /// Upstream `label`.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Field {
            id: id.into(),
            label: label.into(),
            description: None,
            label_hidden: false,
            label_id: None,
            group_label: false,
            disabled: false,
            optional: false,
            required: false,
            label_icon: None,
            label_tooltip: None,
            status: None,
            status_placement: StatusPlacement::Attached,
            width: None,
            style: StyleRefinement::default(),
            children: smallvec::SmallVec::new(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream `description`: between the label and the control.
        ?description: SharedString,
        /// Upstream `isLabelHidden`.
        !label_hidden,
        /// Upstream `labelID`: the label's own node name, for a grouping control.
        ?label_id: SharedString,
        /// Upstream `isGroupLabel`: the field wraps a group of controls, so its label
        /// is the group's name rather than one control's `<label>`.
        !group_label,
        /// Upstream `isDisabled`: greys the label.
        !disabled,
        /// Upstream `isOptional`.
        !optional,
        /// Upstream `isRequired`.
        !required,
        /// Upstream `labelTooltip`: help in an InfoTip after the label.
        ?label_tooltip: SharedString,
        /// Upstream `status`.
        ?status: InputStatus,
        /// Upstream `statusVariant`.
        status_placement: StatusPlacement,
        /// Upstream `width`: the whole field.
        ?width: gpui::Length,
    }

    /// Upstream `labelIcon`.
    pub fn label_icon(mut self, icon: impl IntoElement) -> Self {
        self.label_icon = Some(icon.into_any_element());
        self
    }

    pub(crate) fn description_opt(mut self, description: Option<SharedString>) -> Self {
        self.description = description;
        self
    }
}

impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens();
        let form = form_context(cx);
        let beside = form.direction == FormDirection::HorizontalLabels;
        // Beside its control, a label goes without its description, which
        // moves above the control.
        let (label_description, description) = if beside {
            (None, self.description.clone())
        } else {
            (self.description.clone(), None)
        };
        let mut label = FieldLabel::new(self.label)
            .description_opt(label_description)
            .group_label(self.group_label)
            .label_hidden(self.label_hidden)
            .disabled(self.disabled)
            .optional(self.optional)
            .required(self.required)
            .label_icon_opt(self.label_icon)
            .label_tooltip_opt(self.label_tooltip.clone());
        if let Some(name) = self.label_id.clone() {
            label = label.label_id(name);
        }
        // Upstream `inputID`: the label (and its description) press the field's control,
        // found where it painted last frame.
        let target = (!self.group_label).then(|| {
            window
                .use_keyed_state(
                    ElementId::Name(format!("{:?}-label-target", self.id).into()),
                    cx,
                    |_, _| LabelTarget::default(),
                )
                .read(cx)
                .clone()
        });
        if let Some(target) = target.clone() {
            label = label.target(target);
        }
        let controls = |children: smallvec::SmallVec<[AnyElement; 1]>| match &target {
            Some(target) => div()
                .flex()
                .flex_col()
                .relative()
                .children(children)
                .child(target.probe())
                .into_any_element(),
            None => div()
                .flex()
                .flex_col()
                .children(children)
                .into_any_element(),
        };
        let status = self.status.and_then(|status| {
            let message = status.message?;
            Some(
                FieldStatus::new(
                    ElementId::Name(format!("{:?}-status", self.id).into()),
                    status.status,
                    message,
                )
                .variant(match self.status_placement {
                    StatusPlacement::Attached => FieldStatusVariant::Attached,
                    StatusPlacement::Detached | StatusPlacement::Tooltip => {
                        FieldStatusVariant::Detached
                    }
                }),
            )
            .map(|status| match self.label_id.as_ref() {
                Some(name) => status.message_id(Field::status_name(name)),
                None => status,
            })
            .map(|status| {
                if self.status_placement == StatusPlacement::Tooltip {
                    status.announce_only()
                } else {
                    status
                }
            })
        });
        let control = match self.status_placement {
            // The status slides under the control: listed first and laid
            // out in reverse, so the control paints over the overlap.
            StatusPlacement::Attached => div()
                .flex()
                .flex_col_reverse()
                .children(status)
                .child(controls(self.children))
                .into_any_element(),
            StatusPlacement::Detached | StatusPlacement::Tooltip => div()
                .flex()
                .flex_col()
                .child(controls(self.children))
                .children(status)
                .into_any_element(),
        };
        if beside {
            return horizontal_labels(
                self.id,
                label,
                description,
                self.label_hidden,
                control,
                &theme,
                &self.style,
                window,
            )
            .into_any_element();
        }
        let mut el = div().flex().flex_col().min_w_0();
        if !self.label_hidden {
            el = el.gap(t.spacing.s1);
        }
        if let Some(width) = self.width {
            // A sized field starts from the inline start: right to left, the right.
            let rtl = rustryx_i18n::use_direction(cx).is_rtl();
            el = el.w(width).when(rtl, |el| el.ml_auto());
        }
        theme.refine(el.style(), "field", &[], None);
        el.style().refine(&self.style);
        el.id(self.id)
            .child(label)
            .child(control)
            .into_any_element()
    }
}

/// A Field in a `horizontal-labels` FormLayout, upstream's `display:
/// contents` box: its label cell and its column of description, control and
/// status are the layout grid's items (or, collapsed, its column's).
#[allow(clippy::too_many_arguments)]
fn horizontal_labels(
    id: ElementId,
    label: FieldLabel,
    description: Option<SharedString>,
    label_hidden: bool,
    control: AnyElement,
    theme: &rustryx_theme::ResolvedTheme,
    style: &StyleRefinement,
    window: &mut Window,
) -> impl IntoElement {
    let t = theme.tokens();
    let rem = window.rem_size();
    // The label's first line meets the control's text line.
    let cell = div()
        .pt(t.border.width.to_pixels(rem) + t.spacing.s1.to_pixels(rem))
        .min_w_0()
        .child(label);
    let description = description.map(|description| {
        if label_hidden {
            VisuallyHidden::new().child(description).into_any_element()
        } else {
            div()
                .text_style(&t.text.supporting)
                .text_color(t.color.text_secondary)
                .child(description)
                .into_any_element()
        }
    });
    let column = div()
        .flex()
        .flex_col()
        .min_w_0()
        .children(description)
        .child(control);
    let mut el = div().id(id).display_contents();
    theme.refine(
        el.style(),
        "field",
        &[("layout", "horizontal-labels")],
        None,
    );
    el.style().refine(style);
    el.child(cell).child(column)
}

// ----------------------------------------------------------------------------
// Docs

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

const NO_IDS: &str = "GPUI ties labels to controls through the accessibility tree, not ids";

/// The docs entry of `Field`: its upstream props mapped to the Rust API, and its example.
pub const FIELD_DOC: ComponentDoc = ComponentDoc {
    name: "Field",
    rust_type: "rustryx::components::field::Field",
    props: &[
        p("label", RustApi::Argument("label")),
        p("inputID", RustApi::Waived(NO_IDS)),
        p("labelID", RustApi::Method("label_id")),
        p("isGroupLabel", RustApi::Method("group_label")),
        p("children", RustApi::Trait("ParentElement")),
        p("isLabelHidden", RustApi::Method("label_hidden")),
        p("isDisabled", RustApi::Method("disabled")),
        p("description", RustApi::Method("description")),
        p("descriptionID", RustApi::Waived(NO_IDS)),
        p("isOptional", RustApi::Method("optional")),
        p("isRequired", RustApi::Method("required")),
        p("labelIcon", RustApi::Method("label_icon")),
        p("labelTooltip", RustApi::Method("label_tooltip")),
        p("status", RustApi::Method("status")),
        p("statusVariant", RustApi::Method("status_placement")),
        p("width", RustApi::Method("width")),
        p("ref", RustApi::Waived("GPUI elements have no refs")),
        p("xstyle", RustApi::Trait("Styled")),
        p("className", RustApi::Trait("Styled")),
        p("style", RustApi::Trait("Styled")),
    ],
    example: include_str!("../choice/examples.rs"),
};

/// The docs entry of `FieldStatus`: its upstream props mapped to the Rust API, and its example.
pub const FIELD_STATUS_DOC: ComponentDoc = ComponentDoc {
    name: "FieldStatus",
    rust_type: "rustryx::components::field::FieldStatus",
    props: &[
        p("type", RustApi::Argument("status")),
        p("message", RustApi::Argument("message")),
        p("id", RustApi::Argument("id")),
        p("variant", RustApi::Method("variant")),
    ],
    example: include_str!("../choice/examples.rs"),
};

/// The docs entry of `FormLayout`: its upstream props mapped to the Rust API, and its example.
pub const FORM_LAYOUT_DOC: ComponentDoc = ComponentDoc {
    name: "FormLayout",
    rust_type: "rustryx::components::field::FormLayout",
    props: &[
        p("direction", RustApi::Method("direction")),
        p("defaultOptionality", RustApi::Method("optionality")),
        p(
            "defaultEntryErrorBehavior",
            RustApi::Method("entry_error_behavior"),
        ),
        p("children", RustApi::Trait("ParentElement")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: include_str!("../input/examples.rs"),
};
