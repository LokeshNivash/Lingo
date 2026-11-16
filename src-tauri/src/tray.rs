//! Tray menu: the app has no Dock icon, so this is its main chrome.
use crate::{armed, autostart, flow, settings};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

struct Items {
    armed: CheckMenuItem<tauri::Wry>,
    login: CheckMenuItem<tauri::Wry>,
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let translate = MenuItem::with_id(app, "translate", "Translate selection", true, None::<&str>)?;
    let armed = CheckMenuItem::with_id(app, "armed", "Armed mode", true, false, None::<&str>)?;
    let capture = MenuItem::with_id(app, "capture", "Capture area…", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let welcome = MenuItem::with_id(app, "welcome", "Welcome…", true, None::<&str>)?;
    let login = CheckMenuItem::with_id(app, "login", "Launch at login", true, autostart::enabled(), None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Lingo", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&translate, &capture, &armed, &sep1, &settings, &welcome, &login, &sep2, &quit])?;
    // macOS: monochrome template glyph (adapts to light/dark menu bar). Windows: the coloured app icon.
    #[cfg(target_os = "macos")]
    let (icon, template) = (Image::from_bytes(include_bytes!("../icons/tray.png"))?, true);
    #[cfg(not(target_os = "macos"))]
    let (icon, template) = (Image::from_bytes(include_bytes!("../icons/32x32.png"))?, false);
    TrayIconBuilder::with_id("lingo")
        .icon(icon)
        .icon_as_template(template)
        .tooltip("Lingo")
        .menu(&menu)
        .build(app)?;
    app.manage(Items { armed, login });
    Ok(())
}

/// Keep the check marks in step with the real state.
pub fn sync(app: &AppHandle) {
    if let Some(i) = app.try_state::<Items>() {
        let _ = i.armed.set_checked(armed::is_armed());
        let _ = i.login.set_checked(autostart::enabled());
    }
}

pub fn on_menu_event(app: &AppHandle, id: &str) {
    let app = app.clone();
    match id {
        "quit" => app.exit(0),
        "translate" => {
            tauri::async_runtime::spawn(flow::run(app, flow::Src::Hotkey));
        }
        "capture" => crate::capture::start(&app),
        "armed" => {
            if armed::is_armed() {
                armed::disarm(&app);
            } else {
                armed::arm(&app);
            }
        }
        // Window creation must not run on the event-loop thread (deadlocks on Windows).
        "settings" => {
            std::thread::spawn(move || settings::open_window(&app));
        }
        "welcome" => {
            std::thread::spawn(move || settings::open_welcome(&app));
        }
        "login" => {
            autostart::set(!autostart::enabled());
            sync(&app);
        }
        _ => {}
    }
}
