//! API keys live only in the OS keychain (macOS Keychain / Windows Credential Manager).
use keyring::Entry;

fn entry(provider: &str) -> Option<Entry> {
    matches!(provider, "google" | "claude")
        .then(|| Entry::new("app.lingo.widget", &format!("{provider}-api-key")).ok())
        .flatten()
}
/// In-process cache: the keychain is read (and may prompt) at most once per provider per run.
static CACHE: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
fn cached(provider: &str) -> Option<String> {
    CACHE.lock().unwrap().iter().find(|(p, _)| p == provider).map(|(_, k)| k.clone())
}
fn forget(provider: &str) {
    CACHE.lock().unwrap().retain(|(p, _)| p != provider);
}
pub fn get(provider: &str) -> Option<String> {
    #[cfg(debug_assertions)] // test hook: skip the keychain (dev rebuilds change the binary and re-trigger its prompt)
    if let Ok(k) = std::env::var("LINGO_TEST_KEY") {
        return Some(k);
    }
    if let Some(k) = cached(provider) {
        return Some(k);
    }
    let k = entry(provider)?.get_password().ok().filter(|k| !k.is_empty())?;
    CACHE.lock().unwrap().push((provider.to_string(), k.clone()));
    Some(k)
}
pub fn set(provider: &str, key: &str) -> bool {
    forget(provider);
    entry(provider).is_some_and(|e| e.set_password(key.trim()).is_ok())
}
pub fn delete(provider: &str) -> bool {
    forget(provider);
    entry(provider).is_some_and(|e| e.delete_credential().is_ok())
}
/// True if a key is stored. Reads attributes only, so it never triggers a keychain prompt.
pub fn exists(provider: &str) -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("LINGO_TEST_KEY").is_some() {
        return true;
    }
    entry(provider).is_some_and(|e| e.get_attributes().is_ok())
}
