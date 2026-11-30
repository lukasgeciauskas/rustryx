//! RichTextView (upstream packages/richtext/src/RichTextView.tsx): serialized
//! editor content drawn read-only, with the same nodes, tables, code blocks
//! and Markdown plugin nodes the editor draws and the same geometry (AST-061
//! FR9, FR10). It is document content, not a form field: headings, lists and
//! links keep their own roles, links navigate, and the view takes no label. A
//! table wider than the view scrolls in core Table's region named "Table",
//! which takes a tab stop while it overflows (TableScrollRegionPlugin).

#[cfg(test)]
mod tests;

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, IntoElement, ParentElement as _, RenderOnce, SharedString,
    StyleRefinement, Styled, Window, div, prelude::*,
};
use rustryx_syntax::CodeLanguage;
use rustryx_theme::{ThemeStyled as _, current};

use crate::editor::{ReconcileOptions, RichTextEditorState};
use crate::lexical::table::{register_table_plugin_with, set_scrollable_tables_active};
use crate::lexical::{Editor, EditorConfig, EditorError, NodeRegistration, Unregister};
use crate::markdown::extensions::RichTextMarkdownExtension;
use crate::markdown::serializers::rich_text_default_nodes;
use crate::rich_text_editor::handle::HandleShared;
use crate::rich_text_editor::{RichTextEditorHandle, RichTextPlugin, plugins};
use crate::surface::{DocumentSurface, LinkBehavior};

type ParseErrorFn = Rc<dyn Fn(&EditorError, &mut Window, &mut App)>;

/// What lives as long as one view.
struct ViewHost {
    state: Option<Entity<RichTextEditorState>>,
    value: Option<String>,
    error: Option<EditorError>,
    reported: Option<String>,
    plugins: Vec<(SharedString, Unregister)>,
    extensions: Option<Unregister>,
    owned: Vec<Unregister>,
}

impl Drop for ViewHost {
    fn drop(&mut self) {
        for (_, f) in self.plugins.drain(..) {
            f();
        }
        if let Some(f) = self.extensions.take() {
            f();
        }
        for f in self.owned.drain(..) {
            f();
        }
    }
}

/// RichTextView. See the module docs.
#[must_use = "a component does nothing until it is rendered: return it or add it as a child"]
#[derive(IntoElement)]
pub struct RichTextView {
    id: ElementId,
    value: String,
    nodes: Vec<NodeRegistration>,
    markdown_extensions: Vec<RichTextMarkdownExtension>,
    code_languages: Vec<CodeLanguage>,
    plugins: Vec<Rc<dyn RichTextPlugin>>,
    namespace: String,
    on_parse_error: Option<ParseErrorFn>,
    error_fallback: Option<AnyElement>,
    style: StyleRefinement,
}

impl RichTextView {
    /// Upstream value: the serialized editor state to draw (it follows later
    /// values).
    pub fn new(id: impl Into<ElementId>, value: impl Into<String>) -> Self {
        RichTextView {
            id: id.into(),
            value: value.into(),
            nodes: Vec::new(),
            markdown_extensions: Vec::new(),
            code_languages: Vec::new(),
            plugins: Vec::new(),
            namespace: "astryx-view".into(),
            on_parse_error: None,
            error_fallback: None,
            style: StyleRefinement::default(),
        }
    }

    /// Upstream nodes: the node types the value was authored with beyond the
    /// default set.
    pub fn nodes(mut self, nodes: impl IntoIterator<Item = NodeRegistration>) -> Self {
        self.nodes = nodes.into_iter().collect();
        self
    }

    /// Upstream markdownExtensions: Markdown plugins whose nodes the view draws.
    pub fn markdown_extensions(
        mut self,
        extensions: impl IntoIterator<Item = RichTextMarkdownExtension>,
    ) -> Self {
        self.markdown_extensions = extensions.into_iter().collect();
        self
    }

    /// Upstream codeLanguages.
    pub fn code_languages(mut self, languages: impl IntoIterator<Item = CodeLanguage>) -> Self {
        self.code_languages = languages.into_iter().collect();
        self
    }

    /// Upstream plugins: read-only plugins (hover cards, decorators).
    pub fn plugin(mut self, plugin: impl RichTextPlugin) -> Self {
        self.plugins.push(Rc::new(plugin));
        self
    }

    /// Upstream plugins.
    pub fn plugins(mut self, plugins: impl IntoIterator<Item = Rc<dyn RichTextPlugin>>) -> Self {
        self.plugins.extend(plugins);
        self
    }

    /// Upstream namespace (default astryx-view).
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = namespace.into();
        self
    }

    /// Upstream onParseError: told, after the frame, each distinct failure to
    /// parse or draw value.
    pub fn on_parse_error(
        mut self,
        f: impl Fn(&EditorError, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_parse_error = Some(Rc::new(f));
        self
    }

    /// Upstream errorFallback: drawn instead of a value that fails (nothing by
    /// default).
    pub fn error_fallback(mut self, fallback: impl IntoElement) -> Self {
        self.error_fallback = Some(fallback.into_any_element());
        self
    }
}

