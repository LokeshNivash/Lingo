//! Widget window: creation, drag, edge-snap, per-display position persistence.
//! Event-driven: Rust only runs on drag IPC calls. Position is written on drag end only.
use std::sync::Mutex;
use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

/// The widget is one 48 px glass orb; the window is exactly the orb (native blur fills the whole window).
const SIZE: f64 = 48.0;
const MARGIN: f64 = 2.0; // logical px between window and screen edge when snapped

#[derive(Default)]
pub struct DragState(Mutex<Option<Drag>>);
struct Drag {
    start_pointer: (f64, f64), // CSS px (screenX/Y)
    start_win: (i32, i32),     // physical px
}

fn display_key(m: &Monitor) -> String {
    let n = m.name().map(String::as_str).unwrap_or("");
    format!("{}|{}x{}", n, m.size().width, m.size().height)
}

/// Clamp a physical top-left so the window stays fully inside the monitor work area.
pub(crate) fn clamp(m: &Monitor, x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    let wa = m.work_area();
    let (ax, ay) = (wa.position.x, wa.position.y);
    let (aw, ah) = (wa.size.width as i32, wa.size.height as i32);
    (x.clamp(ax, (ax + aw - w).max(ax)), y.clamp(ay, (ay + ah - h).max(ay)))
}

/// Native frosted glass behind the (transparent) webview: macOS vibrancy, Windows acrylic. Circle-clipped (radius = half the orb).
/// The system makes it solid by itself when "Reduce transparency" is on.
fn apply_glass(win: &WebviewWindow) {
    use tauri::window::{Effect, EffectsBuilder};
    #[cfg(target_os = "macos")]
    let cfg = EffectsBuilder::new().effect(Effect::Popover).state(tauri::window::EffectState::Active).radius(SIZE / 2.0).build();
    #[cfg(target_os = "windows")]
    let cfg = EffectsBuilder::new().effect(Effect::Acrylic).color(tauri::window::Color(255, 255, 255, 40)).build();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let cfg = EffectsBuilder::new().build();
    let _ = win.set_effects(cfg);
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let settings = crate::settings::load(app);
    let monitors = app.available_monitors().unwrap_or_default();
    // Prefer the last-used display if still attached, else primary, else first.
    let target = settings
        .last_display
        .as_ref()
        .and_then(|k| monitors.iter().find(|m| &display_key(m) == k))
        .cloned()
        .or_else(|| app.primary_monitor().ok().flatten())
        .or_else(|| monitors.first().cloned());

    let mut b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Lingo")
        .inner_size(SIZE, SIZE)
        .decorations(false)
        .transparent(true)
        .shadow(true) // native shadow follows the glass shape
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .focusable(false) // never becomes key window: clicking can't deselect user's text
        .accept_first_mouse(true);

    if let Some(m) = &target {
        let s = m.scale_factor();
        let wa = m.work_area();
        let (w, h) = ((SIZE * s) as i32, (SIZE * s) as i32);
        let (x, y) = match settings.positions.get(&display_key(m)) {
            Some((ox, oy)) => (wa.position.x + (ox * s) as i32, wa.position.y + (oy * s) as i32),
            // default: right edge, vertically centred
            None => (
                wa.position.x + wa.size.width as i32 - w - (MARGIN * s) as i32,
                wa.position.y + (wa.size.height as i32 - h) / 2,
            ),
        };
        let (x, y) = clamp(m, x, y, w, h);
        b = b.position(x as f64 / s, y as f64 / s);
    }
    let win = b.build()?;
    apply_glass(&win);
    crate::settings::apply_theme(app);
    crate::platform::make_non_activating(&win);
    Ok(())
}

#[tauri::command]
pub fn widget_drag_start(win: WebviewWindow, st: tauri::State<DragState>, sx: f64, sy: f64) {
    if let Ok(p) = win.outer_position() {
        *st.0.lock().unwrap() = Some(Drag { start_pointer: (sx, sy), start_win: (p.x, p.y) });
    }
}

