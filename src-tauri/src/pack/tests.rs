use super::*;
use std::{net::TcpListener, thread};

fn serve(body: Vec<u8>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/f", l.local_addr().unwrap());
    thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut b = [0u8; 2048];
        let _ = s.read(&mut b);
        write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
        s.write_all(&body).unwrap();
    });
    url
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lingo-pack-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

#[test]
fn manifest_is_pinned_and_https() {
    for f in MODELS {
        assert!(f.url.starts_with("https://huggingface.co/TigreGotico/") && f.url.contains("/resolve/"), "{}", f.url);
        assert_eq!(f.sha256.len(), 64, "{}", f.rel);
        assert!(f.size > 0 && !f.rel.contains(".."));
        // pinned to a 40-hex commit, never a moving branch
        let rev = f.url.split("/resolve/").nth(1).unwrap().split('/').next().unwrap();
        assert_eq!(rev.len(), 40, "{}", f.url);
    }
    if let Some(r) = &RUNTIME {
        assert!(r.url.starts_with("https://github.com/microsoft/onnxruntime/releases/download/v"));
        assert_eq!(r.sha256.len(), 64);
    }
}

#[test]
fn fetch_accepts_matching_file() {
    let body = b"hello offline pack".to_vec();
    let d = tmp("ok");
    let dest = d.join("a/file.bin");
    let mut seen = 0;
    fetch(&serve(body.clone()), &dest, body.len() as u64, &sha(&body), |n| seen += n).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), body);
    assert_eq!(seen, body.len() as u64);
    assert!(!dest.with_extension("part").exists());
    let _ = fs::remove_dir_all(d);
}

#[test]
fn fetch_rejects_tampered_file_and_leaves_nothing() {
    let body = b"hello offline pack".to_vec();
    let mut evil = body.clone();
    evil[3] ^= 1; // one flipped bit
    let d = tmp("bad");
    let dest = d.join("file.bin");
    let err = fetch(&serve(evil), &dest, body.len() as u64, &sha(&body), |_| {}).unwrap_err();
    assert!(err.contains("verification failed"), "{err}");
    assert!(!dest.exists() && !dest.with_extension("part").exists());
    let _ = fs::remove_dir_all(d);
}

#[test]
fn fetch_rejects_oversized_file() {
    let body = vec![7u8; 4096];
    let d = tmp("big");
    let dest = d.join("file.bin");
    let err = fetch(&serve(body.clone()), &dest, 100, &sha(&body), |_| {}).unwrap_err();
    assert!(err.contains("larger"), "{err}");
    assert!(!dest.exists() && !dest.with_extension("part").exists());
    let _ = fs::remove_dir_all(d);
}

#[test]
fn status_counts_only_complete_files() {
    let d = tmp("status");
    fs::create_dir_all(d.join("indic-en")).unwrap();
    assert!(!status_of(&d).installed);
    // right name, wrong size: not counted as present
    fs::write(d.join(MODELS[0].rel), b"short").unwrap();
    assert_eq!(status_of(&d).present_bytes, 0);
    let _ = fs::remove_dir_all(d);
}

/// Live check of the real download path (HTTPS, redirect to the CDN, checksum) on the smallest model file.
/// Opt-in: `LINGO_LIVE=1 cargo test live_small_file`.
#[test]
fn live_small_file() {
    if std::env::var("LINGO_LIVE").is_err() {
        return;
    }
    let f = MODELS.iter().min_by_key(|f| f.size).unwrap();
    let d = tmp("live");
    fetch(f.url, &d.join("x.bin"), f.size, f.sha256, |_| {}).unwrap();
    let _ = fs::remove_dir_all(d);
}
