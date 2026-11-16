//! Translation providers behind one trait. Providers are blocking; call off the UI thread.
//! Errors never carry the selected text or the API key.
mod claude;
mod google;
#[cfg(test)]
mod tests;

use std::time::Duration;

pub struct Translation {
    pub text: String,
    /// Source language reported by the provider, if any.
    pub detected: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProviderError {
    BadKey,
    RateLimited,
    Network,
    Other,
    /// Offline pack not installed or incomplete.
    NoPack,
    /// Language pair not covered by the offline pack.
    Unsupported,
}

pub trait Provider {
    fn translate(&self, text: &str, source: Option<&str>, target: &str) -> Result<Translation, ProviderError>;
}

/// `name` is "google" or "claude".
pub fn by_name(name: &str, key: String) -> Option<Box<dyn Provider>> {
    match name {
        "google" => Some(Box::new(google::Google::new(key, base("LINGO_GOOGLE_URL", google::URL)))),
        "claude" => Some(Box::new(claude::Claude::new(key, base("LINGO_CLAUDE_URL", claude::URL)))),
        _ => None,
    }
}

/// Cloud OCR (Claude vision). Opt-in only; caller checks the setting and that Claude is the provider.
pub fn read_image(key: String, png: &[u8]) -> Result<String, ProviderError> {
    claude::Claude::new(key, base("LINGO_CLAUDE_URL", claude::URL)).ocr(png)
}

/// Debug builds may redirect to a local mock server; release builds always use the real endpoint.
fn base(_env: &str, default: &str) -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var(_env) {
        return v;
    }
    default.to_string()
}

/// HTTPS only (plain HTTP just for a loopback mock), short timeout, no status-as-error.
fn agent(url: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .https_only(!url.starts_with("http://127.0.0.1"))
        .http_status_as_error(false)
        .build()
        .into()
}

fn status_error(status: u16) -> ProviderError {
    match status {
        401 | 403 => ProviderError::BadKey,
        429 | 529 => ProviderError::RateLimited,
        _ => ProviderError::Other,
    }
}
