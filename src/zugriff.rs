//! macOS-Freigaben: was fehlt, wofür, und ein Knopf je Freigabe. Der Stand wird abgefragt, ohne
//! dass macOS dabei einen Dialog zeigt; Dialoge kommen nur auf Knopfdruck.

use serde_json::{json, Value};

const SEITE: &str = "x-apple.systempreferences:com.apple.preference.security?";

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_void};
    type Ref = *const c_void;

    #[link(name = "AVFoundation", kind = "framework")]
    extern "C" {
        static AVMediaTypeAudio: Ref;
    }
    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Ref;
        fn sel_registerName(name: *const c_char) -> Ref;
        fn objc_msgSend();
    }
    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        static kAXTrustedCheckOptionPrompt: Ref;
        fn AXIsProcessTrusted() -> u8;
        fn AXIsProcessTrustedWithOptions(options: Ref) -> u8;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFBooleanTrue: Ref;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFDictionaryCreate(a: Ref, keys: *const Ref, values: *const Ref, n: isize, k: Ref, v: Ref) -> Ref;
        fn CFRelease(r: Ref);
    }

    /// 0 noch nicht gefragt, 1 gesperrt, 2 abgelehnt, 3 erlaubt.
    pub fn mikrofon() -> isize {
        unsafe {
            let send: unsafe extern "C" fn(Ref, Ref, Ref) -> isize = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            send(
                objc_getClass(c"AVCaptureDevice".as_ptr()),
                sel_registerName(c"authorizationStatusForMediaType:".as_ptr()),
                AVMediaTypeAudio,
            )
        }
    }

    pub fn bedienungshilfen() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Zeigt den Systemdialog und trägt das Programm in die Liste ein.
    pub fn bedienungshilfen_anfragen() {
        unsafe {
            let (key, value) = (kAXTrustedCheckOptionPrompt, kCFBooleanTrue);
            let options = CFDictionaryCreate(
                std::ptr::null(),
                &key,
                &value,
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            AXIsProcessTrustedWithOptions(options);
            CFRelease(options);
        }
    }
}

/// Fehlt etwas? Dann zeigt sich das Fenster auch beim stillen Start.
pub fn etwas_fehlt() -> bool {
    liste().iter().any(|r| r["stand"] != "ok")
}

/// Darf das Mikrofon ohne Nachfrage geöffnet werden?
pub fn mikrofon_erlaubt() -> bool {
    #[cfg(target_os = "macos")]
    return mac::mikrofon() == 3;
    #[cfg(not(target_os = "macos"))]
    true
}

fn zeile(id: &str, name: &str, wofuer: &str, stand: &str, hinweis: &str) -> Value {
    json!({ "id": id, "name": name, "wofuer": wofuer, "stand": stand, "hinweis": hinweis })
}

/// Stand aller Freigaben; unter Windows leer. `stand`: ok, fehlt oder offen (noch nie gefragt).
pub fn liste() -> Vec<Value> {
    #[cfg(target_os = "macos")]
    {
        let mic = match mac::mikrofon() {
            3 => "ok",
            0 => "offen",
            _ => "fehlt",
        };
        let ax = mac::bedienungshilfen();
        return vec![
            zeile("mikrofon", "Mikrofon", "Aufnehmen, was du diktierst.", mic, ""),
            zeile(
                "bedienung",
                "Bedienungshilfen",
                "Den Text direkt ins aktive Textfeld einfügen (⌘V). Ohne sie landet er nur in der Zwischenablage.",
                if ax { "ok" } else { "fehlt" },
                if ax { "" } else { "Steht der Schalter dort schon auf an, den Eintrag ymshTalk mit „−“ entfernen und hier neu anfragen." },
            ),
        ];
    }
    #[cfg(not(target_os = "macos"))]
    Vec::new()
}

pub fn adresse(id: &str) -> Option<String> {
    let anker = match id {
        "mikrofon" => "Privacy_Microphone",
        "bedienung" => "Privacy_Accessibility",
        _ => return None,
    };
    Some(format!("{SEITE}{anker}"))
}

/// Knopf einer Freigabe: erstmals anfragen, sonst die passende Einstellungsseite öffnen.
/// `mikrofon_oeffnen` löst den Systemdialog für das Mikrofon aus.
pub fn anfordern(id: &str, mikrofon_oeffnen: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let url = adresse(id).ok_or("Unbekannte Freigabe")?;
    #[cfg(target_os = "macos")]
    {
        if id == "mikrofon" && mac::mikrofon() == 0 {
            return mikrofon_oeffnen();
        }
        // Beim ersten Klick nur der Systemdialog (er trägt ymshTalk in die Liste ein und führt selbst
        // dorthin). Beides zugleich legt Dialog und Einstellungen übereinander.
        static GEFRAGT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if id == "bedienung" && !mac::bedienungshilfen() && !GEFRAGT.swap(true, std::sync::atomic::Ordering::SeqCst) {
            mac::bedienungshilfen_anfragen();
            return Ok(());
        }
        std::process::Command::new("open").arg(url).status().map_err(|e| e.to_string())?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (url, mikrofon_oeffnen);
    Ok(())
}

/// Beendet das Programm und öffnet es gleich wieder.
pub fn neustart() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let bundle = exe.ancestors().find(|p| p.extension().is_some_and(|x| x == "app")).ok_or("Nur aus der App heraus möglich")?;
        // Erst wenn diese Fassung weg ist, sonst reicht der Start nur an sie weiter.
        std::process::Command::new("/bin/sh")
            .args(["-c", "while kill -0 \"$1\" 2>/dev/null; do sleep 0.3; done; open \"$2\"", "sh"])
            .arg(std::process::id().to_string())
            .arg(bundle)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn jede_freigabe_hat_eine_seite() {
        for r in super::liste() {
            assert!(super::adresse(r["id"].as_str().unwrap()).unwrap().contains("Privacy_"));
        }
        assert!(super::adresse("sonst").is_none());
    }
}
