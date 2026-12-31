# ymshTalk

**Diktieren per Taste. Die Erkennung läuft lokal.** Taste drücken, sprechen, der Text steht im aktiven Textfeld. Nichts verlässt den Rechner.

## Herunterladen (Windows)

[**ymshTalk-Setup.exe**](https://github.com/Yumosh20/ymsh-talk/releases/latest/download/ymshTalk-Setup.exe) starten. Braucht eine Grafikkarte mit Vulkan (NVIDIA, AMD, Intel) und WebView2. Das Sprachmodell (etwa 1,6 GB, MIT) lädt das Setup nach Rückfrage von huggingface.co. Die Programme sind nicht signiert; Windows SmartScreen fragt deshalb nach.

Am Mac gibt es keine fertige Datei: selbst bauen mit `./bauen_mac.sh`. **Diese Fassung ist am Mac ungetestet.**

## Was es kann

- **Überall diktieren** per Tastenkürzel, als Umschalten oder gedrückt halten.
- **whisper.cpp** auf der eigenen Grafikkarte, mit Live-Anzeige beim Sprechen.
- **Eigene Wörter**, Ersetzungen und Füllwortfilter.
- **Als E-Mail** ausformulieren und Versprecher korrigieren (optional, mit lokalem Ollama).
- **Themes**: Dunkel, Glas, Schwarz, Hell mit freier Akzentfarbe.

## Updates

ymshTalk sieht beim Start und alle sechs Stunden in diesem Repository nach, ohne Konto und ohne Schlüssel. Unter Windows wird die neue Fassung still eingespielt, wenn kein Diktat läuft und das Fenster zu ist; die alte bleibt unter `alt` liegen. Startet die neue nicht, kommt die vorige zurück. Abschalten, „Jetzt prüfen“ und „Zurück auf …“ stehen in den Einstellungen.

## Selbst bauen

Windows: `bauen.ps1` (Rust, Visual Studio C++ Build Tools, CMake, Vulkan SDK, libclang). `bauen.ps1 test` lässt die Tests laufen. Das Setup entsteht aus `installer/`.
Kommandozeile: `--hidden`, `--toggle`, `--toggle-mail`, `--cancel`, `--devices`, `--transcribe datei.wav [de|tr|en|auto]`.

`vendor/whisper-rs-sys` ist eine Kopie von whisper-rs-sys 0.15.0 mit einer geänderten Zeile in `vulkan-shaders-gen.cpp` (nötig für neuere Vulkan SDKs).

Lizenz: [MIT](LICENSE). Fremde Bestandteile: [THIRD_PARTY.md](THIRD_PARTY.md). Änderungen: [CHANGELOG.md](CHANGELOG.md).
