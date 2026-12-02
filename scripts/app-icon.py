# Draws Armarius's app icon (src-tauri/app-icon.png, 1024 px) from the logo of src/components/Logo.tsx:
# the three books alone, in green, with no background, as the logo stands in the window. The green
# is lighter than the light theme's accent: the accent itself all but vanishes on a dark taskbar.
# Then
#   pnpm tauri icon src-tauri/app-icon.png
# makes every size and format (Windows .ico, macOS .icns, Linux .png, the Store logos); its
# android/ and ios/ folders are not kept (no phone app).
#   python scripts/app-icon.py
# Needs Pillow. Drawn four times larger, then brought down, for smooth edges.
import os
from PIL import Image, ImageDraw

SIZE = 1024
SS = 4  # supersampling
W = SIZE * SS
OUT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "app-icon.png")

INK = (0x4E, 0x9A, 0x63, 255)

# The logo, in its 24-unit grid, filling the square: with its strokes the drawing runs from 3 to
# 20.6 across and from 3 to 21.8 down, so 20 units leave a thin margin.
UNIT = W / 20
STROKE = 2.0 * UNIT  # a little heavier than in the window, to hold at 16 and 24 pixels
cx, cy = 11.8, 12.4  # the middle of the drawing, in units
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
icon = Image.alpha_composite(logo, leaning)

icon = icon.resize((SIZE, SIZE), Image.LANCZOS)
icon.save(OUT)
print(os.path.normpath(OUT))
