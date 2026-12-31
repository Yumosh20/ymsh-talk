"""Lernt deinen Schreibstil aus vorhandenen Dokumenten. Alles lokal: Zählungen in Python, Beschreibung durch Ollama.

    python stil.py                       fragt per Dialog nach den Ordnern
    python stil.py ORDNER [--ki ORDNER]  ORDNER: selbst geschrieben; --ki: mit KI entworfen und überarbeitet
    python stil.py --test                Selbsttest ohne Modell

Ergebnis: stil.md neben den Einstellungen von ymshTalk. Vorhandene Fassungen bleiben als stil-DATUM.md liegen.
"""
import argparse, json, os, random, re, statistics, subprocess, sys, time, urllib.request, zipfile
from collections import Counter
from pathlib import Path
from xml.etree import ElementTree

OLLAMA = "http://127.0.0.1:11434"
ZIEL = (Path(os.environ.get("APPDATA") or Path.home() / "Library" / "Application Support")) / "yumosh Talk"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def lies(pfad):
    end = pfad.suffix.lower()
    if end in (".txt", ".md"):
        roh = pfad.read_bytes()
        try:
            return roh.decode("utf-8-sig")
        except UnicodeDecodeError:
            return roh.decode("cp1252", "replace")
    if end == ".docx":
        with zipfile.ZipFile(pfad) as z:
            baum = ElementTree.fromstring(z.read("word/document.xml"))
        return "\n".join("".join(t.text or "" for t in p.iter(W + "t")) for p in baum.iter(W + "p"))
    if end == ".pdf":
        from pypdf import PdfReader  # nur wenn installiert
        return "\n".join(s.extract_text() or "" for s in PdfReader(pfad).pages)
    return None


def ist_prosa(a):
    """Ausformulierter Absatz: keine Stichpunkte, Überschriften, Tabellen, Zitate oder Quellenangaben."""
    ohne = re.sub(r"!?\[[^\]]*\]\([^)]*\)|https?://\S+", "", a)
    return (len(ohne.split()) >= 20 and not a.startswith(("#", "-", "*", "•", "|", ">", "„", '"'))
            and not re.match(r"\d+[.)] ", a) and bool(re.search(r"[.!?]", ohne)))


def sammle(ordner, gesehen, nur_prosa=False, namen=None):
    """Absätze aller Dokumente; doppelte Absätze (Kopien, Fassungen) zählen nur einmal."""
    dokumente, aus = [], Counter()
    for pfad in sorted(Path(ordner).rglob("*")):
        if not pfad.is_file() or pfad.name.startswith(("~$", ".")):
            continue
        try:
            text = lies(pfad)
        except ImportError:
            aus["PDF (pypdf fehlt)"] += 1
            continue
        except Exception:
            aus["nicht lesbar"] += 1
            continue
        if text is None:
            aus[pfad.suffix.lower() or "ohne Endung"] += 1
            continue
        absaetze = []
        for a in re.split(r"\n\s*\n|\n(?=[-*•#])|\r?\n", text):
            a = " ".join(a.split())
            if nur_prosa and not ist_prosa(a):
                continue
            schluessel = a.lower()
            if a and (len(a) < 40 or schluessel not in gesehen):
                gesehen.add(schluessel)
                absaetze.append(a)
        if absaetze:
            dokumente.append(absaetze)
            if namen is not None:
                namen.append(str(pfad.relative_to(ordner)))
    return dokumente, aus


ARTEN = ["SELBST", "KI", "FREMD"]
# Spuren, die fast nur aus einem Chat mit einem Sprachmodell stammen.
CHATRESTE = re.compile(r"(?i)\b(als ki[- ](sprach)?modell|soll ich (dir|das)|möchtest du,? dass ich|hier ist (eine|ein|der|die) (überarbeitete|mögliche|kurze)|"
                       r"gerne[,!] hier|ich hoffe,? das hilft)")


