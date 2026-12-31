//! Rotes Aufblinken über ganze Bildschirme, wenn das Mikrofon nichts liefert. Die Fenster nehmen
//! keinen Fokus, lassen Klicks durch und verschwinden nach gut einer Sekunde wieder.

use std::time::Duration;

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::settings::Settings;

#[derive(serde::Serialize, Clone)]
pub struct Monitor {
    pub name: String,
    pub label: String,
    pub primary: bool,
}

/// Alle Bildschirme; schreibt die Liste auch nach monitore.json, damit ymshNokta sie zeigen kann.
pub fn list(handle: &AppHandle) -> Vec<Monitor> {
    let primary = handle.primary_monitor().ok().flatten().and_then(|m| m.name().cloned());
    let list: Vec<Monitor> = handle
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let name = m.name().cloned().unwrap_or_else(|| format!("Monitor {}", i + 1));
            let primary = Some(&name) == primary.as_ref();
            let mark = if primary { " (Haupt)" } else { "" };
            let label = format!("Monitor {} · {} × {}{mark}", i + 1, m.size().width, m.size().height);
            Monitor { name, label, primary }
        })
        .collect();
    if let Ok(json) = serde_json::to_vec_pretty(&list) {
        let dir = crate::settings::dir();
        let _ = std::fs::write(dir.join("monitore.json"), json);
    }
    list
}

/// Welche Bildschirme gewarnt werden. Ist von der Auswahl keiner mehr da, der Hauptbildschirm.
fn wanted(mode: &str, chosen: &[String], names: &[(String, bool)]) -> Vec<usize> {
    let pick = |test: &dyn Fn(&(String, bool)) -> bool| -> Vec<usize> {
        names.iter().enumerate().filter(|(_, n)| test(n)).map(|(i, _)| i).collect()
    };
    let hit = match mode {
        "aus" => return Vec::new(),
        "alle" => pick(&|_| true),
        "auswahl" => pick(&|n| chosen.contains(&n.0)),
        _ => Vec::new(),
    };
    if !hit.is_empty() {
        return hit;
    }
    let main = pick(&|n| n.1);
    if main.is_empty() && !names.is_empty() { vec![0] } else { main }
}

/// Nicht aus dem Hauptthread aufrufen: baut Fenster und wartet, bis sie wieder weg sind.
pub fn flash(handle: &AppHandle, cfg: &Settings) {
    let monitors = handle.available_monitors().unwrap_or_default();
    let names: Vec<(String, bool)> = list(handle).into_iter().map(|m| (m.name, m.primary)).collect();
    let mut open = Vec::new();
    for i in wanted(&cfg.warn, &cfg.warn_monitors, &names) {
        let Some(m) = monitors.get(i) else { continue };
        let label = format!("warn{i}");
        if handle.get_webview_window(&label).is_some() {
            continue;
        }
        let built = WebviewWindowBuilder::new(handle, &label, WebviewUrl::App("flash.html".into()))
            .title("Yumosh Talk Warnung")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .focusable(false)
            .visible(false)
            .build();
        let Ok(w) = built else { continue };
        #[cfg(target_os = "macos")]
        let _ = w.set_visible_on_all_workspaces(true);
        let at = PhysicalPosition::new(m.position().x, m.position().y);
        let _ = w.set_ignore_cursor_events(true);
        let _ = w.set_position(at);
        let _ = w.set_size(PhysicalSize::new(m.size().width, m.size().height));
        let _ = w.set_position(at);
        let _ = w.show();
        open.push(w);
    }
    if !open.is_empty() {
        std::thread::sleep(Duration::from_millis(1900));
    }
    for w in open {
        let _ = w.destroy();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn chosen_screens_with_main_as_fallback() {
        let names = [("a".to_string(), false), ("b".to_string(), true)];
        assert_eq!(super::wanted("aus", &[], &names), Vec::<usize>::new());
        assert_eq!(super::wanted("haupt", &[], &names), [1]);
        assert_eq!(super::wanted("alle", &[], &names), [0, 1]);
        assert_eq!(super::wanted("auswahl", &["a".into()], &names), [0]);
        assert_eq!(super::wanted("auswahl", &["weg".into()], &names), [1]);
    }
}
