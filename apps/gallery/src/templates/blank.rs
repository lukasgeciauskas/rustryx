//! Upstream template `blank` ("Blank"): the bare scaffold, one heading in an empty
//! content region, with no navigation and no chrome.

use gpui::{AnyElement, App, IntoElement, ParentElement, Role, Window};
use rustryx::components::layout::{Layout, LayoutContent};
use rustryx::components::text::{Text, TextElement, TextType};

/// The page.
pub fn page(_window: &mut Window, _cx: &mut App) -> AnyElement {
    Layout::new()
        .content(
            LayoutContent::new("blank-content").role(Role::Main).child(
                Text::new("New Page")
                    .element(TextElement::H1)
                    .text_type(TextType::Large),
            ),
        )
        .into_any_element()
}
