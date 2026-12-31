/* yumosh Bedienung für Browser-Programme: änderbare Tasten, Strg+S ohne Wirkung, ziehbare Bereiche.
   Eine Quelle: _bausteine/bedienung.js, jedes Programm trägt eine Kopie.
   Gespeichert und zurückgenommen wird im Programm selbst (lies / schreibe / merke). */
(function () {
  'use strict';
  const imFeld = (z) => !!z && (z.isContentEditable || /^(TEXTAREA|SELECT)$/.test(z.tagName) ||
    (z.tagName === 'INPUT' && !/^(range|checkbox|radio|button|color)$/.test(z.type)));
  const tastenName = (e) => (e.code === 'Space' ? 'Leertaste' : e.key.length === 1 ? e.key.toUpperCase() : e.key);

  /* aktionen: [{id, name, ab, tu}]; die ids "zurueck" und "vor" liegen zusätzlich auf Strg+Z / Strg+Y / Strg+Umschalt+Z.
     lies() -> {id: Taste} (nur Abweichungen), schreibe(neu) merkt sich die Änderung samt Rückgängig. */
  function tasten({ aktionen, lies, schreibe, strgImFeld = true }) {
    let wartet = null, kasten = null;
    const taste = (a) => (lies() || {})[a.id] || a.ab;
    const von = (id) => aktionen.find((a) => a.id === id);
    function male() {
      if (!kasten) return;
      const zeilen = aktionen.map((a) => {
        const z = document.createElement('div'), n = document.createElement('span'), k = document.createElement('button');
        z.className = 'taste';
        z.style.cssText = 'display:flex;justify-content:space-between;align-items:center;gap:10px';
        n.textContent = a.name;
        k.type = 'button';
        k.textContent = wartet === a.id ? 'Taste drücken …' : ({ ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓' })[taste(a)] || taste(a);
        k.onclick = () => { wartet = wartet === a.id ? null : a.id; male(); };
        z.append(n, k);
        return z;
      });
      const z = document.createElement('div'), ab = document.createElement('button');
      ab.type = 'button'; ab.textContent = 'Tasten ab Werk'; ab.disabled = !Object.keys(lies() || {}).length;
      ab.onclick = () => { wartet = null; schreibe({}); male(); };
      z.style.textAlign = 'right'; z.append(ab);
      kasten.replaceChildren(...zeilen, z);
    }
    addEventListener('keydown', (e) => {
      if (wartet) {
        e.preventDefault(); e.stopImmediatePropagation();
        if (/^(Shift|Control|Alt|Meta|AltGraph|Dead)$/.test(e.key)) return;
        const a = von(wartet); wartet = null;
        if (e.key !== 'Escape' && !e.ctrlKey && !e.metaKey && !e.altKey) {
          const neu = tastenName(e), alt = taste(a), b = { ...(lies() || {}) };
          const andere = aktionen.find((x) => x !== a && taste(x) === neu);
          b[a.id] = neu;
          if (andere) b[andere.id] = alt;                    // belegt: die beiden tauschen
          for (const x of aktionen) if (b[x.id] === x.ab) delete b[x.id];
          schreibe(b);
        }
        return male();
      }
      const strg = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
      if (strg && !e.altKey) {
        if (k === 's') { e.preventDefault(); return; }
        const id = k === 'z' ? (e.shiftKey ? 'vor' : 'zurueck') : k === 'y' ? 'vor' : null;
        if (id && von(id) && (strgImFeld || !imFeld(e.target))) { e.preventDefault(); von(id).tu(e); }
        return;
      }
      if (strg || e.altKey || e.defaultPrevented || imFeld(e.target)) return;
      if (e.target.type === 'range' && /^Arrow/.test(e.key)) return;          // Pfeile stellen den Regler
      const a = aktionen.find((x) => taste(x) === tastenName(e));
      if (a) { e.preventDefault(); a.tu(e); }
    }, true);
    return { zeige(el) { if (el) kasten = el; male(); }, abbrechen() { if (wartet) { wartet = null; male(); } } };
  }

  const stil = document.createElement('style');
  stil.textContent = '.teiler{position:absolute;z-index:3;touch-action:none;user-select:none}' +
    '.teiler::after{content:"";position:absolute;border-radius:9px;background:var(--a,#ff6a1a);opacity:0;transition:opacity .15s}' +
    '.teiler:hover::after,.teiler.zieht::after{opacity:.8}' +
    '.teiler.x{cursor:col-resize;width:12px}.teiler.x::after{left:5px;width:2px;top:18px;bottom:18px}' +
    '.teiler.y{cursor:row-resize;height:12px}.teiler.y::after{top:5px;height:2px;left:18px;right:18px}' +
    '.teiler.kante{position:relative;flex:none;height:12px;margin:-12px 0}';
  document.head.append(stil);

  function zug(griff, achse, { beginn, bewege, merke, verwerfe, fertig }) {
    griff.onpointerdown = (ev) => {
      if (ev.button !== 0) return;
      ev.preventDefault();
      const start = achse === 'x' ? ev.clientX : ev.clientY, stand = beginn();
      let anders = false;
      merke();
      griff.classList.add('zieht'); griff.setPointerCapture(ev.pointerId);
      griff.onpointermove = (e) => {
        const d = (achse === 'x' ? e.clientX : e.clientY) - start;
        if (!anders && Math.abs(d) < 3) return;
        anders = true; bewege(stand, d);
      };
      griff.onpointerup = griff.onpointercancel = () => {
        griff.onpointermove = griff.onpointerup = griff.onpointercancel = null;
        griff.classList.remove('zieht');
        if (anders) fertig(); else verwerfe();
      };
    };
  }

  /* Trennlinien zwischen den Spalten (achse "x") oder Zeilen ("y") eines CSS-Gitters.
     lies() -> Anteile oder null (Aufteilung ab Werk), schreibe(anteile | null), aktiv() -> false im schmalen Fenster,
     laenge() -> wie weit die Linie reicht (px im Gitter). */
  function gitter(raster, { achse, anzahl, lies, schreibe, merke, verwerfe, fertig, min = 160, aktiv = () => true, laenge }) {
    const x = achse === 'x', eigen = x ? 'gridTemplateColumns' : 'gridTemplateRows';
    const spuren = () => getComputedStyle(raster)[eigen].split(' ').map(parseFloat);
    const luecke = () => parseFloat(getComputedStyle(raster)[x ? 'columnGap' : 'rowGap']) || 0;
    raster.style.position = 'relative';
    const griffe = Array.from({ length: anzahl - 1 }, (_, i) => {
      const g = document.createElement('div');
      g.className = 'teiler ' + achse; g.title = 'Ziehen: Größe ändern · Doppelklick: Ausgangsaufteilung';
      zug(g, achse, {
        merke, verwerfe, fertig,
        beginn: () => { const r = raster.getBoundingClientRect(); return { s: spuren(), f: x ? raster.offsetWidth / r.width : raster.offsetHeight / r.height }; },
        bewege: ({ s, f }, d) => {
          const summe = s[i] + s[i + 1], m = Math.min(min, summe / 2), neu = s.slice();
          neu[i] = Math.min(summe - m, Math.max(m, s[i] + d * f)); neu[i + 1] = summe - neu[i];
          const ganz = neu.reduce((a, b) => a + b, 0);
          schreibe(neu.map((v) => Math.round(v / ganz * 1000 * neu.length) / 1000)); neu_();
        },
      });
      g.ondblclick = () => { if (!lies()) return; merke(); schreibe(null); neu_(); fertig(); };
      raster.append(g);
      return g;
    });
    function neu_() {
      const an = aktiv(), w = an ? lies() : null;
      raster.style[eigen] = w && w.length === anzahl ? w.map((v) => 'minmax(0,' + v + 'fr)').join(' ') : '';
      const s = spuren(), l = luecke();
      let pos = 0;
      griffe.forEach((g, i) => {
        pos += s[i];
        g.style.display = an && s.length === anzahl && raster.offsetWidth ? '' : 'none';
        const mitte = pos + l * i + l / 2 - 6, weit = laenge ? laenge() : null;
        if (x) Object.assign(g.style, { left: mitte + 'px', top: '0', height: weit ? weit + 'px' : '100%' });
        else Object.assign(g.style, { top: mitte + 'px', left: '0', width: weit ? weit + 'px' : '100%' });
      });
    }
    new ResizeObserver(neu_).observe(raster);
    return neu_;
  }

  /* Höhe eines Kastens in einer Spalte: Griff unter seiner Kante. fest=false: der Kasten wird nur größer als
     sein Inhalt (nichts wird abgeschnitten); fest=true: er darf auch kleiner werden, die Liste darin rollt. */
  function hoehe(kasten, { lies, schreibe, merke, verwerfe, fertig, min = 80, fest = false }) {
    const g = document.createElement('div');
    g.className = 'teiler y kante'; g.title = 'Ziehen: Höhe ändern · Doppelklick: Ausgangshöhe';
    kasten.after(g);
    if (!(parseFloat(getComputedStyle(kasten.parentElement).rowGap) > 0)) g.style.margin = '-6px 0';
    const male = () => {
      const h = lies();
      kasten.style[fest ? 'height' : 'minHeight'] = h ? h + 'px' : '';
      g.style.display = kasten.offsetParent ? '' : 'none';
    };
    zug(g, 'y', {
      merke, verwerfe, fertig,
      beginn: () => ({ h: kasten.offsetHeight, f: kasten.offsetHeight / kasten.getBoundingClientRect().height }),
      bewege: ({ h, f }, d) => { schreibe(Math.round(Math.max(min, h + d * f))); male(); },
    });
    g.ondblclick = () => { if (!lies()) return; merke(); schreibe(null); male(); fertig(); };
    male();
    return male;
  }

  /* Breite einer Spalte in einer Flex-Reihe: Griff an ihrer rechten Kante. */
  function breite(kasten, { lies, schreibe, merke, verwerfe, fertig, min = 180, max = () => innerWidth * 0.5 }) {
    const g = document.createElement('div');
    g.className = 'teiler x'; g.title = 'Ziehen: Breite ändern · Doppelklick: Ausgangsbreite';
    kasten.after(g);
    const luecke = parseFloat(getComputedStyle(kasten.parentElement).columnGap) || 0;
    Object.assign(g.style, { position: 'relative', flex: 'none', alignSelf: 'stretch', margin: '0 ' + -(12 + luecke) / 2 + 'px' });
    const male = () => { const b = lies(); kasten.style.width = b ? b + 'px' : ''; };
    zug(g, 'x', {
      merke, verwerfe, fertig,
      beginn: () => ({ b: kasten.offsetWidth, f: kasten.offsetWidth / kasten.getBoundingClientRect().width }),
      bewege: ({ b, f }, d) => { schreibe(Math.round(Math.max(min, Math.min(max(), b + d * f)))); male(); },
    });
    g.ondblclick = () => { if (!lies()) return; merke(); schreibe(null); male(); fertig(); };
    male();
    return male;
  }

  window.Bedienung = { tasten, gitter, hoehe, breite, imFeld };
})();
