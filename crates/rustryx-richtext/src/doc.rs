//! The richtext package's registry of ported components, read by `rustryx parity`
//! and `rustryx component`.

pub use rustryx_components::doc::{ComponentDoc, PropMapping, RustApi};

const fn p(prop: &'static str, rust: RustApi) -> PropMapping {
    PropMapping { prop, rust }
}

const EXAMPLE: &str = include_str!("examples.rs");

/// Upstream RichTextEditor.
pub const RICH_TEXT_EDITOR_DOC: ComponentDoc = ComponentDoc {
    name: "RichTextEditor",
    rust_type: "rustryx::richtext::RichTextEditor",
    props: &[
        p("label", RustApi::Argument("label")),
        p("isLabelHidden", RustApi::Method("label_hidden")),
        p("description", RustApi::Method("description")),
        p("isOptional", RustApi::Method("optional")),
        p("isRequired", RustApi::Method("required")),
        p("labelTooltip", RustApi::Method("label_tooltip")),
        p("defaultValue", RustApi::Method("default_value")),
        p("onChange", RustApi::Method("on_change")),
        p("placeholder", RustApi::Method("placeholder")),
        p("isReadOnly", RustApi::Method("read_only")),
        p("isDisabled", RustApi::Method("disabled")),
        p("status", RustApi::Method("status")),
        p("statusVariant", RustApi::Method("status_placement")),
        p("size", RustApi::Method("size")),
        p("nodes", RustApi::Method("nodes")),
        p("toolbar", RustApi::Method("toolbar")),
        p("plugins", RustApi::Method("plugins")),
        p(
            "hasMarkdownShortcuts",
            RustApi::Method("markdown_shortcuts"),
        ),
        p("markdownExtensions", RustApi::Method("markdown_extensions")),
        p("codeLanguages", RustApi::Method("code_languages")),
        p("transformers", RustApi::Method("transformers")),
        p("hasAutoFocus", RustApi::Method("auto_focus")),
        p("tabEscapeHint", RustApi::Method("tab_escape_hint")),
        p("maxLength", RustApi::Method("max_length")),
        p("width", RustApi::Method("width")),
        p("minHeight", RustApi::Method("min_height")),
        p("namespace", RustApi::Method("namespace")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: EXAMPLE,
};

/// Upstream RichTextView.
pub const RICH_TEXT_VIEW_DOC: ComponentDoc = ComponentDoc {
    name: "RichTextView",
    rust_type: "rustryx::richtext::RichTextView",
    props: &[
        p("value", RustApi::Argument("value")),
        p("nodes", RustApi::Method("nodes")),
        p("markdownExtensions", RustApi::Method("markdown_extensions")),
        p("codeLanguages", RustApi::Method("code_languages")),
        p("plugins", RustApi::Method("plugins")),
        p("namespace", RustApi::Method("namespace")),
        p("onParseError", RustApi::Method("on_parse_error")),
        p("errorFallback", RustApi::Method("error_fallback")),
        p("xstyle", RustApi::Trait("Styled")),
    ],
    example: EXAMPLE,
};

/// Every ported richtext component's doc.
pub const REGISTRY: &[ComponentDoc] = &[RICH_TEXT_EDITOR_DOC, RICH_TEXT_VIEW_DOC];
