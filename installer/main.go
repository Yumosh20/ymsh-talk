// Setup für ymshTalk (Windows): eine EXE, die alles bis auf das Sprachmodell enthält.
// Das Modell wird neben dem Setup gesucht und sonst nach Rückfrage geladen.
package main

import (
	"bufio"
	"crypto/sha256"
	"embed"
	"encoding/hex"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

//go:embed payload/*
var payload embed.FS

type model struct {
	name, url, sha string
	size           int64
}

var models = []model{
	{"ggml-large-v3-turbo.bin", "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin",
		"1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69", 1624555275},
	{"ggml-silero-v5.1.2.bin", "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin",
		"29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf", 885098},
}

var in = bufio.NewReader(os.Stdin)

func ask(q string) string {
	fmt.Print(q)
	s, _ := in.ReadString('\n')
	return strings.ToLower(strings.TrimSpace(s))
}

func main() {
	fmt.Println("ymshTalk - Diktieren per Taste, alles läuft auf deinem PC.")
	fmt.Println()
	if err := run(); err != nil {
		fmt.Println("\nFehler:", err)
	}
	ask("\nEnter zum Schließen ...")
}

func run() error {
	dir := filepath.Join(os.Getenv("USERPROFILE"), "Developer", "yumosh Talk")
	exe := filepath.Join(dir, "yumoshTalk.exe")
	lnk := filepath.Join(os.Getenv("APPDATA"), "Microsoft", "Windows", "Start Menu", "Programs", "ymshTalk.lnk")

	if _, err := os.Stat(exe); err == nil {
		fmt.Println("ymshTalk ist schon installiert.")
		a := ask("[1] aktualisieren  [2] Installation rückgängig machen  [Enter] abbrechen: ")
		if a == "2" {
			return undo(dir, lnk)
		}
		if a != "1" {
			return nil
		}
	}
	if running() {
		return fmt.Errorf("ymshTalk läuft noch. Bitte unten rechts beim Symbol auf Beenden klicken und das Setup neu starten")
	}
	if err := check(); err != nil {
		return err
	}

	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	files, err := payload.ReadDir("payload")
	if err != nil {
		return err
	}
	stamp := time.Now().Format("20060102-150405")
	for _, f := range files {
		data, err := payload.ReadFile("payload/" + f.Name())
		if err != nil {
			return err
		}
		target := filepath.Join(dir, f.Name())
		// Nichts löschen: die alte Fassung bleibt als .alt liegen.
		if _, err := os.Stat(target); err == nil {
			if err := os.Rename(target, target+"."+stamp+".alt"); err != nil {
				return err
			}
		}
		if err := os.WriteFile(target, data, 0o755); err != nil {
			return err
		}
	}
	fmt.Println("Programm installiert in", dir)

	ps := fmt.Sprintf(`$s=(New-Object -ComObject WScript.Shell).CreateShortcut('%s');$s.TargetPath='%s';$s.WorkingDirectory='%s';$s.Save()`,
		quote(lnk), quote(exe), quote(dir))
	if out, err := exec.Command("powershell", "-NoProfile", "-Command", ps).CombinedOutput(); err != nil {
		fmt.Println("Startmenü-Eintrag ging nicht:", strings.TrimSpace(string(out)))
	} else {
		fmt.Println("Startmenü-Eintrag angelegt.")
	}

	if err := getModels(); err != nil {
		return err
	}

	fmt.Println("\nFertig. Cursor in ein Textfeld setzen, Strg+Umschalt+Leertaste drücken und sprechen.")
	return start(exe)
}

func quote(s string) string { return strings.ReplaceAll(s, "'", "''") }

var running = func() bool {
	out, _ := exec.Command("tasklist", "/FI", "IMAGENAME eq yumoshTalk.exe", "/NH").Output()
	return strings.Contains(strings.ToLower(string(out)), "yumoshtalk.exe")
}

var start = func(exe string) error { return exec.Command(exe).Start() }

func check() error {
	if _, err := os.Stat(filepath.Join(os.Getenv("SystemRoot"), "System32", "vulkan-1.dll")); err != nil {
		return fmt.Errorf("vulkan-1.dll fehlt. Bitte den Grafiktreiber aktualisieren (NVIDIA, AMD oder Intel) und das Setup neu starten")
	}
	for _, root := range []string{os.Getenv("ProgramFiles(x86)"), os.Getenv("ProgramFiles"), os.Getenv("LOCALAPPDATA")} {
		if m, _ := filepath.Glob(filepath.Join(root, "Microsoft", "EdgeWebView", "Application", "*", "msedgewebview2.exe")); len(m) > 0 {
			return nil
		}
	}
	return fmt.Errorf("Microsoft WebView2 fehlt. Bitte von https://developer.microsoft.com/microsoft-edge/webview2/ installieren und das Setup neu starten")
}

func getModels() error {
	dir := filepath.Join(os.Getenv("LOCALAPPDATA"), "YumoshTalk", "models")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	self, _ := os.Executable()
	near := filepath.Dir(self)
	asked := false
	for _, m := range models {
		target := filepath.Join(dir, m.name)
		if s, err := os.Stat(target); err == nil && s.Size() == m.size {
			continue
		}
		var src io.ReadCloser
		for _, p := range []string{filepath.Join(near, m.name), filepath.Join(near, "models", m.name)} {
			if f, err := os.Open(p); err == nil {
				fmt.Println("\nKopiere", m.name)
				src = f
				break
			}
		}
		if src == nil {
			if !asked {
				fmt.Println("\nDas Sprachmodell (Whisper, MIT-Lizenz) fehlt noch: etwa 1,6 GB von huggingface.co.")
				if a := ask("Jetzt herunterladen? [J/n]: "); a == "n" || a == "nein" {
					return fmt.Errorf("ohne Modell kann ymshTalk nichts erkennen. Setup später einfach neu starten")
				}
				asked = true
			}
			fmt.Println("Lade", m.name)
			r, err := http.Get(m.url)
			if err != nil {
				return err
			}
			if r.StatusCode != http.StatusOK {
				r.Body.Close()
				return fmt.Errorf("Download: %s", r.Status)
			}
			src = r.Body
		}
		err := save(src, target, m)
		src.Close()
		if err != nil {
			return err
		}
	}
	fmt.Println("Sprachmodell ist da.")
	return nil
}

type progress struct {
	done, total int64
	last        time.Time
}

func (p *progress) Write(b []byte) (int, error) {
	p.done += int64(len(b))
	if time.Since(p.last) > 500*time.Millisecond || p.done == p.total {
		p.last = time.Now()
		fmt.Printf("\r  %d %%  (%d von %d MB)  ", p.done*100/p.total, p.done>>20, p.total>>20)
	}
	return len(b), nil
}

// Erst in eine .teil-Datei, Prüfsumme vergleichen, dann an den Platz schieben.
func save(src io.Reader, target string, m model) error {
	part := target + ".teil"
	f, err := os.Create(part)
	if err != nil {
		return err
	}
	h := sha256.New()
	_, err = io.Copy(io.MultiWriter(f, h, &progress{total: m.size}), src)
	f.Close()
	fmt.Println()
	if err != nil {
		return err
	}
	if hex.EncodeToString(h.Sum(nil)) != m.sha {
		return fmt.Errorf("%s ist beschädigt oder unvollständig. Setup bitte neu starten", m.name)
	}
	return os.Rename(part, target)
}

// Verschiebt Programmordner und Verknüpfung beiseite, statt zu löschen. Modell und Einstellungen bleiben.
func undo(dir, lnk string) error {
	if running() {
		return fmt.Errorf("bitte ymshTalk zuerst beenden")
	}
	aside := dir + ".entfernt-" + time.Now().Format("20060102-150405")
	if err := os.Rename(dir, aside); err != nil {
		return err
	}
	if _, err := os.Stat(lnk); err == nil {
		if err := os.Rename(lnk, filepath.Join(aside, "ymshTalk.lnk")); err != nil {
			return err
		}
	}
	fmt.Println("Entfernt. Alles liegt noch in", aside)
	fmt.Println("Zum Wiederholen das Setup einfach neu starten.")
	return nil
}
