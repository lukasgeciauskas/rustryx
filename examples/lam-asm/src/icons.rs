//! The app's icons: Heroicons' 24 px outline set (MIT), served from the gallery's copy of
//! the template icons, the way an app ships its own icon library beside Rustryx's.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};
use rustryx::components::icon::IconSource;

macro_rules! icons {
    ($($name:ident => $file:literal),* $(,)?) => {
        $(
            #[doc = concat!("Heroicons' `", $file, "`.")]
            pub const $name: &str = concat!("lam-icons/", $file, ".svg");
        )*
        /// Every icon file, by asset path.
        const FILES: &[(&str, &[u8])] = &[
            $((
                concat!("lam-icons/", $file, ".svg"),
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../apps/gallery/assets/template-icons/24/outline/",
                    $file,
                    ".svg"
                )),
            ),)*
        ];
    };
}

icons! {
    HOME => "HomeIcon",
    STATS => "PresentationChartLineIcon",
    NEWS => "CalendarDaysIcon",
    ACCOUNTS => "UsersIcon",
    EA_CONTROLLER => "AdjustmentsHorizontalIcon",
    SCHEDULER => "ClockIcon",
    DEPLOYER => "FolderArrowDownIcon",
    RISK => "ShieldCheckIcon",
    TRADE_COPY => "DocumentDuplicateIcon",
    LAB => "BeakerIcon",
    ID_GATHERING => "FingerPrintIcon",
    AI_REVIEW => "SparklesIcon",
    SYSTEM => "WrenchScrewdriverIcon",
    PCS => "ComputerDesktopIcon",
    REMOTE => "CloudIcon",
    CONSOLE => "CommandLineIcon",
    SOCIAL => "ChatBubbleLeftRightIcon",
    SETTINGS => "Cog6ToothIcon",
    BELL => "BellIcon",
    SEARCH => "MagnifyingGlassIcon",
    DOWNLOAD => "ArrowDownTrayIcon",
    RESET => "ArrowUturnLeftIcon",
    TRASH => "TrashIcon",
    PLUS => "PlusIcon",
    SWATCH => "SwatchIcon",
    BOLT => "BoltIcon",
}

/// An icon by its asset path, for `Icon::new` and the navigation's icons.
pub fn source(path: &'static str) -> IconSource {
    IconSource::Path(SharedString::new_static(path))
}

/// Serves the icons, then Rustryx's own through `rustryx::Assets::with_fallback`.
#[derive(Clone, Copy, Debug, Default)]
pub struct LamIcons;

impl AssetSource for LamIcons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::new_static(p))
            .collect())
    }
}

/// The app's asset source: its icons in front of Rustryx's.
pub fn assets() -> rustryx::Assets<LamIcons> {
    rustryx::Assets::with_fallback(LamIcons)
}
