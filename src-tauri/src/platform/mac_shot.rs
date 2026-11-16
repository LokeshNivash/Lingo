//! macOS area capture + on-device OCR (Apple Vision). Pixels live in memory only: never written to disk or logs.
use super::Target;
use core_foundation::{base::TCFType, string::CFString};
use objc2::AllocAnyThread;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequestTextRecognitionLevel};
use std::{ffi::c_void, ptr::NonNull};

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGGetDisplaysWithPoint(p: CGPoint, max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(id: u32) -> CGRect;
    fn CGEventCreate(src: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(ev: *const c_void) -> CGPoint;
    fn CFRelease(o: *const c_void);
    fn CFDataCreateMutable(alloc: *const c_void, cap: isize) -> *mut c_void;
    fn CFDataGetLength(d: *const c_void) -> isize;
    fn CFDataGetBytePtr(d: *const c_void) -> *const u8;
}
#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    fn CGImageDestinationCreateWithData(data: *mut c_void, ty: *const c_void, n: usize, opts: *const c_void) -> *mut c_void;
    fn CGImageDestinationAddImage(d: *mut c_void, img: *const c_void, props: *const c_void);
    fn CGImageDestinationFinalize(d: *mut c_void) -> bool;
}
extern "C" {
    fn dlsym(handle: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
}

pub struct Image(CFRetained<CGImage>);

/// The display under the mouse cursor (global points, top-left origin).
pub fn target_at_cursor() -> Option<Target> {
    unsafe {
        let ev = CGEventCreate(std::ptr::null());
        if ev.is_null() {
            return None;
        }
        let p = CGEventGetLocation(ev);
        CFRelease(ev);
        let (mut id, mut n) = (0u32, 0u32);
        if CGGetDisplaysWithPoint(p, 1, &mut id, &mut n) != 0 || n == 0 {
            return None;
        }
        let b = CGDisplayBounds(id);
        Some(Target { id, x: b.origin.x, y: b.origin.y, w: b.size.width, h: b.size.height, scale: 1.0, ox: 0, oy: 0 })
    }
}

/// True if Screen Recording is allowed; otherwise triggers the system request once and returns false.
pub fn ensure_permission() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() && false }
}

/// Grab a rectangle given in display-local points. CGDisplayCreateImageForRect is marked unavailable
/// in the macOS 15+ SDK but still exported; resolved at run time so a future removal degrades to `None`.
pub fn grab(t: &Target, x: f64, y: f64, w: f64, h: f64) -> Option<Image> {
    type F = unsafe extern "C" fn(u32, CGRect) -> *mut CGImage;
    unsafe {
        let sym = dlsym((-2isize) as *mut c_void, c"CGDisplayCreateImageForRect".as_ptr());
        if sym.is_null() {
            return None;
        }
        let f: F = std::mem::transmute(sym);
        let r = CGRect { origin: CGPoint { x, y }, size: CGSize { width: w, height: h } };
        let img = NonNull::new(f(t.id, r))?;
        Some(Image(CFRetained::from_raw(img)))
    }
}

impl Image {
    /// On-device OCR. Vision has no Tamil/Telugu/Kannada/Hindi, so those scripts return None here.
    pub fn ocr(&self) -> Option<String> {
        unsafe {
            let req = VNRecognizeTextRequest::new();
            req.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            req.setAutomaticallyDetectsLanguage(true);
            let handler = VNImageRequestHandler::initWithCGImage_options(VNImageRequestHandler::alloc(), &self.0, &NSDictionary::new());
            let reqs = NSArray::from_retained_slice(&[objc2::rc::Retained::into_super(objc2::rc::Retained::into_super(req.clone()))]);
            handler.performRequests_error(&reqs).ok()?;
            // Vision cannot read Tamil/Telugu/Kannada/Hindi: instead of nothing it invents Latin-looking junk, but with
            // low confidence (~0.3). Keep only confident lines, and if most lines were junk report "no text".
            let all: Vec<(f32, String)> = req
                .results()?
                .iter()
                .filter_map(|o| o.topCandidates(1).firstObject().map(|c| (c.confidence(), c.string().to_string())))
                .collect();
            let kept: Vec<&str> = all.iter().filter(|(c, _)| *c >= 0.5).map(|(_, t)| t.as_str()).collect();
            if all.is_empty() || kept.len() * 2 < all.len() {
                return None;
            }
            let t = kept.join("\n");
            if t.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
                return None;
            }
            (!t.trim().is_empty()).then_some(t)
        }
    }

    pub fn png(&self) -> Option<Vec<u8>> {
        unsafe {
            let data = CFDataCreateMutable(std::ptr::null(), 0);
            let ty = CFString::new("public.png");
            let d = CGImageDestinationCreateWithData(data, ty.as_concrete_TypeRef() as *const c_void, 1, std::ptr::null());
            if d.is_null() {
                CFRelease(data);
                return None;
            }
            CGImageDestinationAddImage(d, &*self.0 as *const CGImage as *const c_void, std::ptr::null());
            let ok = CGImageDestinationFinalize(d);
            CFRelease(d);
            let out = ok.then(|| std::slice::from_raw_parts(CFDataGetBytePtr(data), CFDataGetLength(data) as usize).to_vec());
            CFRelease(data);
            out
        }
    }
}
