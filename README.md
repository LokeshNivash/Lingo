# Lingo

A tiny always-on-top icon. Select text in any app, click the icon (or press ⌥⌘T / Ctrl+Alt+T), read the translation.

- **Armed mode:** click the icon with nothing selected; whatever you select next is translated. Esc stops.
- **Capture area:** right-click the icon (or tray menu) → *Capture area…*, drag a rectangle over text that can't be selected (captions, images). OCR runs on-device. Apple/Windows OCR can't read Tamil, Telugu, Kannada or Hindi, so there is an **opt-in** setting that sends only the cropped image to Claude (your key) to read it, with on-device OCR as the fallback. Off by default.
- **Offline mode (optional):** Settings → *Offline pack* downloads about 550 MB once (IndicTrans2 distilled models + ONNX Runtime, checksum-verified) so English ↔ Tamil, Telugu, Hindi, Kannada translate on your device with no network. Apple Silicon Macs and 64-bit Windows only. The pack loads while a popup is open and is released when you dismiss it.
- **Bring your own key:** Google Cloud Translation or Claude. The key is stored in the OS keychain.
- **Privacy:** no accounts, telemetry, crash reports or update checks. The selected text goes only to the provider you chose.

## Install
- **macOS (12+):** open the `.dmg`, drag Lingo to Applications. Lingo needs *Accessibility* permission to read selections
  (System Settings → Privacy & Security → Accessibility), and *Screen Recording* for Capture area.
- **Windows:** run the `.exe` (per-user, no admin).

### First launch of unsigned builds
The installers are not yet signed with a paid developer certificate, so both systems warn on first launch. Nothing is wrong with the app; the source is in this repository.
- **macOS:** "Lingo Not Opened" → *Done*, then System Settings → Privacy & Security → scroll down → *Open Anyway*. If Accessibility keeps asking after an update, run `tccutil reset Accessibility app.lingo.widget` and grant it once more (the ad-hoc signature changes with each build).
- **Windows:** SmartScreen: *More info → Run anyway*. If *Smart App Control* blocks it ("may be unsafe"), it has no per-app override; the only way through is turning Smart App Control off in Windows Security → App & browser control. That lowers protection for every app, so decide knowingly.
- Signing and notarization are planned; until then these steps are needed once per install.

There is no auto-update; download new versions from the Releases page.

## Develop
`npm run tauri dev` · `npm run tauri build` · `cargo test --manifest-path src-tauri/Cargo.toml`

## Releasing (maintainers)
Push a tag `vX.Y.Z`; `.github/workflows/release.yml` builds a macOS universal dmg and a Windows NSIS installer into a **draft** release.
Signing is optional and activated by repository secrets:
- macOS: `APPLE_CERTIFICATE` (base64 .p12), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, and for notarization
  `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID`.
- Windows: not wired yet (needs a code-signing certificate; add a `signCommand` under `bundle.windows` in `tauri.conf.json`).

## Licence and credits
MIT, see `LICENSE`. Third-party software, models and services are credited in `NOTICE.md` (including AI4Bharat's IndicTrans2 and Microsoft's ONNX Runtime for the optional offline pack).
