//! RichTextEditor (upstream packages/richtext/src/RichTextEditor.tsx): a
//! WYSIWYG rich text editor on the document engine, in TextArea's field
//! chrome, with every plugin upstream's editor composes ([plugins]), a
//! toolbar slot that reaches the editor ([use_rich_text_editor]), the
//! [RichTextPlugin] extension point and the imperative [RichTextEditorHandle].

pub mod context_menu;
pub mod handle;
pub mod plugin;
pub mod plugins;

#[cfg(test)]
pub(crate) mod tests;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, Focusable as _, IntoElement, Length, ParentElement,
    RenderOnce, Role, SharedString, StyleRefinement, Styled, Window, div, prelude::*, rems,
};
use rustryx_components::field::{Field, InputStatus, StatusPlacement, StatusType};
use rustryx_components::input::control::{Chrome, control_box, status_indicator};
use rustryx_i18n::{LogicalStyled as _, use_direction};
use rustryx_primitives::{
    ElementSize, Politeness, announce, is_focus_visible, provide, resolve_size,
};
use rustryx_syntax::CodeLanguage;
use rustryx_theme::{ThemeStyled as _, current, scope};

pub use handle::{
    EMPTY_EDITOR_STATE_JSON, RichTextEditorContext, RichTextEditorHandle, RichTextEditorRef,
    use_rich_text_editor,
};
pub use plugin::RichTextPlugin;

use crate::editor::{
    ReconcileOptions, RichTextEditorState, SelectionLook, SurfaceSettings, SurfaceStyle,
    editing_surface,
};
use crate::lexical::history::{Clock, create_empty_history_state, register_history};
use crate::lexical::link::register_link;
use crate::lexical::list::register_list;
use crate::lexical::rich_text::{
    register_horizontal_rule, register_rich_text, register_tab_indentation,
};
use crate::lexical::table::{register_table_plugin_with, set_scrollable_tables_active};
use crate::lexical::{
    Editor, EditorConfig, EditorState, HISTORY_MERGE_TAG, NodeRegistration, Unregister,
    UpdateOptions,
};
use crate::markdown::extensions::RichTextMarkdownExtension;
use crate::markdown::lexical_markdown::{Transformer, register_markdown_shortcuts};
use crate::markdown::serializers::rich_text_default_nodes;
use crate::markdown::table::default_transformers;
use handle::HandleShared;
use plugins::char_count;

/// The editor's size (upstream RichTextEditorSize): lg adds block padding.
pub type RichTextEditorSize = ElementSize;

type ChangeCallback = Rc<dyn Fn(&EditorState, &Editor, &mut Window, &mut App)>;

/// What lives as long as one editor: its state, its plugins' registrations
/// and the parts that follow its props.
struct EditorHost {
    state: Entity<RichTextEditorState>,
    shared: Rc<HandleShared>,
    plugins: Vec<(SharedString, Unregister)>,
    synced_editable: bool,
    shortcuts: Option<(bool, Vec<Transformer>, Unregister)>,
    task_editing: Option<(bool, Unregister)>,
    extensions: Option<Unregister>,
    count: Rc<Cell<usize>>,
    announced: Option<usize>,
    focused_once: bool,
    _text_listener: Unregister,
}

impl Drop for EditorHost {
    fn drop(&mut self) {
        for (_, f) in self.plugins.drain(..) {
            f();
        }
        if let Some((_, _, f)) = self.shortcuts.take() {
            f();
        }
        if let Some((_, f)) = self.task_editing.take() {
            f();
        }
        if let Some(f) = self.extensions.take() {
            f();
        }
    }
}

fn same_transformers(a: &[Transformer], b: &[Transformer]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.ptr_eq(y))
}

