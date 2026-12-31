//! Fehlende Sprachmodelle beim Start selbst holen. Geladen wird mit dem curl des Systems (Windows und macOS
//! bringen es mit), mit Fortsetzen nach Abbrüchen; erst nach passender Prüfsumme kommt die Datei an ihren Platz.

use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use sha2::{Digest, Sha256};

pub struct Model {
    pub file: &'static str,
    pub url: &'static str,
    pub sha: &'static str,
    pub size: u64,
}

/// Beide MIT-Lizenz.
pub const WHISPER: Model = Model {
    file: "ggml-large-v3-turbo.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
    sha: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
    size: 1_624_555_275,
};
/// Kleines Modell für die Live-Vorschau (MIT).
pub const PREVIEW: Model = Model {
    file: "ggml-large-v3-turbo-q5_0.bin",
    url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
    sha: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    size: 574_041_195,
};
pub const VAD: Model = Model {
    file: "ggml-silero-v5.1.2.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin",
    sha: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
    size: 885_098,
};

/// Was noch geholt werden muss. Wer schon irgendein Whisper-Modell hat, bekommt kein zweites.
pub fn missing(dir: &Path, has_whisper: bool) -> Vec<&'static Model> {
    let mut v = Vec::new();
    if !dir.join(VAD.file).is_file() {
        v.push(&VAD);
    }
    if !has_whisper {
        v.push(&WHISPER);
    }
    v
}

pub fn checksum(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut block = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Lädt ein Modell nach `dir`. `progress` bekommt die schon vorhandenen Bytes.
pub fn fetch(m: &Model, dir: &Path, progress: &mut dyn FnMut(u64)) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Modellordner: {e}"))?;
    let part = dir.join(format!("{}.teil", m.file));
    let have = |p: &Path| std::fs::metadata(p).map_or(0, |x| x.len());
    if have(&part) > m.size {
        std::fs::rename(&part, dir.join(format!("{}.kaputt", m.file))).map_err(|e| e.to_string())?;
    }
    if have(&part) < m.size {
        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        cmd.args(["--fail", "--location", "--silent", "--retry", "5", "--retry-delay", "3", "--connect-timeout", "30", "-C", "-", "-o"])
            .arg(&part)
            .arg(m.url);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        let mut child = cmd.spawn().map_err(|e| format!("curl ließ sich nicht starten: {e}"))?;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            progress(have(&part));
            std::thread::sleep(Duration::from_millis(300));
        };
        if !status.success() {
            return Err("Download unterbrochen. Internet prüfen, dann die Diktiertaste drücken; es geht an derselben Stelle weiter.".into());
        }
    }
    progress(have(&part));
    if checksum(&part).map_err(|e| e.to_string())? != m.sha {
        std::fs::rename(&part, dir.join(format!("{}.kaputt", m.file))).map_err(|e| e.to_string())?;
        return Err("Download beschädigt. Diktiertaste drücken, dann wird neu geladen.".into());
    }
    std::fs::rename(&part, dir.join(m.file)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_resume_and_checksum() {
        let root = std::env::temp_dir().join(format!("yt-dl-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let source = root.join("quelle.bin");
        std::fs::write(&source, b"hallo modell").unwrap();
        let url: &'static str = Box::leak(format!("file:///{}", source.display()).replace('\\', "/").into_boxed_str());
        let sha: &'static str = Box::leak(checksum(&source).unwrap().into_boxed_str());
        let dir = root.join("models");
        std::fs::create_dir_all(&dir).unwrap();
        // Ein halber Download wird fortgesetzt.
        std::fs::write(dir.join("a.bin.teil"), b"hallo").unwrap();
        let good = Model { file: "a.bin", url, sha, size: 12 };
        fetch(&good, &dir, &mut |_| {}).unwrap();
        assert_eq!(std::fs::read(dir.join("a.bin")).unwrap(), b"hallo modell");
        let bad = Model { file: "b.bin", url, sha: "0", size: 12 };
        assert!(fetch(&bad, &dir, &mut |_| {}).is_err());
        assert!(!dir.join("b.bin").exists() && dir.join("b.bin.kaputt").exists());
        assert_eq!(missing(&dir, true).len(), 1);
        assert_eq!(missing(&dir, false).len(), 2);
    }
}
