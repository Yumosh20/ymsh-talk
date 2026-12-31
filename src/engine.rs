//! Spracherkennung mit whisper.cpp: Pausen finden, Sprache je Abschnitt wählen, transkribieren.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use whisper_rs::{
    get_lang_id, FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
    WhisperVadContext, WhisperVadContextParams, WhisperVadParams,
};

pub const RATE: usize = 16_000;
const ALLOWED: [&str; 3] = ["de", "tr", "en"];
/// Kleines, schnelles Modell für die Live-Vorschau neben einem großen Modell.
pub const PREVIEW: &str = "large-v3-turbo-q5_0";
const VAD_FILE: &str = "ggml-silero-v5.1.2.bin";
const GHOSTS: [&str; 5] = ["sous-titrage", "amara.org", "vielen dank fürs zuschauen", "untertitel der", "thanks for watching"];

/// Bricht den laufenden Live-Durchlauf ab, damit das Fertigstellen nicht darauf wartet.
pub static STOP_LIVE: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn stop_requested(_: *mut std::ffi::c_void) -> bool {
    STOP_LIVE.load(Ordering::Relaxed)
}

/// Rechenzeit je Schritt, für das Zeitprotokoll.
#[derive(Default, Clone, Copy)]
pub struct Times {
    pub vad: Duration,
    pub detect: Duration,
    pub run: Duration,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Quality {
    /// Vorschau: abbrechbar, mit dem Vorschaumodell, wenn eines geladen ist.
    Live,
    /// Ende beim Stoppen: einfach gerechnet, aber mit dem gewählten Modell.
    Tail,
    /// Festschreiben während der Aufnahme.
    Final,
}

pub struct Engine {
    state: WhisperState,
    preview: Option<WhisperState>,
    /// Sprache des offenen Endes: (Beginn in der Aufnahme, Sprache).
    heard_lang: Option<(usize, &'static str)>,
    vad: WhisperVadContext,
    pub model: String,
    /// Bis hierhin ist die laufende Aufnahme festgeschrieben.
    done: usize,
    text: String,
    /// Zuletzt erkannte Sprache der laufenden Aufnahme.
    last_lang: &'static str,
    pub times: Times,
    /// Angezeigter Text des offenen Endes und wie weit die Aufnahme dabei gehört wurde.
    open: String,
    covered: usize,
    /// Zu welcher Aufnahme der Stand gehört.
    session: u64,
}

pub fn models_dir() -> PathBuf {
    // Dieselbe Variable liest ymshNokta.
    if let Some(dir) = std::env::var_os("YUMOSH_TALK_MODELLE") {
        return dir.into();
    }
    dirs::data_local_dir().unwrap_or_default().join("YumoshTalk").join("models")
}

/// Zweiter Modellordner auf einem anderen Laufwerk. Er zählt nur, wenn es ihn schon gibt.
fn extra_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(if cfg!(windows) { r"D:\yumosh-modelle\whisper" } else { return None });
    (std::env::var_os("YUMOSH_TALK_MODELLE").is_none() && dir.is_dir()).then_some(dir)
}

/// Wohin zusätzliche Modelle geladen werden.
pub fn extra_target() -> PathBuf {
    extra_dir().unwrap_or_else(models_dir)
}

/// Alle vorhandenen Whisper-Modelle, ohne Präfix "ggml-" und Endung.
pub fn list_models() -> Vec<String> {
    let mut v: Vec<String> = [Some(models_dir()), extra_dir()]
        .into_iter()
        .flatten()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let n = n.strip_prefix("ggml-")?.strip_suffix(".bin")?.to_string();
            (!n.starts_with("silero")).then_some(n)
        })
        .collect();
    v.sort_by_key(|n| (!n.contains("turbo"), n.clone()));
    v.dedup();
    v
}

fn model_path(name: &str) -> PathBuf {
    let file = format!("ggml-{name}.bin");
    let main = models_dir().join(&file);
    match extra_dir().map(|d| d.join(&file)) {
        Some(other) if !main.is_file() && other.is_file() => other,
        _ => main,
    }
}

