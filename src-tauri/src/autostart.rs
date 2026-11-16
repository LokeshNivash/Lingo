//! Launch at login, no extra crates. Off by default; only written when the user toggles it.
#[cfg(target_os = "macos")]
mod imp {
    use std::{fs, path::PathBuf};
    fn plist_path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents/app.lingo.widget.plist"))
    }
    pub fn enabled() -> bool {
        plist_path().is_some_and(|p| p.exists())
    }
    pub fn set(on: bool) -> bool {
        let Some(p) = plist_path() else { return false };
        if !on {
            return fs::remove_file(&p).is_ok() || !p.exists();
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let exe = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>app.lingo.widget</string>\n<key>ProgramArguments</key><array><string>{exe}</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n"
        );
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(p, plist).is_ok()
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use windows::{
        core::{w, PCWSTR},
        Win32::System::Registry::*,
    };
    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const NAME: PCWSTR = w!("Lingo");

    pub fn enabled() -> bool {
        unsafe {
            let mut k = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN, Some(0), KEY_READ, &mut k).is_err() {
                return false;
            }
            let r = RegQueryValueExW(k, NAME, None, None, None, None).is_ok();
            let _ = RegCloseKey(k);
            r
        }
    }
    pub fn set(on: bool) -> bool {
        unsafe {
            let mut k = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, RUN, Some(0), KEY_SET_VALUE, &mut k).is_err() {
                return false;
            }
            let ok = if on {
                let Ok(exe) = std::env::current_exe() else { return false };
                let val: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
                let bytes = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
                RegSetValueExW(k, NAME, None, REG_SZ, Some(bytes)).is_ok()
            } else {
                // Already absent counts as success.
                RegDeleteValueW(k, NAME).is_ok() || !enabled()
            };
            let _ = RegCloseKey(k);
            ok
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod imp {
    pub fn enabled() -> bool { false }
    pub fn set(_: bool) -> bool { false }
}

pub use imp::enabled;

/// Turn launch-at-login on or off. Enabling is refused in debug (dev) builds: the login item would point at the dev
/// binary, which needs the Vite dev server and starts as a blank window at the next login.
pub fn set(on: bool) -> bool {
    #[cfg(debug_assertions)]
    if on {
        return false;
    }
    imp::set(on)
}
