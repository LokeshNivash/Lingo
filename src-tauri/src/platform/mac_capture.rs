//! macOS selection capture: AXUIElement first, Cmd+C fallback with clipboard restore.
use super::{CaptureError, Opts};
use core_foundation::{
    base::{CFRelease, CFTypeRef, TCFType},
    boolean::CFBoolean,
    dictionary::CFDictionary,
    string::{CFString, CFStringRef},
};
use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};
use std::{ffi::c_void, time::{Duration, Instant}};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(el: CFTypeRef, attr: CFStringRef, out: *mut CFTypeRef) -> i32;
    fn CGEventCreateKeyboardEvent(src: *const c_void, key: u16, down: bool) -> CFTypeRef;
    fn CGEventSetFlags(ev: CFTypeRef, flags: u64);
    fn CGEventPost(tap: u32, ev: CFTypeRef);
}

const K_VK_ANSI_C: u16 = 8;
const CMD_FLAG: u64 = 0x0010_0000; // kCGEventFlagMaskCommand
const AX_OK: i32 = 0;

/// Ask for Accessibility trust; shows the system prompt only when not yet trusted.
fn ensure_trusted(prompt: bool) -> bool {
    unsafe {
        if AXIsProcessTrusted() {
            return true;
        }
        if !prompt {
            return false;
        }
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let opts = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
        AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef() as *const c_void)
    }
}

/// Selected text of the focused element. `None` = AX could not answer (fall back to copy).
fn ax_selected_text() -> Option<String> {
    unsafe {
        let sys = AXUIElementCreateSystemWide();
        if sys.is_null() {
            return None;
        }
        let mut focused: CFTypeRef = std::ptr::null();
        let attr = CFString::new("AXFocusedUIElement");
        let mut text = None;
        if AXUIElementCopyAttributeValue(sys, attr.as_concrete_TypeRef(), &mut focused) == AX_OK && !focused.is_null() {
            let mut val: CFTypeRef = std::ptr::null();
            let sel = CFString::new("AXSelectedText");
            if AXUIElementCopyAttributeValue(focused, sel.as_concrete_TypeRef(), &mut val) == AX_OK && !val.is_null() {
                let s = CFString::wrap_under_create_rule(val as CFStringRef);
                text = Some(s.to_string());
            }
            CFRelease(focused);
        }
        CFRelease(sys);
        text
    }
}

type Snapshot = Vec<Vec<(Retained<NSString>, Retained<NSData>)>>;

fn snapshot(pb: &NSPasteboard) -> Snapshot {
    let mut out = Vec::new();
    if let Some(items) = pb.pasteboardItems() {
        for item in items.iter() {
            let mut entry = Vec::new();
            for t in item.types().iter() {
                if let Some(d) = item.dataForType(&t) {
                    entry.push((t, d));
                }
            }
            out.push(entry);
        }
    }
    out
}

fn restore(pb: &NSPasteboard, snap: Snapshot) {
    pb.clearContents();
    let items: Vec<Retained<NSPasteboardItem>> = snap
        .into_iter()
        .map(|entry| {
            let item = NSPasteboardItem::new();
            for (t, d) in entry {
                item.setData_forType(&d, &t);
            }
            item
        })
        .collect();
    if items.is_empty() {
        return;
    }
    let objs: Vec<&ProtocolObject<dyn NSPasteboardWriting>> =
        items.iter().map(|i| ProtocolObject::from_ref(&**i)).collect();
    pb.writeObjects(&NSArray::from_slice(&objs));
}

fn press_cmd_c() {
    unsafe {
        for down in [true, false] {
            let ev = CGEventCreateKeyboardEvent(std::ptr::null(), K_VK_ANSI_C, down);
            if !ev.is_null() {
                CGEventSetFlags(ev, CMD_FLAG);
                CGEventPost(0, ev); // kCGHIDEventTap
                CFRelease(ev);
            }
        }
    }
}

/// Simulate Cmd+C, read the clipboard text, restore the previous clipboard.
fn copy_fallback() -> Option<String> {
    let pb = NSPasteboard::generalPasteboard();
    let snap = snapshot(&pb);
    let before = pb.changeCount();
    press_cmd_c();
    // Bounded wait, only after a user click: the target app writes the clipboard asynchronously.
    let deadline = Instant::now() + Duration::from_millis(300);
    while pb.changeCount() == before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(8));
    }
    let text = if pb.changeCount() != before {
        unsafe { pb.stringForType(NSPasteboardTypeString) }.map(|s| s.to_string())
    } else {
        None
    };
    restore(&pb, snap);
    text
}

pub fn capture(opts: Opts) -> Result<Option<String>, CaptureError> {
    if !ensure_trusted(opts.prompt) {
        return Err(CaptureError::NeedsPermission);
    }
    #[cfg(debug_assertions)] // test hook: exercise the clipboard path in apps where AX works
    let force = std::env::var_os("LINGO_FORCE_FALLBACK").is_some();
    #[cfg(not(debug_assertions))]
    let force = false;
    let text = match if force { None } else { ax_selected_text() } {
        Some(t) => Some(t), // AX answered (possibly empty): trust it, no clipboard touch
        None if opts.fallback => copy_fallback(),
        None => None,
    };
    Ok(text.filter(|t| !t.trim().is_empty()))
}
