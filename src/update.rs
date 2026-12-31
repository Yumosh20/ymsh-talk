//! Stille Updates aus dem öffentlichen GitHub-Repo, ohne Schlüssel und ohne die GitHub-Schnittstelle.
//! Unter Windows wird nur die EXE getauscht: erst laden und Prüfsumme prüfen, dann nur, wenn kein Diktat läuft und das
//! Fenster zu ist. Die alte Fassung bleibt unter `alt`; sie läuft kurz als Wächter und holt sich selbst zurück, wenn
//! die neue nicht sauber startet. Am Mac wird nur gemeldet (ein neuer Bau verlöre Mikrofon- und Bedienungs-Freigaben).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use crate::{download, settings, Shared};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "Yumosh20/ymsh-talk";
const EXE: &str = "yumoshTalk.exe";

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Memory {
    /// Diese Fassungen nicht mehr von allein einspielen (kaputt oder bewusst verlassen).
    blocked: Vec<String>,
    /// Laufender Wechsel: von, nach.
    pending: Option<(String, String)>,
    /// Zuletzt geschehen: von, nach, Unixzeit.
    last: Option<(String, String, u64)>,
}

#[derive(Default)]
struct Found {
    version: String,
    sha: String,
    size: u64,
    checked: u64,
    error: String,
    busy: bool,
}

static FOUND: Mutex<Option<Found>> = Mutex::new(None);

fn found<T>(f: impl FnOnce(&mut Found) -> T) -> T {
    f(FOUND.lock().unwrap().get_or_insert_with(Found::default))
}

fn base() -> String {
    std::env::var("YT_GITHUB").unwrap_or_else(|_| "https://github.com".into())
}

fn memory_file() -> PathBuf {
    settings::dir().join("update.json")
}

fn memory() -> Memory {
    std::fs::read(memory_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn remember(m: &Memory) {
    let _ = std::fs::create_dir_all(settings::dir());
    if let Ok(b) = serde_json::to_vec_pretty(m) {
        let _ = std::fs::write(memory_file(), b);
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn number(v: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for (i, part) in v.split('.').take(3).enumerate() {
        out[i] = part.parse().unwrap_or(0);
    }
    out
}

fn program_dir() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    exe.parent().map(Path::to_path_buf).ok_or_else(|| "Programmordner fehlt".into())
}

/// (Version, Datei) der zuletzt aufgehobenen anderen Fassung.
fn previous() -> Option<(String, PathBuf)> {
    let mut all: Vec<(SystemTime, String, PathBuf)> = std::fs::read_dir(program_dir().ok()?.join("alt"))
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let v = name.strip_prefix("yumoshTalk-")?.strip_suffix(".exe")?.to_string();
            (number(&v) != [0; 3] && v != VERSION && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
                .then(|| (e.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH), v, e.path()))
        })
        .collect();
    all.sort_by_key(|x| x.0);
    all.pop().map(|(_, v, p)| (v, p))
}

fn curl() -> Command {
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args(["--fail", "--location", "--silent", "--connect-timeout", "20", "--max-time", "900"]);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
    cmd
}

/// Liest version.json der neuesten Veröffentlichung.
fn check() {
    let url = format!("{}/{REPO}/releases/latest/download/version.json", base());
    let result = curl().args(["--max-filesize", "100000"]).arg(url).output().map_err(|e| e.to_string()).and_then(|o| {
        if !o.status.success() {
            return Err("GitHub ist gerade nicht erreichbar".to_string());
        }
        let v: Value = serde_json::from_slice(&o.stdout).map_err(|_| "GitHub hat unerwartet geantwortet".to_string())?;
        let file = &v["dateien"][EXE];
        match (v["version"].as_str(), file["sha256"].as_str(), file["groesse"].as_u64()) {
            (Some(version), Some(sha), Some(size)) => Ok((version.to_string(), sha.to_string(), size)),
            _ => Err("GitHub hat unerwartet geantwortet".to_string()),
        }
    });
    found(|f| match result {
        Ok((version, sha, size)) => (f.version, f.sha, f.size, f.checked, f.error) = (version, sha, size, now(), String::new()),
        Err(e) => f.error = e,
    });
}

fn available() -> Option<(String, String, u64)> {
    found(|f| (number(&f.version) > number(VERSION)).then(|| (f.version.clone(), f.sha.clone(), f.size)))
}

/// Läuft ein Diktat oder wird das Fenster benutzt? Dann nicht anfassen.
fn idle(app: &Shared, handle: &AppHandle, quiet: bool) -> bool {
    let busy = {
        let s = app.session.lock().unwrap();
        s.recording || s.processing
    };
    let window = quiet && handle.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false));
    !busy && !window && !app.detecting.load(std::sync::atomic::Ordering::SeqCst)
}

