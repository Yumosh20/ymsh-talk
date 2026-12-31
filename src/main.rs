#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod cancel;
mod download;
mod engine;
mod fix;
mod glass;
mod history;
mod mail;
mod place;
mod text;
mod update;
mod warn;
mod settings;
mod zugriff;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use enigo::{Direction, Enigo, Key, Keyboard};
use serde_json::{json, Value};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use engine::{Engine, RATE};
use settings::Settings;

#[derive(Default)]
struct Session {
    recording: bool,
    processing: bool,
    status: String,
    error: String,
    live: String,
    done_at: Option<Instant>,
    cancelled: bool,
    /// Das Ergebnis wird gerade ausgeliefert, Abbrechen käme zu spät.
    committed: bool,
    /// Seit wann der Auslöser gehalten wird.
    press: Option<Instant>,
    started_at: Option<Instant>,
    /// Während der Aufnahme kommt kein Signal an.
    no_signal: bool,
}

struct App {
    cfg: Mutex<Settings>,
    session: Mutex<Session>,
    engine: Mutex<Option<Engine>>,
    engine_info: Mutex<String>,
    mic: audio::Mic,
    /// Zählt Aufnahmen, damit alte Live-Durchläufe nichts überschreiben.
    run: AtomicU64,
    detecting: AtomicBool,
    /// Die laufende Aufnahme wird als E-Mail ausformuliert.
    mail: AtomicBool,
    /// Die laufende Aufnahme wird von Versprechern bereinigt (dritte Taste).
    fix: AtomicBool,
    last_cancel: Mutex<Option<Instant>>,
    /// Die Tasten werden gerade neu belegt.
    capturing: AtomicBool,
    /// Alle Tasten wurden abgemeldet, auch die Abbrechen-Taste.
    keys_reset: AtomicBool,
    /// Abgebrochene Aufnahmen: ihr Ergebnis geht nur noch in den Verlauf.
    dropped: Mutex<std::collections::HashSet<u64>>,
    /// Zählt Verlaufseinträge, damit das Fenster sie nachlädt.
    entries: AtomicU64,
}

type Shared = Arc<App>;

impl App {
    fn cfg(&self) -> Settings {
        self.cfg.lock().unwrap().clone()
    }

    fn fail(&self, status: &str, error: String) {
        eprintln!("{error}");
        let mut s = self.session.lock().unwrap();
        s.status = status.into();
        s.error = error;
        s.processing = false;
        s.recording = false;
        s.done_at = Some(Instant::now());
    }

    fn snapshot(&self) -> Value {
        let cfg = self.cfg();
        let info = self.engine_info.lock().unwrap().clone();
        let levels = self.mic.buffer.lock().unwrap().levels.clone();
        let s = self.session.lock().unwrap();
        let hold = s.press.and_then(|t| cancel::progress(t.elapsed()));
        let status = if hold.is_some() {
            "Halten bricht ab …"
        } else if s.no_signal {
            "Kein Mikrofonsignal"
        } else {
            s.status.as_str()
        };
        json!({
            "recording": s.recording, "processing": s.processing,
            "status": if status.is_empty() { "Bereit" } else { status }, "hold": hold, "cancelled": s.cancelled,
            "entries": self.entries.load(Ordering::SeqCst), "noSignal": s.no_signal,
            "error": s.error, "text": s.live, "levels": levels, "cfg": cfg, "engine": info,
        })
    }
}

/// Holt fehlende Modelle, immer nur ein Download auf einmal. Die Erkennung bleibt dabei unbelegt,
/// damit kein Diktat auf den Download wartet.
fn fetch_models(app: &Shared) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = engine::models_dir();
    let wanted = download::missing(&dir, !engine::list_models().is_empty());
    let total: u64 = wanted.iter().map(|m| m.size).sum();
    let mut before = 0;
    for m in wanted {
        download::fetch(m, &dir, &mut |have| {
            let done = before + have;
            *app.engine_info.lock().unwrap() =
                format!("Sprachmodell lädt: {} % von {:.1} GB", done * 100 / total.max(1), total as f64 / 1e9);
        })?;
        before += m.size;
    }
    Ok(())
}

fn models_missing() -> bool {
    !download::missing(&engine::models_dir(), !engine::list_models().is_empty()).is_empty()
}

fn load_engine(app: &Shared) {
    if models_missing() {
        app.session.lock().unwrap().error.clear();
        if let Err(e) = fetch_models(app) {
            *app.engine_info.lock().unwrap() = "Modell fehlt".into();
            app.fail("Modell-Fehler", e);
            return;
        }
    }
    load_main(app);
    load_preview(app);
}

fn load_main(app: &Shared) {
    let want = app.cfg().model;
    let mut slot = app.engine.lock().unwrap();
    if slot.as_ref().is_some_and(|e| e.model == want) {
        return;
    }
    *app.engine_info.lock().unwrap() = "Wird geladen …".into();
    *slot = None;
    match Engine::load(&want) {
        Ok(e) => {
            *app.engine_info.lock().unwrap() = "bereit · lokal".into();
            *slot = Some(e);
        }
        Err(e) => {
            *app.engine_info.lock().unwrap() = "Fehler".into();
            app.fail("Modell-Fehler", e);
        }
    }
}

/// Das kleine Vorschaumodell kommt dazu, ohne dass ein Diktat darauf wartet: erst laden, dann einhängen.
fn load_preview(app: &Shared) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let wanted = || {
        let cfg = app.cfg();
        let slot = app.engine.lock().unwrap();
        slot.as_ref().map(|e| (cfg.quick_preview && engine::wants_preview(&e.model), e.has_preview()))
    };
    let Some((want, has)) = wanted() else { return };
    if want == has {
        return;
    }
    let mut small = None;
    if want {
        if !engine::list_models().iter().any(|m| m == engine::PREVIEW) {
            let size = download::PREVIEW.size;
            let fetched = download::fetch(&download::PREVIEW, &engine::extra_target(), &mut |have| {
                *app.engine_info.lock().unwrap() = format!("bereit · Vorschaumodell lädt: {} %", have * 100 / size);
            });
            *app.engine_info.lock().unwrap() = "bereit · lokal".into();
            if let Err(e) = fetched {
                // Ohne Vorschaumodell rechnet das große auch die Vorschau, nur langsamer.
                return append_log(&format!("Vorschaumodell: {e}"));
            }
        }
        match engine::open_model(engine::PREVIEW) {
            Ok(s) => small = Some(s),
            Err(e) => return append_log(&e),
        }
    }
    // Inzwischen kann umgestellt worden sein.
    if wanted().is_some_and(|(want_now, _)| want_now == want) {
        if let Some(e) = app.engine.lock().unwrap().as_mut() {
            e.set_preview(small);
        }
    }
}