/// RichTextEditor. See the module docs.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct RichTextEditor {
    id: ElementId,
    label: SharedString,
    label_hidden: bool,
    description: Option<SharedString>,
    optional: bool,
    required: bool,
    default_value: Option<String>,
    on_change: Option<ChangeCallback>,
    placeholder: Option<SharedString>,
    read_only: bool,
    disabled: bool,
    status: Option<InputStatus>,
    status_placement: StatusPlacement,
    width: Option<Length>,
    min_height: Length,
    label_tooltip: Option<SharedString>,
    size: Option<ElementSize>,
    nodes: Vec<NodeRegistration>,
    toolbar: Option<AnyElement>,
    plugins: Vec<Rc<dyn RichTextPlugin>>,
    markdown_shortcuts: bool,
    transformers: Option<Vec<Transformer>>,
    markdown_extensions: Vec<RichTextMarkdownExtension>,
    code_languages: Vec<CodeLanguage>,
    auto_focus: bool,
    tab_escape_hint: Option<SharedString>,
    max_length: Option<usize>,
    namespace: String,
    spell_check: bool,
    handle_ref: Option<RichTextEditorRef>,
    style: StyleRefinement,
}

impl RichTextEditor {
    /// Upstream label (always the editor's accessible name).
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        RichTextEditor {
            id: id.into(),
            label: label.into(),
            label_hidden: false,
            description: None,
            optional: false,
            required: false,
            default_value: None,
            on_change: None,
            placeholder: None,
            read_only: false,
            disabled: false,
            status: None,
            status_placement: StatusPlacement::Attached,
            width: None,
            min_height: rems(4.5).into(),
            label_tooltip: None,
            size: None,
            nodes: Vec::new(),
            toolbar: None,
            plugins: Vec::new(),
            markdown_shortcuts: true,
            transformers: None,
            markdown_extensions: Vec::new(),
            code_languages: Vec::new(),
            auto_focus: false,
            tab_escape_hint: None,
            max_length: None,
            namespace: "astryx-editor".into(),
            spell_check: true,
            handle_ref: None,
            style: StyleRefinement::default(),
        }
    }

    rustryx_primitives::setters! {
        /// Upstream isLabelHidden: hidden visually, still the editor's name.
        !label_hidden,
        /// Upstream description: between the label and the editor.
        ?description: SharedString,
        /// Upstream isOptional.
        !optional,
        /// Upstream isRequired.
        !required,
        /// Upstream placeholder: shown while the editor is empty.
        ?placeholder: SharedString,
        /// Upstream isReadOnly: full opacity, in the tab order, announced
        /// read-only, never changed. Follows prop changes.
        !read_only,
        /// Upstream isDisabled: dimmed, out of the tab order, announced
        /// disabled; its links neither navigate nor take a tab stop. Wins over
        /// read_only.
        !disabled,
        /// Upstream status: the border, the status icon, the message.
        ?status: InputStatus,
        /// Upstream statusVariant: attached, detached or tooltip.
        status_placement: StatusPlacement,
        /// Upstream width: the whole field.
        ?width: Length,
        /// Upstream labelTooltip: help in an InfoTip after the label.
        ?label_tooltip: SharedString,
        /// Upstream size: lg adds block padding.
        ?size: ElementSize,
        /// Upstream hasMarkdownShortcuts (on by default).
        markdown_shortcuts: bool,
        /// Upstream hasAutoFocus: focuses the editor when it first renders.
        !auto_focus,
    }

    /// Upstream defaultValue: the serialized editor state (Lexical JSON) the
    /// editor starts from, read once.
    pub fn default_value(mut self, json: impl Into<String>) -> Self {
        self.default_value = Some(json.into());
        self
    }

    /// Upstream onChange(editorState, editor): every committed change of the
    /// content (not selection moves or history merges).
    pub fn on_change(
        mut self,
        f: impl Fn(&EditorState, &Editor, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Upstream minHeight: the editable surface's least height (4.5rem).
    pub fn min_height(mut self, height: impl Into<Length>) -> Self {
        self.min_height = height.into();
        self
    }

    /// Upstream nodes: node types beyond the default set (custom NodeClass
    /// registrations), read once.
    pub fn nodes(mut self, nodes: impl IntoIterator<Item = NodeRegistration>) -> Self {
        self.nodes = nodes.into_iter().collect();
        self
    }

    /// Upstream toolbar: drawn edge to edge above the editing surface; an
    /// element rendered in it reads the editor with [use_rich_text_editor].
    pub fn toolbar(mut self, toolbar: impl IntoElement) -> Self {
        self.toolbar = Some(toolbar.into_any_element());
        self
    }

    /// Upstream plugins: one more plugin (AST-106 FR10).
    pub fn plugin(mut self, plugin: impl RichTextPlugin) -> Self {
        self.plugins.push(Rc::new(plugin));
        self
    }

    /// Upstream plugins.
    pub fn plugins(mut self, plugins: impl IntoIterator<Item = Rc<dyn RichTextPlugin>>) -> Self {
        self.plugins.extend(plugins);
        self
    }

    /// Upstream transformers: the Markdown transformers shortcuts and
    /// getMarkdown use (default: Lexical's TRANSFORMERS and GFM tables).
    pub fn transformers(mut self, transformers: impl IntoIterator<Item = Transformer>) -> Self {
        self.transformers = Some(transformers.into_iter().collect());
        self
    }

    /// Upstream markdownExtensions: Markdown plugins whose nodes the editor
    /// draws (AST-064), each adopted with create_rich_text_extension.
    pub fn markdown_extensions(
        mut self,
        extensions: impl IntoIterator<Item = RichTextMarkdownExtension>,
    ) -> Self {
        self.markdown_extensions = extensions.into_iter().collect();
        self
    }

    /// Upstream codeLanguages: CodeBlock languages a fence may name.
    pub fn code_languages(mut self, languages: impl IntoIterator<Item = CodeLanguage>) -> Self {
        self.code_languages = languages.into_iter().collect();
        self
    }

    /// Upstream tabEscapeHint: the screen reader hint about leaving the
    /// editor (Escape, then Tab); an empty string omits it.
    pub fn tab_escape_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.tab_escape_hint = Some(hint.into());
        self
    }

    /// Upstream maxLength: a count/limit counter below the editor, which warns
    /// past the limit and never blocks typing.
    pub fn max_length(mut self, limit: usize) -> Self {
        self.max_length = Some(limit);
        self
    }

    /// Upstream namespace (default astryx-editor).
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = namespace.into();
        self
    }

    /// The browser's spellcheck: misspelled words are underlined once the
    /// editor has had focus (on by default).
    pub fn spell_check(mut self, on: bool) -> Self {
        self.spell_check = on;
        self
    }

    /// Upstream ref: the slot the editor fills with its handle.
    pub fn handle(mut self, handle: &RichTextEditorRef) -> Self {
        self.handle_ref = Some(handle.clone());
        self
    }
}