fn fetch(version: &str, sha: &str, size: u64) -> Result<PathBuf, String> {
    let dir = settings::dir().join("update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("yumoshTalk-{version}.exe"));
    let good = |p: &Path| download::checksum(p).is_ok_and(|s| s == sha);
    if !good(&file) {
        let part = file.with_extension("teil");
        let url = format!("{}/{REPO}/releases/download/v{version}/{EXE}", base());
        let ok = curl().args(["--retry", "3", "--max-filesize", &size.to_string(), "-o"]).arg(&part).arg(url).status().is_ok_and(|s| s.success());
        if !ok {
            return Err("Der Download ist abgebrochen".into());
        }
        if !good(&part) {
            let _ = std::fs::remove_file(&part); // nur der eigene halbe Download
            return Err("Der Download ist beschädigt".into());
        }
        std::fs::rename(&part, &file).map_err(|e| e.to_string())?;
    }
    Ok(file)
}

/// Tauscht die EXE gegen `new` und startet die alte als Wächter. Kehrt nur bei einem Fehler zurück.
fn swap(handle: &AppHandle, new: &Path, version: &str) -> Result<(), String> {
    let io = |e: std::io::Error| format!("Update nicht möglich: {e}");
    let dir = program_dir()?;
    let exe = std::env::current_exe().map_err(io)?;
    let old = dir.join("alt");
    std::fs::create_dir_all(&old).map_err(io)?;
    for e in std::fs::read_dir(&dir).map_err(io)?.flatten() {
        if e.path().extension().is_some_and(|x| x == "dll") && !old.join(e.file_name()).exists() {
            std::fs::copy(e.path(), old.join(e.file_name())).map_err(io)?;
        }
    }
    let keeper = old.join(format!("yumoshTalk-{VERSION}.exe"));
    if keeper.exists() {
        std::fs::rename(&keeper, old.join(format!("yumoshTalk-{VERSION}.{}.alt", now()))).map_err(io)?;
    }
    std::fs::copy(&exe, &keeper).map_err(io)?;
    // Erst daneben legen, dann tauschen: die laufende EXE lässt sich umbenennen, nicht überschreiben.
    let beside = dir.join("yumoshTalk.neu");
    std::fs::copy(new, &beside).map_err(io)?;
    std::fs::rename(&exe, old.join(format!("yumoshTalk-{VERSION}.lief.{}.alt", now()))).map_err(io)?;
    if let Err(e) = std::fs::rename(&beside, &exe) {
        let _ = std::fs::copy(&keeper, &exe);
        return Err(io(e));
    }
    let mut m = memory();
    m.pending = Some((VERSION.into(), version.into()));
    remember(&m);
    Command::new(&keeper).arg("--watch").arg(&exe).arg(version).spawn().map_err(io)?;
    handle.exit(0);
    Ok(())
}

/// Aufruf `--watch <exe> <version>` aus der alten Fassung: neue starten und prüfen, sonst zurück.
pub fn watch(args: &[String]) {
    let (Some(exe), Some(version)) = (args.first().map(PathBuf::from), args.get(1)) else { return };
    let Some(dir) = exe.parent() else { return };
    std::thread::sleep(Duration::from_secs(3)); // die alte Instanz muss weg sein
    let alive = dir.join("lebt.txt");
    let _ = std::fs::write(&alive, "");
    let limit = Duration::from_secs(std::env::var("YT_STARTFRIST").ok().and_then(|s| s.parse().ok()).unwrap_or(90));
    let mut child = Command::new(&exe).arg("--hidden").spawn().ok();
    let start = Instant::now();
    while let Some(c) = child.as_mut() {
        if std::fs::read_to_string(&alive).is_ok_and(|s| s.trim() == version) {
            return;
        }
        if start.elapsed() > limit || !matches!(c.try_wait(), Ok(None)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    }
    let Ok(me) = std::env::current_exe() else { return };
    let _ = std::fs::rename(&exe, dir.join("alt").join(format!("kaputt-{version}.{}.alt", now())));
    if std::fs::copy(me, &exe).is_ok() {
        let mut m = memory();
        m.blocked.push(version.clone());
        m.pending = None;
        remember(&m);
        let _ = Command::new(&exe).arg("--hidden").spawn();
    }
}

/// Beim Start: Zeichen für den Wächter, und festhalten, was gewechselt hat (auch für yumosh Studio).
pub fn started() {
    let Ok(dir) = program_dir() else { return };
    let mut m = memory();
    if let Some((from, to)) = m.pending.take() {
        if to == VERSION {
            m.last = Some((from, to, now()));
            note_in_studio(&dir);
        }
        remember(&m);
    }
    if dir.join("lebt.txt").exists() {
        let _ = std::fs::write(dir.join("lebt.txt"), VERSION);
    }
}

/// Hat yumosh Studio Talk installiert, steht dort die Fassung. Nachtragen, damit nie eine ältere darübergelegt wird.
fn note_in_studio(dir: &Path) {
    let file = std::env::var_os("YT_STUDIO").map(PathBuf::from).or_else(|| dirs::config_dir().map(|c| c.join("yumosh Studio").join("module").join("installiert.json")));
    let Some(file) = file else { return };
    let Some(mut all) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return };
    let here = dir.to_string_lossy().to_lowercase();
    let ours = all["talk"]["ziele"].as_array().is_some_and(|z| z.iter().any(|p| p.as_str().is_some_and(|p| p.to_lowercase().starts_with(&here))));
    if ours {
        all["talk"]["version"] = json!(VERSION);
        let part = file.with_extension("teil");
        if serde_json::to_vec_pretty(&all).is_ok_and(|b| std::fs::write(&part, b).is_ok()) {
            let _ = std::fs::rename(part, file);
        }
    }
}

fn install(app: &Shared, handle: &AppHandle, quiet: bool) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Am Mac bitte die neue Fassung selbst bauen".into());
    }
    let (version, sha, size) = available().ok_or("Es gibt nichts Neueres")?;
    if !idle(app, handle, quiet) {
        return Err("Gerade läuft ein Diktat".into());
    }
    if found(|f| std::mem::replace(&mut f.busy, true)) {
        return Ok(());
    }
    let result = fetch(&version, &sha, size).and_then(|file| {
        if idle(app, handle, quiet) {
            swap(handle, &file, &version)
        } else {
            Err("Gerade läuft ein Diktat".into())
        }
    });
    found(|f| f.busy = false);
    result
}

