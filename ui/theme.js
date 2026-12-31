// Setzt Theme und Akzentfarbe; liefert true, wenn sich etwas geändert hat.
let themeKey = '';
function applyTheme(cfg) {
  const key = [cfg.theme, cfg.accent, cfg.frost, cfg.tint].join();
  if (key === themeKey) return false;
  themeKey = key;
  const root = document.documentElement;
  root.dataset.theme = cfg.theme;
  root.style.setProperty('--accent', cfg.accent);
  // Glas: 1 entspricht Reglerstellung 50.
  root.style.setProperty('--milk', cfg.frost / 50);
  root.style.setProperty('--dye', cfg.tint / 50);
  // Schrift auf der Akzentfarbe: dunkel oder weiß, je nach Helligkeit.
  const [r, g, b] = [1, 3, 5].map(i => parseInt(cfg.accent.slice(i, i + 2), 16));
  root.style.setProperty('--on-accent', 0.299 * r + 0.587 * g + 0.114 * b > 120 ? '#1b1009' : '#fff');
  return true;
}
