//! Translate the captured selection. The text only ever travels Rust -> chosen provider (HTTPS)
//! and back to the popup; it is never logged or written to disk.
use crate::{
    detect, keys, lang, popup::{PopupData, PopupState}, provider, provider::ProviderError, settings,
    widget::Captured,
};
use serde::Serialize;
use tauri::{AppHandle, Manager};

const MAX_CHARS: usize = 5000;

#[derive(Serialize)]
pub struct TranslateResult {
    /// "ok" | "empty" | "nokey" | "badkey" | "ratelimit" | "network" | "error"
    status: &'static str,
    text: String,
    detected: Option<String>,
    target: String,
    /// translated on this device (offline pack)
    offline: bool,
}

fn fail(status: &'static str, target: String) -> TranslateResult {
    TranslateResult { status, text: String::new(), detected: None, target, offline: false }
}

async fn run(app: &AppHandle, target: Option<String>) -> TranslateResult {
    let mut cfg = settings::load(app);
    let explicit = target.is_some();
    let target = target
        .filter(|t| lang::name(t).is_some())
        .or(cfg.target.clone())
        .unwrap_or_else(|| "en".into());
    let provider_name = cfg.provider.clone().unwrap_or_else(|| "google".into());

    let text = app.state::<Captured>().text();
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else { return fail("empty", target) };
    let text: String = text.chars().take(MAX_CHARS).collect();

    let source = detect::language_code(detect::detect(&text));
    // Translating Tamil into Tamil is pointless: when the default target equals the detected language, use English.
    // (A language the user picked explicitly with a chip is always respected.)
    let target = if !explicit && source == Some(target.as_str()) && target != "en" { "en".to_string() } else { target };
    // The offline pack covers only a few languages: a default it can't do falls back to English instead of failing every time.
    let target = if !explicit && provider_name == "offline" && !crate::offline::supports(&target) { "en".to_string() } else { target };
    let tgt = target.clone();
    #[cfg(debug_assertions)]
    eprintln!("translate: lang {:?} -> {} (explicit={})", source, target, explicit); // codes only, never the text
    let offline = provider_name == "offline";
    let pack = crate::pack::dir(app);
    let result = tauri::async_runtime::spawn_blocking(move || {
        if provider_name == "offline" {
            use provider::Provider;
            return crate::offline::Offline { root: pack }.translate(&text, source, &tgt).map_err(Some);
        }
        let key = keys::get(&provider_name).ok_or(None)?;
        let p = provider::by_name(&provider_name, key).ok_or(None)?;
        p.translate(&text, source, &tgt).map_err(Some)
    })
    .await;

    #[cfg(debug_assertions)]
    eprintln!("translate: {}", match &result { Ok(Ok(_)) => "ok", Ok(Err(None)) => "nokey", Ok(Err(Some(e))) => match e { ProviderError::BadKey => "badkey", ProviderError::RateLimited => "ratelimit", ProviderError::Network => "network", ProviderError::Other => "other", ProviderError::NoPack => "nopack", ProviderError::Unsupported => "unsupported" }, Err(_) => "join" });
    match result {
        Ok(Ok(t)) => {
            if explicit && cfg.target.as_deref() != Some(&target) {
                cfg.target = Some(target.clone());
                settings::save(app, &cfg);
            }
            TranslateResult {
            status: "ok",
            text: t.text,
            detected: t.detected.or(source.map(String::from)),
            target,
            offline,
            }
        }
        Ok(Err(None)) => fail("nokey", target),
        Ok(Err(Some(ProviderError::BadKey))) => fail("badkey", target),
        Ok(Err(Some(ProviderError::RateLimited))) => fail("ratelimit", target),
        Ok(Err(Some(ProviderError::Network))) => fail("network", target),
        Ok(Err(Some(ProviderError::NoPack))) => fail("nopack", target),
        Ok(Err(Some(ProviderError::Unsupported))) => fail("unsupported", target),
        _ => fail("error", target),
    }
}

fn remember(app: &AppHandle, r: &TranslateResult) {
    if r.status == "ok" {
        app.state::<PopupState>().set(PopupData { text: r.text.clone(), detected: r.detected.clone(), target: r.target.clone(), offline: r.offline });
    }
}

/// Re-translate the captured text (language chip). Used by the popup.
#[tauri::command]
pub async fn translate_selection(app: AppHandle, target: Option<String>) -> TranslateResult {
    let r = run(&app, target).await;
    remember(&app, &r);
    r
}

/// Swap: translate the current translation back into the detected source language.
#[tauri::command]
pub async fn swap_translation(app: AppHandle) -> TranslateResult {
    let Some(cur) = app.state::<PopupState>().get() else { return fail("error", "en".into()) };
    let Some(src) = cur.detected.clone().filter(|c| lang::name(c).is_some()) else { return fail("error", cur.target) };
    app.state::<Captured>().set(Some(cur.text));
    let r = run(&app, Some(src)).await;
    remember(&app, &r);
    r
}

/// Translate the captured text, then open the popup. Returns only the status (text stays in Rust).
pub async fn translate_open(app: &AppHandle) -> &'static str {
    let r = run(app, None).await;
    if r.status == "ok" {
        crate::popup::open(app, PopupData { text: r.text, detected: r.detected, target: r.target, offline: r.offline });
    }
    r.status
}

#[tauri::command]
pub async fn has_api_key(provider: String) -> bool {
    tauri::async_runtime::spawn_blocking(move || keys::get(&provider).is_some()).await.unwrap_or(false)
}
#[tauri::command]
pub async fn set_api_key(app: AppHandle, provider: String, key: String) -> bool {
    let p = provider.clone();
    let ok = tauri::async_runtime::spawn_blocking(move || keys::set(&p, &key)).await.unwrap_or(false);
    if ok {
        remember_key(&app, &provider, true);
    }
    ok
}
#[tauri::command]
pub async fn delete_api_key(app: AppHandle, provider: String) -> bool {
    let p = provider.clone();
    let ok = tauri::async_runtime::spawn_blocking(move || keys::delete(&p)).await.unwrap_or(false);
    if ok {
        remember_key(&app, &provider, false);
    }
    ok
}

/// Remember (in settings.json, no secret) whether a key is stored, so Settings can show it without touching the keychain.
fn remember_key(app: &AppHandle, provider: &str, stored: bool) {
    let mut c = settings::load(app);
    match provider {
        "google" => c.key_google = Some(stored),
        "claude" => c.key_claude = Some(stored),
        _ => return,
    }
    settings::save(app, &c);
}
