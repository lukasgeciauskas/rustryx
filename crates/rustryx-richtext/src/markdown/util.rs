//! Node predicates the Markdown layer reads (Lexical's $isHeadingNode,
//! $isParagraphNode and friends) as methods on the engine's context.

use crate::lexical::{Cx, NodeKey, NodeType};

/// Lexical's $is…Node checks for the built-in node types, on an optional key.
pub trait NodeKinds {
    /// The node's type, when the node exists.
    fn type_of(&self, key: Option<NodeKey>) -> Option<NodeType>;
    /// $isElementNode.
    fn is_element_node(&self, key: Option<NodeKey>) -> bool;
    /// $isTextNode (tabs and code highlights included).
    fn is_text_node(&self, key: Option<NodeKey>) -> bool;
    /// $isLineBreakNode.
    fn is_line_break_node(&self, key: Option<NodeKey>) -> bool;
    /// $isDecoratorNode.
    fn is_decorator_node(&self, key: Option<NodeKey>) -> bool;
    /// $isParagraphNode.
    fn is_paragraph_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::Paragraph)
    }
    /// $isHeadingNode.
    fn is_heading_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::Heading)
    }
    /// $isQuoteNode.
    fn is_quote_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::Quote)
    }
    /// $isTableCellNode.
    fn is_table_cell_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::TableCell)
    }
    /// $isTableNode.
    fn is_table_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::Table)
    }
    /// $isTableRowNode.
    fn is_table_row_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::TableRow)
    }
    /// $isHorizontalRuleNode.
    fn is_horizontal_rule_node(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::HorizontalRule)
    }
    /// $isListNode.
    fn is_list(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::List)
    }
    /// $isListItemNode.
    fn is_list_item(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::ListItem)
    }
    /// $isLinkNode (an AutoLinkNode is a LinkNode).
    fn is_link(&self, key: Option<NodeKey>) -> bool {
        matches!(self.type_of(key), Some(NodeType::Link | NodeType::AutoLink))
    }
    /// $isCodeNode.
    fn is_code(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::Code)
    }
    /// $isTabNode.
    fn is_tab(&self, key: Option<NodeKey>) -> bool {
        self.type_of(key) == Some(NodeType::Tab)
    }
}

impl NodeKinds for Cx {
    fn type_of(&self, key: Option<NodeKey>) -> Option<NodeType> {
        key.and_then(|k| self.get_node_by_key(k))
            .map(|n| n.node_type())
    }
    fn is_element_node(&self, key: Option<NodeKey>) -> bool {
        key.and_then(|k| self.get_node_by_key(k))
            .is_some_and(|n| n.is_element())
    }
    fn is_text_node(&self, key: Option<NodeKey>) -> bool {
        key.and_then(|k| self.get_node_by_key(k))
            .is_some_and(|n| n.is_text())
    }
    fn is_line_break_node(&self, key: Option<NodeKey>) -> bool {
        key.and_then(|k| self.get_node_by_key(k))
            .is_some_and(|n| n.is_line_break())
    }
    fn is_decorator_node(&self, key: Option<NodeKey>) -> bool {
        key.and_then(|k| self.get_node_by_key(k))
            .is_some_and(|n| n.is_decorator())
    }
}