impl Styled for RichTextEditor {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Creates the engine's editor with every plugin upstream mounts at the
/// composer's creation.
fn create_editor(
    namespace: &str,
    nodes: &[NodeRegistration],
    editable: bool,
    default_value: Option<&str>,
) -> Editor {
    let mut all = rich_text_default_nodes();
    all.extend(nodes.iter().cloned());
    let editor = Editor::new(EditorConfig {
        namespace: namespace.to_string(),
        nodes: all,
        editable,
        headless: false,
        ..EditorConfig::default()
    });
    match default_value.map(|v| editor.parse_editor_state_str(v)) {
        Some(Ok(state)) => editor.set_editor_state(state, Some(HISTORY_MERGE_TAG)),
        other => {
            if let Some(Err(e)) = other {
                rustryx_primitives::dev_warn_once("rich-text-editor-default-value", || {
                    format!("RichTextEditor: defaultValue does not parse: {e}")
                });
            }
            editor.update_with(
                |cx| {
                    let root = cx.get_root();
                    if cx.is_empty(root) {
                        let p = cx.create_paragraph_node();
                        cx.append(root, &[p]);
                    }
                },
                UpdateOptions {
                    discrete: true,
                    ..UpdateOptions::tag(HISTORY_MERGE_TAG)
                },
            );
        }
    }
    editor
}

/// The history's clock (upstream's Date.now): the executor's, which is the
/// platform's monotonic clock in an app and the stepped test clock under
/// GPUI's test platform, so tests can step the merge window.
pub(crate) fn executor_clock(executor: &gpui::BackgroundExecutor) -> Clock {
    let executor = executor.clone();
    let origin = executor.now();
    Rc::new(move || {
        executor
            .now()
            .saturating_duration_since(origin)
            .as_secs_f64()
            * 1000.0
    })
}

/// The plugins every editor registers once, in upstream's order.
fn register_core(state: &mut RichTextEditorState, clock: Clock) {
    let editor = state.editor().clone();
    let layout = state.layout.clone();
    let mut regs = register_engine(&editor, layout, clock);
    let changes = state.changes.clone();
    regs.push(plugins::on_change::register_on_change(
        &editor,
        Rc::new(move |s: &EditorState, _: &Editor, _: &[String]| {
            changes.borrow_mut().push(s.clone())
        }),
    ));
    for r in regs {
        state.own(r);
    }
}

/// The engine half of every editor's plugins, in upstream's order (the
/// HorizontalRuleExtension dependency, RichTextPlugin, HistoryPlugin,
/// ListPlugin, LinkPlugin, TablePlugin with applyTableHandlers'
/// view half, TablePastePlugin, BlockDirectionPlugin, CodeBackspacePlugin,
/// CodePastePlugin, CodeTabPlugin, TabIndentationPlugin, TabFocusEscapePlugin,
/// SelectAllScopePlugin, ImageSourceCaretPlugin).
pub(crate) fn register_engine(
    editor: &Editor,
    layout: Rc<crate::editor::ViewLayout>,
    clock: Clock,
) -> Vec<Unregister> {
    let editor = editor.clone();
    let regs: Vec<Unregister> = vec![
        // HorizontalRuleExtension, a dependency of the editor's extension.
        register_horizontal_rule(&editor),
        register_rich_text(&editor),
        register_history(&editor, create_empty_history_state(), 1000., clock),
        register_list(&editor, false),
        register_link(&editor, None, None),
        register_table_plugin_with(&editor, false, false),
        crate::editor::table::register_table_handlers(&editor, layout),
        plugins::table_paste::register_table_paste(&editor),
        plugins::block_direction::block_direction_plugin(&editor),
        plugins::code_backspace::register_code_backspace(&editor),
        plugins::code_paste::register_code_paste(&editor),
        plugins::code_tab::register_code_tab(&editor),
        register_tab_indentation(&editor, None),
        plugins::tab_focus_escape::register_tab_focus_escape(&editor),
        plugins::select_all_scope::register_select_all_scope(&editor),
        plugins::image_source_caret::register_image_source_caret(&editor),
    ];
    set_scrollable_tables_active(&editor, true);
    regs
}

impl RenderOnce for RichTextEditor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let size = resolve_size(self.size, ElementSize::Md, cx);
        let i18n = rustryx_i18n::current(cx);
        let dir = use_direction(cx);
        let editable = !self.read_only && !self.disabled;
        let transformers = self
            .transformers
            .clone()
            .unwrap_or_else(default_transformers);
        let code_languages: Rc<[CodeLanguage]> = self.code_languages.iter().cloned().collect();

