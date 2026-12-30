/// tinyasr_engine.rs — Telegram's TinyASR ("Tiny Flow") as a third speech engine.
///
/// Tiny 4-bit models, one file ("pack") per group of languages. A pack recognizes one
/// language at a time and never guesses it, so when the user speaks several, tinylid
/// picks one per dictation first. Mixing two languages in a sentence doesn't work well;
/// the detector picks one language for the whole take.
///
/// The model is a folder under `models/`: the installed packs, the language detector and Silero
/// VAD. One pack is in memory at a time.
use std::path::Path;
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

/// Folder under the models dir.
pub const DIR: &str = "tinyasr";
/// The English pack: the main file, whose presence means "downloaded".
pub const MAIN: &str = "en-es-it-pt.tzf";
pub const VAD: &str = "silero_vad.onnx";
pub const LID: &str = "tinylid.bin";
/// Splits long text (over ~300 characters) into paragraphs. Optional.
pub const PARA: &str = "tinypar.tpar";

/// One downloadable language pack (`<id>.tzf`).
pub struct Pack {
    pub id: &'static str,
    pub size_mb: u32,
    pub langs: &'static [&'static str],
}

impl Pack {
    pub fn file(&self) -> String {
        format!("{}.tzf", self.id)
    }
}

/// Every pack offered. The first is the base that comes with the model; the rest are
/// added and deleted by the user. No language is listed twice, so each has one pack
/// (some files also hold English or Bengali, which better packs cover).
pub const PACKS: &[Pack] = &[
    Pack { id: "en-es-it-pt", size_mb: 32, langs: &["en", "es", "it", "pt"] },
    Pack { id: "hi-mr-ur", size_mb: 32, langs: &["hi", "mr", "ur"] },
    Pack { id: "ta-te-kn-ml", size_mb: 39, langs: &["ta", "te", "kn", "ml"] },
    Pack { id: "bn", size_mb: 36, langs: &["bn"] },
    Pack { id: "gu-bn-pa-si-or-as", size_mb: 38, langs: &["gu", "pa", "or", "as", "si"] },
    Pack { id: "fr-de", size_mb: 32, langs: &["fr", "de"] },
    Pack { id: "en-ru-uk", size_mb: 33, langs: &["ru", "uk"] },
    Pack { id: "ar", size_mb: 31, langs: &["ar"] },
    Pack { id: "fa", size_mb: 36, langs: &["fa"] },
    Pack { id: "zh", size_mb: 37, langs: &["zh"] },
    Pack { id: "yue", size_mb: 40, langs: &["yue"] },
    Pack { id: "ja", size_mb: 39, langs: &["ja"] },
    Pack { id: "ko", size_mb: 38, langs: &["ko"] },
    Pack { id: "vi", size_mb: 37, langs: &["vi"] },
    Pack { id: "th-lo", size_mb: 37, langs: &["th", "lo"] },
    Pack { id: "id-ms", size_mb: 31, langs: &["id", "ms"] },
    Pack { id: "my", size_mb: 36, langs: &["my"] },
    Pack { id: "en-km", size_mb: 30, langs: &["km"] },
    Pack { id: "tr-az", size_mb: 31, langs: &["tr", "az"] },
    Pack { id: "pl-cs-sk", size_mb: 32, langs: &["pl", "cs", "sk"] },
    Pack { id: "nl-sv-no-da-is-af", size_mb: 38, langs: &["nl", "sv", "no", "da", "is", "af"] },
    Pack { id: "hu-fi-et", size_mb: 38, langs: &["hu", "fi", "et"] },
    Pack { id: "lt-lv", size_mb: 37, langs: &["lt", "lv"] },
    Pack { id: "ro-sq", size_mb: 37, langs: &["ro", "sq"] },
    Pack { id: "bg-sr-hr-bs-sl-mk", size_mb: 37, langs: &["bg", "sr", "hr", "bs", "sl", "mk"] },
    Pack { id: "el", size_mb: 36, langs: &["el"] },
    Pack { id: "be", size_mb: 37, langs: &["be"] },
    Pack { id: "he", size_mb: 38, langs: &["he"] },
    Pack { id: "ka-hy", size_mb: 37, langs: &["ka", "hy"] },
    Pack { id: "uz", size_mb: 34, langs: &["uz"] },
    Pack { id: "kk-ky", size_mb: 38, langs: &["kk", "ky"] },
    Pack { id: "tg", size_mb: 37, langs: &["tg"] },
    Pack { id: "tk", size_mb: 37, langs: &["tk"] },
    Pack { id: "tt-ba", size_mb: 38, langs: &["tt", "ba"] },
    Pack { id: "mn", size_mb: 37, langs: &["mn"] },
    Pack { id: "am", size_mb: 37, langs: &["am"] },
];

