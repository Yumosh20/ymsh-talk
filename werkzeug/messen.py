"""Fehlerquote der Erkennung auf den Testaufnahmen, mit Rauschen, für beide Modelle.

    python werkzeug/messen.py      (erst werkzeug/testton.ps1 ausführen)
Testton ist Computerstimme: gut zum Vergleichen, kein Maß für die eigene Stimme.
"""
import array, os, random, re, subprocess, sys, wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def referenzen():
    text = (ROOT / "werkzeug" / "testton.ps1").read_text(encoding="utf-8-sig")
    for name, teile in re.findall(r"New-Ton '(\w+)' @\((.*)\)", text):
        yield name, " ".join(t.removeprefix("en:") for t in re.findall(r"'((?:[^']|'')*)'", teile))


def rausche(quelle, ziel, snr):
    with wave.open(str(quelle)) as w:
        werte = array.array("h", w.readframes(w.getnframes()))
    laut = (sum(v * v for v in werte) / len(werte)) ** 0.5 / 10 ** (snr / 20)
    z = random.Random(1)
    neu = array.array("h", (max(-32768, min(32767, int(v + z.gauss(0, laut)))) for v in werte))
    # Kurzer 44-Byte-Kopf, den der Messaufruf erwartet.
    with wave.open(str(ziel), "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000); w.writeframes(neu.tobytes())


def woerter(text):
    ersatz = {"10": "zehn", "2": "zwei"}
    return [ersatz.get(w, w) for w in re.findall(r"\w+", text.lower())]


def fehler(soll, ist):
    zeile = list(range(len(ist) + 1))
    for i, a in enumerate(soll, 1):
        alt, zeile[0] = zeile[0], i
        for j, b in enumerate(ist, 1):
            alt, zeile[j] = zeile[j], min(zeile[j] + 1, zeile[j - 1] + 1, alt + (a != b))
    return zeile[-1]


def main():
    dateien = []
    for name, soll in referenzen():
        ziel = ROOT / "test" / f"{name}-rausch.wav"
        rausche(ROOT / "test" / f"{name}.wav", ziel, 8)
        dateien.append((ziel, woerter(soll)))
    for modell in ("large-v3-turbo", "large-v3-q5_0"):
        gesamt = falsch = 0
        zeiten, stopp = [], []
        for datei, soll in dateien:
            env = dict(os.environ, YT_MODEL=modell)
            aus = subprocess.run([str(ROOT / "yumoshTalk.exe"), "--transcribe", str(datei)], env=env,
                                 capture_output=True, encoding="utf-8").stdout
            text = re.search(r"^final .*?\): (.*)$", aus, re.M)[1]
            stopp.append(re.search(r"^final ([\d.]+m?s)", aus, re.M)[1])
            zeiten.append(re.search(r"im Mittel ([\d.]+m?s)", aus)[1])
            gesamt += len(soll)
            falsch += fehler(soll, woerter(text))
            if "-v" in os.environ.get("YT_ZEIGEN", ""):
                print(f"    {datei.stem}: {text}")
        print(f"{modell:16} {100 * falsch / gesamt:4.1f} % Wortfehler | live {', '.join(zeiten)} | Stopp {', '.join(stopp)}", flush=True)


if __name__ == "__main__":
    main()
