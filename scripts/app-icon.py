# Draws Armarius's app icon (src-tauri/app-icon.png, 1024 px) from the logo of src/components/Logo.tsx:
# the three books in cream on a green tile, the accent of the light theme. Then
#   pnpm tauri icon src-tauri/app-icon.png
# makes every size and format (Windows .ico, macOS .icns, Linux .png, the Store logos); its
# android/ and ios/ folders are not kept (no phone app).
#   python scripts/app-icon.py
# Needs Pillow. Drawn four times larger, then brought down, for smooth edges.
import os
from PIL import Image, ImageDraw, ImageFilter

SIZE = 1024
SS = 4  # supersampling
W = SIZE * SS
OUT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "app-icon.png")

TOP, BOTTOM = (0x3A, 0x6B, 0x47), (0x24, 0x45, 0x2E)
INK = (0xF6, 0xF1, 0xE7, 255)

# the tile: inset like a macOS icon (it keeps its margin on every system), rounded, top-lit
INSET = 92 * SS
RADIUS = 190 * SS
tile = Image.new("RGBA", (W, W), (0, 0, 0, 0))
gradient = Image.new("RGBA", (W, W))
g = ImageDraw.Draw(gradient)
for y in range(W):
    t = y / (W - 1)
    g.line([(0, y), (W, y)], fill=tuple(round(a + (b - a) * t) for a, b in zip(TOP, BOTTOM)) + (255,))
mask = Image.new("L", (W, W), 0)
ImageDraw.Draw(mask).rounded_rectangle([INSET, INSET, W - INSET, W - INSET], RADIUS, fill=255)
tile.paste(gradient, (0, 0), mask)
# a faint light along the top edge
rim = Image.new("L", (W, W), 0)
ImageDraw.Draw(rim).rounded_rectangle([INSET, INSET, W - INSET, W - INSET], RADIUS, outline=60, width=3 * SS)
rim = Image.composite(rim, Image.new("L", (W, W), 0), Image.linear_gradient("L").rotate(180).resize((W, W)))
tile = Image.alpha_composite(tile, Image.merge("RGBA", (Image.new("L", (W, W), 255),) * 3 + (rim,)))

# the shadow under the tile
shadow = Image.new("RGBA", (W, W), (0, 0, 0, 0))
ImageDraw.Draw(shadow).rounded_rectangle([INSET, INSET + 18 * SS, W - INSET, W - INSET + 18 * SS], RADIUS, fill=(0, 0, 0, 90))
shadow = shadow.filter(ImageFilter.GaussianBlur(26 * SS))

# the logo, in its 24-unit grid, centred on the tile
UNIT = 25.5 * SS
STROKE = 1.6 * UNIT
cx, cy = 11.9, 12.0  # the middle of the drawing, in units
ox, oy = W / 2 - cx * UNIT, W / 2 - cy * UNIT


def at(x, y):
    return ox + x * UNIT, oy + y * UNIT


def book(layer, x, y, w, h, r=1.0):
    # an SVG stroke straddles the outline: half outside, half inside
    (x0, y0), (x1, y1) = at(x, y), at(x + w, y + h)
    pad = STROKE / 2
    ImageDraw.Draw(layer).rounded_rectangle([x0 - pad, y0 - pad, x1 + pad, y1 + pad], r * UNIT + pad, outline=INK, width=round(STROKE))


logo = Image.new("RGBA", (W, W), (0, 0, 0, 0))
book(logo, 4, 4, 4, 16)
book(logo, 8, 4, 4, 16)
leaning = Image.new("RGBA", (W, W), (0, 0, 0, 0))
book(leaning, 16.2, 4.4, 3.4, 15.6)
# rotate(-13) about (19.6, 20) in SVG: thirteen degrees anticlockwise
leaning = leaning.rotate(13, resample=Image.BICUBIC, center=at(19.6, 20))
logo = Image.alpha_composite(logo, leaning)

icon = Image.alpha_composite(Image.alpha_composite(shadow, tile), logo)
icon = icon.resize((SIZE, SIZE), Image.LANCZOS)
icon.save(OUT)
print(os.path.normpath(OUT))