def schaetze(modell, text):
    """Herkunft einer Seite. Eine Schätzung, kein Beweis."""
    if CHATRESTE.search(text):
        return "KI"
    schema = {"type": "object", "properties": {"art": {"type": "string", "enum": ARTEN}}, "required": ["art"]}
    antwort = frage(modell, "Ordne den Text eines Studierenden-Notizbuchs ein.\n"
                    "SELBST: von der Person selbst formuliert; eigene Sicht, auch ungeschliffen, mit Tippfehlern, Abkürzungen oder lockeren Wendungen.\n"
                    "KI: von einem Sprachmodell erzeugt; sehr glatt und gleichförmig, ausgewogen, Floskeln wie 'zusammenfassend', 'nicht nur, sondern auch', Listen mit fetten Stichworten.\n"
                    "FREMD: aus fremder Quelle übernommen; Fachliteratur, Aufgabenstellung, Ankündigung, Folientext, Abstract, Lexikonstil.",
                    " ".join(text.split()[:350]), schema)
    return json.loads(antwort)["art"]


def sortiere(modell, seiten, liste):
    """Liest frühere (auch von Hand korrigierte) Einträge, schätzt nur Neues und schreibt die Liste zurück."""
    bekannt = {}
    if liste.exists():
        for zeile in liste.read_text(encoding="utf-8-sig").splitlines():
            art, _, name = zeile.partition("\t")
            if art.strip().upper() in ARTEN:
                bekannt[name] = art.strip().upper()
    for nr, (name, absaetze) in enumerate(seiten, 1):
        if name not in bekannt:
            bekannt[name] = schaetze(modell, "\n".join(absaetze))
        if nr % 20 == 0 or nr == len(seiten):
            print(f"  eingeordnet: {nr} von {len(seiten)}", flush=True)
    liste.parent.mkdir(parents=True, exist_ok=True)
    liste.write_text("".join(f"{art}\t{name}\n" for name, art in sorted(bekannt.items(), key=lambda x: (x[1], x[0]))), encoding="utf-8-sig")
    return bekannt


def zahlen(dokumente):
    absaetze = [a for d in dokumente for a in d]
    text = "\n".join(absaetze)
    saetze = [s for a in absaetze for s in re.split(r"(?<=[.!?])\s+", a) if len(s.split()) > 2]
    laengen = [len(s.split()) for s in saetze] or [0]
    anfaenge = Counter(" ".join(s.split()[:2]).strip(",.:") for s in saetze)
    gruss = Counter(a.rstrip(" ,!") for a in absaetze if len(a) < 60 and re.match(
        r"(?i)(hallo|hi|hey|liebe|lieber|sehr geehrte|guten|moin|viele grüße|liebe grüße|beste grüße|mit freundlichen|lg|vg|merhaba|selam|dear|best|kind regards)\b", a))
    anzahl = lambda muster: len(re.findall(muster, text))
    pro100 = lambda n: round(100 * n / max(len(saetze), 1), 1)
    return {
        "Dokumente": len(dokumente),
        "Wörter": len(text.split()),
        "Wörter je Satz (Median)": statistics.median(laengen),
        "Anteil kurzer Sätze bis 8 Wörter in %": round(100 * sum(n <= 8 for n in laengen) / len(laengen)),
        "du-Anreden je 100 Sätze": pro100(anzahl(r"(?i)\b(du|dich|dir|dein\w*)\b")),
        "euch-Anreden je 100 Sätze": pro100(anzahl(r"(?i)\b(euch|euer|eure\w*)\b")),
        "Sie-Anreden je 100 Sätze": pro100(anzahl(r"(?<![.!?]\s)(?<!^)\b(Sie|Ihnen|Ihre?\w?)\b")),
        "Ausrufezeichen je 100 Sätze": pro100(anzahl("!")),
        "Gedankenstriche je 100 Sätze": pro100(anzahl(r"\s[–—]\s")),
        "Aufzählungspunkte je 100 Absätze": round(100 * sum(a.startswith(("-", "*", "•")) for a in absaetze) / max(len(absaetze), 1)),
        "Häufige Satzanfänge": [a for a, n in anfaenge.most_common(12) if n > 2],
        "Grüße": [g for g, n in gruss.most_common(8) if n > 1],
    }


