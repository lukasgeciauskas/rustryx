//! MarkdownExtensionsPlugin (upstream internal/MarkdownExtensionsPlugin.tsx,
//! spec AST-064 FR2, FR6-FR11): every Markdown plugin node drawn with its
//! plugin's renderer through core Markdown's MarkdownPluginNodeRenderer, so it
//! renders, falls back and reports failures as Markdown does; a node its
//! plugin no longer recognizes, or whose plugin is not adopted, shows its
//! source. A node is atomic: a click selects it whole (as a click on a rule
//! does), the caret steps over it, a selected node shows the focus ring, and
//! bold, italic or strikethrough toggled over it takes it along.

use std::any::Any;
use std::rc::Rc;

use gpui::{FontWeight, IntoElement as _, ParentElement as _, SharedString, Styled as _, div};
use rustryx_components::markdown::MarkdownPluginNodeRenderer;
use rustryx_markdown::plugins::MarkdownPlugin;

use crate::lexical::{
    CLICK_COMMAND, COMMAND_PRIORITY_LOW, ClickEvent, Cx, Editor, NodeSelection, Selection,
    TextFormatType, Unregister, merge_register,
};
use crate::markdown::extension_node::{
    RichTextExtensionNodeFacts, is_rich_text_extension_node, set_rich_text_extension_node_decorator,
};
use crate::markdown::extensions::{RichTextExtensionError, RichTextMarkdownExtension, plugins_of};
use crate::markdown::extensions_plugin::{
    derive_extension_node, marks_of, redraw_extension_nodes, register_extension_formatting,
};
use crate::markdown::lexical_markdown::Transformer;
use crate::surface::BoxRenderFn;

/// The drawing of one plugin node: its plugin's element, else its source,
/// inside the marks its format names (a deletion, emphasis, strong).
fn node_render(
    facts: &RichTextExtensionNodeFacts,
    format: u32,
    plugins: &Rc<Vec<MarkdownPlugin>>,
) -> BoxRenderFn {
    let node = derive_extension_node(facts, plugins);
    let source: SharedString = facts.source.clone().into();
    let marks = marks_of(format);
    let plugins = plugins.clone();
    Rc::new(move |_, _| {
        let content = match &node {
            Some(node) => MarkdownPluginNodeRenderer::new(plugins.iter().cloned(), node.clone())
                .into_any_element(),
            None => source.clone().into_any_element(),
        };
        let mut el = div().child(content);
        for (format, _) in marks.iter().rev() {
            el = match format {
                TextFormatType::Bold => el.font_weight(FontWeight::SEMIBOLD),
                TextFormatType::Italic => el.italic(),
                TextFormatType::Strikethrough => el.line_through(),
                _ => el,
            };
        }
        el.into_any_element()
    })
}

/// Registers the plugin for extensions, checked against transformers first
/// (FR6: a conflicting configuration is refused).
pub fn register_markdown_extensions(
    editor: &Editor,
    extensions: &[RichTextMarkdownExtension],
    transformers: &[Transformer],
) -> Result<Unregister, RichTextExtensionError> {
    let plugins = Rc::new(plugins_of(extensions, transformers)?);
    let unset = set_rich_text_extension_node_decorator(
        editor,
        Rc::new(move |facts, format, _key| {
            Rc::new(node_render(facts, format, &plugins)) as Rc<dyn Any>
        }),
    );
    redraw_extension_nodes(editor);
    let ed = editor.clone();
    let ed2 = editor.clone();
    Ok(merge_register(vec![
        Box::new(move || {
            unset();
            redraw_extension_nodes(&ed2);
        }),
        register_extension_formatting(editor),
        editor.register_command(
            &CLICK_COMMAND,
            move |cx: &mut Cx, event: &ClickEvent| {
                let Some(target) = event.target else {
                    return false;
                };
                if !ed.is_editable()
                    || !cx.has_node(target)
                    || !is_rich_text_extension_node(cx, Some(target))
                {
                    return false;
                }
                let mut selection = NodeSelection::new();
                selection.add(target);
                cx.set_selection(Some(Selection::Node(selection)));
                true
            },
            COMMAND_PRIORITY_LOW,
        ),
    ]))
}
