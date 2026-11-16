//! Windows: extended styles (M1), UI Automation + Ctrl+C fallback capture (M2).
use super::{CaptureError, Opts};
use std::{ffi::c_void, time::{Duration, Instant}};
use windows::Win32::{
    Foundation::{HANDLE, HGLOBAL},
    System::{
        Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
        DataExchange::*,
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        Ole::CF_UNICODETEXT,
    },
    UI::{
        Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub fn make_non_activating(win: &tauri::WebviewWindow) {
    let Ok(hwnd) = win.hwnd() else { return };
    // SAFETY: hwnd belongs to this live window.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let add = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST).0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | add);
        let _ = SetWindowPos(
            hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// UI Automation TextPattern selection of the focused element. `None` = UIA can't answer.
fn uia_selected_text() -> Option<String> {
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let out = (|| {
            let auto: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
            let el = auto.GetFocusedElement().ok()?;
            let pat: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let ranges = pat.GetSelection().ok()?;
            let mut s = String::new();
            for i in 0..ranges.Length().ok()? {
                s.push_str(&ranges.GetElement(i).ok()?.GetText(-1).ok()?.to_string());
            }
            Some(s)
        })();
        if init {
            CoUninitialize();
        }
        out
    }
}

fn with_clipboard<T>(f: impl FnOnce() -> T) -> Option<T> {
    unsafe {
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() {
                let r = f();
                let _ = CloseClipboard();
                return Some(r);
            }
            std::thread::sleep(Duration::from_millis(10)); // another app holds it briefly
        }
    }
    None
}

/// HGLOBAL-backed formats only; GDI handle formats (CF_BITMAP etc.) are re-synthesized by Windows from CF_DIB.
fn is_memory_format(f: u32) -> bool {
    !matches!(f, 2 | 3 | 9 | 14 | 0x80) && !(0x200..=0x3FF).contains(&f)
}

fn snapshot() -> Vec<(u32, Vec<u8>)> {
    with_clipboard(|| unsafe {
        let mut out = Vec::new();
        let mut f = EnumClipboardFormats(0);
        while f != 0 {
            if is_memory_format(f) {
                if let Ok(h) = GetClipboardData(f) {
                    let g = HGLOBAL(h.0);
                    let (p, n) = (GlobalLock(g), GlobalSize(g));
                    if !p.is_null() {
                        out.push((f, std::slice::from_raw_parts(p as *const u8, n).to_vec()));
                        let _ = GlobalUnlock(g);
                    }
                }
            }
            f = EnumClipboardFormats(f);
        }
        out
    })
    .unwrap_or_default()
}

fn restore(snap: Vec<(u32, Vec<u8>)>) {
    with_clipboard(|| unsafe {
        let _ = EmptyClipboard();
        for (f, bytes) in snap {
            let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, bytes.len()) else { continue };
            let p = GlobalLock(g) as *mut u8;
            if p.is_null() {
                continue;
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            let _ = GlobalUnlock(g);
            let _ = SetClipboardData(f, Some(HANDLE(g.0 as *mut c_void)));
        }
    });
}

fn read_text() -> Option<String> {
    with_clipboard(|| unsafe {
        let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
        let g = HGLOBAL(h.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() {
            return None;
        }
        let max = GlobalSize(g) / 2;
        let mut n = 0;
        while n < max && *p.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        let _ = GlobalUnlock(g);
        Some(s)
    })
    .flatten()
}

/// Console windows treat Ctrl+C as SIGINT, so never simulate it there.
fn foreground_is_console() -> bool {
    unsafe {
        let mut buf = [0u16; 64];
        let n = GetClassNameW(GetForegroundWindow(), &mut buf) as usize;
        let class = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        matches!(class.as_str(), "ConsoleWindowClass" | "CASCADIA_HOSTING_WINDOW_CLASS" | "mintty")
    }
}

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn press_ctrl_c() {
    // A held hotkey modifier (Alt/Shift/Win) would turn Ctrl+C into another shortcut: release it first.
    let held: Vec<INPUT> = [VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .into_iter()
        .filter(|vk| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0)
        .map(|vk| key_input(vk, true))
        .collect();
    if !held.is_empty() {
        unsafe { SendInput(&held, std::mem::size_of::<INPUT>() as i32) };
    }
    let key = key_input;
    let seq = [key(VK_CONTROL, false), key(VK_C, false), key(VK_C, true), key(VK_CONTROL, true)];
    unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) };
}

fn copy_fallback() -> Option<String> {
    let snap = snapshot();
    let before = unsafe { GetClipboardSequenceNumber() };
    press_ctrl_c();
    // Bounded wait, only after a user click.
    let deadline = Instant::now() + Duration::from_millis(300);
    while unsafe { GetClipboardSequenceNumber() } == before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(8));
    }
    let text = if unsafe { GetClipboardSequenceNumber() } != before { read_text() } else { None };
    restore(snap);
    text
}

pub fn capture(opts: Opts) -> Result<Option<String>, CaptureError> {
    let text = match uia_selected_text() {
        Some(t) => Some(t),
        None if opts.fallback && !foreground_is_console() => copy_fallback(),
        None => None,
    };
    Ok(text.filter(|t| !t.trim().is_empty()))
}