        let host = window.use_keyed_state(
            ElementId::Name(format!("{}-rich-text-editor", self.id).into()),
            cx,
            {
                let namespace = self.namespace.clone();
                let nodes = self.nodes.clone();
                let default_value = self.default_value.clone();
                let code_languages = code_languages.clone();
                let disabled = self.disabled;
                move |window, cx| {
                    let editor =
                        create_editor(&namespace, &nodes, editable, default_value.as_deref());
                    let options = ReconcileOptions {
                        disabled_links: disabled,
                        code_languages,
                        decorate: None,
                    };
                    let state = cx.new(|cx| {
                        let mut s = RichTextEditorState::new(editor.clone(), options, window, cx);
                        register_core(&mut s, executor_clock(cx.background_executor()));
                        s
                    });
                    let count = Rc::new(Cell::new(char_count::rendered_length(&editor)));
                    let listener = {
                        let count = count.clone();
                        editor.register_text_content_listener(move |text| {
                            count.set(char_count::text_length(text))
                        })
                    };
                    EditorHost {
                        state,
                        shared: Rc::new(HandleShared::default()),
                        plugins: Vec::new(),
                        synced_editable: editable,
                        shortcuts: None,
                        task_editing: None,
                        extensions: None,
                        count,
                        announced: None,
                        focused_once: false,
                        _text_listener: listener,
                    }
                }
            },
        );
        let (state, shared) = {
            let h = host.read(cx);
            (h.state.clone(), h.shared.clone())
        };
        let editor = state.read(cx).editor().clone();
        shared.editable.set(editable);
        shared.editor.replace(Some(editor.clone()));
        *shared.transformers.borrow_mut() = transformers.clone();
        let handle = RichTextEditorHandle::new(state.clone(), shared);
        if let Some(r) = &self.handle_ref {
            r.set(handle.clone());
        }

