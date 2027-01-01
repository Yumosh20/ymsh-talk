//! Einstellungen. Beim ersten Start werden die der alten Fassung übernommen.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Tastenkürzel wie "PageDown" oder "Control+Shift+Space".
    pub hotkey: String,
    pub hot_label: String,
    /// Zweite Taste: Diktat als E-Mail ausformulieren. Leer = keine.
    pub mail_hotkey: String,
    pub mail_hot_label: String,
    /// Dritte Taste: dieses Diktat von Versprechern bereinigen. Leer = keine.
    pub fix_hotkey: String,
    pub fix_hot_label: String,
    /// Jedes Diktat bereinigen, nicht nur das über die dritte Taste.
    pub fix: bool,
    /// Eigene Regeln für die Bereinigung.
    pub fix_rules: String,
    /// Taste, die zweimal kurz gedrückt das laufende Diktat verwirft. Leer = keine.
    pub cancel_hotkey: String,
    pub cancel_hot_label: String,
    /// Im Modus Umschalten: Auslöser gedrückt halten verwirft.
    pub hold_cancel: bool,
    pub mode: String,
    pub copy: bool,
    pub insert: bool,
    /// Gerätename, leer = Standardmikrofon.
    pub mic: String,
    pub autostart: bool,
    /// Neue Fassungen still einspielen, wenn kein Diktat läuft (nur Windows).
    pub auto_update: bool,
    pub lang: String,
    pub model: String,
    /// Neben einem großen Modell rechnet ein kleines die Live-Vorschau.
    pub quick_preview: bool,
    pub ui_scale: u32,
    /// "dunkel", "glas", "schwarz" oder "hell".
    pub theme: String,
    /// Akzentfarbe als #rrggbb; beim Glas ist sie die Tönung.
    pub accent: String,
    /// Füllwörter wie "äh" und "ähm" streichen.
    pub fillers: bool,
    /// Schreibregeln: Satzanfänge groß, Leerzeichen nach Satzzeichen, Leerzeichen am Ende des Eingefügten.
    pub capitals: bool,
    pub punct_space: bool,
    pub end_space: bool,
    /// Eigene Wörter, eine Zeile je Eintrag: "gehört = richtig".
    pub words: String,
    /// Diktate in verlauf.jsonl mitschreiben.
    pub history: bool,
    /// So lange liegt die Maus auf der Anzeige, bis sie durchsichtig wird (ms).
    pub peek: u32,
    /// Zeile mit der Tastenbelegung auf der Anzeige.
    pub key_hint: bool,
    /// Deckkraft der Zeilenstreifen in Prozent.
    pub stripes: u32,
    /// Glas: Milchigkeit (Weichzeichnung und weißer Schleier) und Tönung, je 0 bis 100.
    pub frost: u32,
    pub tint: u32,
    /// Overlay nach dem Fertigwerden: so lange bleibt es stehen und so lange blendet es aus (ms).
    pub linger: u32,
    pub fade: u32,
    /// Rotes Aufblinken ohne Mikrofonsignal: "aus", "haupt", "alle" oder "auswahl".
    pub warn: String,
    pub warn_monitors: Vec<String>,
    /// Im Fenster umbelegte Tasten (nur Abweichungen) und gezogene Kastenhöhen in px.
    pub tasten: std::collections::BTreeMap<String, String>,
    pub hoehen: std::collections::BTreeMap<String, u32>,
}

impl Default for Settings {
    fn default() -> Self {
        // Am MacBook gibt es keine Bild-Tasten, deshalb andere Vorgaben.
        let mac = cfg!(target_os = "macos");
        Settings {
            hotkey: "Control+Shift+Space".into(),
            hot_label: if mac { "⌃ + ⇧ + Leertaste" } else { "Strg + Umschalt + Leertaste" }.into(),
            mail_hotkey: if mac { "Alt+Shift+Space" } else { "Alt+PageDown" }.into(),
            mail_hot_label: if mac { "⌥ + ⇧ + Leertaste" } else { "Alt + Bild ↓" }.into(),
            fix_hotkey: if mac { "Control+Alt+Space" } else { "Control+Alt+PageDown" }.into(),
            fix_hot_label: if mac { "⌃ + ⌥ + Leertaste" } else { "Strg + Alt + Bild ↓" }.into(),
            fix: false,
            fix_rules: String::new(),
            cancel_hotkey: "Escape".into(),
            cancel_hot_label: "Esc".into(),
            hold_cancel: true,
            mode: "toggle".into(),
            copy: true,
            insert: true,
            mic: String::new(),
            autostart: false,
            auto_update: true,
            lang: "auto".into(),
            model: if mac { "large-v3-q5_0" } else { "large-v3-turbo" }.into(),
            quick_preview: true,
            ui_scale: 100,
            theme: "dunkel".into(),
            accent: "#ff6a1a".into(),
            fillers: true,
            capitals: true,
            punct_space: true,
            end_space: true,
            words: String::new(),
            history: true,
            peek: 300,
            key_hint: true,
            stripes: 45,
            frost: 35,
            tint: 50,
            linger: 2500,
            fade: 300,
            warn: "haupt".into(),
            warn_monitors: Vec::new(),
            tasten: Default::default(),
            hoehen: Default::default(),
        }
    }
}

