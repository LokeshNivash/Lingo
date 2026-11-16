//! Minimal pure-Rust SentencePiece **BPE** (what IndicTrans2's tokenizers use): parse the model file,
//! normalise (NFKC + `▁` rules), merge by piece score, decode. No C++ dependency.
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

pub struct Bpe {
    /// mergeable pieces (normal / user-defined) -> score
    scores: HashMap<String, f32>,
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let (mut r, mut s) = (0u64, 0);
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        r |= ((c & 0x7f) as u64) << s;
        s += 7;
        if c & 0x80 == 0 {
            return Some(r);
        }
        if s > 63 {
            return None;
        }
    }
}

/// Walk the top-level fields of a protobuf message: (field number, wire type, payload).
fn fields(b: &[u8]) -> Option<Vec<(u32, &[u8], u64)>> {
    let (mut i, mut out) = (0, Vec::new());
    while i < b.len() {
        let k = varint(b, &mut i)?;
        let (f, w) = ((k >> 3) as u32, k & 7);
        match w {
            0 => out.push((f, &b[0..0], varint(b, &mut i)?)),
            1 => i += 8,
            5 => {
                out.push((f, b.get(i..i + 4)?, 0));
                i += 4;
            }
            2 => {
                let l = varint(b, &mut i)? as usize;
                out.push((f, b.get(i..i + l)?, 0));
                i += l;
            }
            _ => return None,
        }
    }
    Some(out)
}

impl Bpe {
    pub fn from_model(bytes: &[u8]) -> Option<Self> {
        let mut scores = HashMap::new();
        for (f, payload, _) in fields(bytes)? {
            if f != 1 {
                continue;
            }
            let (mut piece, mut score, mut ty) = (None, 0f32, 1u64);
            for (pf, p, v) in fields(payload)? {
                match pf {
                    1 => piece = Some(std::str::from_utf8(p).ok()?.to_string()),
                    2 => score = f32::from_le_bytes(p.try_into().ok()?),
                    3 => ty = v,
                    _ => {}
                }
            }
            if matches!(ty, 1 | 4) {
                if let Some(p) = piece {
                    scores.insert(p, score);
                }
            }
        }
        (!scores.is_empty()).then_some(Self { scores })
    }

    /// Pieces for `text`. Characters that no piece covers come back as themselves (callers map them to <unk>).
    pub fn encode(&self, text: &str) -> Vec<String> {
        // normalisation: NFKC, collapse whitespace, strip, dummy prefix, spaces -> ▁
        // SentencePiece's nmt_nfkc also turns zero-width/format spaces into plain spaces and drops C0 controls.
        let norm: String = text
            .nfkc()
            .filter(|c| !matches!(*c as u32, 0x01..=0x08 | 0x0B | 0x0C | 0x0E..=0x1F | 0x7F | 0x80..=0x9F))
            .map(|c| match c as u32 {
                0x09 | 0x0A | 0x0D | 0x1680 | 0x200B..=0x200F | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF => ' ',
                _ => c,
            })
            .collect();
        let words: Vec<&str> = norm.split_whitespace().collect();
        if words.is_empty() {
            return vec![];
        }
        let s = format!("▁{}", words.join("▁"));
        let mut sym: Vec<String> = s.chars().map(String::from).collect();
        loop {
            // best adjacent pair: highest score of the merged piece, leftmost on ties
            let mut best: Option<(usize, f32)> = None;
            for i in 0..sym.len().saturating_sub(1) {
                let merged = format!("{}{}", sym[i], sym[i + 1]);
                if let Some(&sc) = self.scores.get(&merged) {
                    if best.map_or(true, |(_, b)| sc > b) {
                        best = Some((i, sc));
                    }
                }
            }
            let Some((i, _)) = best else { break };
            let next = sym.remove(i + 1);
            sym[i].push_str(&next);
        }
        sym
    }
}

/// Join pieces back to text (`▁` = space).
pub fn decode(pieces: &[&str]) -> String {
    pieces.concat().replace('▁', " ").trim().to_string()
}
