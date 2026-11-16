//! Platform modules, selected at compile time.
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
mod mac_capture;
#[cfg(target_os = "macos")]
mod mac_shot;
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
mod win_shot;

#[derive(Debug)]
pub enum CaptureError {
    /// macOS Accessibility permission missing.
    #[allow(dead_code)] // macOS only
    NeedsPermission,
    #[allow(dead_code)] // constructed on Windows/other targets
    Failed,
}

#[derive(Clone, Copy)]
pub struct Opts {
    /// Allow the simulated-copy fallback when the accessibility API can't answer.
    pub fallback: bool,
    /// Show the OS permission prompt if access is missing (explicit triggers only).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub prompt: bool,
}

/// Selected text of the frontmost app: accessibility API first, then (if allowed) simulated copy
/// with clipboard restore. `Ok(None)` = nothing selected. Blocking; call off the UI thread.
pub fn capture_selection(opts: Opts) -> Result<Option<String>, CaptureError> {
    #[cfg(target_os = "macos")]
    return macos::capture(opts);
    #[cfg(target_os = "windows")]
    return windows::capture(opts);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = opts;
        Err(CaptureError::Failed)
    }
}

/// Make the window float over everything without ever taking focus.
pub fn make_non_activating(win: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    macos::make_non_activating(win);
    #[cfg(target_os = "windows")]
    windows::make_non_activating(win);
    let _ = win;
}

/// A display the capture overlay covers. Window geometry is logical (macOS points); `ox/oy` is the
/// display origin in physical pixels (used on Windows to grab pixels), `id` the CGDirectDisplayID.
#[derive(Clone, Copy)]
#[allow(dead_code)] // fields are platform specific
pub struct Target {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
    pub ox: i32,
    pub oy: i32,
}

/// Pixels of a screen area, held in memory only.
pub struct Shot(
    #[cfg(target_os = "macos")] mac_shot::Image,
    #[cfg(target_os = "windows")] win_shot::Image,
    #[cfg(not(any(target_os = "macos", target_os = "windows")))] (),
);

#[cfg(target_os = "macos")]
pub fn target_at_cursor() -> Option<Target> {
    mac_shot::target_at_cursor()
}
/// Screen Recording permission (macOS); always true elsewhere.
pub fn screen_permission() -> bool {
    #[cfg(target_os = "macos")]
    return mac_shot::ensure_permission();
    #[cfg(not(target_os = "macos"))]
    true
}
/// Grab a rectangle given in the overlay's CSS pixels (relative to the display).
pub fn grab(t: &Target, x: f64, y: f64, w: f64, h: f64) -> Option<Shot> {
    #[cfg(target_os = "macos")]
    return mac_shot::grab(t, x, y, w, h).map(Shot);
    #[cfg(target_os = "windows")]
    return win_shot::grab(t, x, y, w, h).map(Shot);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (t, x, y, w, h);
        None
    }
}
impl Shot {
    pub fn ocr(&self) -> Option<String> {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        return self.0.ocr();
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        None
    }
    pub fn png(&self) -> Option<Vec<u8>> {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        return self.0.png();
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        None
    }
}
