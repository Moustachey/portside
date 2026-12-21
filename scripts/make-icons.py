"""Generate Portside's placeholder app icon and menu-bar/tray icon.

Usage: python3 scripts/make-icons.py
Then:  npx tauri icon src-tauri/icons/source.png

The motif is a ship's porthole (a ring with four bolts), for "Portside".
Replace with a designed icon before public release.
"""
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "src-tauri" / "icons"
ICONS.mkdir(parents=True, exist_ok=True)

SS = 4  # supersample factor for smooth edges


def porthole(draw: ImageDraw.ImageDraw, cx: float, cy: float, r: float, ring: float, colour, glass=None, bolt_colour=None):
    if glass is not None:
        draw.ellipse([cx - r + ring, cy - r + ring, cx + r - ring, cy + r - ring], fill=glass)
    draw.ellipse([cx - r, cy - r, cx + r, cy + r], outline=colour, width=int(ring))
    bolt = ring * 0.3
    bolt_colour = bolt_colour or colour
    off = r - ring / 2
    for dx, dy in ((0, -off), (off, 0), (0, off), (-off, 0)):
        draw.ellipse([cx + dx - bolt, cy + dy - bolt, cx + dx + bolt, cy + dy + bolt], fill=bolt_colour)


def app_icon(size: int = 1024) -> Image.Image:
    s = size * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bg = Image.new("RGBA", (s, s))
    top, bottom = (24, 92, 150), (11, 42, 82)
    px = bg.load()
    for y in range(s):
        t = y / (s - 1)
        c = tuple(int(top[i] + (bottom[i] - top[i]) * t) for i in range(3)) + (255,)
        for x in range(s):
            px[x, y] = c
    mask = Image.new("L", (s, s), 0)
    margin = int(s * 0.09)
    ImageDraw.Draw(mask).rounded_rectangle([margin, margin, s - margin, s - margin], radius=int(s * 0.2), fill=255)
    img.paste(bg, (0, 0), mask)
    d = ImageDraw.Draw(img)
    porthole(d, s / 2, s / 2, s * 0.27, s * 0.065, (245, 248, 252, 255), glass=(120, 196, 236, 255), bolt_colour=(24, 92, 150, 255))
    # A glint on the glass.
    g = s * 0.1
    d.arc([s / 2 - g * 1.4, s / 2 - g * 1.4, s / 2 + g * 0.6, s / 2 + g * 0.6], 200, 260, fill=(255, 255, 255, 230), width=int(s * 0.02))
    return img.resize((size, size), Image.LANCZOS)


def tray_icon(size: int = 64) -> Image.Image:
    # Monochrome black-on-transparent: macOS uses it as a template image.
    s = size * SS
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    porthole(ImageDraw.Draw(img), s / 2, s / 2, s * 0.36, s * 0.11, (0, 0, 0, 255), bolt_colour=(0, 0, 0, 0))
    return img.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    app_icon().save(ICONS / "source.png")
    tray_icon().save(ICONS / "tray.png")
    print("wrote", ICONS / "source.png", "and", ICONS / "tray.png")
