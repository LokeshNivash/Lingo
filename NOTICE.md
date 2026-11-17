# Third-party notices

Lingo is MIT licensed (see `LICENSE`). It is built on, and can download, the work of others. Thank you to all of them.

## Offline translation (optional download)
The offline pack is **not** part of the installer. When you click *Download offline pack* in Settings, Lingo fetches:

- **IndicTrans2** distilled 200M models by **AI4Bharat** (MIT licence): https://github.com/AI4Bharat/IndicTrans2
- The **int8 ONNX conversions** of those models by **TigreGotico** on Hugging Face (MIT licence):
  `TigreGotico/indictrans2-indic-en-dist-200M-onnx` and `TigreGotico/indictrans2-en-indic-dist-200M-onnx`
- **ONNX Runtime** by **Microsoft** (MIT licence): https://github.com/microsoft/onnxruntime

Each file is checked against a pinned SHA-256 before use. Quality of the int8 models is lower than the originals; results are
a convenience, not a certified translation.

## Software Lingo is built with
- **Tauri 2** (MIT or Apache-2.0), with `tauri-plugin-global-shortcut`, and `tauri-nspanel` (MIT) on macOS
- **Svelte 5** and **Vite** (MIT)
- Rust crates, among them `ort` (MIT or Apache-2.0), `ureq`, `serde`, `keyring`, `sha2`, `base64`, `unicode-normalization`,
  `objc2` and its framework bindings, and the `windows` crate (all MIT and/or Apache-2.0)
- About 500 Rust crates in total. Almost all are MIT, Apache-2.0, BSD, Zlib, Unicode or similar permissive licences.
  Seven are **MPL-2.0** (`cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext`), pulled in by Tauri's HTML
  handling. They are used unmodified, and their source is available from crates.io.

## Services you can choose to use
Google Cloud Translation and Anthropic's Claude API are third-party services. If you pick one, the text you translate (or, for
the optional screenshot reading, the cropped image) is sent to that provider with your own API key, under their terms.
Lingo itself collects nothing.

## Logo
The Lingo mark was supplied by the project owner.
