//! Google Cloud Translation v2 (basic). Key goes in a header, never the URL.
use super::{agent, status_error, Provider, ProviderError, Translation};
use serde_json::{json, Value};

pub const URL: &str = "https://translation.googleapis.com/language/translate/v2";

pub struct Google {
    key: String,
    url: String,
}
impl Google {
    pub fn new(key: String, url: String) -> Self {
        Self { key, url }
    }
}

impl Provider for Google {
    fn translate(&self, text: &str, source: Option<&str>, target: &str) -> Result<Translation, ProviderError> {
        let mut body = json!({ "q": text, "target": target, "format": "text" });
        if let Some(s) = source {
            body["source"] = json!(s);
        }
        let mut resp = agent(&self.url)
            .post(&self.url)
            .header("x-goog-api-key", &self.key)
            .send_json(&body)
            .map_err(|_| ProviderError::Network)?;
        let status = resp.status().as_u16();
        let v: Value = resp.body_mut().read_json().map_err(|_| ProviderError::Other)?;
        if status == 400 && v.to_string().contains("API_KEY_INVALID") {
            return Err(ProviderError::BadKey);
        }
        if status != 200 {
            return Err(status_error(status));
        }
        let t = v.pointer("/data/translations/0").ok_or(ProviderError::Other)?;
        Ok(Translation {
            text: t["translatedText"].as_str().ok_or(ProviderError::Other)?.to_string(),
            detected: t["detectedSourceLanguage"].as_str().map(String::from),
        })
    }
}
