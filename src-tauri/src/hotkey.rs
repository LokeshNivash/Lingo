//! Global hotkey (OS hotkey API via the shortcut plugin; event-driven, no polling).
use crate::{flow, settings};
use tauri::{plugin::TauriPlugin, AppHandle};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};

pub fn plugin() -> TauriPlugin<tauri::Wry> {
    Builder::new()
        .with_handler(|app, _shortcut, ev| {
            if ev.state() == ShortcutState::Pressed {
                tauri::async_runtime::spawn(flow::run(app.clone(), flow::Src::Hotkey));
            }
        })
        .build()
}

/// Register the saved hotkey, falling back to the default if it's invalid or taken.
pub fn register_saved(app: &AppHandle) {
    let saved = settings::load(app).hotkey.unwrap_or_else(|| settings::default_hotkey().into());
    if !bind(app, &saved) && saved != settings::default_hotkey() {
        bind(app, settings::default_hotkey());
    }
}

fn bind(app: &AppHandle, hotkey: &str) -> bool {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.register(hotkey).is_ok()
}

/// Switch to a new hotkey; on failure the previous one is restored.
pub fn rebind(app: &AppHandle, new: &str) -> bool {
    if bind(app, new) {
        return true;
    }
    register_saved(app);
    false
}
