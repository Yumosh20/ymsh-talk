//! Merkt sich, wo das Einstellungsfenster zuletzt stand. Die Größe ergibt sich aus dem Inhalt.

use std::path::PathBuf;
use std::time::{Duration, Instant};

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

/// So lange muss die Maus auf der Aufnahme-Anzeige liegen, bis diese durchsichtig wird.
const DWELL: Duration = Duration::from_secs(1);

/// Ob die Anzeige jetzt durchsichtig ist. `since` merkt sich, seit wann die Maus darauf liegt.
pub fn dwell(since: &mut Option<Instant>, over: bool, now: Instant) -> bool {
    if !over {
        *since = None;
        return false;
    }
    now.duration_since(*since.get_or_insert(now)) >= DWELL
}

/// Die Anzeige lässt alle Klicks durch und bekommt deshalb keine Mausereignisse: Zeigerstand abfragen.
pub fn pointer_on(w: &WebviewWindow) -> bool {
    let (Ok(c), Ok(p), Ok(s)) = (w.cursor_position(), w.outer_position(), w.outer_size()) else {
        return false;
    };
    inside(c.x - f64::from(p.x), c.y - f64::from(p.y), s.width, s.height)
}

fn inside(x: f64, y: f64, w: u32, h: u32) -> bool {
    x >= 0.0 && y >= 0.0 && x < f64::from(w) && y < f64::from(h)
}

/// Die Titelleiste muss greifbar bleiben.
fn visible(x: i32, y: i32, screens: &[(i32, i32, i32, i32)]) -> bool {
    screens.iter().any(|&(sx, sy, w, h)| x + 200 > sx && x + 100 < sx + w && y >= sy - 10 && y + 60 < sy + h)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    #[test]
    fn overlay_turns_clear_after_one_second_and_back_at_once() {
        let (mut since, t) = (None, Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!super::dwell(&mut since, true, at(0)));
        assert!(!super::dwell(&mut since, true, at(999)));
        assert!(super::dwell(&mut since, true, at(1000)));
        assert!(!super::dwell(&mut since, false, at(1100)));
        assert!(!super::dwell(&mut since, true, at(1200)));
        assert!(super::inside(0.0, 0.0, 620, 118) && super::inside(619.0, 117.0, 620, 118));
        assert!(!super::inside(620.0, 0.0, 620, 118) && !super::inside(5.0, -1.0, 620, 118));
    }

    #[test]
    fn off_screen_positions_are_rejected() {
        let screens = [(0, 0, 3840, 2160), (-1920, 520, 1920, 1080)];
        assert!(super::visible(100, 100, &screens));
        assert!(super::visible(-1800, 600, &screens));
        assert!(!super::visible(5000, 100, &screens));
        assert!(!super::visible(100, 2150, &screens));
    }
}
