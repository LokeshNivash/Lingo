//! Offline translation (v2): IndicTrans2 distilled 200M, int8 ONNX, run through ONNX Runtime.
//! English <-> Tamil/Telugu/Hindi/Kannada; Indic <-> Indic pivots through English. Nothing leaves the device.
//! The ONNX Runtime library and models live in the optional pack (`pack.rs`), never in the app binary.
mod script;
mod spm;

use crate::provider::{Provider, ProviderError, Translation};
use ort::{
    environment::Environment,
    inputs,
    session::{RunOptions, OutputSelector, Session},
    value::Tensor,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const EOS: i64 = 2;
const UNK: i64 = 3;
const MAX_SRC: usize = 254; // model limit is 256 including the two tags... tags + eos are added on top

/// One translation direction: encoder + decoder + vocabularies.
struct Dir {
    enc: Session,
    dec: Session,
    src_dict: HashMap<String, i64>,
    tgt_inv: Vec<String>,
    src_bpe: spm::Bpe,
}

pub struct Engine {
    env: Arc<Environment>,
    root: PathBuf,
    to_en: Option<Dir>,
    from_en: Option<Dir>,
}

/// ONNX Runtime can only be initialised once per process: keep the environment across engine reloads.
/// (It holds no models, so keeping it costs next to nothing.)
static ENV: Mutex<Option<Arc<Environment>>> = Mutex::new(None);

fn environment(lib: PathBuf) -> Result<Arc<Environment>, ProviderError> {
    let mut g = ENV.lock().unwrap();
    if let Some(e) = g.as_ref() {
        return Ok(e.clone());
    }
    let env: Arc<Environment> = ort::init_from(lib).map_err(|_| ProviderError::Other)?.build().map_err(|_| ProviderError::Other)?.into();
    *g = Some(env.clone());
    Ok(env)
}

/// Loaded engine, kept between translations while a popup is open; dropped by `unload()`.
static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

pub fn unload() {
    *ENGINE.lock().unwrap() = None;
}

/// Pack directory. Debug builds may point `LINGO_PACK_DIR` at an unpacked pack for tests.
pub fn pack_dir(default: PathBuf) -> PathBuf {
    #[cfg(debug_assertions)]
    if let Ok(p) = std::env::var("LINGO_PACK_DIR") {
        return PathBuf::from(p);
    }
    default
}

fn dylib_name() -> &'static str {
    if cfg!(target_os = "windows") { "onnxruntime.dll" } else { "libonnxruntime.dylib" }
}

fn session_level() -> ort::session::builder::GraphOptimizationLevel {
    use ort::session::builder::GraphOptimizationLevel as L;
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("LINGO_OPT") {
        return match v.as_str() { "0" => L::Disable, "1" => L::Level1, "2" => L::Level2, _ => L::All };
    }
    L::Level1
}

/// Load one direction. The two ONNX sessions and the tokenizer/dictionaries are independent, so they load in parallel.
fn load_dir(env: &Arc<Environment>, dir: &Path) -> Result<Dir, ProviderError> {
    let sess = |f: &str| -> Result<Session, ProviderError> {
        #[cfg(debug_assertions)]
        let t = std::time::Instant::now();
        let r = (|| -> ort::Result<Session> {
            let mut b = Session::builder(env)?;
            b = b.with_intra_threads(4)?;
            b = b.with_optimization_level(session_level())?;
            b.commit_from_file(dir.join(f))
        })()
        .map_err(|_| ProviderError::Other);
        #[cfg(debug_assertions)]
        eprintln!("PROFILE session {f}: {:?}", t.elapsed());
        r
    };
    let json = |f: &str| -> Result<HashMap<String, i64>, ProviderError> {
        serde_json::from_slice(&std::fs::read(dir.join(f)).map_err(|_| ProviderError::NoPack)?).map_err(|_| ProviderError::Other)
    };
    std::thread::scope(|sc| {
        let enc = sc.spawn(|| sess("encoder_model.onnx"));
        let dec = sc.spawn(|| sess("decoder_model.onnx"));
        let vocab = sc.spawn(|| -> Result<(HashMap<String, i64>, Vec<String>), ProviderError> {
            let src_dict = json("dict.SRC.json")?;
            let tgt = json("dict.TGT.json")?;
            let mut tgt_inv = vec![String::new(); tgt.len() + 1];
            for (p, i) in tgt {
                if let Some(slot) = tgt_inv.get_mut(i as usize) {
                    *slot = p;
                }
            }
            Ok((src_dict, tgt_inv))
        });
        let model = std::fs::read(dir.join("model.SRC")).map_err(|_| ProviderError::NoPack)?;
        let src_bpe = spm::Bpe::from_model(&model).ok_or(ProviderError::Other)?;
        let (src_dict, tgt_inv) = vocab.join().map_err(|_| ProviderError::Other)??;
        Ok(Dir {
            enc: enc.join().map_err(|_| ProviderError::Other)??,
            dec: dec.join().map_err(|_| ProviderError::Other)??,
            src_dict,
            tgt_inv,
            src_bpe,
        })
    })
}

impl Engine {
    fn open(root: PathBuf) -> Result<Self, ProviderError> {
        let lib = root.join(dylib_name());
        if !lib.exists() {
            return Err(ProviderError::NoPack);
        }
        Ok(Self { env: environment(lib)?, root, to_en: None, from_en: None })
    }

    fn dir(&mut self, to_english: bool) -> Result<&mut Dir, ProviderError> {
        let (slot, sub) = if to_english { (&mut self.to_en, "indic-en") } else { (&mut self.from_en, "en-indic") };
        if slot.is_none() {
            *slot = Some(load_dir(&self.env, &self.root.join(sub))?);
        }
        Ok(slot.as_mut().unwrap())
    }
}

