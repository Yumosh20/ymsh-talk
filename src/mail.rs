//! "Als Mail": ein Diktat mit dem lokalen Ollama ausformulieren. Nichts verlässt den Rechner.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

const MODELS: [&str; 2] = ["qwen3:8b", "qwen3:14b"];
const DEFAULT_STYLE: &str = "Kurz, klar und freundlich. Anrede wie im Diktat (du oder Sie), ohne Hinweis darauf: du.\n\
Keine Floskeln, keine Ausschmückungen. Grußformel: Viele Grüße.\n";
const RULES: &str = "Du machst aus einem diktierten Text eine fertige E-Mail in der Sprache des Diktats. \
Nutze ausschließlich Inhalte aus dem Diktat und erfinde nichts dazu. Setze Anrede, Absätze und Grußformel. \
Namen nur, wenn sie diktiert wurden. E-Mail-Adressen, Zahlen und Links unverändert übernehmen. \
Antworte nur mit dem Mailtext, ohne Betreff und ohne Kommentar.\n\nStil der Person:\n";

fn style_file() -> PathBuf {
    crate::settings::dir().join("stil-mail.md")
}

/// Legt die Stilvorgabe an, damit man sie bearbeiten kann.
pub fn ensure_style() {
    if !style_file().exists() {
        let _ = std::fs::write(style_file(), DEFAULT_STYLE);
    }
}

pub(crate) fn post(path: &str, body: &str, wait: Duration) -> Result<serde_json::Value, String> {
    let address = "127.0.0.1:11434";
    let mut stream = TcpStream::connect_timeout(&address.parse().map_err(|_| "Adresse")?, Duration::from_secs(2))
        .map_err(|_| "Ollama läuft nicht".to_string())?;
    let _ = stream.set_read_timeout(Some(wait));
    // HTTP/1.0: die Antwort kommt am Stück und endet mit dem Schließen.
    let request = format!(
        "POST {path} HTTP/1.0\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).map_err(|e| format!("Ollama antwortet nicht: {e}"))?;
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer.split_once("\r\n\r\n").ok_or("Leere Antwort von Ollama")?;
    if !head.lines().next().is_some_and(|l| l.contains(" 200")) {
        return Err(format!("Ollama: {}", body.trim()));
    }
    serde_json::from_str(body).map_err(|e| format!("Ollama: {e}"))
}

pub fn write(dictation: &str) -> Result<String, String> {
    let style = std::fs::read_to_string(style_file()).unwrap_or_else(|_| DEFAULT_STYLE.into());
    let mut last = String::new();
    for model in MODELS {
        let body = serde_json::json!({
            "model": model, "stream": false, "think": false, "keep_alive": "5m",
            "options": { "temperature": 0.2, "num_ctx": 4096 },
            "messages": [
                { "role": "system", "content": format!("{RULES}{style}") },
                { "role": "user", "content": dictation },
            ],
        });
        match post("/api/chat", &body.to_string(), Duration::from_secs(90)) {
            Ok(v) => {
                let text = v["message"]["content"].as_str().unwrap_or("").trim();
                return if text.is_empty() { Err("Leere Antwort von Ollama".into()) } else { Ok(text.into()) };
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}
