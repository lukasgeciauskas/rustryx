//! The page templates' icon placeholders, upstream `@astryxdesign/template-icons`: one
//! asset path per icon meaning in each look (`outline` is the package root, 24 px
//! outline; `solid24`, `solid20`, `solid16` and `lucide` its subpaths), generated
//! from upstream's table, and the asset source that serves their SVG files.
//!
//! The gallery serves them in front of its own icons:
//! `rustryx::Assets::with_fallback(templates::icons::TemplateIconAssets)`.

use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};
use rustryx::components::icon::{Icon, IconSource};

// Every look of the package, as upstream exports it, whether or not a ported template
// draws from it yet.
#[allow(unused_imports)]
pub use super::generated::icons::{FILES, lucide, outline, solid16, solid20, solid24};

/// Serves the template icons' SVG files (`template-icons/<look>/<icon>.svg`).
#[derive(Clone, Copy, Debug, Default)]
pub struct TemplateIconAssets;

impl AssetSource for TemplateIconAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .binary_search_by_key(&path, |(p, _)| p)
            .ok()
            .map(|i| Cow::Borrowed(FILES[i].1)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::new_static(p))
            .collect())
    }
}

/// A template icon as an [`Icon`] source: upstream's `icon={DeleteIcon}`.
pub fn source(path: &'static str) -> IconSource {
    IconSource::Path(SharedString::new_static(path))
}

/// An [`Icon`] drawing a template icon: upstream's `<Icon icon={DeleteIcon} />`.
pub fn icon(path: &'static str) -> Icon {
    Icon::new(source(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_names_served_files() {
        let assets = TemplateIconAssets;
        for path in [
            outline::DELETE,
            solid24::DELETE,
            solid20::ARROW_RIGHT,
            solid16::CHECK,
            lucide::ADD,
        ] {
            let bytes = assets.load(path).unwrap().expect(path);
            assert!(bytes.starts_with(b"<svg"), "{path}");
        }
        assert!(assets.load("template-icons/none.svg").unwrap().is_none());
        assert!(FILES.windows(2).all(|w| w[0].0 < w[1].0), "FILES is sorted");
    }
}