/// Lädt ein Modell auf die Grafikkarte.
pub fn open_model(name: &str) -> Result<WhisperState, String> {
    let mut params = WhisperContextParameters::default();
    // Rechnet dasselbe, nur schneller.
    params.flash_attn(true);
    let ctx = WhisperContext::new_with_params(model_path(name), params)
        .map_err(|e| format!("Modell {name} ließ sich nicht laden: {e}"))?;
    ctx.create_state().map_err(|e| format!("Whisper-Start fehlgeschlagen: {e}"))
}

/// Turbo braucht die Strahlsuche für gute Ergebnisse; large-v3 ist ohne sie gemessen gleich gut und viel schneller.
fn beam(model: &str) -> i32 {
    if model.contains("turbo") { 5 } else { 1 }
}

/// Ob zu diesem Modell ein kleineres für die Vorschau gehört.
pub fn wants_preview(model: &str) -> bool {
    !model.contains("turbo")
}

/// Gleichanteil entfernen, leise Aufnahmen anheben, Stille verwerfen.
fn normalize(pcm: &[f32]) -> Option<Vec<f32>> {
    if pcm.is_empty() {
        return None;
    }
    let mean = pcm.iter().sum::<f32>() / pcm.len() as f32;
    let mut out: Vec<f32> = pcm.iter().map(|v| v - mean).collect();
    let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
    let rms = (out.iter().map(|v| v * v).sum::<f32>() / out.len() as f32).sqrt();
    if peak < 0.012 || rms < 0.0018 {
        return None;
    }
    if peak < 0.45 {
        let gain = (0.55 / peak).min(8.0);
        out.iter_mut().for_each(|v| *v = (*v * gain).clamp(-1.0, 1.0));
    }
    Some(out)
}