def proben(dokumente, anzahl, zufall):
    """Höchstens eine Probe von rund 120 Wörtern je Dokument, quer durch alle."""
    ergebnis = []
    for d in zufall.sample(dokumente, len(dokumente)):
        start = zufall.randrange(len(d))
        stueck = ""
        for a in d[start:] + d[:start]:
            stueck += a + "\n"
            if len(stueck.split()) >= 120:
                break
        if len(stueck.split()) >= 30:
            ergebnis.append(" ".join(stueck.split(" ")[:180]).strip())
        if len(ergebnis) == anzahl:
            break
    return ergebnis


def frage(modell, system, inhalt, schema=None):
    daten = {"model": modell, "stream": False, "think": False, "keep_alive": "2m",
             "options": {"num_ctx": 8192, "temperature": 0.2},
             "messages": [{"role": "system", "content": system}, {"role": "user", "content": inhalt}]}
    if schema:
        daten["format"] = schema
    anfrage = urllib.request.Request(OLLAMA + "/api/chat", json.dumps(daten).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(anfrage, timeout=1800) as antwort:
        return json.load(antwort)["message"]["content"].strip()


def beschreibe(modell, texte, fakten):
    notizen = []
    stapel = [texte[i:i + 10] for i in range(0, len(texte), 10)]
    for nr, gruppe in enumerate(stapel, 1):
        print(f"  lese Proben, Stapel {nr} von {len(stapel)} …", flush=True)
        notizen.append(frage(modell, "Du untersuchst den Schreibstil einer Person. Beschreibe nur, WIE geschrieben wird "
                             "(Ton, Satzbau, Wortwahl, Anrede, Aufbau, typische Wendungen), nie worum es geht. Keine Namen, "
                             "keine Inhalte. Stichpunkte, Deutsch.", "\n\n---\n\n".join(gruppe)))
    print("  fasse zusammen …", flush=True)
    return frage(modell, "Fasse die Beobachtungen zu höchstens 20 konkreten Schreibregeln zusammen, die ein Sprachmodell "
                 "befolgen kann, um genau so zu schreiben. Jede Regel eine Zeile, beginnt mit „- “. Nur was mehrfach "
                 "belegt ist. Keine Namen, keine Inhalte. Danach unter „Vermeiden:“ höchstens 8 Zeilen, was diese Person nicht tut.",
                 "Zählungen:\n" + json.dumps(fakten, ensure_ascii=False) + "\n\nBeobachtungen:\n" + "\n\n".join(notizen))


def waehle_modell():
    with urllib.request.urlopen(OLLAMA + "/api/tags", timeout=5) as a:
        da = [m["name"] for m in json.load(a)["models"]]
    try:
        frei = int(subprocess.run(["nvidia-smi", "--query-gpu=memory.free", "--format=csv,noheader,nounits"],
                                  capture_output=True, text=True).stdout.split()[0])
    except Exception:
        frei = 0
    wunsch = ["qwen3:14b", "qwen3:8b"] if frei > 11000 else ["qwen3:8b", "qwen3:14b"]
    for m in wunsch + da:
        if m in da:
            return m
    raise SystemExit("Kein Ollama-Modell vorhanden.")


def ordner_fragen(titel):
    import tkinter
    from tkinter import filedialog
    fenster = tkinter.Tk()
    fenster.withdraw()
    wahl = filedialog.askdirectory(title=titel)
    fenster.destroy()
    return wahl


def selbsttest():
    import tempfile
    with tempfile.TemporaryDirectory() as d:
        absatz = "Hallo zusammen, ich schicke dir kurz den Stand. Er passt so!"
        Path(d, "a.txt").write_text(absatz + "\n\nViele Grüße\n", encoding="utf-8")
        Path(d, "b.md").write_text(absatz + "\n\nViele Grüße\n", encoding="utf-8")
        with zipfile.ZipFile(Path(d, "c.docx"), "w") as z:
            z.writestr("word/document.xml", f'<w:document xmlns:w="{W[1:-1]}"><w:body><w:p><w:r><w:t>Das ist aus Word.</w:t></w:r></w:p></w:body></w:document>')
        dokumente, _ = sammle(d, set())
        fakten = zahlen(dokumente)
        assert len(dokumente) == 3, dokumente
        assert sum(absatz in x for x in dokumente) == 1, "Doppelte zählen nur einmal"
        assert fakten["Grüße"] == ["Viele Grüße"], fakten
    assert ist_prosa("Ich habe den Film gestern noch einmal gesehen und finde, dass die zweite Hälfte deutlich stärker ist als die erste, weil sie ruhiger erzählt.")
    assert not ist_prosa("- Stichpunkt mit vielen Wörtern " * 5) and not ist_prosa("Kurz notiert.")
    print("Selbsttest bestanden")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("ordner", nargs="?")
    p.add_argument("--ki")
    p.add_argument("--modell")
    p.add_argument("--fliesstext", action="store_true", help="nur ausformulierte Absätze (für Mitschriften)")
    p.add_argument("--test", action="store_true")
    p.add_argument("--sortieren", action="store_true", help="je Seite schätzen: selbst, KI oder fremd")
    a = p.parse_args()
    if a.test:
        return selbsttest()
    eigen, ki = a.ordner, a.ki
    if not eigen:
        eigen = ordner_fragen("Ordner mit Texten, die du SELBST geschrieben hast")
        ki = ordner_fragen("Ordner mit KI-Entwürfen, die du überarbeitet hast (Abbrechen = keiner)")
    if not eigen and not ki:
        return print("Kein Ordner gewählt.")
    gesehen, zufall = set(), random.Random(1)
    namen = []
    mine, aus = sammle(eigen, gesehen, a.fliesstext, namen) if eigen else ([], Counter())
    ai, aus_ki = sammle(ki, gesehen, a.fliesstext) if ki else ([], Counter())
    aus += aus_ki
    print(f"{len(mine)} eigene und {len(ai)} KI-Dokumente gelesen. Ausgelassen: {dict(aus) or 'nichts'}")
    if not mine and not ai:
        return print("Nichts Lesbares gefunden (txt, md, docx, pdf).")
    modell = a.modell or waehle_modell()
    if a.sortieren and mine:
        # Sehr kurze Seiten lassen sich nicht beurteilen und bleiben außen vor.
        seiten = [(n, d) for n, d in zip(namen, mine) if len(" ".join(d).split()) >= 60]
        liste = ZIEL / "stil-zuordnung.tsv"
        art = sortiere(modell, seiten, liste)
        mine = [d for n, d in seiten if art[n] == "SELBST"]
        ai += [d for n, d in seiten if art[n] == "KI"]
        print(f"Selbst: {len(mine)}, KI: {len(ai)}, fremd: {len(seiten) - len(mine) - sum(art[n] == 'KI' for n, _ in seiten)}. Liste: {liste}")
    # Eigene Texte wiegen dreimal so viel; aus KI-Entwürfen lernt man sonst vor allem den Stil der KI.
    basis = mine or ai
    texte = proben(mine, 30, zufall) + proben(ai, 10 if mine else 40, zufall)
    fakten = zahlen(basis)
    print(f"Modell {modell}, {len(texte)} Proben. Bleibt alles auf diesem Rechner.")
    regeln = beschreibe(modell, texte, fakten)
    ZIEL.mkdir(parents=True, exist_ok=True)
    datei = ZIEL / "stil.md"
    if datei.exists():
        datei.rename(ZIEL / f"stil-{time.strftime('%Y%m%d-%H%M%S')}.md")
    zeilen = "\n".join(f"- {k}: {', '.join(v) if isinstance(v, list) else v}" for k, v in fakten.items())
    datei.write_text(f"# Mein Schreibstil\n\n## Regeln\n\n{regeln}\n\n## Gemessen\n\n{zeilen}\n", encoding="utf-8")
    print(f"Fertig: {datei}")
    if not a.ordner and os.name == "nt":
        os.startfile(datei)


if __name__ == "__main__":
    main()
