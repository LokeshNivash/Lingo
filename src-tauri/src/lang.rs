//! Language table. The first five are the UI's primary chips; the rest sit behind "More".
pub const LANGS: &[(&str, &str)] = &[
    ("en", "English"), ("ta", "Tamil"), ("te", "Telugu"), ("hi", "Hindi"), ("kn", "Kannada"),
    ("ml", "Malayalam"), ("mr", "Marathi"), ("bn", "Bengali"), ("gu", "Gujarati"), ("pa", "Punjabi"),
    ("ur", "Urdu"), ("es", "Spanish"), ("fr", "French"), ("de", "German"), ("pt", "Portuguese"),
    ("ru", "Russian"), ("ar", "Arabic"), ("zh-CN", "Chinese"), ("ja", "Japanese"), ("ko", "Korean"),
];

pub fn name(code: &str) -> Option<&'static str> {
    LANGS.iter().find(|(c, _)| *c == code).map(|(_, n)| *n)
}

#[tauri::command]
pub fn languages() -> &'static [(&'static str, &'static str)] {
    LANGS
}
