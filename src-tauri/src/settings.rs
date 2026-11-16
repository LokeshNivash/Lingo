//! Local JSON settings (widget position, provider, target language). No secrets, no text.
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Default)]
pub struct Settings {
    pub last_display: Option<String>,
    /// display key -> logical offset from that display's work-area origin
    pub positions: HashMap<String, (f64, f64)>,
    /// "google" | "claude"; default google
    pub provider: Option<String>,
    /// Last used target language code; default "en"
    pub target: Option<String>,
    /// Global hotkey, plugin syntax (e.g. "Alt+Command+T")
    pub hotkey: Option<String>,
    /// "system" | "light" | "dark"
    pub theme: Option<String>,
    /// Set once the welcome screen has been completed or dismissed.
    pub onboarded: Option<bool>,
    /// Opt-in: send a captured area to Claude when on-device OCR finds no text (Indic scripts).
    pub ocr_cloud: Option<bool>,
    /// Whether a key is stored per provider. Remembered here so Settings never has to query the keychain
    /// (an unsigned/rebuilt app would get a macOS password dialog). None = not yet known.
    pub key_google: Option<bool>,
    pub key_claude: Option<bool>,
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("settings.json"))
}
pub fn load(app: &AppHandle) -> Settings {
    settings_path(app)
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
pub fn save(app: &AppHandle, s: &Settings) {
    let Some(p) = settings_path(app) else { return };
    if let Some(dir) = p.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let tmp = p.with_extension("tmp");
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        if fs::write(&tmp, b).is_ok() {
            let _ = fs::rename(tmp, p);
        }
    }
}


pub fn default_hotkey() -> &'static str {
    if cfg!(target_os = "macos") { "Alt+Command+T" } else { "Alt+Control+T" }
}

#[derive(Serialize)]
pub struct SettingsView {
    provider: String,
    target: String,
    hotkey: String,
    theme: String,
    autostart: bool,
    ocr_cloud: bool,
    has_google: bool,
    has_claude: bool,
}

/// Theme only. Popup/welcome pages call this on load; it must never touch the keychain
/// (an unsigned build makes macOS show a password dialog that steals focus and closes the popup).
#[tauri::command]
pub fn get_theme(app: AppHandle) -> String {
    load(&app).theme.unwrap_or_else(|| "system".into())
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> SettingsView {
    let c = load(&app);
    // Key presence comes from the remembered flags; only an unknown flag asks the keychain (once, then it is stored).
    let (has_google, has_claude) = tauri::async_runtime::spawn_blocking({
        let app = app.clone();
        move || {
            let mut cfg = load(&app);
            let mut changed = false;
            let g = *cfg.key_google.get_or_insert_with(|| { changed = true; crate::keys::exists("google") });
            let c = *cfg.key_claude.get_or_insert_with(|| { changed = true; crate::keys::exists("claude") });
            if changed {
                save(&app, &cfg);
            }
            (g, c)
        }
    })
    .await
    .unwrap_or((false, false));
    SettingsView {
        provider: c.provider.unwrap_or_else(|| "google".into()),
        target: c.target.unwrap_or_else(|| "en".into()),
        hotkey: c.hotkey.unwrap_or_else(|| default_hotkey().into()),
        theme: c.theme.unwrap_or_else(|| "system".into()),
        autostart: crate::autostart::enabled(),
        ocr_cloud: c.ocr_cloud.unwrap_or(false),
        has_google,
        has_claude,
    }
}

/// Make every window (and with it the native glass and `prefers-color-scheme`) follow the Settings theme.
/// "system" = no override. Called on window creation and whenever the theme setting changes.
pub fn apply_theme(app: &AppHandle) {
    let theme = match load(app).theme.as_deref() {
        Some("light") => Some(tauri::Theme::Light),
        Some("dark") => Some(tauri::Theme::Dark),
        _ => None,
    };
    for w in app.webview_windows().values() {
        let _ = w.set_theme(theme);
    }
}

/// Validated single-field update. Returns false if the value is rejected.
#[tauri::command]
pub fn set_setting(app: AppHandle, key: String, value: String) -> bool {
    let mut c = load(&app);
    match key.as_str() {
        "provider" if matches!(value.as_str(), "google" | "claude" | "offline") => c.provider = Some(value),
        "target" if crate::lang::name(&value).is_some() => c.target = Some(value),
        "theme" if matches!(value.as_str(), "system" | "light" | "dark") => c.theme = Some(value),
        "ocr_cloud" if matches!(value.as_str(), "true" | "false") => c.ocr_cloud = Some(value == "true"),
        _ => return false,
    }
    save(&app, &c);
    if key == "theme" {
        apply_theme(&app);
    }
    true
}

#[tauri::command]
pub fn set_hotkey(app: AppHandle, hotkey: String) -> bool {
    if !crate::hotkey::rebind(&app, &hotkey) {
        return false;
    }
    let mut c = load(&app);
    c.hotkey = Some(hotkey);
    save(&app, &c);
    true
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, on: bool) -> bool {
    let ok = crate::autostart::set(on);
    crate::tray::sync(&app);
    ok
}

/// Native frosted background for the Settings and Welcome windows (macOS sidebar material, Windows mica).
fn glass_window(w: &tauri::WebviewWindow) {
    use tauri::window::{Effect, EffectsBuilder};
    #[cfg(target_os = "macos")]
    let cfg = EffectsBuilder::new().effect(Effect::Sidebar).state(tauri::window::EffectState::Active).build();
    #[cfg(target_os = "windows")]
    let cfg = EffectsBuilder::new().effect(Effect::Mica).build();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let cfg = EffectsBuilder::new().build();
    let _ = w.set_effects(cfg);
}

/// Lazy settings window: created on demand, destroyed when closed.
pub fn open_window(app: &AppHandle) {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let win = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title("Lingo Settings")
        .inner_size(460.0, 640.0)
        .resizable(false)
        .maximizable(false)
        .transparent(true)
        .build();
    if let Ok(w) = &win {
        glass_window(w);
        apply_theme(app);
        let _ = w.set_focus();
    }
}

/// Welcome screen (first run, or from the tray). Lazy; destroyed when done.
pub fn open_welcome(app: &AppHandle) {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    if let Some(w) = app.get_webview_window("welcome") {
        let _ = w.set_focus();
        return;
    }
    let win = WebviewWindowBuilder::new(app, "welcome", WebviewUrl::App("index.html".into()))
        .title("Welcome to Lingo")
        .inner_size(460.0, 700.0)
        .resizable(false)
        .maximizable(false)
        .transparent(true)
        .build();
    if let Ok(w) = &win {
        glass_window(w);
        apply_theme(app);
        let _ = w.set_focus();
    }
}

/// First run only: show the welcome screen when nothing is set up yet.
pub fn maybe_welcome(app: &AppHandle) {
    let c = load(app);
    if c.onboarded.unwrap_or(false) {
        return;
    }
    let (g, cl) = (c.key_google, c.key_claude);
    // unknown flags: ask the keychain (this runs on its own thread, never on the startup path)
    let has = g.unwrap_or_else(|| crate::keys::exists("google")) || cl.unwrap_or_else(|| crate::keys::exists("claude"));
    if !has {
        open_welcome(app);
    }
}

#[tauri::command]
pub fn welcome_done(app: AppHandle) {
    let mut c = load(&app);
    c.onboarded = Some(true);
    save(&app, &c);
    if let Some(w) = app.get_webview_window("welcome") {
        let _ = w.destroy();
    }
}