        // EditorRefBridge: editable follows the props after mount, and only on
        // a change, so a plugin that set it during its own mount stays in
        // charge.
        let markdown_extensions = self.markdown_extensions.clone();
        host.update(cx, |h, _| {
            if h.synced_editable != editable {
                h.synced_editable = editable;
                editor.set_editable(editable);
            }
            // MarkdownShortcutPlugin and ListItemShortcutsPlugin follow
            // hasMarkdownShortcuts and transformers.
            let current = h.shortcuts.as_ref().map(|(on, t, _)| (*on, t.clone()));
            let wanted_changed = match &current {
                Some((on, t)) => {
                    *on != self.markdown_shortcuts || !same_transformers(t, &transformers)
                }
                None => true,
            };
            if wanted_changed {
                if let Some((_, _, f)) = h.shortcuts.take() {
                    f();
                }
                let unregister: Unregister = if self.markdown_shortcuts {
                    crate::lexical::merge_register(vec![
                        register_markdown_shortcuts(&editor, &transformers),
                        plugins::list_item_shortcuts::register_list_item_shortcuts(
                            &editor,
                            transformers.clone(),
                        ),
                    ])
                } else {
                    Box::new(|| {})
                };
                h.shortcuts = Some((self.markdown_shortcuts, transformers.clone(), unregister));
            }
            // TaskCheckboxPlugin follows isReadOnly and isDisabled.
            let read_only = !editable;
            if h.task_editing.as_ref().is_none_or(|(r, _)| *r != read_only) {
                if let Some((_, f)) = h.task_editing.take() {
                    f();
                }
                h.task_editing = Some((
                    read_only,
                    plugins::task_checkbox::register_task_checkbox(&editor, read_only),
                ));
            }
            if h.extensions.is_none() && !markdown_extensions.is_empty() {
                match plugins::markdown_extensions::register_markdown_extensions(
                    &editor,
                    &markdown_extensions,
                    &transformers,
                ) {
                    Ok(f) => h.extensions = Some(f),
                    Err(e) => panic!("{e}"),
                }
            }
        });
        // Plugins: registered on first sight, torn down when gone.
        {
            let keys: Vec<SharedString> = self.plugins.iter().map(|p| p.key()).collect();
            let mut fresh = Vec::new();
            host.update(cx, |h, _| {
                let mut kept = Vec::new();
                for (key, f) in h.plugins.drain(..) {
                    if keys.contains(&key) {
                        kept.push((key, f));
                    } else {
                        f();
                    }
                }
                h.plugins = kept;
                for p in &self.plugins {
                    if !h.plugins.iter().any(|(k, _)| *k == p.key()) {
                        fresh.push(p.clone());
                    }
                }
            });
            for p in fresh {
                let f = p.register(&handle);
                host.update(cx, |h, _| h.plugins.push((p.key(), f)));
            }
        }
        let on_change = self.on_change.clone();
        state.update(cx, |s, _| {
            s.set_settings(SurfaceSettings {
                read_only: self.read_only,
                disabled: self.disabled,
                spell_check: self.spell_check,
            });
            s.set_options(ReconcileOptions {
                disabled_links: self.disabled,
                code_languages: code_languages.clone(),
                decorate: None,
            });
            s.on_change = on_change;
        });
        if !state.read(cx).changes.borrow().is_empty() {
            let s = state.clone();
            window.defer(cx, move |window, cx| {
                s.update(cx, |s, cx| s.flush_changes(window, cx))
            });
        }

