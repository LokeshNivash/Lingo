//! Optional offline pack: download, verify, locate, delete. Network use happens only when the user clicks
//! "Download" in Settings; there are no background checks. Every file is pinned by size and SHA-256 (models are pinned
//! to an immutable Hugging Face commit; ONNX Runtime to Microsoft's v1.28.3 release), so a changed or tampered file is rejected.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Emitter, Manager};

struct F {
    rel: &'static str,
    url: &'static str,
    size: u64,
    sha256: &'static str,
}

/// IndicTrans2 distilled 200M, int8 ONNX (MIT licence, AI4Bharat; ONNX conversion by TigreGotico).
const MODELS: &[F] = &[
    F { rel: "indic-en/encoder_model.onnx", url: "https://huggingface.co/TigreGotico/indictrans2-indic-en-dist-200M-onnx/resolve/12ead62b4a390603b6c84dc12e1cf0a17e97639b/int8/encoder_model.onnx", size: 121038144, sha256: "4af34ee8e31beb787e08badcb3e9aa3808bbd6d8d4c590d81cb0b73c8f640101" },
    F { rel: "indic-en/decoder_model.onnx", url: "https://huggingface.co/TigreGotico/indictrans2-indic-en-dist-200M-onnx/resolve/12ead62b4a390603b6c84dc12e1cf0a17e97639b/int8/decoder_model.onnx", size: 111123188, sha256: "70d1421b541394148b4ba458bcedf8e53639bb64c183a9bb1de81ba879c0f15e" },
    F { rel: "indic-en/dict.SRC.json", url: "https://huggingface.co/TigreGotico/indictrans2-indic-en-dist-200M-onnx/resolve/12ead62b4a390603b6c84dc12e1cf0a17e97639b/int8/dict.SRC.json", size: 3391208, sha256: "3d3b180702520742dec423a5a7f7b4e3dad399d69e40ca7df294a1567884bed5" },
    F { rel: "indic-en/dict.TGT.json", url: "https://huggingface.co/TigreGotico/indictrans2-indic-en-dist-200M-onnx/resolve/12ead62b4a390603b6c84dc12e1cf0a17e97639b/int8/dict.TGT.json", size: 644755, sha256: "13c3a162fe655dbe99c790a413675c5d0634cd771fadcefe8d407676a7d1a311" },
    F { rel: "indic-en/model.SRC", url: "https://huggingface.co/TigreGotico/indictrans2-indic-en-dist-200M-onnx/resolve/12ead62b4a390603b6c84dc12e1cf0a17e97639b/int8/model.SRC", size: 3256903, sha256: "ac9257c8e76b8b607705b959cc3d075656ea33032f7a974e467b8941df6e98d4" },
    F { rel: "indic-en/model.TGT", url: "https://huggingface.co/TigreGotico/indictrans2-indic-en-dist-200M-onnx/resolve/12ead62b4a390603b6c84dc12e1cf0a17e97639b/int8/model.TGT", size: 759425, sha256: "3cedc5cbcc740369b76201942a0f096fec7287fee039b55bdb956f301235b914" },
    F { rel: "en-indic/encoder_model.onnx", url: "https://huggingface.co/TigreGotico/indictrans2-en-indic-dist-200M-onnx/resolve/4c9aeb9ed0d5917b04b1bb542e03726e5b1ce27e/int8/encoder_model.onnx", size: 74761536, sha256: "e3af222c3235519a6a87e67e19482f927badd643b1fedc76dd0f39d6209ab8b1" },
    F { rel: "en-indic/decoder_model.onnx", url: "https://huggingface.co/TigreGotico/indictrans2-en-indic-dist-200M-onnx/resolve/4c9aeb9ed0d5917b04b1bb542e03726e5b1ce27e/int8/decoder_model.onnx", size: 203668211, sha256: "4eccdf167bf8da2d70a031f89c75472a72ba20e849afe89b87e195f9ac5025a3" },
    F { rel: "en-indic/dict.SRC.json", url: "https://huggingface.co/TigreGotico/indictrans2-en-indic-dist-200M-onnx/resolve/4c9aeb9ed0d5917b04b1bb542e03726e5b1ce27e/int8/dict.SRC.json", size: 645314, sha256: "c6f65113581422c8777991d3770123c63447fe63dc5f3e8f4187eeff7553a689" },
    F { rel: "en-indic/dict.TGT.json", url: "https://huggingface.co/TigreGotico/indictrans2-en-indic-dist-200M-onnx/resolve/4c9aeb9ed0d5917b04b1bb542e03726e5b1ce27e/int8/dict.TGT.json", size: 3390440, sha256: "f7817850c9e4b99c59fad57d0611c7720f1921f215e6f247cf25d52eff7f1146" },
    F { rel: "en-indic/model.SRC", url: "https://huggingface.co/TigreGotico/indictrans2-en-indic-dist-200M-onnx/resolve/4c9aeb9ed0d5917b04b1bb542e03726e5b1ce27e/int8/model.SRC", size: 759425, sha256: "3cedc5cbcc740369b76201942a0f096fec7287fee039b55bdb956f301235b914" },
    F { rel: "en-indic/model.TGT", url: "https://huggingface.co/TigreGotico/indictrans2-en-indic-dist-200M-onnx/resolve/4c9aeb9ed0d5917b04b1bb542e03726e5b1ce27e/int8/model.TGT", size: 3256903, sha256: "ac9257c8e76b8b607705b959cc3d075656ea33032f7a974e467b8941df6e98d4" },
];