/// Download id of a pack: "pack:hi-mr-ur". The base has none: it is the model.
pub fn pack_by_download_id(id: &str) -> Option<&'static Pack> {
    let id = id.strip_prefix("pack:")?;
    PACKS[1..].iter().find(|p| p.id == id)
}

/// Is this a language some pack has?
pub fn knows(lang: &str) -> bool {
    pack_for(lang).is_some()
}

const IDLE_TTL: Duration = crate::whisper::MODEL_IDLE_TTL;
/// Performance cores on the smallest Apple Silicon chips; more doesn't help.
const THREADS: usize = 4;

pub fn is_tinyasr(model: &str) -> bool {
    Path::new(model).parent().and_then(|p| p.file_name()).is_some_and(|d| d == DIR)
}

fn pack_for(lang: &str) -> Option<&'static Pack> {
    PACKS.iter().find(|p| p.langs.contains(&lang))
}

/// The languages to choose among: the pinned one, or those the user speaks whose pack
/// is installed. With none of theirs installed, the base pack's English.
fn candidates(requested: &str, allowed: &[String], installed: impl Fn(&Pack) -> bool) -> Result<Vec<String>, String> {
    let has = |l: &str| pack_for(l).is_some_and(&installed);
    if requested != "auto" && !requested.is_empty() {
        return if has(requested) {
            Ok(vec![requested.to_string()])
        } else {
            Err("Tiny Flow doesn't have that language yet. Add it in Language Model.".into())
        };
    }
    let mine: Vec<String> = allowed.iter().filter(|l| has(l)).cloned().collect();
    Ok(if mine.is_empty() { vec!["en".into()] } else { mine })
}

struct Loaded {
    dir: String,
    pack: &'static Pack,
    models: tinyasr::Models,
    lid: Option<tinyasr::lid::Model>,
    last_used: Instant,
}

static MODEL: Mutex<Option<Loaded>> = Mutex::new(None);
/// The pack used last, so preload warms the one most likely to be needed.
static LAST_PACK: Mutex<&'static Pack> = Mutex::new(&PACKS[0]);
static REAPER: Once = Once::new();

/// Free the model now (the user switched to or deleted another model).
pub fn unload() {
    *MODEL.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

fn spawn_reaper() {
    REAPER.call_once(|| {
        std::thread::Builder::new()
            .name("tinyasr-model-reaper".into())
            .spawn(|| loop {
                std::thread::sleep(crate::whisper::REAP_INTERVAL);
                // Never while the mic is open: that dictation is about to need it.
                if crate::audio::RECORDING.load(std::sync::atomic::Ordering::SeqCst) {
                    continue;
                }
                // try_lock: a dictation in progress holds the lock, and is not idle.
                if let Ok(mut m) = MODEL.try_lock() {
                    if m.as_ref().is_some_and(|l| l.last_used.elapsed() >= IDLE_TTL) {
                        *m = None;
                        drop(m);
                        crate::whisper::return_freed_memory();
                    }
                }
            })
            .ok();
    });
}

/// The pack used last, or the base if that one was deleted since.
fn last_pack(dir: &Path) -> &'static Pack {
    let p = *LAST_PACK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if dir.join(p.file()).exists() { p } else { &PACKS[0] }
}

