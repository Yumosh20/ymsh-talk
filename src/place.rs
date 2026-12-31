//! Merkt sich, wo das Einstellungsfenster zuletzt stand. Die Größe ergibt sich aus dem Inhalt.

use std::path::PathBuf;

use tauri::{PhysicalPosition, WebviewWindow};

fn file() -> PathBuf {
    crate::settings::dir().join("fenster.json")
}

pub fn save(x: i32, y: i32) {
    // Minimierte Fenster meldet Windows weit außerhalb (-32000).
    if x > -20_000 && y > -20_000 {
        let _ = std::fs::write(file(), format!("[{x},{y}]"));
    }
}

/// Liegt die gemerkte Stelle auf keinem Bildschirm mehr, kommt das Fenster auf den Hauptbildschirm.
pub fn restore(w: &WebviewWindow) {
    let Some([x, y]) = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice::<[i32; 2]>(&b).ok()) else {
        return;
    };
    let screens: Vec<_> = w
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| (m.position().x, m.position().y, m.size().width as i32, m.size().height as i32))
        .collect();
    if visible(x, y, &screens) {
        let _ = w.set_position(PhysicalPosition::new(x, y));
    } else if let Ok(Some(m)) = w.primary_monitor() {
        let _ = w.set_position(PhysicalPosition::new(m.position().x + 80, m.position().y + 60));
    }
}

/// Die Titelleiste muss greifbar bleiben.
fn visible(x: i32, y: i32, screens: &[(i32, i32, i32, i32)]) -> bool {
    screens.iter().any(|&(sx, sy, w, h)| x + 200 > sx && x + 100 < sx + w && y >= sy - 10 && y + 60 < sy + h)
}

#[cfg(test)]
mod tests {
    #[test]
    fn off_screen_positions_are_rejected() {
        let screens = [(0, 0, 3840, 2160), (-1920, 520, 1920, 1080)];
        assert!(super::visible(100, 100, &screens));
        assert!(super::visible(-1800, 600, &screens));
        assert!(!super::visible(5000, 100, &screens));
        assert!(!super::visible(100, 2150, &screens));
    }
}