fn transcribe(app: &Shared, run: u64, pcm: &[i16], live: bool) -> Result<String, String> {
    let cfg = app.cfg();
    let mut slot = app.engine.lock().unwrap();
    let text = match slot.as_mut() {
        Some(e) if live => e.live(run, pcm, &cfg.lang),
        Some(e) => e.finish(run, pcm, &cfg.lang),
        None => Err("Spracherkennung ist nicht geladen".into()),
    }?;
    Ok(text::polish(&text, cfg.fillers, cfg.punct_space, cfg.capitals, &cfg.words))
}

fn start_recording(app: &Shared) {
    // Ohne Modell wird nicht aufgenommen; der Druck stößt den Download wieder an.
    if models_missing() {
        app.fail("Modell fehlt", "Das Sprachmodell wird gerade einmalig geladen. Fortschritt im Fenster von ymshTalk.".into());
        let app = app.clone();
        std::thread::spawn(move || load_engine(&app));
        return;
    }
    {
        let mut s = app.session.lock().unwrap();
        // Während das vorige Diktat noch verarbeitet wird, darf das nächste schon beginnen:
        // sonst verschwindet der Druck, und der folgende startet, statt zu stoppen.
        if s.recording || app.detecting.load(Ordering::SeqCst) {
            return;
        }
        let fixing = app.fix.load(Ordering::SeqCst) || app.cfg().fix;
        if fixing {
            std::thread::spawn(fix::preload);
        }
        let status = if fixing { "Hört zu · Korrektur …" } else { "Hört zu …" };
        *s = Session { recording: true, status: status.into(), started_at: Some(Instant::now()), ..Default::default() };
    }
    let run = app.run.fetch_add(1, Ordering::SeqCst) + 1;
    {
        app.mic.buffer.lock().unwrap().start();
    }
    if let Err(e) = app.mic.open(&app.cfg().mic) {
        app.mic.buffer.lock().unwrap().recording = false;
        app.fail("Mikrofon-Fehler", e);
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || live_loop(app, run));
}

fn live_loop(app: Shared, run: u64) {
    let mut seen = 0;
    let mut pause = Duration::ZERO;
    let current = |app: &Shared| app.run.load(Ordering::SeqCst) == run && app.session.lock().unwrap().recording;
    while current(&app) {
        // Nach jedem Durchlauf so lange warten, wie er gedauert hat: die Grafikkarte bleibt
        // mindestens zur Hälfte frei, sonst ruckelt während der Aufnahme alles.
        std::thread::sleep(Duration::from_millis(40).max(pause));
        let pcm = app.mic.buffer.lock().unwrap().samples.clone();
        if pcm.len() < RATE * 45 / 100 || pcm.len() < seen + RATE * 3 / 20 {
            continue;
        }
        seen = pcm.len();
        let started = Instant::now();
        let result = transcribe(&app, run, &pcm, true);
        pause = started.elapsed().min(Duration::from_millis(900));
        if std::env::var_os("YT_SIM").is_some() {
            append_log(&format!("Durchlauf {:.2} s bei {:.1} s Ton", started.elapsed().as_secs_f32(), pcm.len() as f32 / RATE as f32));
        }
        match result {
            Ok(text) if current(&app) && !text.is_empty() => {
                let mut s = app.session.lock().unwrap();
                if s.recording {
                    s.live = text;
                }
            }
            Ok(_) => {}
            Err(e) if current(&app) => eprintln!("{e}"),
            Err(_) => {}
        }
    }
}

/// Eine Zeile je Aufnahme, damit langsames Fertigstellen nachvollziehbar ist.
fn log_times(app: &Shared, samples: usize, total: Duration) {
    let Some(t) = app.engine.lock().unwrap().as_ref().map(|e| e.times) else { return };
    let used = t.vad + t.detect + t.run;
    append_log(&format!(
        "{:.1} s Ton: fertig nach {:.2} s (Warten {:.2}, Pausen {:.2}, Sprache {:.2}, Text {:.2})",
        samples as f32 / RATE as f32,
        total.as_secs_f32(),
        total.saturating_sub(used).as_secs_f32(),
        t.vad.as_secs_f32(),
        t.detect.as_secs_f32(),
        t.run.as_secs_f32(),
    ));
}

fn append_log(line: &str) {
    let Some(path) = Some(settings::dir().join("zeiten.log")) else { return };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{line}");
    }
}

/// Wie flüssig das Overlay während einer Aufnahme lief.
#[tauri::command]
fn frames(count: u32, slow: u32, worst: f64) {
    append_log(&format!("Anzeige: {count} Bilder, {slow} Aussetzer über 50 ms, längster {worst:.0} ms"));
}

fn stop_recording(app: &Shared, handle: &AppHandle) {
    {
        let mut s = app.session.lock().unwrap();
        if !s.recording {
            return;
        }
        engine::STOP_LIVE.store(true, Ordering::SeqCst);
        s.recording = false;
        s.processing = true;
        s.press = None;
        s.status = "Transkribiere …".into();
    }
    let run = app.run.load(Ordering::SeqCst);
    let mail = app.mail.swap(false, Ordering::SeqCst);
    let fixing = app.fix.swap(false, Ordering::SeqCst) || app.cfg().fix;
    let started = app.session.lock().unwrap().started_at;
    let (pcm, first, peak) = {
        let mut b = app.mic.buffer.lock().unwrap();
        b.recording = false;
        let first = b.first_at.zip(started).map(|(f, s)| f.saturating_duration_since(s).as_secs_f32());
        (std::mem::take(&mut b.samples), first, b.peak)
    };
    // Damit sich "nichts aufgenommen" später nachvollziehen lässt.
    append_log(&format!(
        "Aufnahme {:.1} s lang, {:.1} s Ton, erster Ton nach {}, Spitze {peak}",
        started.map_or(0.0, |t| t.elapsed().as_secs_f32()),
        pcm.len() as f32 / RATE as f32,
        first.map_or("nie".into(), |f| format!("{f:.2} s")),
    ));
    let app = app.clone();
    let handle = handle.clone();
    std::thread::spawn(move || finish(app, handle, pcm, run, mail, fixing));
}

