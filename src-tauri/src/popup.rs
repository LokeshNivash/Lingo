//! Popup card window: created on demand beside the widget, destroyed on dismiss.
//! The translated text lives in `PopupState` (memory only) and is fetched by the popup page.
use serde::Serialize;
use std::sync::{atomic::{AtomicU32, Ordering}, Mutex};
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

const WIDTH: f64 = 320.0; // the window is exactly the card: native glass fills it, native shadow surrounds it
const MAX_H: f64 = 480.0;
const GAP: f64 = 8.0; // logical px between the widget and the popup
static SEQ: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Serialize)]
pub struct PopupData {
    pub text: String,
    pub detected: Option<String>,
    pub target: String,
    pub offline: bool,
}

#[derive(Default)]
pub struct PopupState(Mutex<Option<PopupData>>);
impl PopupState {
    pub fn get(&self) -> Option<PopupData> {
        self.0.lock().unwrap().clone()
    }
    pub fn set(&self, d: PopupData) {
        *self.0.lock().unwrap() = Some(d);
    }
}

/// Native frosted glass behind the card (macOS vibrancy / Windows acrylic), clipped to the card's corner radius.
fn apply_glass(win: &WebviewWindow) {
    use tauri::window::{Effect, EffectsBuilder};
    #[cfg(target_os = "macos")]
    let cfg = EffectsBuilder::new().effect(Effect::Popover).state(tauri::window::EffectState::Active).radius(20.0).build();
    #[cfg(target_os = "windows")]
    let cfg = EffectsBuilder::new().effect(Effect::Acrylic).color(tauri::window::Color(255, 255, 255, 40)).build();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let cfg = EffectsBuilder::new().build();
    let _ = win.set_effects(cfg);
}

/// Create the (hidden) popup; it shows itself once the page reports its height via `popup_fit`.
pub fn open(app: &AppHandle, data: PopupData) {
    close(app);
    app.state::<PopupState>().set(data);
    // Unique label: destroying a window is asynchronous, so a reused label could still be taken.
    let label = format!("popup-{}", SEQ.fetch_add(1, Ordering::Relaxed));
    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .inner_size(WIDTH, 160.0)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .visible(false)
        .build();
    let Ok(win) = win else { return };
    apply_glass(&win);
    crate::settings::apply_theme(app);
    #[cfg(target_os = "macos")]
    {
        // AppKit window changes must happen on the main thread (this runs on an async worker).
        let (app2, win2) = (app.clone(), win.clone());
        let _ = app.run_on_main_thread(move || {
            crate::platform::macos::make_popup_panel(&win2, move || dismiss(&app2));
        });
    }
    #[cfg(not(target_os = "macos"))]
    {
        let app = app.clone();
        win.on_window_event(move |e| {
            if matches!(e, tauri::WindowEvent::Focused(false)) {
                dismiss(&app);
            }
        });
    }
}

/// User dismissed the popup: close it and free the offline engine (event-driven; no idle timer).
pub fn dismiss(app: &AppHandle) {
    close(app);
    crate::offline::unload();
}

pub fn close(app: &AppHandle) {
    let labels: Vec<String> = app.webview_windows().into_keys().filter(|l| l.starts_with("popup")).collect();
    #[cfg(target_os = "macos")]
    {
        // AppKit work (leaving the panel registry) must happen on the main thread, then the window can go.
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            for l in labels {
                crate::platform::macos::release_popup_panel(&a, &l);
                if let Some(w) = a.get_webview_window(&l) {
                    let _ = w.destroy();
                }
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    for l in labels {
        if let Some(w) = app.get_webview_window(&l) {
            let _ = w.destroy();
        }
    }
    app.state::<PopupState>().0.lock().unwrap().take();
}

/// Put the popup beside the widget: opposite its snapped edge, clamped to the display.
fn place(app: &AppHandle, win: &WebviewWindow, height: f64) {
    let Some(widget) = app.get_webview_window("main") else { return };
    let (Ok(wp), Ok(ws), Ok(Some(m))) = (widget.outer_position(), widget.outer_size(), widget.current_monitor())
    else {
        return;
    };
    let s = m.scale_factor();
    let (pw, ph) = ((WIDTH * s) as i32, (height * s) as i32);
    let (ww, wh) = (ws.width as i32, ws.height as i32);
    let wa = m.work_area();
    let (ax, ay, aw, ah) = (wa.position.x, wa.position.y, wa.size.width as i32, wa.size.height as i32);
    let (l, r, t, b) = (wp.x - ax, ax + aw - (wp.x + ww), wp.y - ay, ay + ah - (wp.y + wh));
    let g = (GAP * s) as i32;
    let (x, y) = match l.min(r).min(t).min(b) {
        d if d == l => (wp.x + ww + g, wp.y),
        d if d == r => (wp.x - pw - g, wp.y),
        d if d == t => (wp.x + ww / 2 - pw / 2, wp.y + wh + g),
        _ => (wp.x + ww / 2 - pw / 2, wp.y - ph - g),
    };
    let (x, y) = crate::widget::clamp(&m, x, y, pw, ph);
    // Logical coordinates: the popup may still be on another display (other scale) when positioned.
    let _ = win.set_position(LogicalPosition::new(x as f64 / s, y as f64 / s));
}

#[tauri::command]
pub fn popup_data(app: AppHandle) -> Option<PopupData> {
    app.state::<PopupState>().get()
}

#[tauri::command]
pub fn popup_close(app: AppHandle) {
    dismiss(&app);
}

/// Called by the page whenever its content height changes; first call shows the window.
#[tauri::command]
pub fn popup_fit(app: AppHandle, win: WebviewWindow, height: f64) {
    let h = height.clamp(80.0, MAX_H);
    let _ = win.set_size(LogicalSize::new(WIDTH, h));
    place(&app, &win, h);
    #[cfg(target_os = "macos")]
    {
        let w2 = win.clone();
        let _ = win.run_on_main_thread(move || crate::platform::macos::refresh_shadow(&w2));
    }
    if !win.is_visible().unwrap_or(true) {
        #[cfg(target_os = "macos")]
        crate::platform::macos::show_popup(&win);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}