fn load_pack(dir: &Path, pack: &Pack) -> Result<tinyasr::Models, String> {
    let mut models = tinyasr::Models::load_file(dir.join(pack.file()), dir.join(VAD))
        .map_err(|e| format!("Failed to load the speech model: {e}"))?;
    models.set_threads(THREADS);
    let para = dir.join(PARA);
    if para.exists() {
        // Only formatting: without it the text just comes out as one block.
        if let Err(e) = models.set_para_file(Some(&para)) {
            eprintln!("tinyasr: no paragraphs ({e})");
        }
    }
    Ok(models)
}

fn ensure_loaded(guard: &mut Option<Loaded>, dir: &Path, pack: &'static Pack) -> Result<(), String> {
    let dir_str = dir.to_string_lossy().to_string();
    match guard.as_mut() {
        Some(l) if l.dir == dir_str => {
            l.last_used = Instant::now();
            if l.pack.id != pack.id {
                l.models = load_pack(dir, pack)?;
                l.pack = pack;
            }
        }
        _ => {
            *guard = None;
            // Never hold two speech engines in memory at once.
            crate::whisper::invalidate_model_cache();
            crate::parakeet::unload();
            let models = load_pack(dir, pack)?;
            *guard = Some(Loaded { dir: dir_str, pack, models, lid: None, last_used: Instant::now() });
        }
    }
    Ok(())
}

fn load_lid(dir: &Path) -> Result<tinyasr::lid::Model, String> {
    let err = |e: String| format!("Failed to load the language detector: {e}");
    let mut lid = tinyasr::lid::Model::from_file(dir.join(LID)).map_err(|e| err(e.to_string()))?;
    let vad = std::fs::read(dir.join(VAD)).map_err(|e| err(e.to_string()))?;
    lid.set_vad(&vad).map_err(|e| err(e.to_string()))?;
    lid.set_threads(THREADS);
    Ok(lid)
}

/// Load the model now (the mic just opened), so it's ready when you stop talking.
pub fn preload(model_path: &str) -> Result<(), String> {
    spawn_reaper();
    let dir = Path::new(model_path).parent().ok_or("Bad model path")?;
    let pack = last_pack(dir);
    let mut guard = MODEL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    ensure_loaded(&mut guard, dir, pack)
}

/// Restart the idle clock (the mic just closed; transcription is next).
pub fn touch() {
    if let Ok(mut m) = MODEL.try_lock() {
        if let Some(l) = m.as_mut() {
            l.last_used = Instant::now();
        }
    }
}

/// Transcribe 16 kHz mono audio. Returns the text and the language it was heard in.
/// `prompt` is the dictionary ("Term, Term."), used as hints for the recognizer.
pub fn transcribe(
    model_path: &str,
    audio: &[f32],
    requested: &str,
    allowed: &[String],
    prompt: &str,
) -> Result<(String, String), String> {
    spawn_reaper();
    let dir = Path::new(model_path).parent().ok_or("Bad model path")?;
    let langs = candidates(requested, allowed, |p| dir.join(p.file()).exists())?;

    let mut guard = MODEL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut lang = langs[0].clone();
    if langs.len() > 1 {
        let pack = last_pack(dir);
        ensure_loaded(&mut guard, dir, pack)?;
        let loaded = guard.as_mut().unwrap();
        if loaded.lid.is_none() {
            loaded.lid = Some(load_lid(dir)?);
        }
        let codes: Vec<&str> = langs.iter().map(String::as_str).collect();
        match loaded.lid.as_ref().unwrap().detect(audio, &codes) {
            Some((l, p)) => {
                eprintln!("tinyasr: heard {l} ({:.0}%)", p * 100.0);
                lang = l;
            }
            None => return Ok((String::new(), lang)), // no speech
        }
    }

    let pack = pack_for(&lang).ok_or("Unknown language")?;
    ensure_loaded(&mut guard, dir, pack)?;
    *LAST_PACK.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = pack;
    let loaded = guard.as_mut().unwrap();

    let started = Instant::now();
    let mut words: Vec<tinyasr::Word> = Vec::new();
    {
        let mut t = tinyasr::Transcription::new(&loaded.models, &lang, tinyasr::DEFAULT_BEAM)?;
        let terms: Vec<&str> =
            prompt.trim_end_matches('.').split(", ").map(str::trim).filter(|s| !s.is_empty()).collect();
        t.set_context_phrases(&terms, tinyasr::DEFAULT_CONTEXT_SCORE);
        t.push(audio);
        t.finish();
        words.extend(t.by_ref().flatten());
    }
    loaded.last_used = Instant::now();
    eprintln!("tinyasr: {:.1} s of audio in {:?}", audio.len() as f32 / 16_000.0, started.elapsed());
    Ok((join(&words), lang))
}