/// Bricht Aufnahme und Verarbeitung ab: nichts wird kopiert oder eingefügt. Das Gesprochene
/// wird im Hintergrund zu Ende erkannt und nur im Verlauf abgelegt.
fn cancel_dictation(app: &Shared, handle: &AppHandle) {
    let (run, was_recording) = {
        let mut s = app.session.lock().unwrap();
        if !(s.recording || s.processing) || s.committed {
            return;
        }
        let run = app.run.load(Ordering::SeqCst);
        app.dropped.lock().unwrap().insert(run);
        engine::STOP_LIVE.store(true, Ordering::SeqCst);
        let was_recording = s.recording;
        *s = Session { status: "Abgebrochen".into(), cancelled: true, done_at: Some(Instant::now()), ..Default::default() };
        (run, was_recording)
    };
    if was_recording {
        let pcm = {
            let mut b = app.mic.buffer.lock().unwrap();
            b.recording = false;
            std::mem::take(&mut b.samples)
        };
        let (app, handle) = (app.clone(), handle.clone());
        std::thread::spawn(move || finish(app, handle, pcm, run, false, false));
    }
}

fn finish(app: Shared, handle: AppHandle, pcm: Vec<i16>, run: u64, mail_wanted: bool, fix_wanted: bool) {
    let dropped = || app.dropped.lock().unwrap().contains(&run);
    let done = |status: &str, error: &str| {
        let mut s = app.session.lock().unwrap();
        // Nach einem Abbruch oder bei neuer Aufnahme gehört die Anzeige schon dem nächsten Zustand.
        if dropped() || app.run.load(Ordering::SeqCst) != run {
            return;
        }
        s.processing = false;
        s.status = status.into();
        s.error = error.into();
        s.done_at = Some(Instant::now());
    };
    if pcm.len() < RATE / 4 {
        return done("Zu kurz", "");
    }
    if pcm.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0) < 150 {
        return done("Kein Signal", "Vom Mikrofon kam kein Signal. Anderes Mikrofon wählen oder den Mikrofonzugriff im System prüfen.");
    }
    let started = Instant::now();
    let result = transcribe(&app, run, &pcm, false);
    log_times(&app, pcm.len(), started.elapsed());
    let text = match result {
        Ok(t) => t,
        Err(_) if dropped() => return,
        Err(e) => return app.fail("Whisper-Fehler", e),
    };
    {
        let mut s = app.session.lock().unwrap();
        if !dropped() && app.run.load(Ordering::SeqCst) == run {
            s.live = text.clone();
        }
    }
    if text.is_empty() {
        return done("Kein Text erkannt", "");
    }
    let remember = |text: &str, cancelled: bool| {
        if app.cfg().history {
            history::add(text, cancelled);
            app.entries.fetch_add(1, Ordering::SeqCst);
        }
    };
    let cfg = app.cfg();
    let (mut text, mut note) = (text, String::new());
    let dictated = text.clone();
    if fix_wanted && !dropped() {
        if app.run.load(Ordering::SeqCst) == run {
            app.session.lock().unwrap().status = "Korrigiere …".into();
        }
        let started = Instant::now();
        match fix::correct(&text, &cfg.fix_rules) {
            Ok(t) => text = t,
            Err(e) => note = format!("Ohne Korrektur ({e})"),
        }
        append_log(&format!("Korrektur {:.2} s {note}", started.elapsed().as_secs_f32()));
    }
    let corrected = text != dictated;
    if mail_wanted && !dropped() {
        if app.run.load(Ordering::SeqCst) == run {
            app.session.lock().unwrap().status = "Formuliere Mail …".into();
        }
        match mail::write(&text) {
            Ok(m) => text = m,
            // Das Diktat geht nicht verloren: ohne Ollama kommt der Text, wie er ist.
            Err(e) => note = format!("Ohne Mail-Stil ({e})"),
        }
    }
    {
        let mut s = app.session.lock().unwrap();
        if dropped() {
            drop(s);
            return remember(&dictated, true);
        }
        if app.run.load(Ordering::SeqCst) == run {
            s.committed = true;
            s.live = text.clone();
        }
    }
    // Hat die Korrektur etwas gestrichen, bleibt das Gesagte im Verlauf erreichbar.
    if corrected && !mail_wanted {
        remember(&dictated, false);
    }
    remember(&text, false);
    let own_window = handle.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
    let insert = cfg.insert && !own_window;
    if insert && cfg.end_space {
        text = text::with_trailing_space(text);
    }
    if cfg.copy || insert {
        if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
            return done("Zwischenablage-Fehler", &e.to_string());
        }
    }
    if insert {
        std::thread::sleep(Duration::from_millis(80));
        return match paste() {
            Ok(()) => done(if note.is_empty() { "Eingefügt" } else { &note }, ""),
            Err(e) => done("Einfügen fehlgeschlagen", &e),
        };
    }
    done(if cfg.copy { "In Zwischenablage kopiert" } else { "Fertig" }, "")
}

