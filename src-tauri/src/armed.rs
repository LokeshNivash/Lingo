//! Armed mode: while armed, a mouse-up anywhere triggers capture+translate. The OS-level
//! mouse/Esc hooks exist ONLY while armed and are removed on disarm (no idle cost).
use crate::{flow, tray};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
use tauri::{AppHandle, Manager};

static ARMED: AtomicBool = AtomicBool::new(false);
const DRAG_PX: f64 = 4.0;

#[derive(Default)]
pub struct ArmedState(Mutex<Option<imp::Hook>>);

pub fn is_armed() -> bool {
    ARMED.load(Ordering::SeqCst)
}

pub fn arm(app: &AppHandle) {
    if ARMED.swap(true, Ordering::SeqCst) {
        return;
    }
    flow::emit(app, "armed", "Armed: select text. Esc to stop");
    tray::sync(app);
    imp::install(app);
}

pub fn disarm(app: &AppHandle) {
    if !ARMED.swap(false, Ordering::SeqCst) {
        return;
    }
    imp::remove(app);
    flow::emit(app, "idle", "Translate selection");
    tray::sync(app);
}

/// A mouse-up happened outside Lingo. Give the target app a moment to update its selection.
fn mouse_up(app: &AppHandle, dragged: bool, clicks: i64) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        let fallback = dragged || clicks >= 2; // never fire a simulated copy on a plain click
        tauri::async_runtime::block_on(flow::run(app, flow::Src::Armed { fallback }));
    });
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use block2::RcBlock;
    use objc2::runtime::AnyObject;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventType};
    use std::ptr::NonNull;

    pub struct Hook(Retained<AnyObject>);
    // SAFETY: only created, used and removed on the main thread (via run_on_main_thread).
    unsafe impl Send for Hook {}

    pub fn install(app: &AppHandle) {
        let app = app.clone();
        let a2 = app.clone();
        let _ = a2.run_on_main_thread(move || {
            let down = Mutex::new(None::<(f64, f64)>);
            let handle = app.clone();
            let block = RcBlock::new(move |ev: NonNull<NSEvent>| {
                // SAFETY: AppKit passes a valid event for the duration of the callback.
                let ev = unsafe { ev.as_ref() };
                match ev.r#type() {
                    NSEventType::LeftMouseDown => {
                        let p = NSEvent::mouseLocation();
                        *down.lock().unwrap() = Some((p.x, p.y));
                    }
                    NSEventType::LeftMouseUp => {
                        let p = NSEvent::mouseLocation();
                        let dragged = down
                            .lock()
                            .unwrap()
                            .take()
                            .is_some_and(|(x, y)| (p.x - x).hypot(p.y - y) > DRAG_PX);
                        mouse_up(&handle, dragged, ev.clickCount() as i64);
                    }
                    NSEventType::KeyDown if ev.keyCode() == 53 => disarm(&handle), // Esc
                    _ => {}
                }
            });
            let mask = NSEventMask::LeftMouseDown | NSEventMask::LeftMouseUp | NSEventMask::KeyDown;
            let token = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &block);
            let state = app.state::<ArmedState>();
            *state.0.lock().unwrap() = token.map(Hook);
            // Disarmed again before the monitor was installed: remove it right away.
            if !is_armed() {
                remove_now(&app);
            }
        });
    }

    fn remove_now(app: &AppHandle) {
        if let Some(Hook(m)) = app.state::<ArmedState>().0.lock().unwrap().take() {
            // SAFETY: `m` is the monitor object returned by addGlobalMonitor...; main thread.
            unsafe { NSEvent::removeMonitor(&m) };
        }
    }

    pub fn remove(app: &AppHandle) {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || remove_now(&a));
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::*;
    use std::sync::OnceLock;
    use windows::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::Threading::{GetCurrentProcessId, GetCurrentThreadId},
        UI::{Input::KeyboardAndMouse::{GetDoubleClickTime, VK_ESCAPE}, WindowsAndMessaging::*},
    };

    pub struct Hook {
        thread_id: u32,
    }

    static APP: OnceLock<AppHandle> = OnceLock::new();
    static DOWN: Mutex<Option<(i32, i32)>> = Mutex::new(None);
    static LAST_UP: Mutex<Option<(i32, i32, u32)>> = Mutex::new(None);

    unsafe fn is_own_window(pt: windows::Win32::Foundation::POINT) -> bool {
        let mut pid = 0u32;
        GetWindowThreadProcessId(WindowFromPoint(pt), Some(&mut pid));
        pid == GetCurrentProcessId()
    }

    unsafe extern "system" fn mouse_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 {
            let info = &*(l.0 as *const MSLLHOOKSTRUCT);
            let (x, y) = (info.pt.x, info.pt.y);
            if w.0 as u32 == WM_LBUTTONDOWN {
                *DOWN.lock().unwrap() = Some((x, y));
            } else if w.0 as u32 == WM_LBUTTONUP && !is_own_window(info.pt) {
                let dragged = DOWN
                    .lock()
                    .unwrap()
                    .take()
                    .is_some_and(|(dx, dy)| f64::from(x - dx).hypot(f64::from(y - dy)) > DRAG_PX);
                let mut last = LAST_UP.lock().unwrap();
                let double = last.is_some_and(|(lx, ly, t)| {
                    info.time.wrapping_sub(t) <= GetDoubleClickTime() && (lx - x).abs() <= 4 && (ly - y).abs() <= 4
                });
                *last = Some((x, y, info.time));
                if let Some(app) = APP.get() {
                    mouse_up(app, dragged, if double { 2 } else { 1 });
                }
            }
        }
        CallNextHookEx(None, code, w, l) // observe only, never swallow
    }

    unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && (w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN) {
            let info = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if info.vkCode == u32::from(VK_ESCAPE.0) {
                if let Some(app) = APP.get() {
                    disarm(app);
                }
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    pub fn install(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        // Low-level hooks need a message loop on their own thread; it ends on disarm.
        std::thread::spawn(move || unsafe {
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE); // create the queue
            let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0).ok();
            let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0).ok();
            let _ = tx.send(GetCurrentThreadId());
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
            for h in [m, k].into_iter().flatten() {
                let _ = UnhookWindowsHookEx(h);
            }
        });
        if let Ok(thread_id) = rx.recv() {
            *app.state::<ArmedState>().0.lock().unwrap() = Some(Hook { thread_id });
        }
    }

    pub fn remove(app: &AppHandle) {
        if let Some(h) = app.state::<ArmedState>().0.lock().unwrap().take() {
            unsafe {
                let _ = PostThreadMessageW(h.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    use super::*;
    pub struct Hook;
    pub fn install(_: &AppHandle) {}
    pub fn remove(_: &AppHandle) {}
}
