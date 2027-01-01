//! Merkt sich Lage, Größe und „maximiert“ des Einstellungsfensters.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow, Window};

fn file() -> PathBuf {
    crate::settings::dir().join("fenster.json")
}

/// [x, y, Breite, Höhe, maximiert] in physischen Pixeln; ältere Dateien haben nur [x, y].
fn saved() -> Vec<i32> {
    std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(w: &Window) {
    if w.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(p), Ok(s)) = (w.outer_position(), w.inner_size()) else { return };
    // Maximiert bleiben Lage und Größe von davor gemerkt, damit „Wiederherstellen“ dorthin zurückführt.
    let old = saved();
    let v = if w.is_maximized().unwrap_or(false) && old.len() >= 4 {
        vec![old[0], old[1], old[2], old[3], 1]
    } else {
        vec![p.x, p.y, s.width as i32, s.height as i32, i32::from(w.is_maximized().unwrap_or(false))]
    };
    // Minimierte Fenster meldet Windows weit außerhalb (-32000).
    if p.x > -20_000 && p.y > -20_000 && s.width > 100 && s.height > 100 {
        let _ = std::fs::write(file(), serde_json::to_string(&v).unwrap_or_default());
    }
}

/// Ohne gemerkte Größe: die Ausgangsgröße passend zur UI-Größe. Liegt die gemerkte Stelle auf keinem
/// Bildschirm mehr, kommt das Fenster auf den Hauptbildschirm.
pub fn restore(w: &WebviewWindow, zoom: f64) {
    let v = saved();
    let screen = w.primary_monitor().ok().flatten();
    if v.len() >= 4 {
        let _ = w.set_size(PhysicalSize::new(v[2].max(300) as u32, v[3].max(300) as u32));
    } else if let Some(m) = &screen {
        let max_w = m.size().width as f64 / m.scale_factor() - 40.0;
        let max_h = m.size().height as f64 / m.scale_factor() - 100.0;
        let _ = w.set_size(tauri::LogicalSize::new((780.0 * zoom).min(max_w), (700.0 * zoom).min(max_h)));
    }
    if v.len() < 2 {
        return;
    }
    let (x, y) = (v[0], v[1]);
    let screens: Vec<_> = w
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| (m.position().x, m.position().y, m.size().width as i32, m.size().height as i32))
        .collect();
    if visible(x, y, &screens) {
        let _ = w.set_position(PhysicalPosition::new(x, y));
    } else if let Some(m) = &screen {
        let _ = w.set_position(PhysicalPosition::new(m.position().x + 80, m.position().y + 60));
    }
    if v.get(4) == Some(&1) {
        let _ = w.maximize();
    }
}

/// Ob die Anzeige jetzt durchsichtig ist. `since` merkt sich, seit wann die Maus darauf liegt.
pub fn dwell(since: &mut Option<Instant>, over: bool, now: Instant, after: Duration) -> bool {
    if !over {
        *since = None;
        return false;
    }
    now.duration_since(*since.get_or_insert(now)) >= after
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
        let second = Duration::from_secs(1);
        assert!(!super::dwell(&mut since, true, at(0), second));
        assert!(!super::dwell(&mut since, true, at(999), second));
        assert!(super::dwell(&mut since, true, at(1000), second));
        assert!(!super::dwell(&mut since, false, at(1100), second));
        assert!(!super::dwell(&mut since, true, at(1200), second));
        assert!(super::dwell(&mut since, true, at(1200), Duration::ZERO));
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