/// Wartet, bis Strg, Umschalt und Alt losgelassen sind, sonst kommt eine falsche Kombination an.
#[cfg(windows)]
fn wait_for_modifiers() {
    #[link(name = "user32")]
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    for _ in 0..75 {
        if [0x10, 0x11, 0x12].iter().all(|&k| unsafe { GetAsyncKeyState(k) } >= 0) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(target_os = "macos")]
fn wait_for_modifiers() {
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventSourceFlagsState(state: i32) -> u64;
    }
    // Umschalt, Control, Option, Command.
    const HELD: u64 = 0x2_0000 | 0x4_0000 | 0x8_0000 | 0x10_0000;
    for _ in 0..75 {
        if unsafe { CGEventSourceFlagsState(0) } & HELD == 0 {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn paste() -> Result<(), String> {
    // Tastencodes statt Zeichen, damit es mit jedem Layout funktioniert.
    #[cfg(windows)]
    let (modifier, v) = (Key::Control, Key::Other(0x56));
    #[cfg(target_os = "macos")]
    let (modifier, v) = (Key::Meta, Key::Other(9));
    wait_for_modifiers();
    #[allow(unused_mut)]
    let mut settings = enigo::Settings::default();
    // Den Systemdialog nicht selbst aufrufen; die Meldung sagt, wo die Freigabe fehlt.
    #[cfg(target_os = "macos")]
    {
        settings.open_prompt_to_get_permissions = false;
    }
    let mut e = Enigo::new(&settings).map_err(|e| {
        if cfg!(target_os = "macos") {
            "Text liegt in der Zwischenablage (⌘V). Fürs Einfügen fehlt die Freigabe: Systemeinstellungen → Datenschutz & Sicherheit → Bedienungshilfen → ymshTalk.".to_string()
        } else {
            e.to_string()
        }
    })?;
    e.key(modifier, Direction::Press).map_err(|e| e.to_string())?;
    let result = e.key(v, Direction::Click).map_err(|e| e.to_string());
    let _ = e.key(modifier, Direction::Release);
    result
}

fn register_hotkey(handle: &AppHandle, keys: [&str; 3]) -> Result<(), String> {
    let shortcuts = handle.global_shortcut();
    let _ = shortcuts.unregister_all();
    handle.state::<Shared>().keys_reset.store(true, Ordering::SeqCst);
    for key in keys {
        if key.is_empty() || shortcuts.is_registered(key) {
            continue;
        }
        let parsed: Shortcut = key.parse().map_err(|e| format!("Diese Taste kann nicht verwendet werden: {e}"))?;
        shortcuts.register(parsed).map_err(|_| {
            format!("Taste {key} ließ sich nicht registrieren (von einem anderen Programm belegt, z. B. der alten Fassung?)")
        })?;
    }
    Ok(())
}

fn on_hotkey(handle: &AppHandle, shortcut: &Shortcut, state: ShortcutState) {
    let app: Shared = handle.state::<Shared>().inner().clone();
    let cfg = app.cfg();
    let is = |key: &str| key.parse::<Shortcut>().is_ok_and(|k| k == *shortcut);
    if is(&cfg.cancel_hotkey) && !is(&cfg.hotkey) && !is(&cfg.mail_hotkey) && !is(&cfg.fix_hotkey) {
        if state == ShortcutState::Pressed && cancel::double(&mut app.last_cancel.lock().unwrap(), Instant::now()) {
            cancel_dictation(&app, handle);
        }
        return;
    }
    let as_mail = is(&cfg.mail_hotkey);
    let as_fix = is(&cfg.fix_hotkey) && !is(&cfg.hotkey);
    let handle = handle.clone();
    let hold = cfg.mode == "hold";
    let (recording, processing) = {
        let s = app.session.lock().unwrap();
        (s.recording, s.processing)
    };
    if !hold && cfg.hold_cancel && (recording || processing) {
        // Antippen wirkt erst beim Loslassen, damit das Halten etwas anderes sein kann.
        let pressed = {
            let mut s = app.session.lock().unwrap();
            match state {
                ShortcutState::Pressed => {
                    s.press = Some(Instant::now());
                    false
                }
                ShortcutState::Released => s.press.take().is_some(),
            }
        };
        if pressed && recording {
            stop_recording(&app, &handle);
        } else if pressed {
            app.mail.store(as_mail, Ordering::SeqCst);
            app.fix.store(as_fix, Ordering::SeqCst);
            start_recording(&app);
        }
        return;
    }
    match (state, hold, recording) {
        (ShortcutState::Pressed, _, false) => {
            app.mail.store(as_mail, Ordering::SeqCst);
            app.fix.store(as_fix, Ordering::SeqCst);
            start_recording(&app)
        }
        (ShortcutState::Pressed, false, true) | (ShortcutState::Released, true, true) => stop_recording(&app, &handle),
        _ => {}
    }
}

fn open_window(handle: &AppHandle) {
    if let Some(w) = handle.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn toggle(app: &Shared, handle: &AppHandle) {
    if app.session.lock().unwrap().recording {
        stop_recording(app, handle);
    } else {
        start_recording(app);
    }
}

#[tauri::command]
fn get_state(app: State<Shared>) -> Value {
    app.snapshot()
}

#[tauri::command(async)]
fn devices() -> Vec<String> {
    audio::list_devices()
}

#[tauri::command]
fn models() -> Vec<String> {
    engine::list_models()
}

#[tauri::command]
fn toggle_recording(app: State<Shared>, handle: AppHandle) {
    let app = app.inner().clone();
    if !app.session.lock().unwrap().recording {
        app.mail.store(false, Ordering::SeqCst);
        app.fix.store(false, Ordering::SeqCst);
    }
    std::thread::spawn(move || toggle(&app, &handle));
}

#[tauri::command]
fn save_settings(app: State<Shared>, handle: AppHandle, cfg: Settings) -> Result<(), String> {
    apply_settings(app.inner(), &handle, cfg)
}

/// Übernimmt neue Einstellungen, aus dem eigenen Fenster oder aus der geänderten Datei.
fn apply_settings(app: &Shared, handle: &AppHandle, mut cfg: Settings) -> Result<(), String> {
    cfg.clamp();
    let old = app.cfg();
    if cfg.hotkey != old.hotkey || cfg.mail_hotkey != old.mail_hotkey || cfg.fix_hotkey != old.fix_hotkey {
        if let Err(e) = register_hotkey(handle, cfg.keys()) {
            let _ = register_hotkey(handle, old.keys());
            return Err(e);
        }
    }
    if cfg.autostart != old.autostart {
        let auto = handle.autolaunch();
        let result = if cfg.autostart { auto.enable() } else { auto.disable() };
        result.map_err(|e| format!("Autostart ließ sich nicht ändern: {e}"))?;
    }
    *app.cfg.lock().unwrap() = cfg.clone();
    cfg.save();
    if cfg.ui_scale != old.ui_scale {
        if let Some(w) = handle.get_webview_window("main") {
            let _ = w.set_zoom(cfg.ui_scale as f64 / 100.0);
        }
    }
    if cfg.theme != old.theme || clear_glass(&cfg) != clear_glass(&old) {
        apply_theme(handle, &cfg);
    }
    if cfg.mic != old.mic && !app.session.lock().unwrap().recording {
        app.mic.close();
    }
    if cfg.model != old.model || cfg.quick_preview != old.quick_preview {
        let app = app.clone();
        std::thread::spawn(move || load_engine(&app));
    }
    Ok(())
}

#[tauri::command]
fn hotkey_pause(app: State<Shared>, handle: AppHandle, on: bool) {
    app.capturing.store(on, Ordering::SeqCst);
    let cfg = app.cfg();
    let keys = if on { [""; 3] } else { cfg.keys() };
    if let Err(e) = register_hotkey(&handle, keys) {
        eprintln!("{e}");
    }
}

/// Probiert alle Mikrofone kurz an und wählt das mit dem lautesten Signal.
#[tauri::command(async)]
fn autodetect(app: State<Shared>) -> Result<String, String> {
    if app.session.lock().unwrap().recording || app.detecting.swap(true, Ordering::SeqCst) {
        return Err("Während der Aufnahme nicht möglich".into());
    }
    let mut best = (0u16, String::new());
    for name in audio::list_devices() {
        let probe: audio::Shared = Default::default();
        probe.lock().unwrap().recording = true;
        let Ok(stream) = audio::open(&name, probe.clone()) else { continue };
        std::thread::sleep(Duration::from_millis(900));
        drop(stream);
        let peak = probe.lock().unwrap().samples.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
        if peak > best.0 {
            best = (peak, name);
        }
    }
    app.detecting.store(false, Ordering::SeqCst);
    if best.0 < 300 {
        return Err("Kein Mikrofon mit Signal gefunden. Sprich beim Suchen laut oder prüfe Kabel/Phantomspeisung.".into());
    }
    let mut cfg = app.cfg.lock().unwrap();
    cfg.mic = best.1.clone();
    cfg.save();
    Ok(best.1)
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| e.to_string())
}

/// Echtes Glas: Das System zeichnet das Dahinterliegende weich, getönt wird in theme.css.
/// Das Overlay bekommt unter Windows keinen Systemeffekt (siehe glass.rs).
fn apply_theme(handle: &AppHandle, cfg: &Settings) {
    let theme = cfg.theme.as_str();
    for label in ["main", "overlay"] {
        let Some(w) = handle.get_webview_window(label) else { continue };
        let effects = if theme != "glas" {
            None
        } else if cfg!(target_os = "macos") {
            Some(EffectsBuilder::new().effect(Effect::HudWindow).state(EffectState::Active).radius(if label == "overlay" { 38.0 } else { 0.0 }).build())
        } else if label == "main" && !clear_glass(cfg) {
            // Ohne den Windows-Blur ist die Scheibe klar; er selbst lässt sich nicht regeln.
            Some(EffectsBuilder::new().effect(Effect::Acrylic).build())
        } else {
            None
        };
        if let Err(e) = w.set_effects(effects) {
            eprintln!("Glas: {e}");
        }
        let _ = w.set_theme(Some(if theme == "hell" { tauri::Theme::Light } else { tauri::Theme::Dark }));
    }
}

fn clear_glass(cfg: &Settings) -> bool {
    cfg.frost < 20
}

/// Bildschirm in logischen Pixeln (nach Windows-Skalierung).
fn screen_size(w: &tauri::WebviewWindow) -> (f64, f64) {
    w.current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten())
        .map(|m| (m.size().width as f64 / m.scale_factor(), m.size().height as f64 / m.scale_factor()))
        .unwrap_or((1920.0, 1080.0))
}

/// Platz für den Inhalt in CSS-Pixeln bei der eingestellten UI-Größe.
#[tauri::command]
fn room(app: State<Shared>, handle: AppHandle) -> f64 {
    let zoom = app.cfg().ui_scale as f64 / 100.0;
    handle.get_webview_window("main").map_or(900.0, |w| (screen_size(&w).1 - 100.0) / zoom)
}

/// Passt das Fenster an den Inhalt an und holt es zurück, falls es aus dem Bild ragt.
#[tauri::command]
fn fit(app: State<Shared>, handle: AppHandle, width: f64, height: f64) {
    let zoom = app.cfg().ui_scale as f64 / 100.0;
    let Some(w) = handle.get_webview_window("main") else { return };
    let (screen_w, screen_h) = screen_size(&w);
    // Passt die Höhe nicht, braucht die Bildlaufleiste eigenen Platz, sonst verdeckt sie die Karten.
    let bar = if height * zoom > screen_h - 100.0 { 10.0 } else { 0.0 };
    let size = LogicalSize::new(((width + bar) * zoom).min(screen_w), (height * zoom).min(screen_h - 100.0));
    let _ = w.set_size(size);
    if let (Ok(pos), Ok(Some(m))) = (w.outer_position(), w.current_monitor()) {
        let scale = m.scale_factor();
        let right = (pos.x - m.position().x) as f64 / scale + size.width;
        let bottom = (pos.y - m.position().y) as f64 / scale + size.height + 40.0;
        if right > screen_w || bottom > screen_h - 40.0 {
            let _ = w.center();
        }
    }
}

#[tauri::command]
fn rechte() -> Vec<Value> {
    zugriff::liste()
}

#[tauri::command(async)]
fn recht_anfordern(app: State<Shared>, id: String) -> Result<(), String> {
    zugriff::anfordern(&id, || app.mic.open(&app.cfg().mic))
}

#[tauri::command]
fn neustart(app: State<Shared>, handle: AppHandle) -> Result<(), String> {
    {
        let s = app.session.lock().unwrap();
        if s.recording || s.processing {
            return Err("Erst die laufende Aufnahme beenden.".into());
        }
    }
    zugriff::neustart()?;
    handle.exit(0);
    Ok(())
}

#[tauri::command]
fn quit(handle: AppHandle) {
    handle.exit(0);
}

/// Mindestdauer des Ausblendens nach dem Abbruch, wie in overlay.html.
const ABORT_FADE: u64 = 350;

/// Schickt den Zustand an die Fenster, zeigt das Overlay und schließt das Mikrofon im Leerlauf.
fn ticker(app: Shared, handle: AppHandle) {
    let mut overlay_shown = false;
    let mut hide_at: Option<Instant> = None;
    let mut stamp = Settings::changed();
    let mut checked = Instant::now();
    let mut cancel_key = String::new();
    let mut reopened = Instant::now();
    let (mut hover, mut ghost) = (None, false);
    loop {
        std::thread::sleep(Duration::from_millis(33));
        if checked.elapsed() >= Duration::from_secs(1) {
            checked = Instant::now();
            let now = Settings::changed();
            if now != stamp {
                if let Some(cfg) = Settings::read() {
                    stamp = now;
                    if let Err(e) = apply_settings(&app, &handle, cfg) {
                        eprintln!("{e}");
                    }
                }
            }
        }
        if app.session.lock().unwrap().press.is_some_and(|t| t.elapsed() >= cancel::HOLD) {
            cancel_dictation(&app, &handle);
        }
        update_cancel_key(&app, &handle, &mut cancel_key);
        watch_signal(&app, &handle, &mut reopened);
        let (linger, mut fade) = {
            let c = app.cfg.lock().unwrap();
            (u64::from(c.linger), u64::from(c.fade))
        };
        // Nach dem Abbruch blendet das Feld immer sichtbar aus, auch wenn sonst sofort.
        if app.session.lock().unwrap().cancelled {
            fade = fade.max(ABORT_FADE);
        }
        let (recording, busy, wanted) = {
            let s = app.session.lock().unwrap();
            // Eine Fehlermeldung muss lesbar bleiben, auch wenn das Ergebnis sofort verschwinden soll.
            let stay = if s.cancelled { 900 } else if s.error.is_empty() { linger } else { linger.max(2500) };
            let fresh = s.done_at.is_some_and(|t| t.elapsed() < Duration::from_millis(stay));
            (s.recording, s.recording || s.processing, s.recording || s.processing || fresh)
        };
        let window_open = handle.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false));
        if let Some(o) = handle.get_webview_window("overlay") {
            if wanted {
                hide_at = None;
                if !overlay_shown {
                    overlay_shown = true;
                    let cfg = app.cfg();
                    place_overlay(&o, cfg.ui_scale as f64 / 100.0, cfg.theme == "glas");
                    let _ = o.show();
                }
            } else if overlay_shown {
                // Erst ausblenden lassen, dann das Fenster schließen.
                if Instant::now() >= *hide_at.get_or_insert_with(|| Instant::now() + Duration::from_millis(fade + 30)) {
                    let _ = o.hide();
                    overlay_shown = false;
                    hide_at = None;
                }
            }
        }
        // Liegt die Maus eine Sekunde auf der Anzeige, gibt sie den Blick frei; die Aufnahme läuft weiter.
        // Die rote Abbruch-Meldung bleibt sichtbar.
        let cancelled = app.session.lock().unwrap().cancelled;
        let over = overlay_shown && !cancelled && handle.get_webview_window("overlay").is_some_and(|o| place::pointer_on(&o));
        let clear = place::dwell(&mut hover, over, Instant::now());
        if clear != ghost {
            ghost = clear;
            glass_effect(&app, &handle, !ghost);
        }
        if window_open || overlay_shown {
            let mut state = app.snapshot();
            state["overlay"] = wanted.into();
            state["ghost"] = ghost.into();
            let _ = handle.emit("state", state);
        }
        // Ohne Freigabe bleibt das Mikrofon zu: gefragt wird erst per Knopf oder beim Diktieren.
        if window_open && !busy && !app.detecting.load(Ordering::SeqCst) && zugriff::mikrofon_erlaubt() {
            let _ = app.mic.open(&app.cfg().mic);
        } else if !window_open && !recording {
            app.mic.close();
        }
    }
}

