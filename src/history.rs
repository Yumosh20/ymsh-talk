//! Verlauf der Diktate: eine Zeile je Diktat, nur lokal. Die Datei wird nur ergänzt; beim
//! Zurücksetzen wandert sie ins Archiv daneben, gelöscht wird nichts.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(serde::Serialize, Debug, PartialEq)]
pub struct Entry {
    text: String,
    /// Vom Benutzer abgebrochen: nur gemerkt, nie kopiert oder eingefügt.
    cancelled: bool,
}

fn dir() -> PathBuf {
    crate::settings::dir()
}

fn file() -> PathBuf {
    dir().join("verlauf.jsonl")
}

pub fn add(text: &str, cancelled: bool) {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut line = serde_json::json!({ "zeit": time, "text": text });
    if cancelled {
        line["abgebrochen"] = true.into();
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file()) {
        let _ = writeln!(f, "{line}");
    }
}

/// Die neuesten Einträge zuerst.
fn latest(content: &str, count: usize) -> Vec<Entry> {
    content
        .lines()
        .rev()
        .filter_map(|l| {
            let v = serde_json::from_str::<serde_json::Value>(l).ok()?;
            Some(Entry { text: v["text"].as_str()?.into(), cancelled: v["abgebrochen"] == true })
        })
        .take(count)
        .collect()
}

#[tauri::command]
pub fn history() -> Vec<Entry> {
    latest(&std::fs::read_to_string(file()).unwrap_or_default(), 30)
}

/// Archiviert den Verlauf; `stamp` ist die Ortszeit als JJJJMMTT-HHMMSS. Liefert den Archivnamen.
fn archive(dir: &Path, stamp: &str) -> Result<String, String> {
    if stamp.is_empty() || !stamp.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return Err("Ungültiger Zeitstempel".into());
    }
    let current = dir.join("verlauf.jsonl");
    if std::fs::metadata(&current).map_or(true, |m| m.len() == 0) {
        return Err("Der Verlauf ist leer".into());
    }
    let mut name = format!("verlauf.{stamp}.alt.jsonl");
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("verlauf.{stamp}-{n}.alt.jsonl");
    }
    std::fs::rename(current, dir.join(&name)).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Setzt ein Archiv wieder vor die seither neu entstandenen Zeilen. Das Archiv bleibt liegen.
fn restore(dir: &Path, name: &str) -> Result<(), String> {
    if !name.starts_with("verlauf.") || !name.ends_with(".alt.jsonl") || name.contains(['/', '\\']) {
        return Err("Kein Archiv".into());
    }
    let mut all = std::fs::read_to_string(dir.join(name)).map_err(|e| e.to_string())?;
    all += &std::fs::read_to_string(dir.join("verlauf.jsonl")).unwrap_or_default();
    let temp = dir.join("verlauf.jsonl.neu");
    std::fs::write(&temp, all).map_err(|e| e.to_string())?;
    std::fs::rename(temp, dir.join("verlauf.jsonl")).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn history_reset(stamp: String) -> Result<String, String> {
    archive(&dir(), &stamp)
}

#[tauri::command]
pub fn history_restore(name: String) -> Result<(), String> {
    restore(&dir(), &name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_cancelled_marked_and_broken_lines_skipped() {
        let content = "{\"text\":\"eins\"}\nkaputt\n{\"text\":\"zwei\",\"abgebrochen\":true}\n";
        let got: Vec<(String, bool)> = latest(content, 5).into_iter().map(|e| (e.text, e.cancelled)).collect();
        assert_eq!(got, [("zwei".into(), true), ("eins".into(), false)]);
    }

    #[test]
    fn reset_archives_and_undo_restores_before_newer_lines() {
        let dir = std::env::temp_dir().join(format!("talk-verlauf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("verlauf.jsonl"), "alt\n").unwrap();
        let name = archive(&dir, "20261229-120000").unwrap();
        assert!(!dir.join("verlauf.jsonl").exists());
        assert!(archive(&dir, "20261229-120001").is_err());
        std::fs::write(dir.join("verlauf.jsonl"), "neu\n").unwrap();
        restore(&dir, &name).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("verlauf.jsonl")).unwrap(), "alt\nneu\n");
        assert!(dir.join(&name).exists());
        assert!(restore(&dir, "..\\x.alt.jsonl").is_err());
    }
}
