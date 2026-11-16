//! One trigger path for click, hotkey, tray and armed mode: capture -> translate -> popup,
//! reporting state to the widget icon through the `widget-state` event.
use crate::{armed, platform::Opts, translate, widget};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager};

static BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
pub enum Src {
    /// Widget click: an empty selection arms the widget.
    Click,
    /// Hotkey / tray item: an empty selection shakes the icon.
    Hotkey,
    /// Armed-mode mouse-up: silent on empty; copy fallback only after a drag or multi-click.
    Armed { fallback: bool },
}

/// Tell the widget what to show: idle | busy | empty | error | armed.
pub fn emit(app: &AppHandle, state: &str, tip: &str) {
    let _ = app.emit_to("main", "widget-state", serde_json::json!({ "state": state, "tip": tip }));
}

fn fix(status: &str) -> &'static str {
    match status {
        "nokey" => "No API key yet: open Settings from the tray menu",
        "badkey" => "API key rejected. Check the key and billing",
        "ratelimit" => "Rate limited. Try again shortly",
        "network" => "No network connection",
        "nopack" => "Offline pack not installed: open Settings and download it",
        "unsupported" => "Offline mode can't translate this language pair",
        _ => "Translation failed",
    }
}

fn settle(app: &AppHandle) {
    if armed::is_armed() {
        emit(app, "armed", "Armed: select text. Esc to stop");
    } else {
        emit(app, "idle", "Translate selection");
    }
}

pub async fn run(app: AppHandle, src: Src) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let passive = matches!(src, Src::Armed { .. });
    let opts = match src {
        Src::Armed { fallback } => Opts { fallback, prompt: false },
        _ => Opts { fallback: true, prompt: true },
    };
    if !passive {
        emit(&app, "busy", "Translating…");
    }
    match widget::capture_into_state(&app, opts).await {
        "ok" => {
            if passive {
                emit(&app, "busy", "Translating…");
            }
            match translate::translate_open(&app).await {
                "ok" if armed::is_armed() => settle(&app),
                "ok" => emit(&app, "done", "Translate selection"), // check-pop; widget returns itself to idle
                s => emit(&app, "error", fix(s)),
            }
        }
        "empty" => match src {
            Src::Click => {
                armed::arm(&app);
                settle(&app);
            }
            Src::Hotkey => emit(&app, "empty", "Select text first"),
            Src::Armed { .. } => {}
        },
        "permission" => {
            if passive {
                armed::disarm(&app);
            }
            emit(&app, "error", "Enable Accessibility for Lingo in System Settings > Privacy & Security");
        }
        _ if passive => {}
        _ => emit(&app, "error", "Couldn't read selection"),
    }
    BUSY.store(false, Ordering::SeqCst);
}

/// Capture-area result: opt-in Claude vision first (Indic), on-device OCR otherwise / as fallback.
/// Pixels and recognised text stay in memory; only statuses are ever logged.
pub async fn run_shot(app: AppHandle, shot: Option<crate::platform::Shot>) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    emit(&app, "busy", "Reading…");
    let cfg = crate::settings::load(&app);
    let cloud = cfg.ocr_cloud == Some(true) && cfg.key_claude != Some(false);
    let text = match shot {
        None => Err("Couldn't capture the screen. Allow Screen Recording for Lingo in System Settings > Privacy & Security"),
        Some(shot) => tauri::async_runtime::spawn_blocking(move || {
            // Opted in: Claude reads first (on-device engines miss Indic text even when they find Latin text
            // in the same image). On-device OCR is the fallback if the cloud step fails or finds nothing.
            let mut cloud_err = None;
            if cloud {
                if let (Some(key), Some(png)) = (crate::keys::get("claude"), shot.png()) {
                    match crate::provider::read_image(key, &png) {
                        Ok(t) if !t.is_empty() => return Ok(t),
                        Ok(_) => {}
                        Err(crate::provider::ProviderError::BadKey) => cloud_err = Some("API key rejected. Check the key and billing"),
                        Err(crate::provider::ProviderError::Network) => cloud_err = Some("No network connection"),
                        Err(_) => {}
                    }
                }
            }
            if let Some(t) = shot.ocr() {
                return Ok(t);
            }
            Err(cloud_err.unwrap_or(if cloud { "No text found in that area" } else { "No text found. For Tamil/Telugu/Kannada/Hindi, enable cloud OCR in Settings" }))
        })
        .await
        .unwrap_or(Err("Couldn't read that area")),
    };
    #[cfg(debug_assertions)]
    eprintln!("ocr: {}", match &text { Ok(t) => format!("ok ({} chars)", t.chars().count()), Err(_) => "none".into() });
    match text {
        Ok(t) => {
            app.state::<widget::Captured>().set(Some(t));
            match translate::translate_open(&app).await {
                "ok" => settle(&app),
                s => emit(&app, "error", fix(s)),
            }
        }
        Err(tip) => emit(&app, "error", tip),
    }
    BUSY.store(false, Ordering::SeqCst);
}
