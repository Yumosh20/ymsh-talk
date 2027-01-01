# Changelog

## 2.27.0 · 01.01.2027

- Aufgeräumtes Einstellungsfenster: links Diktat, Tasten, Anzeige, Text, Aussehen und Programm, Erklärungen hinter „?“
- Das Fenster lässt sich frei ziehen und maximieren; breiter gibt mehr Spalten, Größe und Lage werden gemerkt
- Neuer Regler „Durchsichtig unter der Maus nach“ (sofort bis 2 s, ab Werk 0,3 s), auch der Übergang ist flinker

## 2.26.0 · 01.01.2027

- Liegt die Maus 1 Sekunde auf der Aufnahme-Anzeige, blinkt ihr Rahmen und sie wird durchsichtig, nur die Pegelkurve bleibt schwach sichtbar; Maus weg, wieder normal. Die Aufnahme läuft weiter
- Die Zeile mit der Tastenbelegung auf der Anzeige lässt sich ausschalten
- Die Pegelkurve hat auch bei langen Tastennamen Platz, sobald die Zeile unsichtbar ist

## 2.25.0 · 31.12.2026

- ymshTalk aktualisiert sich still selbst, wenn kein Diktat läuft und das Fenster zu ist; abschaltbar in den Einstellungen
- Startet eine neue Fassung nicht, kommt die vorige von allein zurück; „Zurück auf …“ geht auch von Hand

## 2.24.0 · 31.12.2026

- Korrektur-Modus: aus „am Montag, nein, am Dienstag“ wird „am Dienstag“. Eigene Taste (Strg+Alt+Bild ↓) oder Schalter für jedes Diktat, mit eigenen Regeln, lokal mit Ollama
- Eigenständiges Setup (ymshTalk-Setup.exe) auf diesem Stand: installiert Talk als eigenes Programm

## 2.23.0 · 31.12.2026

- Beim Abbrechen blinkt das eingeblendete Feld rot und blendet dann aus, egal welche Akzentfarbe

## 2.22.0 · 31.12.2026

- Neue Schreibregeln als Schalter: Satzanfänge großschreiben, Leerzeichen nach Satzzeichen, Leerzeichen am Ende des Eingefügten

## 2.21.0 · 31.12.2026

- Live-Anzeige läuft dem Sprechen viel weniger hinterher: bei großem Modell zeigt ein kleines (574 MB, lädt einmal) die Vorschau, eingefügt wird weiter das Ergebnis des gewählten Modells
- Grafikkarte rechnet schneller (Flash Attention), neue Wörter erscheinen ohne gestaffelte Verzögerung
- Sprache „Automatisch“ wird in der Vorschau nicht mehr bei jedem Durchlauf neu bestimmt
- Neuer Schalter „Schnelle Live-Vorschau“; Modellliste zeigt auch das kleine Turbo-Modell

## 2.20.0 · 30.12.2026

- W macht rückgängig, E wiederholt; beide unter „Tasten im Fenster“ änderbar
- Transkript und Verlauf lassen sich in der Höhe ziehen, „Kästen ab Werk“ setzt zurück
- macOS: Freigaben werden im Fenster angezeigt und je per Knopf angefragt; diese Fassung ist am Mac nicht neu gebaut

## 2.19.0 · 30.12.2026

- Fehlt das Sprachmodell, lädt ymshTalk es beim ersten Start selbst (etwa 1,6 GB), mit Fortschritt und Fortsetzen nach Abbrüchen
- Läuft auch auf einem frisch eingerichteten Windows

## 2.18.0 · 29.12.2026

- Fehler behoben: Ein Tastendruck während der Verarbeitung ging verloren, der nächste startete dann statt zu stoppen

## 2.17.0 · 29.12.2026

- Rotes Aufblinken, wenn vom Mikrofon nichts ankommt (Hauptmonitor, alle oder ausgewählte)
- Fehler behoben: Das Mikrofon konnte beim Tastendruck sofort wieder geschlossen werden
- Ein toter Mikrofonstrom wird während der Aufnahme neu geöffnet
- Jede Aufnahme hinterlässt Länge und Pegel im Protokoll

## 2.16.0 · 29.12.2026

- „Verlauf zurücksetzen“ steht oben in der Überschriftzeile
- Ecke im Textfeld ohne weißes Kästchen

## 2.15.0 · 29.12.2026

- Diktat abbrechen: Esc zweimal drücken oder den Auslöser gedrückt halten; nichts wird kopiert oder eingefügt
- Abgebrochene Diktate stehen rot markiert im Verlauf
- Verlauf zurücksetzen (archiviert, mit Strg+Z zurück)
- Fenster ohne Bildlaufleisten über den Ecken, umbenanntes Mikrofon wird angezeigt

## 2.14.1 · 29.12.2026

- Neues Programmzeichen auch im laufenden Fenster und in der Taskleiste

## 2.14.0 · 29.12.2026

- Einstellbar, wie lange das Ergebnis stehen bleibt und wie schnell die Anzeige ausblendet, mit Live-Vorschau

## 2.13.0 · 28.12.2026

- Eigene Taste: Diktat als E-Mail ausformulieren (lokal mit Ollama)
- Angehängtes „genau“ wird gestrichen, gesprochene Adressen werden zusammengesetzt
- Glas mit weicher Lichtbrechung ohne harte Kante
- Live-Wörter laufen gleichmäßiger ein

## 2.12.0 · 28.12.2026

- Auswahllisten im Einstellungsfenster klappen nicht mehr zu
- Weniger Ruckeln während der Aufnahme
- Glas: Regler für Milchigkeit und Tönung
- Autostart wird wiederhergestellt, falls der Eintrag fehlt

## 2.11.0 · 28.12.2026

- Zeilenstreifen dezenter und per Regler einstellbar (0 bis 100 %, ab Werk 45 %)

## 2.10.0 · 28.12.2026

- Verlauf und Schalterzeilen abwechselnd hell und dunkel hinterlegt
- Einstellungen mit Strg+Z zurücknehmen und mit Strg+Y wiederholen

## 2.9.0 · 28.12.2026

- Sauberere Aufbereitung des Mikrofontons (Tiefpass beim Umrechnen, ein Kanal statt Kanalspringen)
- Mikrofon wird auch nach einer Umbenennung durch den Treiber gefunden
- Strg+S tut nichts mehr

## 2.8.0 · 28.12.2026

- Übernimmt Einstellungen, die ymshNokta ändert, sofort (Vorbereitung für den Bereich „Diktat“)

## 2.7.0 · 28.12.2026

- Verlauf der Diktate, nur lokal, Klick kopiert
- Textbausteine: ein Stichwort fügt einen ganzen Block ein
- Schreibstil aus eigenen Dokumenten lernen (Stil lernen.bat, lokal mit Ollama)

## 2.6.0 · 28.12.2026

- Fertigstellen in Bruchteilen einer Sekunde, auch nach langen Aufnahmen
- Festgeschriebener Text ändert sich nicht mehr nachträglich („Claude“ bleibt „Claude“)
- Live-Wörter werden ruhiger korrigiert
- Rahmen der Aufnahmeanzeige vollständig
- Position des Einstellungsfensters wird gemerkt

## 2.5.0 · 27.12.2026

- Neue Fassung veröffentlicht

## 2.4.0 · 27.12.2026

- Neue Fassung veröffentlicht

## 2.3.0 · 26.12.2026

- Erste Fassung
