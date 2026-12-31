// Flüssiges Glas: Im Randstreifen wird das Bild dahinter von weiter innen geholt. Die Stärke läuft
// quadratisch auf null aus, deshalb gibt es nirgends eine Kante. Rot und Blau brechen leicht verschieden.
function refract(src, w, h, radius, bezel, strength) {
  const out = new Uint8ClampedArray(w * h * 4);
  const sample = (x, y, c) => {
    x = Math.max(0, Math.min(w - 1.001, x));
    y = Math.max(0, Math.min(h - 1.001, y));
    const x0 = x | 0, y0 = y | 0, fx = x - x0, fy = y - y0, i = (y0 * w + x0) * 4 + c, row = w * 4;
    const top = src[i] + (src[i + 4] - src[i]) * fx;
    const bottom = src[i + row] + (src[i + row + 4] - src[i + row]) * fx;
    return top + (bottom - top) * fy;
  };
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      // Abstand zum abgerundeten Rand und Richtung nach außen.
      const px = x + 0.5 - w / 2, py = y + 0.5 - h / 2;
      const qx = Math.abs(px) - (w / 2 - radius), qy = Math.abs(py) - (h / 2 - radius);
      let d, nx = 0, ny = 0;
      if (qx > 0 && qy > 0) {
        const len = Math.hypot(qx, qy);
        d = radius - len; nx = qx / len; ny = qy / len;
      } else {
        d = radius - Math.max(qx, qy);
        if (qx > qy) nx = 1; else ny = 1;
      }
      nx *= Math.sign(px); ny *= Math.sign(py);
      const t = Math.max(0, Math.min(1, 1 - d / bezel)), bend = strength * t * t, light = 1 + 0.16 * t * t * t;
      const o = (y * w + x) * 4;
      for (let c = 0; c < 3; c++) {
        const k = bend * (1.08 - 0.08 * c);
        out[o + c] = sample(x - nx * k, y - ny * k, c) * light;
      }
      out[o + 3] = 255;
    }
  }
  return out;
}