/// Am Mac zeichnet das System das Glas hinter der Anzeige; CSS allein macht es nicht durchsichtig.
fn glass_effect(app: &Shared, handle: &AppHandle, on: bool) {
    let cfg = app.cfg();
    if !cfg!(target_os = "macos") || cfg.theme != "glas" {
        return;
    }
    if on {
        apply_theme(handle, &cfg);
    } else if let Some(o) = handle.get_webview_window("overlay") {
        let _ = o.set_effects(None);
    }
}

/// Außerhalb eines Diktats gehört die Abbrechen-Taste den anderen Programmen. Nach dem Abbruch
/// bleibt sie noch kurz belegt, damit ein gehaltener zweiter Druck nicht durchrutscht.
fn update_cancel_key(app: &Shared, handle: &AppHandle, registered: &mut String) {
    if app.keys_reset.swap(false, Ordering::SeqCst) {
        registered.clear();
    }
    let active = {
        let s = app.session.lock().unwrap();
        s.recording || s.processing || (s.cancelled && s.done_at.is_some_and(|t| t.elapsed() < Duration::from_millis(900)))
    };
    let cfg = app.cfg();
    let free = !cfg.keys().contains(&cfg.cancel_hotkey.as_str());
    let want = if active && free && !app.capturing.load(Ordering::SeqCst) { cfg.cancel_hotkey } else { String::new() };
    if want == *registered {
        return;
    }
    let shortcuts = handle.global_shortcut();
    if let Ok(old) = registered.parse::<Shortcut>() {
        let _ = shortcuts.unregister(old);
    }
    if let Ok(new) = want.parse::<Shortcut>() {
        if let Err(e) = shortcuts.register(new) {
            eprintln!("Abbrechen-Taste: {e}");
        }
    }
    *registered = want;
}

