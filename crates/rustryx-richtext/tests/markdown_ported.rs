//! Upstream's Markdown tests (packages/richtext/src/markdown*.test.ts(x) and the
//! serializer parts of RichTextEditor.test.tsx), ported: one module per upstream
//! file, one test per upstream case (or per it.each table).

#[path = "markdown/support.rs"]
mod support;

#[path = "markdown/plugins.rs"]
mod plugins;

#[path = "markdown/ported/ast_064.rs"]
mod ast_064;
#[path = "markdown/ported/markdown_angle_code_spans.rs"]
mod markdown_angle_code_spans;
#[path = "markdown/ported/markdown_angle_destinations.rs"]
mod markdown_angle_destinations;
#[path = "markdown/ported/markdown_character_references.rs"]
mod markdown_character_references;
#[path = "markdown/ported/markdown_code_fence.rs"]
mod markdown_code_fence;
#[path = "markdown/ported/markdown_code_spans.rs"]
mod markdown_code_spans;
#[path = "markdown/ported/markdown_escapes.rs"]
mod markdown_escapes;
#[path = "markdown/ported/markdown_extension_node.rs"]
mod markdown_extension_node;
#[path = "markdown/ported/markdown_extension_selection.rs"]
mod markdown_extension_selection;
#[path = "markdown/ported/markdown_extensions.rs"]
mod markdown_extensions;
#[path = "markdown/ported/markdown_extensions_plugin.rs"]
mod markdown_extensions_plugin;
#[path = "markdown/ported/markdown_heading_markers.rs"]
mod markdown_heading_markers;
#[path = "markdown/ported/markdown_images.rs"]
mod markdown_images;
#[path = "markdown/ported/markdown_indented_fences.rs"]
mod markdown_indented_fences;
#[path = "markdown/ported/markdown_indented_tables.rs"]
mod markdown_indented_tables;
#[path = "markdown/ported/markdown_list_continuation.rs"]
mod markdown_list_continuation;
#[path = "markdown/ported/markdown_list_indentation.rs"]
mod markdown_list_indentation;
#[path = "markdown/ported/markdown_list_thematic_break.rs"]
mod markdown_list_thematic_break;
#[path = "markdown/ported/markdown_open_fence.rs"]
mod markdown_open_fence;
#[path = "markdown/ported/markdown_ordered_list.rs"]
mod markdown_ordered_list;
#[path = "markdown/ported/markdown_quote_markers.rs"]
mod markdown_quote_markers;
#[path = "markdown/ported/markdown_refused_links.rs"]
mod markdown_refused_links;
#[path = "markdown/ported/markdown_source.rs"]
mod markdown_source;
#[path = "markdown/ported/markdown_space_runs.rs"]
mod markdown_space_runs;
#[path = "markdown/ported/markdown_spaced_block_starts.rs"]
mod markdown_spaced_block_starts;
#[path = "markdown/ported/markdown_tab_runs.rs"]
mod markdown_tab_runs;
#[path = "markdown/ported/markdown_table.rs"]
mod markdown_table;
#[path = "markdown/ported/markdown_table_links.rs"]
mod markdown_table_links;
#[path = "markdown/ported/markdown_task_list.rs"]
mod markdown_task_list;
#[path = "markdown/ported/markdown_thematic_break.rs"]
mod markdown_thematic_break;
#[path = "markdown/ported/markdown_trailing_line_break.rs"]
mod markdown_trailing_line_break;
#[path = "markdown/ported/rich_text_editor_serializers.rs"]
mod rich_text_editor_serializers;
