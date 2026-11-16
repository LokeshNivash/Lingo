# Lingo Widget — PRD + Build Prompt for Claude Code

Working name: **Lingo** (rename freely).
One-liner: A tiny always-on-top icon. Select text anywhere on screen, get it translated instantly. No accounts, no tracking.

---

## 1. Product

**Problem:** Text in other languages is everywhere (Docs, Sheets, Chrome, Canva, Notepad, any app). Today you copy, open a translator, paste, read, come back.

**Solution:** Floating icon + popup card. Works over any app on Mac and Windows.

**Primary languages (chips shown first):** English, Tamil, Telugu, Hindi, Kannada. All others available via search (Spanish, French, etc.).

**Principles**
1. Simple: one icon, one popup, one settings screen.
2. Light: idle RAM < 60 MB, idle CPU ~0%.
3. Private: zero collection. No analytics, no accounts, no crash reporters, no own server.
4. Indic-first quality.

**Non-goals (v1):** speech-to-text, accounts, history sync, mobile, browser extension.

---

## 2. User flows

**Flow A — Select then click (default)**
1. User selects text in any app.
2. User clicks the floating icon (icon never steals focus, so the selection stays).
3. Popup appears near the icon/selection with the translation.

**Flow B — Armed mode**
1. User clicks the icon once (it pulses = armed).
2. User selects text; on mouse-up, translation appears automatically.
3. Esc or click icon again to disarm.

**Flow C — Hotkey**
Global hotkey (default `Ctrl+Alt+T` / `Cmd+Option+T`) does the same as Flow A.

**Flow D — Non-selectable text (v1.1)**
Right-click icon > "Capture area": drag a rectangle, on-device OCR reads it (YouTube captions, images, Canva canvas), then translate.

**Popup card contents:** translation, detected source language, target-language chips (top 5 + "more"), Copy, Speak (system TTS), Swap, Close. Esc dismisses. Click outside dismisses.

---

## 3. Flowchart

```mermaid
flowchart TD
    A[User selects text in any app] --> B{Trigger}
    B -->|Click icon| C[Capture selection]
    B -->|Armed + mouse-up| C
    B -->|Hotkey| C
    C --> D{Accessibility API<br/>returns text?}
    D -->|Yes| F[Selected text]
    D -->|No| E[Fallback: simulate Copy,<br/>read clipboard, restore old clipboard]
    E --> F
    F --> G{Text empty?}
    G -->|Yes| H[Icon shakes + tooltip: Select text first]
    G -->|No| I[Detect script locally<br/>Unicode ranges + lightweight detector]
    I --> J[Pick target language<br/>last used or default]
    J --> K{Provider}
    K -->|Cloud, user key| L[Direct HTTPS call from device]
    K -->|Offline pack, v2| M[Local model]
    L --> N[Show popup card]
    M --> N
    N --> O[Copy / Speak / Change language / Dismiss]
    O -->|Change language| K
```

---

## 4. Architecture

**Framework: Tauri 2 (Rust core + system webview + small UI).** Reason: ~10-15 MB installer and ~30-50 MB RAM versus Electron's 150 MB+ and 100 MB+. Single codebase for Mac + Windows.

**UI:** Svelte or Preact (tiny bundle) + plain CSS. No heavy UI libraries.

```
┌──────────────────────── Tauri app ────────────────────────┐
│ Frontend (webview windows)                                │
│  • widget window  (48px, transparent, always-on-top)      │
│  • popup window   (card, created on demand, destroyed     │
│                    after dismiss to free RAM)             │
│  • settings window (lazy, opened from tray)               │
├───────────────────────────────────────────────────────────┤
│ Rust core (event-driven, no polling)                      │
│  • window manager: drag, edge-snap, position persistence  │
│  • selection capture (platform modules below)             │
│  • global hotkey + armed-mode mouse-up listener           │
│  • translation service (provider trait)                   │
│  • local settings store (JSON file)                       │
│  • tray icon, launch-at-login                             │
├───────────────────────────────────────────────────────────┤
│ Platform modules                                          │
│  macOS:   AXUIElement (selected text) → fallback Cmd+C    │
│           NSPanel non-activating, all Spaces, above       │
│           fullscreen; Vision OCR (v1.1)                   │
│  Windows: UI Automation TextPattern → fallback Ctrl+C     │
│           WS_EX_NOACTIVATE | TOPMOST | TOOLWINDOW;        │
│           Windows.Media.Ocr (v1.1)                        │
└───────────────────────────────────────────────────────────┘
```

