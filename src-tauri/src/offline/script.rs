//! Script handling around IndicTrans2: its vocabulary is Devanagari-based, so Tamil/Telugu/Kannada are
//! mapped to Devanagari on the way in and back on the way out. Plus punctuation cleanup and sentence splitting.

/// IndicTrans2 language tag for a Lingo language code (None = not covered by the offline pack).
pub fn tag(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "eng_Latn",
        "ta" => "tam_Taml",
        "te" => "tel_Telu",
        "hi" => "hin_Deva",
        "kn" => "kan_Knda",
        _ => return None,
    })
}

fn block(code: &str) -> Option<u32> {
    match code {
        "ta" => Some(0x0B80),
        "te" => Some(0x0C00),
        "kn" => Some(0x0C80),
        _ => None,
    }
}

// Danda/double danda and the abbreviation sign are shared across scripts; leave them alone.
fn shared(o: u32) -> bool {
    matches!(o, 0x0964 | 0x0965 | 0x0970)
}

pub fn to_deva(text: &str, code: &str) -> String {
    let Some(b) = block(code) else { return text.to_string() };
    text.chars()
        .map(|c| match c as u32 {
            o if (b..b + 0x80).contains(&o) && !shared(o - b + 0x0900) => char::from_u32(o - b + 0x0900).unwrap_or(c),
            _ => c,
        })
        .collect()
}

/// Tamil has no aspirated/voiced stops: fold Devanagari ones to the plain letter (as the reference tooling does).
fn tamil_fold(o: u32) -> u32 {
    match o {
        0x0916..=0x0918 => 0x0B95,
        0x091B => 0x0B9A,
        0x091D => 0x0B9C,
        0x0920..=0x0922 => 0x0B9F,
        0x0925..=0x0927 => 0x0BA4,
        0x092B..=0x092D => 0x0BAA,
        _ => o + 0x0B80 - 0x0900,
    }
}
fn tamil_valid(o: u32) -> bool {
    matches!(o, 0x0B82..=0x0B83 | 0x0B85..=0x0B8A | 0x0B8E..=0x0B90 | 0x0B92..=0x0B95 | 0x0B99..=0x0B9A | 0x0B9C | 0x0B9E..=0x0B9F
        | 0x0BA3..=0x0BA4 | 0x0BA8..=0x0BAA | 0x0BAE..=0x0BB9 | 0x0BBE..=0x0BC2 | 0x0BC6..=0x0BC8 | 0x0BCA..=0x0BCD | 0x0BD0 | 0x0BD7 | 0x0BE6..=0x0BEF)
}

pub fn from_deva(text: &str, code: &str) -> String {
    let Some(b) = block(code) else { return text.to_string() };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        let o = c as u32;
        if !(0x0900..0x0980).contains(&o) || shared(o) {
            out.push(c);
        } else if code == "ta" {
            if o == 0x093C {
                continue; // nukta has no Tamil form
            }
            let t = tamil_fold(o);
            if tamil_valid(t) {
                out.extend(char::from_u32(t));
            }
        } else {
            out.extend(char::from_u32(o - 0x0900 + b));
        }
    }
    out
}

/// The model emits tokenised punctuation ("market ."); close the gaps.
pub fn clean(text: &str) -> String {
    let mut s = text.to_string();
    for p in [" .", " ,", " !", " ?", " ;", " :", " ।", " ॥", " )", " ]", " %"] {
        s = s.replace(p, &p[1..]);
    }
    for p in ["( ", "[ "] {
        s = s.replace(p, &p[..1]);
    }
    s.trim().to_string()
}

/// Split into translation units: lines, then sentences ending in . ! ? । (kept with their punctuation).
pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cur = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            cur.push(c);
            if matches!(c, '.' | '!' | '?' | '।' | '॥') && chars.get(i + 1).map_or(true, |n| n.is_whitespace()) {
                out.push(std::mem::take(&mut cur));
            }
        }
        out.push(cur);
    }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deva_round_trip_telugu_kannada() {
        for (code, s) in [("te", "నేను రేపు ఉదయం వెళ్తాను."), ("kn", "ನಾನು ನಾಳೆ ಬೆಂಗಳೂರಿಗೆ ಹೋಗುತ್ತೇನೆ.")] {
            let d = to_deva(s, code);
            assert!(d.chars().any(|c| ('\u{0900}'..'\u{0980}').contains(&c)));
            assert_eq!(from_deva(&d, code), s);
        }
    }

    #[test]
    fn tamil_maps_and_folds() {
        let d = to_deva("வணக்கம்", "ta");
        assert_eq!(d, "वणक्कम्");
        assert_eq!(from_deva(&d, "ta"), "வணக்கம்");
        assert_eq!(from_deva("गा", "ta"), "கா"); // voiced ga folds to ka
    }

    #[test]
    fn shared_danda_and_latin_untouched() {
        assert_eq!(to_deva("a।b", "ta"), "a।b");
        assert_eq!(from_deva("hello । x", "kn"), "hello । x");
    }

    #[test]
    fn punctuation_cleanup() {
        assert_eq!(clean("Hello , world ! ( ok ) ."), "Hello, world! (ok).");
        assert_eq!(clean("मुझे चाय पसंद है ।"), "मुझे चाय पसंद है।");
    }

    #[test]
    fn splits_sentences_and_lines() {
        assert_eq!(sentences("One. Two!  Three\nFour?"), vec!["One.", "Two!", "Three", "Four?"]);
        assert_eq!(sentences("3.5 is a number. ok"), vec!["3.5 is a number.", "ok"]);
    }
}
