//! The plugins upstream's editor composes (packages/richtext/src/internal and
//! the RichTextEditor.tsx-local ones), each a registration on the engine's
//! editor; the parts the DOM did are drawn by the surface:
//!
//! - BlockDirectionPlugin: [block_direction].
//! - CodeBackspacePlugin: [code_backspace].
//! - CodeBlockHeaderPlugin: the surface draws core CodeBlock's header over
//!   every code block (its language label, from codeLanguages, and the copy
//!   control, which copies the block's text with its announcement), outside the
//!   block's text so it is never edited (AST-061 FR8, DEC-4).
//! - CodePastePlugin: [code_paste].
//! - CodeSyntaxPlugin: the editor keeps each code block's
//!   [CodeTokens](crate::editor::CodeTokens), re-tokenizing only the lines an
//!   edit can change, and the surface paints each token in its syntax color.
//! - CodeTabPlugin: [code_tab].
//! - DisabledLinkGuardPlugin: a disabled editor's links are drawn disabled (no
//!   tab stop, no pointer, never navigating), through the reconciliation's
//!   disabled_links.
//! - ImageSourceCaretPlugin: [image_source_caret].
//! - ListItemShortcutsPlugin: [list_item_shortcuts].
//! - MarkdownExtensionsPlugin: [markdown_extensions].
//! - SelectAllScopePlugin: [select_all_scope].
//! - TableColumnFloorPlugin: the surface gives each column core Markdown's
//!   floor ([table_column_floors](crate::surface::table_column_floors)) every
//!   frame, so the floors follow edits.
//! - TablePastePlugin: [table_paste].
//! - TableScrollRegionPlugin (RichTextView only): core Table's scroll region
//!   is the table's wrapper, a group named "Table" that takes a tab stop while
//!   the table overflows.
//! - TaskCheckboxPlugin: [task_checkbox].
//! - TabFocusEscapePlugin: [tab_focus_escape]; CharCountPlugin: [char_count];
//!   OnChangePlugin: [on_change]; AutoFocusOnMount and EditorRefBridge are the
//!   component's own.
//! - TextSemanticsExtension: the surface exposes struck text as a deletion and
//!   bold italic text as emphasis too (surface::semantics).
//! - HorizontalRuleExtension: the engine's register_horizontal_rule (a click
//!   selects a rule); the editor rings a selected rule.

pub mod block_direction;
pub mod char_count;
pub mod code_backspace;
pub mod code_paste;
pub mod code_tab;
pub mod image_source_caret;
pub mod list_item_shortcuts;
pub mod markdown_extensions;
pub mod on_change;
pub mod select_all_scope;
pub mod tab_focus_escape;
pub mod table_paste;
pub mod task_checkbox;

#[cfg(test)]
pub(crate) mod tests;
