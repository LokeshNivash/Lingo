//! Providers against a one-shot local mock HTTP server (no real network, no real keys).
use super::{claude::Claude, google::Google, Provider, ProviderError};
use std::{io::{Read, Write}, net::TcpListener, thread};

/// Serves one request; returns (url, handle yielding the raw request text).
fn mock(status: &str, body: &str) -> (String, thread::JoinHandle<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", l.local_addr().unwrap());
    let (status, body) = (status.to_string(), body.to_string());
    let h = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let n = s.read(&mut tmp).unwrap();
            buf.extend_from_slice(&tmp[..n]);
            let txt = String::from_utf8_lossy(&buf).to_string();
            if let Some(i) = txt.find("\r\n\r\n") {
                let cl = txt.to_lowercase().split("content-length:").nth(1)
                    .and_then(|r| r.trim_start().split("\r\n").next()?.trim().parse::<usize>().ok()).unwrap_or(0);
                if buf.len() >= i + 4 + cl { break; }
            }
            if n == 0 { break; }
        }
        write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        String::from_utf8_lossy(&buf).to_string()
    });
    (url, h)
}

#[test]
fn google_ok_request_shape_and_parse() {
    let (url, h) = mock("200 OK", r#"{"data":{"translations":[{"translatedText":"Hello","detectedSourceLanguage":"ta"}]}}"#);
    let t = Google::new("K123".into(), url).translate("வணக்கம்", Some("ta"), "en").unwrap();
    assert_eq!((t.text.as_str(), t.detected.as_deref()), ("Hello", Some("ta")));
    let req = h.join().unwrap().to_lowercase();
    assert!(req.contains("x-goog-api-key: k123"));
    assert!(!req.split("\r\n").next().unwrap().contains("k123"), "key must not be in the URL");
    let compact = req.replace([' ', '\n'], "");
    assert!(compact.contains(r#""target":"en""#) && compact.contains(r#""source":"ta""#));
}

#[test]
fn google_errors() {
    let (u, _h) = mock("400 Bad Request", r#"{"error":{"details":[{"reason":"API_KEY_INVALID"}]}}"#);
    assert_eq!(Google::new("x".into(), u).translate("a", None, "en").err(), Some(ProviderError::BadKey));
    let (u, _h) = mock("403 Forbidden", "{}");
    assert_eq!(Google::new("x".into(), u).translate("a", None, "en").err(), Some(ProviderError::BadKey));
    let (u, _h) = mock("429 Too Many Requests", "{}");
    assert_eq!(Google::new("x".into(), u).translate("a", None, "en").err(), Some(ProviderError::RateLimited));
}

#[test]
fn claude_ok_request_shape_and_parse() {
    let (url, h) = mock("200 OK", r#"{"content":[{"type":"text","text":" வணக்கம் \n"}]}"#);
    let t = Claude::new("sk-test".into(), url).translate("Hello", None, "ta").unwrap();
    assert_eq!(t.text, "வணக்கம்");
    let req = h.join().unwrap().to_lowercase();
    assert!(req.contains("x-api-key: sk-test") && req.contains("anthropic-version: 2023-06-01"));
    assert!(req.contains("claude-haiku-5-5") && req.contains("tamil"));
}

#[test]
fn claude_errors() {
    let (u, _h) = mock("401 Unauthorized", "{}");
    assert_eq!(Claude::new("x".into(), u).translate("a", None, "en").err(), Some(ProviderError::BadKey));
    let (u, _h) = mock("429 Too Many Requests", "{}");
    assert_eq!(Claude::new("x".into(), u).translate("a", None, "en").err(), Some(ProviderError::RateLimited));
}

#[test]
fn unreachable_is_network_error() {
    assert_eq!(Google::new("x".into(), "http://127.0.0.1:1/".into()).translate("a", None, "en").err(), Some(ProviderError::Network));
}

#[test]
fn claude_skips_non_text_blocks() {
    let (url, _h) = mock("200 OK", r#"{"content":[{"type":"thinking","thinking":"..."},{"type":"text","text":"Hello"}]}"#);
    assert_eq!(Claude::new("k".into(), url).translate("வணக்கம்", None, "en").unwrap().text, "Hello");
}

#[test]
fn claude_ocr_sends_image_block_and_returns_text() {
    let (url, h) = mock("200 OK", r#"{"content":[{"type":"text","text":" வணக்கம் \n"}]}"#);
    let out = Claude::new("sk-test".into(), url).ocr(&[1, 2, 3, 4]).unwrap();
    assert_eq!(out, "வணக்கம்");
    let req = h.join().unwrap();
    let low = req.to_lowercase();
    assert!(low.contains("x-api-key: sk-test"));
    let compact = req.replace([' ', '\n'], "");
    assert!(compact.contains(r#""type":"image""#) && compact.contains(r#""media_type":"image/png""#) && compact.contains("AQIDBA=="));
    assert!(!low.split("\r\n").next().unwrap().contains("sk-test"));
}
