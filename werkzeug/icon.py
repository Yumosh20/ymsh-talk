"""Zeichnet das Mikrofon-Icon (icons/icon.png und icons/icon.ico)."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

S = 4096  # vierfach gezeichnet, dann verkleinert
OUT = Path(__file__).resolve().parent.parent / "icons"


def box(x0, y0, x1, y1):
    return [v * 4 for v in (x0, y0, x1, y1)]


def gradient(top, bottom, y0, y1):
    col = Image.new("RGB", (1, S))
    for y in range(S):
        t = min(1.0, max(0.0, (y - y0 * 4) / ((y1 - y0) * 4)))
        col.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(top, bottom)))
    return col.resize((S, S))


def mic_mask():
    m = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(m)
    d.rounded_rectangle(box(377, 150, 647, 610), radius=135 * 4, fill=255)  # Kapsel
    d.arc(box(272, 245, 752, 725), 0, 180, fill=255, width=66 * 4)          # Bügel
    for x in (305, 719):                                                    # runde Enden
        d.ellipse(box(x - 33, 452, x + 33, 518), fill=255)
    d.rounded_rectangle(box(479, 690, 545, 830), radius=20 * 4, fill=255)   # Stiel
    d.rounded_rectangle(box(362, 796, 662, 870), radius=37 * 4, fill=255)   # Fuß
    return m


def main():
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    tile = Image.new("L", (S, S), 0)
    ImageDraw.Draw(tile).rounded_rectangle(box(24, 24, 1000, 1000), radius=228 * 4, fill=255)
    img.paste(gradient((58, 46, 40), (22, 18, 16), 24, 1000), (0, 0), tile)
    ImageDraw.Draw(img).rounded_rectangle(box(24, 24, 1000, 1000), radius=228 * 4, outline=(122, 104, 92, 255), width=10 * 4)

    mic = mic_mask()
    glow = Image.new("RGBA", (S, S), (255, 106, 26, 0))
    glow.putalpha(mic.filter(ImageFilter.GaussianBlur(38 * 4)).point(lambda v: v * 0.55))
    img.alpha_composite(glow)
    img.paste(gradient((255, 176, 122), (255, 94, 16), 150, 870), (0, 0), mic)

    big = img.resize((1024, 1024), Image.LANCZOS)
    big.save(OUT / "icon.png")
    big.save(OUT / "icon.ico", sizes=[(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 128, 256)])


if __name__ == "__main__":
    main()