/// Im Hintergrund: beim Start und alle sechs Stunden nachsehen, still einspielen, sobald Ruhe ist.
pub fn run(app: Shared, handle: AppHandle) {
    let secs = |name: &str, usual: u64| Duration::from_secs(std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(usual));
    std::thread::sleep(secs("YT_UPDATE_WARTEN", 20));
    let mut checked: Option<Instant> = None;
    loop {
        if checked.is_none_or(|t| t.elapsed() > Duration::from_secs(6 * 3600)) {
            checked = Some(Instant::now());
            check();
        }
        if app.cfg().auto_update && available().is_some_and(|(v, _, _)| !memory().blocked.contains(&v)) {
            if let Err(e) = install(&app, &handle, true) {
                found(|f| f.error = e);
            }
        }
        std::thread::sleep(secs("YT_UPDATE_TAKT", 120));
    }
}

fn status() -> Value {
    let m = memory();
    let (checked, error) = found(|f| (f.checked, f.error.clone()));
    json!({
        "version": VERSION,
        "available": available().map(|x| x.0),
        "previous": if cfg!(windows) { previous().map(|x| x.0) } else { None },
        "last": m.last,
        "blocked": m.blocked,
        "checked": checked,
        "error": error,
        "installs": cfg!(windows),
    })
}

#[tauri::command]
pub fn update_status() -> Value {
    status()
}

#[tauri::command(async)]
pub fn update_check() -> Value {
    check();
    status()
}

#[tauri::command(async)]
pub fn update_install(app: State<Shared>, handle: AppHandle) -> Result<(), String> {
    install(app.inner(), &handle, false)
}

#[tauri::command(async)]
pub fn update_rollback(app: State<Shared>, handle: AppHandle) -> Result<(), String> {
    let (version, file) = previous().ok_or("Es gibt keine frühere Fassung")?;
    if !idle(app.inner(), &handle, false) {
        return Err("Gerade läuft ein Diktat".into());
    }
    let mut m = memory();
    m.blocked.push(VERSION.into()); // sonst käme die verlassene Fassung gleich von allein wieder
    remember(&m);
    swap(&handle, &file, &version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(number("2.10.0") > number("2.9.9"));
        assert!(number("kaputt") == [0; 3]);
    }
}
