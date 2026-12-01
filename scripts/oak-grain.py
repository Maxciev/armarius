# Makes src/assets/oak-grain.jpg, the grain every wooden theme is drawn from, out of a photograph
# of a solid oak desk (the maintainer's, 2026-12-01), taken from above:
#   python scripts/oak-grain.py photo.jpg src/assets/oak-grain.jpg
# The room's light is divided out (a very soft blur of the picture), three bands away from the
# reflection and the knot are glued like boards, the length is cross-faded so the tile repeats with
# no join, and only the grain is kept, in grey around mid-grey (textures.ts tints it per wood).
# Needs numpy, scipy and Pillow.
import numpy as np, sys
from PIL import Image
from scipy.ndimage import gaussian_filter
src = sys.argv[1]; out = sys.argv[2]
rgb = np.asarray(Image.open(src).convert('RGB'), dtype=np.float32)
L = rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
# the light of the room: very soft; dividing it out leaves the wood alone
d = L / gaussian_filter(L, 260)
X0, X1 = 40, 4040
bands = [(60, 560, 1.0), (1580, 2080, 0.955), (2080, 2560, 1.035)]
rows = [d[a:b, X0:X1] * tone for a, b, tone in bands]
t = np.vstack(rows)
# seamless along the grain: cross-fade the start with what follows the period
F = 600
P = t.shape[1] - F
w = np.linspace(0, 1, F, dtype=np.float32)[None, :]
tile = t[:, :P].copy()
tile[:, :F] = t[:, :F] * w + t[:, P:P + F] * (1 - w)
# a glue line between boards: a faint darker row
for y in np.cumsum([b - a for a, b, _ in bands])[:-1].tolist() + [0]:
    tile[max(0, y - 1):y + 1, :] *= 0.93
# to the size shown (2 device pixels per CSS pixel): 920 x ~400 CSS px
H = round(tile.shape[0] * 1840 / tile.shape[1])
img = Image.fromarray(np.clip(tile * 128, 0, 255).astype(np.uint8)).resize((1840, H), Image.LANCZOS)
a = np.asarray(img, dtype=np.float32)
dev = a - 128
lo, hi = np.percentile(dev, 0.5), np.percentile(dev, 99.5)
k = 110 / max(-lo, hi)
a = np.clip(128 + dev * k, 0, 255).astype(np.uint8)
Image.fromarray(a).save(out, quality=80, optimize=True)
print(out, a.shape, 'k', round(float(k), 2), 'mean', float(a.mean()))