/// Kommt während der Aufnahme nichts an, wird gewarnt und das Mikrofon neu aufgebaut.
fn watch_signal(app: &Shared, handle: &AppHandle, reopened: &mut Instant) {
    let (started, was) = {
        let s = app.session.lock().unwrap();
        match s.started_at.filter(|_| s.recording) {
            Some(t) => (t, s.no_signal),
            None => return,
        }
    };
    let (peak, data, alive, samples) = {
        let b = app.mic.buffer.lock().unwrap();
        let since = |t: Option<Instant>| t.map_or(0.0, |t| t.elapsed().as_secs_f32());
        (b.peak, since(b.data_at), since(b.alive_at), b.samples.len())
    };
    let (warning, dead) = audio::watch(started.elapsed().as_secs_f32(), peak, data, alive);
    if dead && reopened.elapsed() >= Duration::from_secs(2) && started.elapsed() >= Duration::from_millis(1500) {
        *reopened = Instant::now();
        app.mic.reopen(&app.cfg().mic);
        append_log(&format!("Mikrofon neu geöffnet: seit {data:.1} s keine Daten, seit {alive:.1} s nur Stille"));
    }
    if warning == was {
        return;
    }
    app.session.lock().unwrap().no_signal = warning;
    if warning {
        append_log(&format!(
            "Warnung kein Signal nach {:.1} s: Spitze {peak}, {:.1} s Ton angekommen, Gerät \"{}\"",
            started.elapsed().as_secs_f32(),
            samples as f32 / RATE as f32,
            app.cfg().mic
        ));
        warn::flash(handle, &app.cfg());
    }
}

#[tauri::command(async)]
fn monitors(handle: AppHandle) -> Vec<warn::Monitor> {
    warn::list(&handle)
}

/// Vorführen der Warnung aus den Einstellungen.
#[tauri::command(async)]
fn warn_test(app: State<Shared>, handle: AppHandle) {
    let mut cfg = app.cfg();
    if cfg.warn == "aus" {
        cfg.warn = "haupt".into();
    }
    warn::flash(&handle, &cfg);
}