**Critical technical details (don't miss)**
- Widget window must be **non-activating**, otherwise clicking it deselects the user's text.
- Fallback copy must **save and restore the previous clipboard** and only run after the user trigger.
- Accessibility fails in some apps (Chrome with a11y off, Canva canvas, games). Fallback + OCR cover this.
- Armed-mode needs a global mouse hook only while armed; remove the hook when disarmed (battery).
- Popup window is created on demand and closed after dismiss.
- No background timers. Everything is event-driven.

### Translation providers (trait-based, swappable)

| Version | Provider | Notes |
|---|---|---|
| v1 | Bring-your-own API key: Google Cloud Translation (good Indic coverage) or an LLM API key (e.g. Claude Haiku, good context/tone) | Called **directly from the device**. No Lingo server. Key stored in OS keychain. |
| v1.1 | OCR for non-selectable text | On-device only |
| v2 | Optional offline pack: **IndicTrans2** (AI4Bharat, open source, strong Tamil/Telugu/Hindi/Kannada) via CTranslate2/ONNX, int8 | Optional download (~200-500 MB), fully offline |

**Honest privacy note:** "We collect nothing" is true for Lingo itself. With a cloud provider, the selected text goes to that provider under their terms. State this clearly in onboarding, and offer the offline pack for zero-network use.

**Language detection:** local. Script ranges identify Tamil, Telugu, Kannada, Devanagari (Hindi) instantly; Latin-script languages use a tiny local detector.

### Privacy rules (hard requirements)
- No telemetry, analytics, crash reporting, or update pings that send identifiers.
- No accounts, no history by default (optional local-only history, off by default).
- Settings stored locally only: target language, hotkey, theme, widget position, provider choice.
- API key in macOS Keychain / Windows Credential Manager, never in plain text.
- No selected text written to disk or logs.

---

## 5. UI / animation spec

**Widget icon**
- 44-48 px circle, subtle shadow, glassy/soft look, works on light and dark backgrounds.
- Draggable anywhere; snaps to nearest screen edge on release with a short spring; remembers position per display.
- Idle: dims to ~45% opacity after 3 s, no continuous animation.
- Hover: scale 1.0 → 1.1, opacity 100%, small tooltip ("Translate selection").
- Armed: soft pulsing ring (CSS only).
- Loading: thin rotating arc.
- Success: quick check-pop then popup appears.
- Empty selection: gentle horizontal shake.
- Error (no network / bad key): icon tint + tooltip with one-line fix.

**Popup**
- Fade + 8 px slide-up, 150-180 ms. Appears near the selection, stays on-screen.
- Language chips: English, Tamil, Telugu, Hindi, Kannada, then "More".

**Performance rules for animation**
- Only `transform` and `opacity` (GPU-friendly). No layout-animating properties.
- Respect OS "reduce motion".
- No animation running while idle.

**Icons:** one SVG sprite, inline. No icon libraries.

---

## 6. Performance budget (acceptance criteria)

| Metric | Target |
|---|---|
| Idle RAM | < 60 MB |
| Idle CPU | ~0% (no polling) |
| Cold start | < 1 s |
| Click → popup (cloud) | < 600 ms typical |
| Installer size | < 20 MB (without offline pack) |
| Frontend bundle | < 150 KB gzipped |
| Network when idle | none |

---

## 7. Milestones (build in this order; stop and verify after each)

- **M0** Scaffold Tauri 2 + Svelte/Preact, CI build for Mac and Windows.
- **M1** Widget window: frameless, transparent, always-on-top, non-activating, draggable, edge-snap, position saved.
- **M2** Selection capture: Windows (UI Automation + copy fallback), macOS (AX + copy fallback), clipboard restore, accessibility permission flow on Mac.
- **M3** Translation trait + Google provider + LLM provider, keychain key storage, local script detection.
- **M4** Popup card UI + language chips + copy + system TTS.
- **M5** Armed mode, global hotkey, tray menu, launch-at-login, settings window.
- **M6** Animations, onboarding (privacy note + key setup), icons, polish.
- **M7** Packaging, signing/notarization, auto-update decision (manual download in v1, no pings).
- **M8 (v1.1)** OCR capture-area.
- **M9 (v2)** Offline IndicTrans2 pack.

**Distribution notes:** macOS needs direct distribution (Accessibility APIs don't work in the App Store sandbox), Apple Developer account for notarization, and a Windows code-signing certificate to avoid SmartScreen warnings.

---

## 8. Go-to-market (CEO view, short)

- Competitors: browser translate extensions, Apple built-in translate, DeepL, PopClip, Bob, Pot. Gap: **system-wide, one-click, Indic-first, zero-collection.**
- Free with bring-your-own-key is easy to ship. Later paid option: "just works" tier with a stateless, no-logging proxy, plus the offline pack as the privacy selling point.
- Position: "The translator that follows your cursor and forgets everything."

---

# 9. PASTE THIS INTO CLAUDE CODE

```
You are the lead engineer building "Lingo": a tiny cross-platform (macOS + Windows)
floating widget that translates any selected on-screen text. Read the spec in
lingo-widget-prd.md sections 1-7 before coding.

WORKING RULES (token + resource discipline)
1. First, list the skills installed in this environment and use the relevant ones
   (e.g. frontend design for widget/popup UI). Don't use a skill if it isn't clearly useful.
2. Use plan mode first. Produce a short plan for the current milestone only (max ~15 lines),
   wait for my OK, then implement.
3. Build ONE milestone at a time (M0, M1, ...). Stop after each milestone with a 5-line summary
   and how to test it. Do not start the next milestone unprompted.
4. Keep CLAUDE.md under 40 lines: stack, commands, architecture rules, privacy rules. Update it
   only when decisions change.
5. Don't re-read files you already know. Use targeted greps and line ranges. Prefer small diffs
   over rewriting files. Don't paste large files back to me.
6. No exploratory refactors, no speculative features, no extra dependencies unless you justify
   them in one line. Prefer std/platform APIs over crates/packages.
7. Run only the tests/builds relevant to the change.
8. Keep answers short: what changed, how to verify, what's next.

STACK
- Tauri 2 (Rust core) + Svelte or Preact + plain CSS. No UI component libraries.
- Rust platform modules behind cfg(target_os). Translation via a Provider trait.

NON-NEGOTIABLE REQUIREMENTS
- Widget window is non-activating (macOS NSPanel nonactivating; Windows WS_EX_NOACTIVATE) so
  clicking it never deselects the user's text. Always on top, visible on all Spaces/fullscreen.
- Draggable, snaps to nearest edge, remembers position per display.
- Selection capture: accessibility API first (AXUIElement / UI Automation TextPattern); fallback
  simulate copy, read clipboard, then RESTORE the original clipboard.
- Event-driven only: no polling, no idle timers. Global mouse hook only while "armed".
- Popup window created on demand and destroyed on dismiss.
- Animations: CSS transform/opacity only, 150-200 ms, respect reduced-motion, none while idle.
- PRIVACY: no telemetry, analytics, accounts, crash reporters, or update pings. Never write
  selected text to disk or logs. API keys only in OS keychain. Settings local JSON only.
- Local script detection for Tamil, Telugu, Kannada, Devanagari; top languages in UI:
  English, Tamil, Telugu, Hindi, Kannada.
- Budgets: idle RAM < 60 MB, idle CPU ~0%, cold start < 1 s, installer < 20 MB,
  frontend bundle < 150 KB gzipped. Measure and report these at M6.

START NOW: enter plan mode and propose the plan for M0 and M1 only.
```