        let focus = state.read(cx).focus_handle(cx);
        if self.auto_focus && !host.read(cx).focused_once {
            host.update(cx, |h, _| h.focused_once = true);
            let handle = handle.clone();
            window.defer(cx, move |window, cx| handle.focus(window, cx));
        }

        // The field chrome, TextArea's (inputWrapperStyles, the status border,
        // hover shadow and focus-within, the disabled dimming).
        let wrapper_focus = window
            .use_keyed_state(
                ElementId::Name(format!("{}-wrapper-focus", self.id).into()),
                cx,
                |_, cx| cx.focus_handle().tab_stop(false),
            )
            .read(cx)
            .clone();
        let status = self.status.as_ref().map(|s| s.status);
        // Upstream's themeProps('rich-text-editor', {size, status}): the target
        // matches on those two alone (the box's own styles take disabled and
        // read-only), so control_box refines no target of its own.
        let mut theme_props = vec![("size", size.as_str())];
        if let Some(status) = status {
            theme_props.push(("status", status.as_str()));
        }
        let chrome = Chrome {
            id: ElementId::Name(format!("{}-control", self.id).into()),
            target: "",
            variant: None,
            size,
            status,
            disabled: self.disabled,
            read_only: self.read_only,
            focused: wrapper_focus.contains_focused(window, cx),
            focus_visible: is_focus_visible(&focus, window),
            row: false,
            place: None,
            dir,
        };
        let part_override = theme.for_part("rich-text-editor", &theme_props);
        let part = part_override.clone().unwrap_or_else(|| theme.clone());
        let t = part.tokens().clone();
        let rem = window.rem_size();

        let status_message = self.status.as_ref().and_then(|s| s.message.clone());
        let status_glyph = status
            .filter(|_| self.status_placement != StatusPlacement::Detached)
            .map(|st| {
                status_indicator(
                    &self.id,
                    st,
                    self.status_placement,
                    status_message.as_ref(),
                    &part,
                    window,
                    cx,
                )
            });

        // The textbox's description, in upstream's aria-describedby order.
        let tab_hint = self
            .tab_escape_hint
            .clone()
            .unwrap_or_else(|| i18n.t("@astryx.richTextEditor.tabEscapeHint"));
        let has_tab_hint = editable && !tab_hint.is_empty();
        let count = host.read(cx).count.get();
        let counter = self.max_length.map(|limit| format!("{count}/{limit}"));
        // The field label's and the counter's node names (fork patch R15).
        let label_name: SharedString = format!("{}-label", self.id).into();
        let counter_name: SharedString = format!("{}-counter", self.id).into();
        let mut described: Vec<SharedString> = Vec::new();
        described.extend(self.description.clone());
        if let Some(message) = &status_message {
            described.push(message.clone());
        }
        described.extend(self.placeholder.clone());
        described.extend(counter.clone().map(SharedString::from));
        if has_tab_hint {
            described.push(tab_hint.clone());
        }

        // CharCountPlugin's live region: past 80% of the limit, the characters
        // left or over, politely.
        if let Some(limit) = self.max_length {
            let announced = host.read(cx).announced;
            if announced != Some(count) {
                host.update(cx, |h, _| h.announced = Some(count));
                if announced.is_some() && char_count::announces(count, limit) {
                    let text = if count > limit {
                        i18n.format(
                            "@astryx.textArea.charactersOverLimit",
                            &[("count", ((count - limit) as f64).into())],
                        )
                    } else {
                        i18n.format(
                            "@astryx.textArea.charactersRemaining",
                            &[("count", ((limit - count) as f64).into())],
                        )
                    };
                    window.defer(cx, move |window, cx| {
                        announce(text, Politeness::Polite, window, cx)
                    });
                }
            }
        }

