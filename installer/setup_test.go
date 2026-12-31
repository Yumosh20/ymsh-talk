package main

import (
	"bufio"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Läuft komplett in einem Wegwerf-Profil: installieren, aktualisieren, rückgängig.
func TestSetup(t *testing.T) {
	real := filepath.Join(os.Getenv("LOCALAPPDATA"), "YumoshTalk", "models")
	root := t.TempDir()
	for _, v := range []string{"USERPROFILE", "APPDATA", "LOCALAPPDATA"} {
		t.Setenv(v, filepath.Join(root, v))
	}
	lnk := filepath.Join(root, "APPDATA", "Microsoft", "Windows", "Start Menu", "Programs")
	os.MkdirAll(lnk, 0o755)
	dst := filepath.Join(root, "LOCALAPPDATA", "YumoshTalk", "models")
	os.MkdirAll(dst, 0o755)
	// Das große Modell nur verknüpfen, das kleine über den echten Kopierweg mit Prüfsumme.
	if err := os.Link(filepath.Join(real, models[0].name), filepath.Join(dst, models[0].name)); err != nil {
		t.Skip("kein Modell:", err)
	}
	f, err := os.Open(filepath.Join(real, models[1].name))
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	bad := models[1]
	bad.sha = "0"
	if save(strings.NewReader("kaputt"), filepath.Join(dst, "x.bin"), bad) == nil {
		t.Fatal("falsche Prüfsumme angenommen")
	}
	if err := save(f, filepath.Join(dst, models[1].name), models[1]); err != nil {
		t.Fatal(err)
	}
	started := 0
	running = func() bool { return false }
	start = func(string) error { started++; return nil }
	dir := filepath.Join(root, "USERPROFILE", "Developer", "yumosh Talk")
	exists := func(p string) bool { _, err := os.Stat(p); return err == nil }
	for _, answer := range []string{"", "1\n", "2\n"} {
		in = bufio.NewReader(strings.NewReader(answer))
		if err := run(); err != nil {
			t.Fatal(err)
		}
		want := answer != "2\n"
		if exists(filepath.Join(dir, "yumoshTalk.exe")) != want || exists(filepath.Join(lnk, "ymshTalk.lnk")) != want {
			t.Fatalf("nach %q falscher Stand", answer)
		}
	}
	if started != 2 {
		t.Fatal("gestartet:", started)
	}
	if old, _ := filepath.Glob(dir + ".entfernt-*/*.alt"); len(old) != 4 {
		t.Fatal("alte Fassungen:", old)
	}
}
