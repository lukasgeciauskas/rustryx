//! RichTextEditorAutoLinkPlugin (upstream
//! packages/richtext/src/RichTextEditorAutoLinkPlugin.tsx): turns typed and
//! pasted URLs and email addresses into links, except inside a code block.
//! A thin pass-through to the engine's [register_auto_link] (Lexical's
//! AutoLinkPlugin), so an application with its own link conventions passes
//! its own matchers.
//!
//! ```
//! # use rustryx_richtext::{RichTextEditor, RichTextEditorAutoLinkPlugin};
//! # fn example() -> impl gpui::IntoElement {
//! RichTextEditor::new("notes", "Notes").plugin(RichTextEditorAutoLinkPlugin::new())
//! # }
//! ```

use std::rc::Rc;

use gpui::SharedString;

pub use crate::lexical::auto_link::{
    AutoLinkAttributes, ChangeHandler, LinkMatcher, LinkMatcherResult,
    create_link_matcher_with_regexp,
};
use crate::lexical::auto_link::{
    AutoLinkConfig, ExcludeParent, has_auto_link_node, register_auto_link,
};
use crate::lexical::{Cx, NodeKey, Unregister};
use crate::link_utils::{EMAIL_MATCHER, URL_MATCHER, sanitize_url};
use crate::rich_text_editor::{RichTextEditorHandle, RichTextPlugin};

/// Upstream NEW_TAB_LINK_ATTRIBUTES ({target: '_blank', rel: 'noopener
/// noreferrer'}, no title): written onto every auto link so it opens in a
/// new tab; rel="noopener noreferrer" goes with target="_blank" against
/// reverse tabnabbing.
pub fn new_tab_link_attributes() -> AutoLinkAttributes {
    AutoLinkAttributes {
        target: Some(Some(NEW_TAB_LINK_ATTRIBUTES.0.to_string())),
        rel: Some(Some(NEW_TAB_LINK_ATTRIBUTES.1.to_string())),
        title: None,
    }
}

/// Upstream NEW_TAB_LINK_ATTRIBUTES' target and rel, as upstream's constant
/// spells them.
pub const NEW_TAB_LINK_ATTRIBUTES: (&str, &str) = ("_blank", "noopener noreferrer");

fn with_new_tab(found: Option<LinkMatcherResult>) -> Option<LinkMatcherResult> {
    found.map(|m| LinkMatcherResult {
        attributes: Some(new_tab_link_attributes()),
        ..m
    })
}

/// Upstream DEFAULT_LINK_MATCHERS: bare URLs (through sanitize_url, so a
/// scheme-less host is an https link and only http, https, mailto and tel are
/// written) and email addresses (mailto links), both opening in a new tab.
pub fn default_link_matchers() -> Vec<LinkMatcher> {
    let url = create_link_matcher_with_regexp(URL_MATCHER.clone(), sanitize_url);
    let email =
        create_link_matcher_with_regexp(EMAIL_MATCHER.clone(), |email| format!("mailto:{email}"));
    vec![
        Rc::new(move |text: &str| with_new_tab(url(text))),
        Rc::new(move |text: &str| with_new_tab(email(text))),
    ]
}

/// Upstream's EXCLUDE_PARENTS: text in a code block is never linked.
fn exclude_code(cx: &Cx, parent: NodeKey) -> bool {
    cx.is_code_node(parent)
}

/// RichTextEditorAutoLinkPlugin. See the module docs.
#[derive(Clone, Default)]
pub struct RichTextEditorAutoLinkPlugin {
    matchers: Option<Vec<LinkMatcher>>,
    on_change: Option<ChangeHandler>,
}

impl RichTextEditorAutoLinkPlugin {
    /// The plugin with the default matchers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Upstream matchers: the link matchers to use (default:
    /// [default_link_matchers]). Build more with
    /// [create_link_matcher_with_regexp].
    #[must_use]
    pub fn matchers(mut self, matchers: impl IntoIterator<Item = LinkMatcher>) -> Self {
        self.matchers = Some(matchers.into_iter().collect());
        self
    }

    /// Upstream onChange(url, prevUrl): auto-linking made, changed or removed
    /// a link (the new URL is None when it was removed).
    #[must_use]
    pub fn on_change(mut self, f: impl Fn(Option<&str>, Option<&str>) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }
}

impl RichTextPlugin for RichTextEditorAutoLinkPlugin {
    fn key(&self) -> SharedString {
        "astryx-auto-link".into()
    }

    fn register(&self, handle: &RichTextEditorHandle) -> Unregister {
        let editor = handle.shared_editor();
        assert!(
            has_auto_link_node(&editor),
            "LexicalAutoLinkPlugin: AutoLinkNode not registered on editor"
        );
        let exclude: ExcludeParent = Rc::new(exclude_code);
        register_auto_link(
            &editor,
            AutoLinkConfig {
                change_handlers: self.on_change.clone().into_iter().collect(),
                exclude_parents: vec![exclude],
                matchers: self.matchers.clone().unwrap_or_else(default_link_matchers),
                ..AutoLinkConfig::default()
            },
        )
    }
}

#[cfg(test)]
mod tests;