#[tauri::command]
pub fn widget_drag_move(win: WebviewWindow, st: tauri::State<DragState>, sx: f64, sy: f64) {
    let Some(d) = st.0.lock().unwrap().as_ref().map(|d| (d.start_pointer, d.start_win)) else { return };
    let s = win.scale_factor().unwrap_or(1.0);
    let x = d.1 .0 + ((sx - d.0 .0) * s).round() as i32;
    let y = d.1 .1 + ((sy - d.0 .1) * s).round() as i32;
    let _ = win.set_position(PhysicalPosition::new(x, y));
}

/// Snap to the nearest edge of the display the widget is on, then persist.
#[tauri::command]
pub fn widget_drag_end(win: WebviewWindow, st: tauri::State<DragState>) {
    *st.0.lock().unwrap() = None;
    let (Ok(p), Ok(sz)) = (win.outer_position(), win.outer_size()) else { return };
    let (w, h) = (sz.width as i32, sz.height as i32);
    let monitor = win
        .monitor_from_point((p.x + w / 2) as f64, (p.y + h / 2) as f64)
        .ok()
        .flatten()
        .or_else(|| win.current_monitor().ok().flatten());
    let Some(m) = monitor else { return };

    let s = m.scale_factor();
    let wa = m.work_area();
    let (ax, ay, aw, ah) = (wa.position.x, wa.position.y, wa.size.width as i32, wa.size.height as i32);
    let mg = (MARGIN * s) as i32;
    let (l, r, t, bt) = (p.x - ax, ax + aw - (p.x + w), p.y - ay, ay + ah - (p.y + h));
    let (mut x, mut y) = (p.x, p.y);
    match l.min(r).min(t).min(bt) {
        d if d == l => x = ax + mg,
        d if d == r => x = ax + aw - w - mg,
        d if d == t => y = ay + mg,
        _ => y = ay + ah - h - mg,
    }
    let (x, y) = clamp(&m, x, y, w, h);
    let _ = win.set_position(PhysicalPosition::new(x, y));

    let app = win.app_handle();
    let mut cfg = crate::settings::load(app);
    let key = display_key(&m);
    cfg.positions.insert(key.clone(), (((x - ax) as f64) / s, ((y - ay) as f64) / s));
    cfg.last_display = Some(key);
    crate::settings::save(app, &cfg);
}

/// Right-click menu (tray menu arrives in M5). A native menu avoids accidental quits.
#[tauri::command]
pub fn widget_menu(win: WebviewWindow) -> tauri::Result<()> {
    use tauri::menu::{ContextMenu, Menu, MenuItem};
    let capture = MenuItem::with_id(&win, "capture", "Capture area…", true, None::<&str>)?;
    let quit = MenuItem::with_id(&win, "quit", "Quit Lingo", true, None::<&str>)?;
    Menu::with_items(&win, &[&capture, &quit])?.popup(win.as_ref().window().clone())
}

/// Last captured selection. Lives in memory only (never logged, never sent to the webview, never on disk).
#[derive(Default)]
pub struct Captured(Mutex<Option<String>>);
impl Captured {
    pub fn text(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    pub fn set(&self, t: Option<String>) {
        *self.0.lock().unwrap() = t;
    }
}

/// Capture the frontmost app's selection into `Captured`. Returns "ok" | "empty" | "permission" | "error".
pub async fn capture_into_state(app: &AppHandle, opts: crate::platform::Opts) -> &'static str {
    let r = tauri::async_runtime::spawn_blocking(move || crate::platform::capture_selection(opts)).await;
    let (status, text) = match r {
        Ok(Ok(Some(t))) => ("ok", Some(t)),
        Ok(Ok(None)) => ("empty", None),
        Ok(Err(crate::platform::CaptureError::NeedsPermission)) => ("permission", None),
        _ => ("error", None),
    };
    #[cfg(debug_assertions)]
    eprintln!("capture: {status} ({} chars)", text.as_ref().map_or(0, |t| t.chars().count())); // never the text itself
    app.state::<Captured>().set(text);
    status
}

/// Widget click: disarm if armed, else translate the current selection (empty selection arms).
#[tauri::command]
pub async fn widget_click(app: AppHandle) {
    if crate::armed::is_armed() {
        crate::armed::disarm(&app);
    } else {
        crate::flow::run(app, crate::flow::Src::Click).await;
    }
}