fn join(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for w in words {
        if !out.is_empty() && !w.join && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_installed_languages_are_considered() {
        let all = |_: &Pack| true;
        let base_and_hindi = |p: &Pack| ["en-es-it-pt", "hi-mr-ur"].contains(&p.id);
        assert_eq!(candidates("auto", &v(&["en", "hi", "xx", "te"]), all).unwrap(), v(&["en", "hi", "te"]));
        assert_eq!(candidates("auto", &v(&["en", "hi", "te"]), base_and_hindi).unwrap(), v(&["en", "hi"]));
        assert_eq!(candidates("hi", &v(&["en"]), base_and_hindi).unwrap(), v(&["hi"]));
        // Nothing of theirs installed: the base's English.
        assert_eq!(candidates("auto", &v(&["te"]), base_and_hindi).unwrap(), v(&["en"]));
        // A pinned language without its pack is advice, not a failure.
        assert!(crate::whisper::is_language_hint(&candidates("te", &v(&["te"]), base_and_hindi).unwrap_err()));
    }

    #[test]
    fn packs_are_well_formed() {
        assert_eq!(PACKS[0].file(), MAIN);
        let mut seen = std::collections::HashSet::new();
        for l in PACKS.iter().flat_map(|p| p.langs) {
            assert!(seen.insert(l), "{l} is in two packs");
        }
        assert!(pack_by_download_id("pack:hi-mr-ur").is_some());
        assert!(pack_by_download_id("pack:en-es-it-pt").is_none(), "the base can't be deleted on its own");
        assert!(pack_by_download_id("pack:../x").is_none());
    }

    #[test]
    fn paragraph_breaks_get_no_stray_spaces() {
        let w = |text: &str, join| tinyasr::Word { text: text.into(), start: 0.0, end: 0.0, join };
        assert_eq!(join(&[w("One.", false), w("\n\n", true), w("Two", false), w("three.", false)]), "One.\n\nTwo three.");
    }

    #[test]
    fn engine_is_recognized_by_its_folder() {
        assert!(is_tinyasr("/x/models/tinyasr/en-es-it-pt.tzf"));
        assert!(!is_tinyasr("/x/tinyasr/models/ggml-small.en-q5_1.bin"));
        assert!(!is_tinyasr("/x/models/parakeet-tdt-0.6b-v2/encoder-model.onnx"));
    }

    /// Real run: TINYASR_DIR=<unzipped models> TINYASR_WAVS=<folder of 16 kHz mono wavs>
    /// cargo test --lib tinyasr_real -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tinyasr_real() {
        let dir = std::env::var("TINYASR_DIR").unwrap();
        let main = format!("{dir}/{MAIN}");
        let mut wavs: Vec<_> =
            std::fs::read_dir(std::env::var("TINYASR_WAVS").unwrap()).unwrap().flatten().map(|e| e.path()).collect();
        wavs.sort();
        for w in wavs.iter().filter(|p| p.extension().is_some_and(|e| e == "wav")) {
            let b = std::fs::read(w).unwrap();
            let at = b.windows(4).position(|x| x == b"data").unwrap() + 8;
            let pcm: Vec<f32> =
                b[at..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
            let t = Instant::now();
            let r = transcribe(&main, &pcm, "auto", &v(&["en", "hi", "te", "kn"]), "");
            println!("{:?} [{:?}] {:?}", w.file_name().unwrap(), t.elapsed(), r);
        }
    }
}
