use super::*;

#[test]
fn rejects_unsupported_pairs_without_a_pack() {
    let o = Offline { root: PathBuf::from("/nonexistent") };
    assert_eq!(o.translate("hi", Some("en"), "fr").err(), Some(ProviderError::Unsupported));
    assert_eq!(o.translate("hi", Some("en"), "en").err(), Some(ProviderError::Unsupported));
    assert_eq!(o.translate("hi", Some("ta"), "ta").err(), Some(ProviderError::Unsupported));
}

#[test]
fn missing_pack_is_reported() {
    let o = Offline { root: PathBuf::from("/nonexistent") };
    assert_eq!(o.translate("hello", None, "ta").err(), Some(ProviderError::NoPack));
}

/// Tokenizer parity with the Python SentencePiece reference. Runs only when a pack directory is available
/// (`LINGO_PACK_DIR` with `indic-en/model.SRC` and `en-indic/model.SRC`).
#[test]
fn tokenizer_matches_reference() {
    let Ok(root) = std::env::var("LINGO_PACK_DIR") else { return };
    let golden: serde_json::Value = serde_json::from_str(include_str!("golden.json")).unwrap();
    let mut checked = 0;
    for dir in ["indic-en", "en-indic"] {
        let bpe = spm::Bpe::from_model(&std::fs::read(PathBuf::from(&root).join(dir).join("model.SRC")).unwrap()).unwrap();
        for c in golden[dir].as_array().unwrap() {
            let (lang, text) = (c["lang"].as_str().unwrap(), c["text"].as_str().unwrap());
            let want: Vec<String> = c["pieces"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect();
            assert_eq!(bpe.encode(&script::to_deva(text, lang)), want, "{dir}: {text}");
            checked += 1;
        }
    }
    assert_eq!(checked, 28);
}

/// Full pipeline against a real pack (`LINGO_PACK_DIR`): runs only when one is available.
#[test]
fn translates_end_to_end() {
    let Ok(root) = std::env::var("LINGO_PACK_DIR") else { return };
    let o = Offline { root: PathBuf::from(root) };
    let cases: &[(&str, &str, &str)] = &[
        ("मुझे चाय पीना बहुत पसंद है।", "hi", "en"),
        ("இன்று வானிலை மிகவும் நன்றாக இருக்கிறது.", "ta", "en"),
        ("ఈ పుస్తకం చాలా ఆసక్తికరంగా ఉంది.", "te", "en"),
        ("ನಾನು ನಾಳೆ ಬೆಂಗಳೂರಿಗೆ ಹೋಗುತ್ತೇನೆ.", "kn", "en"),
        ("The weather is very good today.", "en", "ta"),
        ("I love drinking tea.", "en", "hi"),
        ("I am going to Bangalore tomorrow.", "en", "kn"),
        ("This book is very interesting.", "en", "te"),
        ("மிகவும் நன்றி. நாளை சந்திப்போம்!", "ta", "hi"),
    ];
    for (text, src, tgt) in cases {
        let t0 = std::time::Instant::now();
        let r = o.translate(text, Some(src), tgt).unwrap();
        eprintln!("{src}->{tgt} {:?} | {}", t0.elapsed(), r.text);
        assert!(!r.text.is_empty());
    }
    assert_eq!(o.translate("मुझे चाय पीना बहुत पसंद है।", Some("hi"), "en").unwrap().text, "I love drinking tea.");
    assert_eq!(o.translate("The weather is very good today.", Some("en"), "ta").unwrap().text, "இன்று வானிலை நன்றாக உள்ளது.");
    unload();
}

/// The engine is dropped when a popup closes and rebuilt on the next translation: that must keep working.
#[test]
fn works_again_after_unload() {
    let Ok(root) = std::env::var("LINGO_PACK_DIR") else { return };
    let o = Offline { root: PathBuf::from(root) };
    for _ in 0..3 {
        let r = o.translate("मुझे चाय पीना बहुत पसंद है।", Some("hi"), "en").unwrap();
        assert_eq!(r.text, "I love drinking tea.");
        unload();
    }
}

/// Mixed Tamil + English ("Tanglish") with a Hindi target, as selected in a chat window.
#[test]
fn mixed_script_pivot() {
    let Ok(root) = std::env::var("LINGO_PACK_DIR") else { return };
    let o = Offline { root: PathBuf::from(root) };
    let r = o.translate("உங்களால இந்த requirement குடுக்க முடியும்னு நெனைக்குறிங்களா அப்போ எங்களை கீள இருக்க link click பண்ணி contact பண்ணுங்க", Some("ta"), "hi");
    eprintln!("{:?}", r.as_ref().map(|t| &t.text));
    assert!(r.is_ok());
    unload();
}

#[test]
fn sentences_already_in_the_target_language_need_no_pack() {
    // Mixed text where every sentence is English and the target is English: passes through, even with no pack installed.
    let o = Offline { root: PathBuf::from("/nonexistent") };
    let r = o.translate("We are hiring. Contact us: 8151858670", Some("ta"), "en").unwrap();
    assert_eq!(r.text, "We are hiring. Contact us: 8151858670");
}

#[test]
fn mixed_text_keeps_english_lines_and_translates_the_rest() {
    let Ok(root) = std::env::var("LINGO_PACK_DIR") else { return };
    let o = Offline { root: PathBuf::from(root) };
    let r = o.translate("We are hiring female telecallers\nவாடிக்கையாளர்களுக்கு உதவ எங்களுடன் இணையுங்கள்\nContact us: 8151858670", Some("ta"), "en").unwrap();
    eprintln!("{}", r.text);
    let lines: Vec<&str> = r.text.lines().collect();
    assert_eq!(lines.len(), 3, "line breaks are kept: {}", r.text);
    assert_eq!(lines[0], "We are hiring female telecallers");
    assert_eq!(lines[2], "Contact us: 8151858670");
    unload();
}
