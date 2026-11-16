# Lingo — system-wide selection translator (macOS + Windows)
Spec: lingo-widget-prd.md. Build one milestone at a time (M0..M9); stop after each with a 5-line summary.

## Stack
Tauri 2 (Rust) + Svelte 5 + Vite + plain CSS. No UI libs. New deps need a one-line justification.

## Commands
- `. ~/.cargo/env` (rust is user-installed)
- `npm run tauri dev` — run app; `npm run tauri build` — bundle
- `cargo check --manifest-path src-tauri/Cargo.toml` — fast Rust check
- `npm run build` — frontend bundle (budget <150 KB gz)

## Architecture
- `src-tauri/src/lib.rs` app setup; `widget.rs` window mgr; `platform/{macos,windows}.rs` behind cfg(target_os).
- Translation via `Provider` trait (`provider/`: google, claude; blocking ureq, HTTPS only). Keys: OS keychain via `keys.rs`; `lingo --set-key google|claude` reads stdin. Script detection: `detect.rs`. Popup window created on demand, destroyed on dismiss.
- Widget non-activating: macOS NSPanel via tauri-nspanel (plain NSWindow still activates on click); Windows WS_EX_NOACTIVATE. Always on top, all Spaces.
- Popup (`popup.rs`): window per click, unique label `popup-N`, destroyed on dismiss; macOS = key-able nonactivating NSPanel (AppKit calls on main thread only); text only in Rust memory.
- Widget drag is pointer-based (screenX/Y -> Rust); position saved per display in app config settings.json on drag end only.
- Event-driven only: no polling, no idle timers. Armed mode (`armed.rs`): mouse/Esc hooks (NSEvent monitors / WH_*_LL) exist only while armed, observe only. Hotkey = global-shortcut plugin; tray (`tray.rs`) + lazy settings + first-run welcome windows (`settings.rs`, `Welcome.svelte`); never call the keychain on the startup path (blocks ~6 s); autostart hand-rolled (LaunchAgent / HKCU Run).
- Look: native glass via Tauri window effects (macOS Popover/Sidebar, Windows Acrylic/Mica); widget = 48 px orb, popup window = card size. Icons from `design/logo/*.svg` (`npx tauri icon`; `icons/tray.png` = tray-mark.svg, template).
- Animations: CSS transform/opacity only, 150-200 ms, honor prefers-reduced-motion, none idle.
- Capabilities stay minimal (core only); add permissions per feature.

## Privacy (hard rules)
- No telemetry, analytics, accounts, crash reporters, updater/update pings.
- Never write selected text to disk or logs. Clipboard fallback must restore original.
- API keys only in OS keychain. Settings = local JSON only.

## Budgets
Idle RAM <60 MB, idle CPU ~0%, cold start <1 s, installer <20 MB. Measure at M6.

## OCR (capture area)
`capture.rs` overlay -> `platform::grab` -> on-device OCR (Vision / Windows.Media.Ocr). Pixels/text memory-only. Indic needs opt-in cloud OCR (`ocr_cloud`, Claude only; cloud first, on-device fallback).

## Offline pack (M9)
`offline/` = pure-Rust BPE tokenizer + ort (load-dynamic) IndicTrans2 int8; `pack.rs` = user-click-only download, SHA-256 pinned (HF commit, ORT 1.28.3). Engine dropped on popup dismiss (no timers). Dev: `LINGO_PACK_DIR`.

## Release
Tag `v*` -> `.github/workflows/release.yml` -> draft release (signing via secrets, see README). No updater, ever (privacy).
