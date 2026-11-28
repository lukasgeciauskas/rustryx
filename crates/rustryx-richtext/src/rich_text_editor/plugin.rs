//! The extension point (spec AST-106 FR10, DEC-1: every affordance is a
//! plugin): what upstream's plugins prop takes, Lexical plugins that register
//! commands, transforms and listeners on the editor through the composer's
//! context, and may draw over the document.

use gpui::{AnyElement, App, SharedString, Window};

use super::handle::RichTextEditorHandle;
use crate::lexical::Unregister;

/// A plugin of RichTextEditor or RichTextView. It is registered once, the
/// first time a surface renders with it, and torn down when a render no longer
/// passes a plugin of its key or the surface goes.
pub trait RichTextPlugin: 'static {
    /// The plugin's key: a render that passes the same key keeps the
    /// registration.
    fn key(&self) -> SharedString;

    /// Registers commands, transforms and listeners on the editor (Lexical's
    /// useEffect(() => editor.register…, [editor])); the returned teardown runs
    /// when the plugin leaves.
    fn register(&self, handle: &RichTextEditorHandle) -> Unregister;

    /// Draws over the document each frame (a menu, a popover, a handle,
    /// positioned from the handle's geometry; FR6: editing chrome overlays the
    /// document and never reflows it).
    fn render(
        &self,
        _handle: &RichTextEditorHandle,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyElement> {
        None
    }
}