/// ONNX Runtime shared library archive for this platform (MIT licence, Microsoft).
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const RUNTIME: Option<F> = Some(F {
    rel: "ort.tgz",
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.28.3/onnxruntime-osx-arm64-1.28.3.tgz",
    size: 33057743,
    sha256: "c436bd9f47dbce6f6311ccc21de97f829b3c862c09d24aa321958cb72f0a1d32",
});
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const RUNTIME: Option<F> = Some(F {
    rel: "ort.zip",
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.28.3/onnxruntime-win-x64-1.28.3.zip",
    size: 78606946,
    sha256: "1d6fab48e85f948436af7c8c971d2c145cf224e2c444755dec894f8b0de11a83",
});
#[cfg(not(any(all(target_os = "macos", target_arch = "aarch64"), all(target_os = "windows", target_arch = "x86_64"))))]
const RUNTIME: Option<F> = None;

#[cfg(target_os = "windows")]
const LIB_NAME: &str = "onnxruntime.dll";
#[cfg(not(target_os = "windows"))]
const LIB_NAME: &str = "libonnxruntime.dylib";
/// Where the library sits inside the ONNX Runtime archive.
#[cfg(target_os = "windows")]
const LIB_IN_ARCHIVE: &str = "onnxruntime-win-x64-1.28.3/lib/onnxruntime.dll";
#[cfg(not(target_os = "windows"))]
const LIB_IN_ARCHIVE: &str = "onnxruntime-osx-arm64-1.28.3/lib/libonnxruntime.1.28.3.dylib";

static BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn dir(app: &AppHandle) -> PathBuf {
    crate::offline::pack_dir(app.path().app_data_dir().unwrap_or_default().join("offline-pack"))
}

#[derive(Serialize)]
pub struct Status {
    /// false on platforms ONNX Runtime has no official build for (Intel Mac, Linux, ARM Windows)
    supported: bool,
    installed: bool,
    total_bytes: u64,
    present_bytes: u64,
}

fn all_files() -> impl Iterator<Item = &'static F> {
    MODELS.iter().chain(RUNTIME.as_ref())
}

fn present(root: &Path, f: &F) -> bool {
    // the runtime archive is deleted after unpacking: the library itself stands in for it
    let p = if f.rel.starts_with("ort.") { root.join(LIB_NAME) } else { root.join(f.rel) };
    f.rel.starts_with("ort.") && p.is_file() || fs::metadata(&p).map(|m| m.len() == f.size).unwrap_or(false)
}

pub fn status_of(root: &Path) -> Status {
    let supported = RUNTIME.is_some();
    let total_bytes = all_files().map(|f| f.size).sum();
    let present_bytes = all_files().filter(|f| present(root, f)).map(|f| f.size).sum();
    Status { supported, installed: supported && present_bytes == total_bytes, total_bytes, present_bytes }
}

#[tauri::command]
pub fn pack_status(app: AppHandle) -> Status {
    status_of(&dir(&app))
}

