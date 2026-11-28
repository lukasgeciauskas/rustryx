//! MarkdownExtensionsPlugin's drawing (upstream
//! internal/MarkdownExtensionsPlugin.test.tsx): each plugin node is drawn by
//! its adopted plugin, falls back to its source when its plugin is not
//! adopted, and draws inside the marks around it.

#[path = "markdown/plugins.rs"]
mod plugins;

fn mentions_extension() -> rustryx_richtext::markdown::extensions::RichTextMarkdownExtension {
    rustryx_richtext::markdown::extensions::create_rich_text_extension(&plugins::mentions())
        .unwrap()
}

use std::rc::Rc;

use gpui::{
    Context, IntoElement, ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px,
};
use rustryx_richtext::RichTextView;
use rustryx_richtext::editor::{ReconcileOptions, reconcile};
use rustryx_richtext::lexical::{Editor, EditorConfig};
use rustryx_richtext::markdown::extension_node::{
    decorate_extension_node, is_rich_text_extension_node,
};
use rustryx_richtext::markdown::serializers::{
    MarkdownSerializerOptions, markdown_to_editor_state_json, rich_text_default_nodes,
};
use rustryx_richtext::rich_text_editor::plugins::markdown_extensions::register_markdown_extensions;
use rustryx_richtext::surface::{Block, BoxRenderFn, Inline};

fn json(md: &str) -> String {
    markdown_to_editor_state_json(
        md,
        &MarkdownSerializerOptions {
            extensions: vec![mentions_extension()],
            ..MarkdownSerializerOptions::default()
        },
    )
    .unwrap()
}

fn editor_of(md: &str) -> Editor {
    let editor = Editor::new(EditorConfig {
        nodes: rich_text_default_nodes(),
        ..EditorConfig::default()
    });
    let state = editor.parse_editor_state_str(&json(md)).unwrap();
    editor.set_editor_state(state, None);
    editor
}

fn first_box(editor: &Editor) -> rustryx_richtext::surface::AtomicBox {
    let options = ReconcileOptions {
        disabled_links: false,
        code_languages: Rc::from(Vec::new()),
        decorate: None,
    };
    let r = reconcile(editor, &options, &Default::default());
    let Block::Paragraph(p) = &r.document.blocks[0] else {
        panic!("a paragraph");
    };
    p.inlines
        .iter()
        .find_map(|i| match i {
            Inline::Box(b) => Some(b.clone()),
            _ => None,
        })
        .expect("the plugin node is an inline box")
}

#[test]
fn shows_the_source_of_a_node_whose_plugin_the_surface_was_not_given() {
    let editor = editor_of("Hi @{ada}.\n");
    let node = editor.read(|cx| {
        cx.dfs(None, None)
            .into_iter()
            .map(|d| d.node)
            .find(|k| is_rich_text_extension_node(cx, Some(*k)))
            .unwrap()
    });
    assert!(
        editor
            .read(|cx| decorate_extension_node(&editor, cx, node))
            .is_none(),
        "no plugin adopted"
    );
    assert_eq!(
        first_box(&editor).text.as_ref(),
        "@{ada}",
        "the node shows its source"
    );
}

#[test]
fn draws_each_node_with_its_adopted_plugin() {
    let editor = editor_of("Hi @{ada}.\n");
    let unregister = register_markdown_extensions(&editor, &[mentions_extension()], &[]).unwrap();
    let node = editor.read(|cx| {
        cx.dfs(None, None)
            .into_iter()
            .map(|d| d.node)
            .find(|k| is_rich_text_extension_node(cx, Some(*k)))
            .unwrap()
    });
    let drawn = editor.read(|cx| decorate_extension_node(&editor, cx, node));
    assert!(
        drawn.is_some_and(|d| d.downcast_ref::<BoxRenderFn>().is_some()),
        "the plugin's renderer draws it"
    );
    unregister();
    assert!(
        editor
            .read(|cx| decorate_extension_node(&editor, cx, node))
            .is_none(),
        "unset with the plugin"
    );
}

#[test]
fn refuses_a_configuration_that_adopts_one_plugin_twice() {
    let editor = editor_of("x\n");
    let both = [mentions_extension(), mentions_extension()];
    assert!(register_markdown_extensions(&editor, &both, &[]).is_err());
}

struct Host(Rc<dyn Fn() -> RichTextView>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().p(px(20.)).w(px(640.)).child((self.0)())
    }
}

#[gpui::test]
fn renders_plugin_nodes_in_the_view_and_inside_marks(cx: &mut TestAppContext) {
    cx.update(|cx| {
        rustryx_theme::init(cx);
        rustryx_richtext::init(cx);
    });
    let value = json("Hi **@{ada}** and @{grace}.\n");
    let (_, cx) = cx.add_window_view(move |_, _| {
        let value = value.clone();
        Host(Rc::new(move || {
            RichTextView::new("v", value.clone()).markdown_extensions([mentions_extension()])
        }))
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("v-document-block-0").is_some());
}
