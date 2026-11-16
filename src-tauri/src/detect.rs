//! Local script detection from Unicode ranges. Nothing leaves the device.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Script {
    Tamil,
    Telugu,
    Kannada,
    Devanagari,
    Latin,
    Other,
}

fn script_of(c: char) -> Option<Script> {
    match c as u32 {
        0x0900..=0x097F => Some(Script::Devanagari),
        0x0B80..=0x0BFF => Some(Script::Tamil),
        0x0C00..=0x0C7F => Some(Script::Telugu),
        0x0C80..=0x0CFF => Some(Script::Kannada),
        _ if c.is_alphabetic() && (c as u32) < 0x250 => Some(Script::Latin),
        _ if c.is_alphabetic() => Some(Script::Other),
        _ => None,
    }
}

/// Dominant script among the letters of `text` (`Other` when there are none).
pub fn detect(text: &str) -> Script {
    let mut n = [0usize; 6];
    for s in text.chars().filter_map(script_of) {
        n[s as usize] += 1;
    }
    let all = [Script::Tamil, Script::Telugu, Script::Kannada, Script::Devanagari, Script::Latin, Script::Other];
    all.into_iter()
        .max_by_key(|s| n[*s as usize])
        .filter(|s| n[*s as usize] > 0)
        .unwrap_or(Script::Other)
}

/// Language implied by the script alone. Devanagari maps to Hindi (also used by Marathi/Nepali).
/// Latin is ambiguous, so the provider's own detection decides.
pub fn language_code(s: Script) -> Option<&'static str> {
    match s {
        Script::Tamil => Some("ta"),
        Script::Telugu => Some("te"),
        Script::Kannada => Some("kn"),
        Script::Devanagari => Some("hi"),
        Script::Latin | Script::Other => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indic_scripts() {
        assert_eq!(detect("வணக்கம் உலகம்"), Script::Tamil);
        assert_eq!(detect("నమస్కారం ప్రపంచం"), Script::Telugu);
        assert_eq!(detect("ನಮಸ್ಕಾರ ಜಗತ್ತು"), Script::Kannada);
        assert_eq!(detect("नमस्ते दुनिया"), Script::Devanagari);
        assert_eq!(language_code(detect("नमस्ते")), Some("hi"));
    }
    #[test]
    fn mixed_picks_dominant() {
        assert_eq!(detect("Open the file வணக்கம் உலகம் நண்பா"), Script::Tamil);
        assert_eq!(detect("வணக்கம் hello world how are you"), Script::Latin);
    }
    #[test]
    fn latin_other_and_empty() {
        assert_eq!(detect("hello world"), Script::Latin);
        assert_eq!(language_code(Script::Latin), None);
        assert_eq!(detect("你好"), Script::Other);
        assert_eq!(detect("123 !?"), Script::Other);
        assert_eq!(detect(""), Script::Other);
    }
}