fn agent(url: &str) -> ureq::Agent {
    // No global timeout: a 500 MB download legitimately takes minutes. The user can cancel.
    ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(15)))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .https_only(!url.starts_with("http://127.0.0.1"))
        .build()
        .into()
}

/// Stream `url` into `dest.part`, hashing as it goes. Rename into place only if size and SHA-256 match.
fn fetch(url: &str, dest: &Path, size: u64, sha256: &str, mut progress: impl FnMut(u64)) -> Result<(), String> {
    let part = dest.with_extension("part");
    let result = (|| {
        let mut resp = agent(url).get(url).call().map_err(|_| "network error".to_string())?;
        if resp.status().as_u16() != 200 {
            return Err(format!("server answered {}", resp.status().as_u16()));
        }
        if let Some(d) = dest.parent() {
            fs::create_dir_all(d).map_err(|_| "can't create the pack folder".to_string())?;
        }
        let mut out = fs::File::create(&part).map_err(|_| "can't write to disk".to_string())?;
        let (mut hasher, mut total) = (Sha256::new(), 0u64);
        let mut body = resp.body_mut().as_reader();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if CANCEL.load(Ordering::Relaxed) {
                return Err("cancelled".into());
            }
            let n = body.read(&mut buf).map_err(|_| "network error".to_string())?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|_| "disk full or not writable".to_string())?;
            total += n as u64;
            progress(n as u64);
            if total > size {
                return Err("file larger than expected".into());
            }
        }
        out.flush().ok();
        let hex: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if total != size || hex != sha256 {
            return Err("verification failed (file does not match the pinned checksum)".into());
        }
        fs::rename(&part, dest).map_err(|_| "can't finalise the file".to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Unpack the runtime library from its archive with the system `tar` (macOS, Windows 10+), then drop the archive.
fn unpack_runtime(root: &Path, archive: &Path) -> Result<(), String> {
    let tmp = root.join(".unpack");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|_| "can't create a temp folder".to_string())?;
    let ok = std::process::Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&tmp)
        .arg(LIB_IN_ARCHIVE)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let res = if ok { fs::rename(tmp.join(LIB_IN_ARCHIVE), root.join(LIB_NAME)).map_err(|_| "can't install the runtime".to_string()) } else { Err("can't unpack the runtime".to_string()) };
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_file(archive);
    res
}

#[derive(Clone, Serialize)]
struct Progress {
    done: u64,
    total: u64,
}

#[tauri::command]
pub async fn pack_download(app: AppHandle) -> Result<(), String> {
    if RUNTIME.is_none() {
        return Err("The offline pack isn't available for this platform".into());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("A download is already running".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let root = dir(&app);
    let a = app.clone();
    let r = tauri::async_runtime::spawn_blocking(move || {
        let todo: Vec<&F> = all_files().filter(|f| !present(&root, f)).collect();
        let total: u64 = todo.iter().map(|f| f.size).sum();
        let (mut done, mut last_emit) = (0u64, 0u64);
        let _ = a.emit("pack-progress", Progress { done, total });
        for f in todo {
            let dest = root.join(f.rel);
            let base = done;
            fetch(f.url, &dest, f.size, f.sha256, |n| {
                done += n;
                if done - last_emit >= 512 * 1024 {
                    last_emit = done;
                    let _ = a.emit("pack-progress", Progress { done, total });
                }
            })?;
            done = base + f.size;
            if f.rel.starts_with("ort.") {
                unpack_runtime(&root, &dest)?;
            }
        }
        let _ = a.emit("pack-progress", Progress { done: total, total });
        Ok(())
    })
    .await
    .unwrap_or_else(|_| Err("download failed".into()));
    BUSY.store(false, Ordering::SeqCst);
    r
}

#[tauri::command]
pub fn pack_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn pack_delete(app: AppHandle) -> bool {
    if BUSY.load(Ordering::SeqCst) {
        return false;
    }
    crate::offline::unload();
    let ok = fs::remove_dir_all(dir(&app)).is_ok() || !dir(&app).exists();
    // Never leave the app pointing at a provider that no longer works.
    let mut c = crate::settings::load(&app);
    if c.provider.as_deref() == Some("offline") {
        c.provider = Some("google".into());
        crate::settings::save(&app, &c);
    }
    ok
}

#[cfg(test)]
mod tests;