impl Styled for RichTextView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn create_view_editor(namespace: &str, nodes: &[NodeRegistration]) -> Editor {
    let mut all = rich_text_default_nodes();
    all.extend(nodes.iter().cloned());
    Editor::new(EditorConfig {
        namespace: namespace.to_string(),
        nodes: all,
        editable: false,
        headless: false,
        ..EditorConfig::default()
    })
}

impl RenderOnce for RichTextView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = current(window, cx);
        let t = theme.tokens().clone();
        let host = window.use_keyed_state(
            ElementId::Name(format!("{}-rich-text-view", self.id).into()),
            cx,
            |_, _| ViewHost {
                state: None,
                value: None,
                error: None,
                reported: None,
                plugins: Vec::new(),
                extensions: None,
                owned: Vec::new(),
            },
        );
        let code_languages: Rc<[CodeLanguage]> = self.code_languages.iter().cloned().collect();

        // The value, parsed again whenever it changes; a failure renders the
        // fallback and recovers once a valid value arrives.
        if host.read(cx).value.as_deref() != Some(self.value.as_str()) {
            let value = self.value.clone();
            let existing = host.read(cx).state.clone();
            let state = match existing {
                Some(state) => state,
                None => {
                    let editor = create_view_editor(&self.namespace, &self.nodes);
                    let options = ReconcileOptions {
                        disabled_links: false,
                        code_languages: code_languages.clone(),
                        decorate: None,
                    };
                    let state = {
                        let editor = editor.clone();
                        cx.new(|cx| RichTextEditorState::new(editor, options, window, cx))
                    };
                    let mut owned = vec![
                        register_table_plugin_with(&editor, false, false),
                        plugins::block_direction::block_direction_plugin(&editor),
                    ];
                    set_scrollable_tables_active(&editor, true);
                    owned.push(plugins::task_checkbox::register_task_checkbox(
                        &editor, true,
                    ));
                    host.update(cx, |h, _| {
                        h.state = Some(state.clone());
                        h.owned.extend(owned);
                    });
                    state
                }
            };
            let editor = state.read(cx).editor().clone();
            let parsed = serde_json::from_str::<serde_json::Value>(&value)
                .map_err(|e| EditorError::new(e.to_string()))
                .and_then(|json| editor.parse_editor_state(&json));
            let error = match parsed {
                Ok(parsed) => {
                    editor.set_editor_state(parsed, None);
                    None
                }
                Err(e) => Some(e),
            };
            host.update(cx, |h, _| {
                h.value = Some(value);
                h.error = error;
            });
        }
        let Some(state) = host.read(cx).state.clone() else {
            return div().into_any_element();
        };
        let editor = state.read(cx).editor().clone();
        let shared = Rc::new(HandleShared::default());
        shared.editor.replace(Some(editor.clone()));
        let handle = RichTextEditorHandle::new(state.clone(), shared);

        if host.read(cx).extensions.is_none() && !self.markdown_extensions.is_empty() {
            match plugins::markdown_extensions::register_markdown_extensions(
                &editor,
                &self.markdown_extensions,
                &[],
            ) {
                Ok(f) => host.update(cx, |h, _| h.extensions = Some(f)),
                Err(e) => panic!("{e}"),
            }
        }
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

        let mut root = div()
            .id(self.id.clone())
            .relative()
            .w_full()
            .font_stack(&t.font.family.body)
            .text_style(&t.text.body)
            .text_color(t.color.text_primary);
        root.style().refine(&self.style);

        if let Some(error) = host.read(cx).error.clone() {
            let message = error.to_string();
            if host.read(cx).reported.as_deref() != Some(message.as_str()) {
                host.update(cx, |h, _| h.reported = Some(message));
                if let Some(f) = self.on_parse_error.clone() {
                    window.defer(cx, move |window, cx| f(&error, window, cx));
                }
            }
            return root.children(self.error_fallback).into_any_element();
        }

        let reconciled = state.update(cx, |s, _| {
            s.set_options(ReconcileOptions {
                disabled_links: false,
                code_languages: code_languages.clone(),
                decorate: None,
            });
            s.reconciled()
        });
        let registry = state.read(cx).registry().clone();
        let surface = DocumentSurface::new(
            ElementId::Name(format!("{}-document", self.id).into()),
            reconciled.document,
        )
        .registry(&registry)
        .links(LinkBehavior::Navigate)
        .tasks_read_only(true)
        .code_languages(code_languages.iter().cloned());
        let overlays: Vec<AnyElement> = self
            .plugins
            .iter()
            .filter_map(|p| p.render(&handle, window, cx))
            .collect();
        root.child(surface).children(overlays).into_any_element()
    }
}
