//! macOS: NSPanel conversion (M1), AXUIElement capture (M2).
use tauri::{Manager, WebviewWindow};
use tauri_nspanel::{
    objc2_app_kit::{NSWindowCollectionBehavior as B, NSWindowStyleMask},
    tauri_panel, ManagerExt, PanelLevel, WebviewWindowExt,
};

tauri_panel! {
    panel!(WidgetPanel {
        config: { can_become_key_window: false, can_become_main_window: false, is_floating_panel: true }
    })
    // Popup: nonactivating but key-able, so Esc works without deactivating the user's app.
    panel!(PopupPanel {
        config: { can_become_key_window: true, can_become_main_window: false, is_floating_panel: true }
    })
    panel_event!(PopupEvents {
        window_did_resign_key(notification: &NSNotification) -> ()
    })
}

/// Swap the NSWindow for a non-activating NSPanel, float it above fullscreen apps on all Spaces.
pub fn make_non_activating(win: &WebviewWindow) {
    let Ok(panel) = win.to_panel::<WidgetPanel>() else { return };
    let _ = panel.add_style_mask(NSWindowStyleMask::NonactivatingPanel);
    panel.set_level(PanelLevel::Status.value());
    panel.set_hides_on_deactivate(false);
    panel.set_collection_behavior(
        B::CanJoinAllSpaces | B::FullScreenAuxiliary | B::Stationary | B::IgnoresCycle,
    );
}

pub fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_nspanel::init()
}

pub use super::mac_capture::capture;

// ---- popup panel: nonactivating but key-able, so Esc works without deactivating the user's app
/// Convert the popup to a panel; `on_blur` runs when it stops being the key window.
pub fn make_popup_panel(win: &WebviewWindow, on_blur: impl Fn() + Send + Sync + 'static) {
    let Ok(panel) = win.to_panel::<PopupPanel>() else { return };
    let _ = panel.add_style_mask(NSWindowStyleMask::NonactivatingPanel);
    panel.set_level(PanelLevel::Status.value() + 1);
    panel.set_hides_on_deactivate(false);
    panel.set_collection_behavior(
        B::CanJoinAllSpaces | B::FullScreenAuxiliary | B::Stationary | B::IgnoresCycle,
    );
    let handler = PopupEvents::new();
    handler.window_did_resign_key(move |_| on_blur());
    panel.set_event_handler(Some(handler.as_ref()));
}

pub fn show_popup(win: &WebviewWindow) {
    match win.app_handle().get_webview_panel(win.label()) {
        Ok(panel) => panel.show_and_make_key(),
        Err(_) => {
            let _ = win.show();
        }
    }
}

/// Take a popup out of the panel registry before its window is destroyed. Otherwise the registry keeps the
/// window (and its WebKit content process, ~30 MB) alive forever. Main thread only.
pub fn release_popup_panel(app: &tauri::AppHandle, label: &str) {
    if let Ok(panel) = app.get_webview_panel(label) {
        panel.set_event_handler(None);
        let _ = panel.to_window();
    }
}

/// After a resize the native window shadow can keep the old outline (a stray arc at a corner): redraw it. Main thread only.
pub fn refresh_shadow(win: &WebviewWindow) {
    if let Ok(ptr) = win.ns_window() {
        let obj = ptr as *mut objc2::runtime::AnyObject;
        unsafe {
            let _: () = objc2::msg_send![obj, invalidateShadow];
        }
    }
}
