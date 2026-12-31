// Zeigt das Live-Transkript; nur neue Wörter werden eingeblendet.
function showWords(el, text, placeholder) {
  const words = text ? text.split(/\s+/).filter(Boolean) : [];
  el.classList.toggle('dim', !words.length);
  if (!words.length) {
    if (el.textContent !== placeholder) el.textContent = placeholder;
    el._words = [];
    return;
  }
  const old = el._words || [];
  let same = 0;
  while (same < old.length && same < words.length && old[same] === words[same]) same++;
  if (same === words.length && old.length === words.length) return;
  if (!old.length) el.textContent = '';
  const spans = el.querySelectorAll('span');
  for (let i = words.length; i < spans.length; i++) spans[i].remove();
  // Korrigierte Wörter wechseln still an Ort und Stelle; eingeblendet wird nur, was neu dazukommt.
  for (let i = same; i < Math.min(spans.length, words.length); i++) spans[i].textContent = words[i] + ' ';
  // Höchstens eine Viertelsekunde für den ganzen Schub: die Anzeige soll dem Sprechen nicht nachlaufen.
  const step = Math.min(40, 250 / Math.max(1, words.length - spans.length));
  for (let i = spans.length; i < words.length; i++) {
    const span = document.createElement('span');
    span.textContent = words[i] + ' ';
    // Neue Wörter laufen kurz nacheinander ein statt als Block.
    span.style.animationDelay = Math.min(i - spans.length, 14) * step + 'ms';
    el.append(span);
  }
  el._words = words;
  // Nur scrollen, wenn eine neue Zeile dazukam.
  if (el.scrollHeight !== el._height) {
    el._height = el.scrollHeight;
    el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' });
  }
}

// Nur ändern, was sich geändert hat: sonst rechnet der Browser 30-mal je Sekunde das Layout neu.
function setText(el, value) {
  if (el.textContent !== value) el.textContent = value;
}

// Gleitende Annäherung, unabhängig von der Bildwiederholrate (Zeiten in ms).
function approach(value, target, dt) {
  return value + (target - value) * (1 - Math.exp(-dt / (target > value ? 45 : 130)));
}
