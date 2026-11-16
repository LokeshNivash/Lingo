//! Capture area: a transparent overlay lets the user drag a rectangle; the overlay is destroyed,
//! the pixels are grabbed in memory, OCR'd and translated. Nothing is written to disk.
use crate::platform::{self, Target};
use std::sync::Mutex;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Default)]
pub struct CaptureState(Mutex<Option<Target>>);

#[cfg(target_os = "macos")]
fn target(_app: &AppHandle) -> Option<Target> {
    platform::target_at_cursor()
}
#[cfg(not(target_os = "macos"))]
fn target(app: &AppHandle) -> Option<Target> {
    let c = app.cursor_position().ok()?;
    let m = app.monitor_from_point(c.x, c.y).ok().flatten().or_else(|| app.primary_monitor().ok().flatten())?;
    let s = m.scale_factor();
    let (p, z) = (m.position(), m.size());
    Some(Target { id: 0, x: p.x as f64 / s, y: p.y as f64 / s, w: z.width as f64 / s, h: z.height as f64 / s, scale: s, ox: p.x, oy: p.y })
}

/// Open the selection overlay on the display under the cursor. Safe to call from any thread.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if app.get_webview_window("capture").is_some() {
            return;
        }
        if !platform::screen_permission() {
            crate::flow::emit(&app, "error", "Allow Screen Recording for Lingo in System Settings > Privacy & Security, then try again");
            return;
        }
        let Some(t) = target(&app) else { return };
        *app.state::<CaptureState>().0.lock().unwrap() = Some(t);
        let built = WebviewWindowBuilder::new(&app, "capture", WebviewUrl::App("index.html".into()))
            .title("Lingo capture")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible_on_all_workspaces(true)
            .position(t.x, t.y)
            .inner_size(t.w, t.h)
            .build();
        if let Ok(w) = built {
            let _ = w.set_position(LogicalPosition::new(t.x, t.y));
            let _ = w.set_size(LogicalSize::new(t.w, t.h));
            let _ = w.set_focus();
        }
    });
}

fn close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("capture") {
        let _ = w.destroy();
    }
}

#[tauri::command]
pub fn capture_cancel(app: AppHandle) {
    close(&app);
}

/// Rectangle in overlay CSS pixels. Overlay is destroyed first so it isn't in the picture.
#[tauri::command]
pub async fn capture_finish(app: AppHandle, x: f64, y: f64, w: f64, h: f64) {
    close(&app);
    let Some(t) = app.state::<CaptureState>().0.lock().unwrap().take() else { return };
    if w < 8.0 || h < 8.0 {
        return;
    }
    let shot = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(90)); // let the compositor drop the overlay
        platform::grab(&t, x, y, w, h)
    })
    .await
    .ok()
    .flatten();
    crate::flow::run_shot(app, shot).await;
}