        let mut selection = t.color.accent;
        selection.a *= 0.3;
        let surface_style = SurfaceStyle {
            min_height: self.min_height,
            placeholder: self.placeholder.clone(),
            placeholder_color: t.color.text_secondary,
            look: SelectionLook {
                selection,
                caret: t.color.text_primary,
            },
            spelling_color: t.color.error,
        };
        let not_editable = !editor.is_editable();
        let mut surface = editing_surface(
            ElementId::Name(format!("{}-surface", self.id).into()),
            &state,
            surface_style,
            window,
            cx,
        )
        .role(Role::MultilineTextInput)
        .aria_label(self.label.clone())
        .aria_required(self.required && !self.optional)
        .aria_invalid(status == Some(StatusType::Error));
        // Read-only stays reachable and is announced read-only; disabled is
        // announced disabled instead; a plugin that drives editability keeps
        // Lexical's own read-only announcement.
        surface = if self.disabled {
            surface.aria_disabled(true)
        } else if self.read_only || not_editable {
            surface.aria_read_only(true)
        } else {
            surface
        };
        if let Some(placeholder) = &self.placeholder {
            surface = surface.aria_placeholder(placeholder.clone());
        }
        if !described.is_empty() {
            surface = surface.aria_description(SharedString::from(described.join(" ")));
        }
        // Upstream's `aria-labelledby` (the field's label, unless hidden) and
        // `aria-describedby` (its description, status message and counter, in that
        // order) as node relations (fork patches R15 and R31). The text name and
        // description above stay: AccessKit reads a node's own first.
        if !self.label_hidden {
            surface = surface.aria_labelled_by([label_name.clone()]);
        }
        let mut describers: Vec<SharedString> = Vec::new();
        if self.description.is_some() && !self.label_hidden {
            describers.push(Field::description_name(&label_name));
        }
        if status_message.is_some() && self.status_placement != StatusPlacement::Tooltip {
            describers.push(Field::status_name(&label_name));
        }
        // Upstream's placeholder element, while the editor is empty.
        let placeholder_node = self
            .placeholder
            .clone()
            .filter(|_| count == 0)
            .map(|text| (SharedString::from(format!("{}-placeholder", self.id)), text));
        if let Some((name, _)) = &placeholder_node {
            describers.push(name.clone());
        }
        if counter.is_some() {
            describers.push(counter_name.clone());
        }
        // Upstream's visually hidden Tab hint.
        let tab_hint_node = has_tab_hint.then(|| {
            (
                SharedString::from(format!("{}-tab-hint", self.id)),
                tab_hint.clone(),
            )
        });
        if let Some((name, _)) = &tab_hint_node {
            describers.push(name.clone());
        }
        if !describers.is_empty() {
            surface = surface.aria_described_by(describers);
        }
        // The placeholder and the Tab hint as nodes of their own, which take no room and
        // draw nothing (the surface draws the placeholder), for the relation to read.
        let hidden_describers: Vec<AnyElement> = placeholder_node
            .into_iter()
            .chain(tab_hint_node)
            .map(|(name, text)| {
                div()
                    .id(ElementId::Name(name.clone()))
                    .absolute()
                    .size_0()
                    .overflow_hidden()
                    .role(Role::Paragraph)
                    .aria_label(text)
                    .aria_id(name)
                    .into_any_element()
            })
            .collect();
        let surface = context_menu::with_editor_menu(
            surface,
            &self.id,
            &state,
            &focus,
            self.disabled,
            window,
            cx,
        );