fn place_overlay(o: &tauri::WebviewWindow, scale: f64, glass: bool) {
    if let Ok(Some(m)) = o.primary_monitor() {
        let width = m.size().width as f64 / m.scale_factor();
        let zoom = scale.min((width - 40.0) / 620.0);
        // Ganze Pixel: halbe lassen den Rand rechts und unten ungleich aussehen.
        let _ = o.set_zoom(zoom);
        let _ = o.set_size(LogicalSize::new((620.0 * zoom).round(), (118.0 * zoom).round()));
        // Am Mac liegt oben die Menüleiste (mit Notch höher), deshalb unter ihr ansetzen.
        #[cfg(target_os = "macos")]
        let top = (m.work_area().position.y - m.position().y) as f64 / m.scale_factor() + 8.0;
        #[cfg(not(target_os = "macos"))]
        let top = 22.0;
        let _ = o.set_position(LogicalPosition::new((width - 620.0 * zoom) / 2.0, top));
        if glass {
            // Das Fenster ist noch unsichtbar, das Foto zeigt also genau das, was dahinter liegt.
            let dpi = m.scale_factor();
            let px = |v: f64| (v * dpi).round() as i32;
            let (x, y) = (m.position().x + px((width - 620.0 * zoom) / 2.0), m.position().y + px(22.0));
            if let Some(data) = glass::behind(x, y, px(620.0 * zoom), px(118.0 * zoom), 414, 80) {
                let _ = o.emit_to("overlay", "glass", data);
            }
        }
    }
}