pub(crate) fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("YT_TEST_DIR") {
        return d.into();
    }
    dirs::config_dir().unwrap_or_default().join("yumosh Talk")
}

fn path() -> PathBuf {
    dir().join("einstellungen-v2.json")
}

fn vk_code(vk: u64) -> Option<String> {
    let fixed = match vk {
        0x20 => "Space",
        0x0D => "Enter",
        0x09 => "Tab",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x23 => "End",
        0x24 => "Home",
        0x2D => "Insert",
        0x2E => "Delete",
        0x13 => "Pause",
        0x91 => "ScrollLock",
        _ => "",
    };
    match vk {
        _ if !fixed.is_empty() => Some(fixed.into()),
        0x30..=0x39 => Some(format!("Digit{}", vk - 0x30)),
        0x41..=0x5A => Some(format!("Key{}", vk as u8 as char)),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => None,
    }
}

/// Liest die Einstellungen der Go-Fassung. Autostart bleibt aus, damit nicht beide starten.
fn import_old() -> Option<Settings> {
    let raw = std::fs::read(dir().join("einstellungen.json")).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let mut s = Settings::default();
    if let Some(code) = v["hotVk"].as_u64().and_then(vk_code) {
        let mods = v["hotMods"].as_u64().unwrap_or(0);
        let mut parts: Vec<&str> = [(2, "Control"), (4, "Shift"), (1, "Alt"), (8, "Super")]
            .iter()
            .filter(|(bit, _)| mods & bit != 0)
            .map(|(_, n)| *n)
            .collect();
        parts.push(&code);
        s.hotkey = parts.join("+");
        if let Some(l) = v["hotLabel"].as_str() {
            s.hot_label = l.into();
        }
    }
    s.mode = v["mode"].as_str().unwrap_or("toggle").into();
    s.lang = v["lang"].as_str().unwrap_or("auto").into();
    s.copy = v["copy"].as_bool().unwrap_or(true);
    s.insert = v["insert"].as_bool().unwrap_or(true);
    s.ui_scale = v["uiScale"].as_u64().unwrap_or(100) as u32;
    Some(s)
}

impl Settings {
    /// Die Tasten, die immer belegt sind.
    pub fn keys(&self) -> [&str; 3] {
        [&self.hotkey, &self.mail_hotkey, &self.fix_hotkey]
    }

    /// Änderungszeit der Datei, um Änderungen von außen (ymshNokta) zu bemerken.
    pub fn changed() -> Option<std::time::SystemTime> {
        std::fs::metadata(path()).and_then(|m| m.modified()).ok()
    }

    /// Nur eine vollständig lesbare Datei; halb Geschriebenes wird nicht übernommen.
    pub fn read() -> Option<Self> {
        let mut s: Settings = serde_json::from_slice(&std::fs::read(path()).ok()?).ok()?;
        s.clamp();
        Some(s)
    }

    pub fn load() -> Self {
        let mut s: Settings = std::fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .or_else(import_old)
            .unwrap_or_default();
        s.clamp();
        s
    }

    pub fn clamp(&mut self) {
        self.ui_scale = self.ui_scale.clamp(70, 250);
        self.stripes = self.stripes.min(100);
        self.frost = self.frost.min(100);
        self.tint = self.tint.min(100);
        self.linger = self.linger.min(5000);
        self.fade = self.fade.min(1000);
        self.peek = self.peek.min(2000);
        if !["aus", "haupt", "alle", "auswahl"].contains(&self.warn.as_str()) {
            self.warn = "haupt".into();
        }
        if !["dunkel", "glas", "schwarz", "hell"].contains(&self.theme.as_str()) {
            self.theme = "dunkel".into();
        }
        let hex = self.accent.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if !hex {
            self.accent = "#ff6a1a".into();
        }
        if self.mode != "hold" {
            self.mode = "toggle".into();
        }
        if !["de", "tr", "en", "auto"].contains(&self.lang.as_str()) {
            self.lang = "auto".into();
        }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(dir());
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path(), b);
        }
    }
}