        let overlays: Vec<AnyElement> = self
            .plugins
            .iter()
            .filter_map(|p| p.render(&handle, window, cx))
            .collect();
        let root = div()
            .relative()
            .w_full()
            .font_stack(&t.font.family.body)
            .text_style(&t.text.body)
            .text_color(t.color.text_primary)
            .child(surface)
            .children(overlays);

        let has_toolbar = self.toolbar.is_some();
        let inline = t.spacing.s2.to_pixels(rem);
        let mut body = div()
            .relative()
            .w_full()
            .py(if size == ElementSize::Lg {
                t.spacing.s2
            } else {
                t.spacing.s1
            })
            .px(t.spacing.s2)
            .when(has_toolbar, |b| {
                b.border_t(t.border.width).border_color(t.color.border)
            });
        if status_glyph.is_some() {
            body = body.padding_end(dir, inline + t.spacing.s6.to_pixels(rem));
        }
        let body = body.child(root).children(status_glyph.map(|glyph| {
            div()
                .absolute()
                .top(t.spacing.s2)
                .inset_end(dir, inline)
                .flex()
                .items_center()
                .child(glyph)
        }));

        let context = RichTextEditorContext {
            handle: handle.clone(),
            editable,
            id: self.id.clone(),
        };
        let focused = chrome.focused;
        let mut wrapper = control_box(&chrome, &part, window, cx);
        part.refine(wrapper.style(), "rich-text-editor", &theme_props, None);
        // The status hover shadow only while neither disabled nor read-only
        // (upstream's inputStatusHoverShadowStyles); a read-only editor keeps
        // the base field's hover ring.
        if self.read_only && !self.disabled && status.is_some() && !focused {
            let ring = gpui::BoxShadow {
                color: rustryx_theme::color::mix_srgb(
                    gpui::Hsla::transparent_black(),
                    t.color.border_emphasized,
                    0.3,
                ),
                offset: gpui::point(gpui::px(0.), gpui::px(0.)),
                blur_radius: gpui::px(0.),
                spread_radius: gpui::px(2.),
                inset: true,
            };
            wrapper = wrapper.hover(move |mut s| {
                s.box_shadow = Some(vec![ring.clone()]);
                s
            });
        }
        let mut wrapper = wrapper
            .track_focus(&wrapper_focus)
            .flex_col()
            .items_stretch()
            .gap_0()
            .p_0();
        wrapper.style().min_size.height = Some(Length::Auto);
        if self.disabled {
            wrapper = wrapper.cursor_default();
        }
        let wrapper = wrapper
            .children(
                self.toolbar
                    .map(|toolbar| provide(context, toolbar).into_any_element()),
            )
            .child(body);
        let wrapper = match part_override {
            Some(part) => scope(part, wrapper).into_any_element(),
            None => wrapper.into_any_element(),
        };

        let counter_el = counter.map(|text| {
            let over = self.max_length.is_some_and(|limit| count > limit);
            div()
                .id(ElementId::Name(counter_name.clone()))
                .role(Role::Paragraph)
                .aria_label(SharedString::from(text.clone()))
                .aria_id(counter_name.clone())
                .flex()
                .justify_end()
                .mt(t.spacing.s1)
                .font_stack(&t.font.family.body)
                .text_style(&t.text.supporting)
                .text_color(if over {
                    t.color.text_error
                } else {
                    t.color.text_secondary
                })
                .child(text)
        });

        let mut field = Field::new(self.id, self.label)
            .label_id(label_name)
            .label_hidden(self.label_hidden)
            .disabled(self.disabled)
            .optional(self.optional)
            .required(self.required)
            .status_placement(self.status_placement);
        if let Some(d) = self.description {
            field = field.description(d);
        }
        if let Some(status) = self.status {
            field = field.status(status);
        }
        if let Some(tooltip) = self.label_tooltip {
            field = field.label_tooltip(tooltip);
        }
        if let Some(width) = self.width {
            field = field.width(width);
        }
        field.style().refine(&self.style);
        field
            .child(wrapper)
            .children(counter_el)
            .children(hidden_describers)
    }
}