/// Fasst Sprachabschnitte zusammen, solange die Pause kurz und das Stück nicht zu lang ist.
fn merge(spans: &[(usize, usize)], max_gap: usize, max_len: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &(a, b) in spans {
        match out.last_mut() {
            Some(last) if a.saturating_sub(last.1) <= max_gap && b - last.0 <= max_len => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

impl Engine {
    pub fn load(model: &str) -> Result<Self, String> {
        let available = list_models();
        let name = if available.iter().any(|m| m == model) {
            model.to_string()
        } else {
            available.first().cloned().ok_or_else(|| format!("Kein Modell in {}", models_dir().display()))?
        };
        let state = open_model(&name)?;
        let vad_path = models_dir().join(VAD_FILE);
        if !vad_path.is_file() {
            return Err(format!("Pausenerkennung fehlt: {}", vad_path.display()));
        }
        let vad = new_vad(&vad_path)?;
        let mut engine = Engine { state, preview: None, heard_lang: None, vad, model: name, done: 0, text: String::new(), last_lang: "", times: Times::default(), open: String::new(), covered: 0, session: 0 };
        // Einmal aufwärmen, damit die erste echte Aufnahme nicht wartet.
        engine.warm_up();
        Ok(engine)
    }

    fn warm_up(&mut self) {
        let _ = self.run(&vec![0.0; RATE + RATE / 10], "de", Quality::Live);
    }

    pub fn has_preview(&self) -> bool {
        self.preview.is_some()
    }

    pub fn set_preview(&mut self, state: Option<WhisperState>) {
        self.preview = state;
        self.warm_up();
    }

    /// Vor jeder Aufnahme.
    pub fn reset_live(&mut self, session: u64) {
        self.session = session;
        self.done = 0;
        self.text.clear();
        self.last_lang = "";
        self.open.clear();
        self.covered = 0;
        self.heard_lang = None;
        STOP_LIVE.store(false, Ordering::Relaxed);
    }

    /// Live-Anzeige: Was bis zu einer Sprechpause reicht, wird festgeschrieben; neu gerechnet
    /// wird nur das offene Ende.
    pub fn live(&mut self, session: u64, pcm: &[i16], lang: &str) -> Result<String, String> {
        // Ein abgebrochenes Diktat wird im Hintergrund noch zu Ende gerechnet und darf den Stand
        // der neuen Aufnahme nicht hinterlassen.
        if self.session != session {
            self.reset_live(session);
        }
        let tail = &pcm[self.done.min(pcm.len())..];
        let spans = self.speech(tail)?;
        if let Some(cut) = cut_point(tail, &spans) {
            // Festgeschrieben wird gründlich und nur einmal; danach ändert sich dieser Text nie mehr.
            let part = self.pass(&tail[..cut], self.done, &clip(&spans, cut), lang, Quality::Final)?;
            append(&mut self.text, &part);
            self.done += cut;
        }
        let rest = &pcm[self.done.min(pcm.len())..];
        // Ohne Schnitt ist der Rest derselbe Ton: die Pausen nicht zweimal suchen.
        let spans = if rest.len() == tail.len() { spans } else { self.speech(rest)? };
        let open = self.pass(rest, self.done, &spans, lang, Quality::Live)?;
        let mut all = self.text.clone();
        append(&mut all, &open);
        self.open = open;
        self.covered = pcm.len();
        Ok(all)
    }

    /// Fertigstellen: Was schon angezeigt wurde, bleibt stehen. Gerechnet wird nur, was nach dem
    /// letzten Live-Durchlauf noch gesprochen wurde, deshalb hängt die Wartezeit nicht an der
    /// Länge der Aufnahme.
    pub fn finish(&mut self, session: u64, pcm: &[i16], lang: &str) -> Result<String, String> {
        if self.session != session {
            self.reset_live(session);
        }
        STOP_LIVE.store(false, Ordering::Relaxed);
        self.times = Times::default();
        let tail = &pcm[self.done.min(pcm.len())..];
        let spans = self.speech(tail)?;
        let heard = self.covered.saturating_sub(self.done);
        // Text aus dem Vorschaumodell wird nie ausgeliefert.
        let nothing_new = self.preview.is_none() && heard > 0 && spans.last().map_or(true, |s| s.1 <= heard + RATE / 5);
        let open = if nothing_new { self.open.clone() } else { self.pass(tail, self.done, &spans, lang, Quality::Tail)? };
        let mut all = self.text.clone();
        append(&mut all, &open);
        Ok(all)
    }

    /// Abschnitte mit Sprache als (Anfang, Ende) in Abtastwerten.
    fn speech(&mut self, pcm: &[i16]) -> Result<Vec<(usize, usize)>, String> {
        let floats: Vec<f32> = pcm.iter().map(|&v| v as f32 / 32768.0).collect();
        let Some(norm) = normalize(&floats) else { return Ok(Vec::new()) };
        let mut vp = WhisperVadParams::new();
        vp.set_threshold(0.5);
        vp.set_min_speech_duration(170);
        vp.set_min_silence_duration(220);
        vp.set_speech_pad(180);
        let t = Instant::now();
        let spans = self
            .vad
            .segments_from_samples(vp, &norm)
            .map_err(|e| format!("Pausenerkennung: {e}"))?
            .map(|s| {
                // Zeitmarken kommen in Hundertstelsekunden.
                let a = ((s.start * RATE as f32 / 100.0) as usize).min(norm.len());
                let b = ((s.end * RATE as f32 / 100.0) as usize).min(norm.len());
                (a, b)
            })
            .filter(|(a, b)| b > a)
            .collect();
        self.times.vad += t.elapsed();
        Ok(spans)
    }

    fn pass(&mut self, pcm: &[i16], offset: usize, spans: &[(usize, usize)], lang: &str, quality: Quality) -> Result<String, String> {
        let auto = lang == "auto";
        // Bei "Automatisch" kürzere Stücke, damit ein Sprachwechsel nach einer Pause erkannt wird.
        let chunks = if auto { merge(spans, RATE * 6 / 10, RATE * 20) } else { merge(spans, RATE, RATE * 28) };
        // Erst je Abschnitt die Sprache bestimmen ...
        let mut parts: Vec<(usize, usize, String)> = Vec::new();
        for (a, b) in chunks {
            if b - a < RATE * 22 / 100 {
                continue;
            }
            let language = if auto {
                // Das offene Ende wächst Durchlauf für Durchlauf: seine Sprache nur einmal bestimmen,
                // sobald genug gehört ist. Beim Festschreiben wird immer neu bestimmt.
                match self.heard_lang.filter(|h| quality != Quality::Final && h.0 == offset + a) {
                    Some((_, known)) => self.last_lang = known,
                    None => {
                        let Some(chunk) = prepare(&pcm[a..b]) else { continue };
                        let (found, share) = self.detect(&chunk, quality)?;
                        // Kurze Einwürfe wechseln die Sprache nur, wenn die Erkennung eindeutig ist.
                        let unsure = b - a < RATE * 2 && share < 0.85 && !self.last_lang.is_empty();
                        self.last_lang = if unsure { self.last_lang } else { found };
                        if b - a >= RATE * 3 {
                            self.heard_lang = Some((offset + a, self.last_lang));
                        }
                    }
                }
                self.last_lang.to_string()
            } else {
                lang.to_string()
            };
            // ... und gleichsprachige Nachbarn wieder zusammenlegen: Am Stück stimmen
            // Satzzeichen und Großschreibung deutlich besser.
            match parts.last_mut() {
                Some(last) if last.2 == language && a - last.1 <= RATE * 2 && b - last.0 <= RATE * 28 => last.1 = b,
                _ => parts.push((a, b, language)),
            }
        }
        let mut text = String::new();
        for (a, b, language) in parts {
            if quality == Quality::Live && STOP_LIVE.load(Ordering::Relaxed) {
                return Err("Live abgebrochen".into());
            }
            let Some(chunk) = prepare(&pcm[a..b]) else { continue };
            // Bewusst ohne vorherigen Text als Vorspann: gemessen kostet das Satzzeichen und
            // verleitet bei einem Sprachwechsel zum Übersetzen.
            let part = self.run(&chunk, &language, quality)?;
            append(&mut text, &part);
        }
        Ok(text)
    }

    /// Wahrscheinlichste der drei erlaubten Sprachen und ihr Anteil unter den dreien.
    fn state_for(&mut self, quality: Quality) -> &mut WhisperState {
        match &mut self.preview {
            Some(small) if quality == Quality::Live => small,
            _ => &mut self.state,
        }
    }

    fn detect(&mut self, chunk: &[f32], quality: Quality) -> Result<(&'static str, f32), String> {
        let threads = threads();
        let t = Instant::now();
        let state = self.state_for(quality);
        state.pcm_to_mel(chunk, threads).map_err(|e| e.to_string())?;
        let (_, probs) = state.lang_detect(0, threads).map_err(|e| e.to_string())?;
        self.times.detect += t.elapsed();
        let score = |l: &str| get_lang_id(l).and_then(|i| probs.get(i as usize).copied()).unwrap_or(0.0);
        let best = ALLOWED.iter().copied().max_by(|a, b| score(a).total_cmp(&score(b))).unwrap_or("de");
        let total: f32 = ALLOWED.iter().map(|l| score(l)).sum();
        Ok((best, score(best) / total.max(f32::EPSILON)))
    }

    fn run(&mut self, chunk: &[f32], language: &str, quality: Quality) -> Result<String, String> {
        let strategy = match (quality, beam(&self.model)) {
            (Quality::Final, size) if size > 1 => SamplingStrategy::BeamSearch { beam_size: size, patience: -1.0 },
            _ => SamplingStrategy::Greedy { best_of: 1 },
        };
        let mut p = FullParams::new(strategy);
        p.set_n_threads(threads() as i32);
        p.set_language(Some(language));
        p.set_translate(false);
        p.set_no_context(true);
        p.set_no_timestamps(true);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_print_special(false);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_timestamps(false);
        if quality == Quality::Live {
            // SAFETY: die Funktion liest nur das globale Flag und braucht keine Daten.
            unsafe { p.set_abort_callback(Some(stop_requested)) };
        }
        let t = Instant::now();
        let state = self.state_for(quality);
        state.full(p, chunk).map_err(|e| format!("Whisper: {e}"))?;
        let spent = t.elapsed();
        self.times.run += spent;
        let state = self.state_for(quality);
        let mut text = String::new();
        for i in 0..state.full_n_segments() {
            let Some(seg) = state.get_segment(i) else { continue };
            let s = seg.to_str_lossy().map_err(|e| e.to_string())?;
            let low = s.to_lowercase();
            if !GHOSTS.iter().any(|g| low.contains(g)) {
                text.push_str(&s);
            }
        }
        Ok(text.trim().to_string())
    }
}

/// Abschnitt für Whisper: Pegel angleichen, mindestens eine Sekunde lang.
fn prepare(pcm: &[i16]) -> Option<Vec<f32>> {
    let floats: Vec<f32> = pcm.iter().map(|&v| v as f32 / 32768.0).collect();
    let mut chunk = normalize(&floats)?;
    chunk.resize(chunk.len().max(RATE + RATE / 10), 0.0);
    Some(chunk)
}

/// Die Abschnitte vor der Schnittstelle.
fn clip(spans: &[(usize, usize)], cut: usize) -> Vec<(usize, usize)> {
    spans.iter().filter(|s| s.0 < cut).map(|&(a, b)| (a, b.min(cut))).collect()
}

fn append(text: &mut String, part: &str) {
    if part.is_empty() {
        return;
    }
    if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(part);
}

/// Wo die offene Aufnahme festgeschrieben werden kann: an der letzten Sprechpause, bei langem
/// Reden ohne Pause an der leisesten Stelle kurz vor dem Ende.
fn cut_point(pcm: &[i16], spans: &[(usize, usize)]) -> Option<usize> {
    if let Some(&(start, end)) = spans.last() {
        if pcm.len() > end + RATE * 7 / 10 {
            return Some(end);
        }
        if spans.len() > 1 {
            let previous = spans[spans.len() - 2].1;
            // Mitten im Reden erst festschreiben, wenn genug beisammen ist: jedes Festschreiben hält die
            // Vorschau an.
            if previous >= RATE * 8 && start > previous + RATE * 35 / 100 {
                return Some((previous + start) / 2);
            }
        }
    }
    if pcm.len() <= RATE * 12 {
        return None;
    }
    let frame = RATE / 10;
    (pcm.len() - RATE * 4..pcm.len() - RATE)
        .step_by(frame)
        .min_by_key(|&i| pcm[i..i + frame].iter().map(|&v| (v as i64).pow(2)).sum::<i64>())
        .map(|i| i + frame / 2)
}

fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get().min(8)).unwrap_or(4)
}

fn new_vad(path: &Path) -> Result<WhisperVadContext, String> {
    let mut p = WhisperVadContextParams::new();
    p.set_n_threads(4);
    p.set_use_gpu(false);
    WhisperVadContext::new(&path.to_string_lossy(), p).map_err(|e| format!("Pausenerkennung: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_respects_gap_and_length() {
        let spans = [(0, 10), (12, 20), (100, 110), (111, 300)];
        assert_eq!(merge(&spans, 5, 150), vec![(0, 20), (100, 110), (111, 300)]);
    }

    #[test]
    fn cut_at_last_pause_or_quietest_spot() {
        let short = vec![1000i16; RATE * 5];
        assert_eq!(cut_point(&short, &[(0, RATE * 5)]), None);
        assert_eq!(cut_point(&short, &[(0, RATE), (RATE * 2, RATE * 5)]), None);
        assert_eq!(cut_point(&short, &[(0, RATE * 3)]), Some(RATE * 3));
        let talking = vec![1000i16; RATE * 11];
        assert_eq!(cut_point(&talking, &[(0, RATE * 9), (RATE * 10, RATE * 11)]), Some(RATE * 19 / 2));
        let mut long = vec![1000i16; RATE * 14];
        long[RATE * 12..RATE * 12 + RATE / 10].fill(0);
        assert_eq!(cut_point(&long, &[(0, RATE * 14)]), Some(RATE * 12 + RATE / 20));
    }

    #[test]
    fn silence_is_rejected() {
        assert!(normalize(&[0.0; 1600]).is_none());
    }
}
