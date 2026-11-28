//! macOS: Reduce Motion, Increase Contrast and Reduce Transparency from `NSWorkspace`, as
//! Chromium reads them
//! (`ui/native_theme/os_settings_provider_mac.mm`; BSD-3-Clause, The Chromium Authors),
//! read again when the workspace posts
//! `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`. AppKit answers on the
//! main thread only. macOS has no forced colors.

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
use objc2_foundation::NSNotification;

use super::super::{ContrastPreference, SystemSettings};

/// The settings now, or `None` off the main thread.
pub(in crate::system) fn read() -> Option<SystemSettings> {
    MainThreadMarker::new()?;
    let workspace = NSWorkspace::sharedWorkspace();
    Some(SystemSettings {
        reduced_motion: workspace.accessibilityDisplayShouldReduceMotion(),
        contrast: if workspace.accessibilityDisplayShouldIncreaseContrast() {
            ContrastPreference::More
        } else {
            ContrastPreference::NoPreference
        },
        forced_colors: None,
        reduced_transparency: workspace.accessibilityDisplayShouldReduceTransparency(),
    })
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct DisplayOptionsObserver;

    impl DisplayOptionsObserver {
        /// The workspace's display options changed: read them again.
        #[unsafe(method(displayOptionsChanged:))]
        fn display_options_changed(&self, _notification: &NSNotification) {
            super::super::wake();
        }
    }
);

/// Observes the workspace's display options for the rest of the app's life.
pub(in crate::system) fn watch() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let observer = mtm.alloc::<DisplayOptionsObserver>().set_ivars(());
    // SAFETY: NSObject's init initializes an object with no instance variables.
    let observer: Retained<DisplayOptionsObserver> = unsafe { msg_send![super(observer), init] };
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the observer answers displayOptionsChanged: with one NSNotification
    // argument, and it lives as long as the app: it is never released, so the center
    // never messages a freed object.
    unsafe {
        center.addObserver_selector_name_object(
            &observer,
            sel!(displayOptionsChanged:),
            Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
            None,
        );
    }
    std::mem::forget(observer);
}