/// Kommandozeile zum Messen: yumoshTalk --transcribe datei.wav [de|tr|en|auto]
fn cli(args: &[String]) -> Result<(), String> {
    let bytes = std::fs::read(&args[0]).map_err(|e| e.to_string())?;
    if bytes.len() < 44 {
        return Err("WAV zu kurz".into());
    }
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]) as usize;
    let rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]) as f64;
    let src: Vec<i16> = bytes[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).step_by(channels.max(1)).collect();
    let len = (src.len() as f64 * RATE as f64 / rate) as usize;
    let pcm: Vec<i16> = (0..len).map(|i| src[((i as f64 * rate / RATE as f64) as usize).min(src.len() - 1)]).collect();
    let lang = args.get(1).map(String::as_str).unwrap_or("auto");
    let t = Instant::now();
    let mut engine = Engine::load(&std::env::var("YT_MODEL").unwrap_or_else(|_| Settings::load().model))?;
    if engine::wants_preview(&engine.model) && Settings::load().quick_preview && std::env::var_os("YT_OHNE_VORSCHAU").is_none() {
        engine.set_preview(Some(engine::open_model(engine::PREVIEW)?));
    }
    println!("geladen: {}{} in {:?}", engine.model, if engine.has_preview() { " + Vorschaumodell" } else { "" }, t.elapsed());
    // Live nachstellen wie live_loop: ein Durchlauf rechnet, danach die Pause, derweil läuft die Aufnahme weiter.
    engine.reset_live(1);
    let end = pcm.len().saturating_sub(RATE);
    let (mut at, mut took, mut behind) = (RATE / 2, Vec::new(), Vec::new());
    let mut pause = Duration::ZERO;
    while at < end {
        engine.times = Default::default();
        let t = Instant::now();
        engine.live(1, &pcm[..at], lang)?;
        let d = t.elapsed();
        if std::env::var_os("YT_PASSES").is_some() {
            let x = engine.times;
            println!("bei {:6.1} s: {:.2} s (Pausen {:.2}, Sprache {:.2}, Text {:.2})", at as f32 / RATE as f32, d.as_secs_f32(), x.vad.as_secs_f32(), x.detect.as_secs_f32(), x.run.as_secs_f32());
        }
        took.push(d.as_secs_f32());
        // Ein Wort kommt kurz nach dem Beginn eines Durchlaufs erst mit dem nächsten auf den Schirm.
        behind.push((pause.max(Duration::from_millis(40)) + d).as_secs_f32());
        pause = d.min(Duration::from_millis(900));
        at += (((d + pause.max(Duration::from_millis(40))).as_secs_f32() * RATE as f32) as usize).max(RATE * 3 / 20);
    }
    let stat = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        let n = v.len().max(1);
        (v.iter().sum::<f32>() / n as f32, v.get(n * 95 / 100).copied().unwrap_or(0.0), v.last().copied().unwrap_or(0.0))
    };
    let n = took.len();
    let slow = took.iter().filter(|&&d| d > 1.5).count();
    let (a, p, m) = stat(&mut took);
    let (ba, bp, bm) = stat(&mut behind);
    println!("live {n} Durchläufe: Mittel {a:.2} s, 95 % {p:.2} s, höchstens {m:.2} s, über 1,5 s: {slow}");
    println!("Anzeige hinkt: Mittel {ba:.2} s, 95 % {bp:.2} s, höchstens {bm:.2} s");
    let t = Instant::now();
    let text = engine.finish(1, &pcm, lang)?;
    let times = engine.times;
    println!("final {:?} (Pausen {:?}, Sprache {:?}, Text {:?}): {text}", t.elapsed(), times.vad, times.detect, times.run);
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() >= 2 && args[0] == "--transcribe" {
        if let Err(e) = cli(&args[1..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.len() >= 2 && args[0] == "--fix" {
        let t = Instant::now();
        match fix::correct(&args[1], &Settings::load().fix_rules) {
            Ok(text) => println!("{:.2} s: {text}", t.elapsed().as_secs_f32()),
            Err(e) => eprintln!("{:.2} s: {e}", t.elapsed().as_secs_f32()),
        }
        return;
    }
    if args.len() >= 2 && args[0] == "--mail" {
        match mail::write(&args[1]) {
            Ok(t) => println!("{t}"),
            Err(e) => eprintln!("{e}"),
        }
        return;
    }
    // Messen: wie lange Öffnen dauert und wann der erste Ton kommt.
    if args.iter().any(|a| a == "--mic-timing") {
        let cfg = Settings::load();
        for n in 1..=12 {
            let mic = audio::Mic::start();
            mic.buffer.lock().unwrap().start();
            let t = Instant::now();
            if let Err(e) = mic.open(&cfg.mic) {
                eprintln!("{e}");
                return;
            }
            // Je halbe Sekunde: lautester Wert und Anteil exakter Nullen.
            let (mut parts, mut seen) = (Vec::new(), 0);
            for _ in 0..6 {
                std::thread::sleep(Duration::from_millis(500));
                let b = mic.buffer.lock().unwrap();
                let new = &b.samples[seen..];
                let peak = new.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
                let zeros = new.iter().filter(|&&v| v == 0).count() * 100 / new.len().max(1);
                parts.push(format!("{peak}/{zeros}%"));
                seen = b.samples.len();
            }
            println!("{n:2}: geöffnet {:?} | Spitze/Nullen je 0,5 s: {}", t.elapsed() - Duration::from_secs(3), parts.join(" "));
            mic.buffer.lock().unwrap().recording = false;
            mic.close();
            std::thread::sleep(Duration::from_millis(if n % 2 == 0 { 4000 } else { 300 }));
        }
        return;
    }
    if args.iter().any(|a| a == "--devices") {
        audio::describe_devices().iter().for_each(|d| println!("{d}"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--watch") {
        update::watch(&args[i + 1..]);
        return;
    }
    let hidden = args.iter().any(|a| a == "--hidden");
    // Nur für Tests: eigener Ordner, ohne Einzelinstanz, Modelle und Autostart, damit das echte Talk unberührt bleibt.
    let testing = std::env::var_os("YT_TEST_DIR").is_some();
    let app: Shared = Arc::new(App {
        cfg: Mutex::new(Settings::load()),
        session: Default::default(),
        engine: Mutex::new(None),
        engine_info: Mutex::new("Wird geladen …".into()),
        mic: audio::Mic::start(),
        run: AtomicU64::new(0),
        detecting: AtomicBool::new(false),
        mail: AtomicBool::new(false),
        fix: AtomicBool::new(false),
        last_cancel: Mutex::new(None),
        capturing: AtomicBool::new(false),
        keys_reset: AtomicBool::new(false),
        dropped: Default::default(),
        entries: AtomicU64::new(0),
    });

    let mut builder = tauri::Builder::default();
    if !testing {
        builder = builder
        // Ein zweiter Start öffnet das Fenster; mit --toggle startet oder stoppt er die Aufnahme.
        .plugin(tauri_plugin_single_instance::init(|handle, args, _| {
            if args.iter().any(|a| a == "--cancel") {
                cancel_dictation(&handle.state::<Shared>().inner().clone(), handle);
                return;
            }
            if args.iter().any(|a| a == "--warn-test") {
                let handle = handle.clone();
                let cfg = handle.state::<Shared>().cfg();
                std::thread::spawn(move || warn::flash(&handle, &cfg));
                return;
            }
            let as_mail = args.iter().any(|a| a == "--toggle-mail");
            let as_fix = args.iter().any(|a| a == "--toggle-fix");
            if as_mail || as_fix || args.iter().any(|a| a == "--toggle") {
                handle.state::<Shared>().mail.store(as_mail, Ordering::SeqCst);
                handle.state::<Shared>().fix.store(as_fix, Ordering::SeqCst);
                toggle(&handle.state::<Shared>().inner().clone(), handle);
            } else {
                open_window(handle);
            }
        }));
    }
    builder
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_global_shortcut::Builder::new().with_handler(|h, key, event| on_hotkey(h, key, event.state())).build())
        .manage(app.clone())
        .invoke_handler(tauri::generate_handler![
            get_state, devices, models, toggle_recording, save_settings, hotkey_pause, autodetect, copy_text, room, fit, quit, frames, history::history, history::history_reset, history::history_restore, rechte, recht_anfordern, neustart, monitors, warn_test, update::update_status, update::update_check, update::update_install, update::update_rollback
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Moved(p) = event {
                if window.label() == "main" {
                    place::save(p.x, p.y);
                }
            }
            // Schließen minimiert in den Tray.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(move |tauri_app| {
            // Nur Menüleiste, kein Dock-Symbol: so nimmt das Overlay dem Textfeld nicht den Fokus.
            #[cfg(target_os = "macos")]
            tauri_app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = tauri_app.handle().clone();
            let cfg = app.cfg();
            cfg.save();
            mail::ensure_style();
            warn::list(&handle);

            let main = handle.get_webview_window("main").ok_or("Hauptfenster fehlt")?;
            let _ = main.set_zoom(cfg.ui_scale as f64 / 100.0);
            place::restore(&main);
            // Der Autostart soll bleiben: fehlt der Eintrag, wird er neu gesetzt (nicht aus dem Bauordner).
            let installed = std::env::current_exe().is_ok_and(|p| {
                let p = p.to_string_lossy();
                !p.contains("yumosh-talk-rs") && !p.contains("quellen-talk")
            });
            if cfg.autostart && installed && !testing && !handle.autolaunch().is_enabled().unwrap_or(true) {
                let _ = handle.autolaunch().enable();
            }
            // Beim ersten Start wird geladen: das Fenster zeigt den Fortschritt, auch bei --hidden.
            if !hidden || (!testing && (models_missing() || zugriff::etwas_fehlt())) {
                main.show()?;
            }

            let overlay = WebviewWindowBuilder::new(tauri_app, "overlay", WebviewUrl::App("overlay.html".into()))
                .title("Yumosh Talk Overlay")
                .inner_size(620.0, 118.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .focused(false)
                .focusable(false)
                .visible(false)
                .visible_on_all_workspaces(cfg!(target_os = "macos"))
                .build()?;
            overlay.set_ignore_cursor_events(true)?;
            apply_theme(&handle, &cfg);

            let open = MenuItem::with_id(tauri_app, "open", "Einstellungen öffnen", true, None::<&str>)?;
            let rec = MenuItem::with_id(tauri_app, "toggle", "Aufnahme starten/stoppen", true, None::<&str>)?;
            let exit = MenuItem::with_id(tauri_app, "quit", "Beenden", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(tauri_app.default_window_icon().ok_or("Icon fehlt")?.clone())
                .tooltip("Yumosh Talk")
                .menu(&Menu::with_items(tauri_app, &[&open, &rec, &exit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|h, e| match e.id.as_ref() {
                    "open" => open_window(h),
                    "toggle" => toggle(&h.state::<Shared>().inner().clone(), h),
                    "quit" => h.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        open_window(tray.app_handle());
                    }
                })
                .build(tauri_app)?;

            if let Err(e) = register_hotkey(&handle, cfg.keys()) {
                app.session.lock().unwrap().error = e;
            }
            if !testing {
                let loader = app.clone();
                std::thread::spawn(move || load_engine(&loader));
            }
            update::started();
            let (updater, shown) = (app.clone(), handle.clone());
            std::thread::spawn(move || update::run(updater, shown));
            let tick = app.clone();
            std::thread::spawn(move || ticker(tick, handle));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Yumosh Talk ließ sich nicht starten")
        .run(|_handle, _event| {
            // Erneutes Öffnen der App aus Finder oder Spotlight zeigt das Fenster.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                open_window(_handle);
            }
        });
}