impl Dir {
    /// Translate one sentence. `src`/`tgt` are Lingo codes. Output is in Devanagari-unified script for Indic targets.
    fn sentence(&mut self, text: &str, src: &str, tgt: &str) -> Result<String, ProviderError> {
        let (stag, ttag) = (script::tag(src).ok_or(ProviderError::Unsupported)?, script::tag(tgt).ok_or(ProviderError::Unsupported)?);
        let prepared = script::to_deva(text, src);
        let mut ids: Vec<i64> = vec![self.src_dict[stag], self.src_dict[ttag]];
        ids.extend(self.src_bpe.encode(&prepared).iter().take(MAX_SRC).map(|p| self.src_dict.get(p).copied().unwrap_or(UNK)));
        ids.push(EOS);
        let n = ids.len();
        let mask = vec![1i64; n];

        let h = {
            let out = self
                .enc
                .run(inputs!["input_ids" => Tensor::from_array(([1usize, n], ids)).map_err(|_| ProviderError::Other)?,
                             "attention_mask" => Tensor::from_array(([1usize, n], mask.clone())).map_err(|_| ProviderError::Other)?])
                .map_err(|_| ProviderError::Other)?;
            let (shape, data) = out["last_hidden_state"].try_extract_tensor::<f32>().map_err(|_| ProviderError::Other)?;
            (shape.iter().map(|d| *d as usize).collect::<Vec<_>>(), data.to_vec())
        };
        let opts = RunOptions::new().map_err(|_| ProviderError::Other)?.with_outputs(OutputSelector::no_default().with("logits"));

        let mut out = vec![EOS];
        for _ in 0..(2 * n + 10).min(250) {
            let t = out.len();
            let res = self
                .dec
                .run_with_options(
                    inputs!["encoder_attention_mask" => Tensor::from_array(([1usize, n], mask.clone())).map_err(|_| ProviderError::Other)?,
                            "input_ids" => Tensor::from_array(([1usize, t], out.clone())).map_err(|_| ProviderError::Other)?,
                            "encoder_hidden_states" => Tensor::from_array((h.0.clone(), h.1.clone())).map_err(|_| ProviderError::Other)?],
                    &opts,
                )
                .map_err(|_| ProviderError::Other)?;
            let (shape, logits) = res["logits"].try_extract_tensor::<f32>().map_err(|_| ProviderError::Other)?;
            let v = shape[2] as usize;
            let last = &logits[(t - 1) * v..t * v];
            let next = last.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i as i64).unwrap_or(EOS);
            if next == EOS {
                break;
            }
            out.push(next);
        }
        let pieces: Vec<&str> = out[1..].iter().filter(|i| **i > 3).filter_map(|i| self.tgt_inv.get(*i as usize)).map(String::as_str).collect();
        Ok(script::clean(&script::from_deva(&spm::decode(&pieces), tgt)))
    }
}

/// Language of one sentence from its script (mixed text is common: Tamil lines next to English ones).
/// Latin script counts as English; anything unrecognised keeps the text-wide guess.
fn part_lang(s: &str, fallback: &str) -> String {
    use crate::detect::{detect, language_code, Script};
    match detect(s) {
        Script::Latin => "en".to_string(),
        Script::Other => fallback.to_string(),
        sc => language_code(sc).unwrap_or(fallback).to_string(),
    }
}

fn run(engine: &mut Engine, lines: &[Vec<(String, String)>], tgt: &str) -> Result<String, ProviderError> {
    let mut out_lines = Vec::new();
    for line in lines {
        let mut out = Vec::new();
        for (s, src) in line {
            let src = src.as_str();
            let t = if src == tgt {
                s.clone() // already in the target language: leave it exactly as written
            } else if tgt == "en" {
                engine.dir(true)?.sentence(s, src, "en")?
            } else if src == "en" {
                engine.dir(false)?.sentence(s, "en", tgt)?
            } else {
                // Indic -> Indic: pivot through English
                let mid = engine.dir(true)?.sentence(s, src, "en")?;
                engine.dir(false)?.sentence(&mid, "en", tgt)?
            };
            out.push(t);
        }
        out_lines.push(out.join(" "));
    }
    Ok(out_lines.join("\n"))
}

/// Languages the offline pack can translate (to or from English).
pub fn supports(code: &str) -> bool {
    script::tag(code).is_some()
}

pub struct Offline {
    pub root: PathBuf,
}

impl Provider for Offline {
    fn translate(&self, text: &str, source: Option<&str>, target: &str) -> Result<Translation, ProviderError> {
        // No source means Latin script (see detect.rs): treat as English.
        let src = source.unwrap_or("en");
        if script::tag(target).is_none() || script::tag(src).is_none() || src == target {
            return Err(ProviderError::Unsupported);
        }
        let lines: Vec<Vec<(String, String)>> = text
            .lines()
            .map(|ln| script::sentences(ln).into_iter().map(|p| { let l = part_lang(&p, src); (p, l) }).collect::<Vec<_>>())
            .filter(|l: &Vec<(String, String)>| !l.is_empty())
            .collect();
        // Nothing needs translating (every sentence is already in the target language): no models, no pack needed.
        if lines.iter().flatten().all(|(_, l)| l == target) {
            return Ok(Translation { text: text.trim().to_string(), detected: Some(src.to_string()) });
        }
        let mut guard = ENGINE.lock().unwrap();
        if guard.is_none() {
            *guard = Some(Engine::open(self.root.clone())?);
        }
        let out = run(guard.as_mut().unwrap(), &lines, target)?;
        Ok(Translation { text: out, detected: Some(src.to_string()) })
    }
}

#[cfg(test)]
mod tests;
