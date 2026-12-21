# Draws src/assets/wood-*.webp, the grain of the six woods a bookcase is made of (session W of
# docs/AUDIT.md): python scripts/wood-grain.py [folder] [wood ...]
# Needs numpy and Pillow. No picture is read: the grain is worked out, and the same every time.
#
# Each wood is sawn as wood is. A trunk is a stack of growth rings of uneven width; a board is a
# flat cut through it, near its heart (the rings draw arches) or far from it (straight lines), and
# the trunk bends and tapers along the board. What a ring is made of is each wood's own: the oak's
# wide open pores at its beginning, the walnut's streaks, the mahogany's ribbons, and so on.
#
# A file holds four boards side by side, their fibres down, in grey around mid-grey (128: the
# wood's flat colour; darker: toward its grain; lighter: toward the light: `textures.ts` gives the
# colours). A board is 128 CSS pixels wide and 1,024 long, drawn at twice that, and each repeats
# along its length with no join. 1 CSS pixel stands for about a millimetre.
import os
import sys
import numpy as np
from PIL import Image

W, H = 256, 2048  # one board, in the file's pixels
BOARDS = 4
OUT = 2.0  # pixels of the file to one CSS pixel
M = 64  # drawn beyond the board's sides, and cut off: noise wraps around, a board does not


def rng_of(*key):
    return np.random.default_rng(np.random.SeedSequence([sum(ord(c) << (i % 4 * 8) for i, c in enumerate(str(k))) for k in key]))


def noise(rng, across, along, shape):
    """Smooth noise of unit spread, its features some `across` x `along` pixels; it wraps around."""
    h, w = shape
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.rfftfreq(w)[None, :]
    f = np.fft.rfft2(rng.standard_normal(shape)) * np.exp(-2 * np.pi**2 * ((fx * across) ** 2 + (fy * along) ** 2))
    f[0, 0] = 0
    n = np.fft.irfft2(f, s=shape)
    return n / n.std()


def smooth(a, b, x):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def pores(rng, where, count, length, width, shape):
    """Vessels cut open: short dark dashes along the fibres, thrown where `where` (0 to 1) says, `count` to a thousand pixels."""
    h, w = shape
    out = np.zeros(shape)
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.rfftfreq(w)[None, :]
    # (most are short; none is wider than a pixel of the file, or the grain would look combed)
    for share, stretch in ((0.55, 0.4), (0.33, 0.9), (0.12, 1.8)):
        dots = (rng.random(shape) < where * count * share / 1000) * rng.uniform(0.45, 1.0, shape)
        long = length * stretch
        # a dash: flat along its length, soft at its sides
        line = np.sinc(fy * long) * np.exp(-2 * np.pi**2 * (fy * long * 0.12) ** 2) * np.exp(-2 * np.pi**2 * (fx * width) ** 2)
        out = np.maximum(out, np.fft.irfft2(np.fft.rfft2(dots) * line, s=shape) * long * width * 2.5)
    return np.clip(out, 0, 1)


def board(wood, k):
    p = WOODS[wood]
    rng = rng_of(wood, k)
    shape = (H, W + 2 * M)
    z = np.arange(H)[:, None] / H
    x = (np.arange(shape[1])[None, :] - M) / OUT  # across, in CSS pixels
    heart, depth, sway, turn = p["cuts"][k]
    # the trunk: its heart wanders and nears the saw along the board, slowly; the fibres waver
    drift = noise(rng, 90, 420, shape)
    ripple = noise(rng, 16, 150, shape)
    fray = noise(rng, 1.6, 26, shape)
    axis = heart * 128 + 5 * np.sin(2 * np.pi * (z + turn * 0.7))
    near = depth + sway * np.cos(2 * np.pi * (z + turn)) + p["wander"] * drift
    r = np.hypot(x - axis, near) + p["ripple"] * ripple + p["fray"] * fray
    # rings of uneven width, some years thinner than others
    n = 900
    years = np.convolve(rng.standard_normal(n + 40), np.ones(7) / 7**0.5, "same")[20 : n + 20]
    widths = p["ring"] * np.exp(0.34 * years + 0.16 * rng.standard_normal(n))
    edges = np.concatenate([[0], np.cumsum(widths)])
    at = np.interp(np.abs(r), edges, np.arange(n + 1))
    year = np.minimum(at.astype(int), n - 1)
    ring = at - year
    tone = rng.standard_normal(n)[year]
    grain = p["draw"](p, rng, ring, tone, r, x, shape)
    # the board's own tone, and broad soft changes of it along the length
    grain += p["figure"] * noise(rng, 60, 330, shape) + p["tones"][k]
    grain = grain[:, M : M + W]
    # its edges eased, the light at the left: the left one catches it, the right one turns away
    grain[:, 0] -= 0.22
    grain[:, 1] -= 0.08
    grain[:, -2] += 0.2
    grain[:, -1] += 0.5
    return grain


def early(ring, end, soft):
    """A ring's beginning: 1 at once, then fading toward `end`; the ring before it ends softly."""
    return (1 - smooth(end * 0.35, end + soft, ring)) * smooth(0, 0.05, ring) + smooth(0.965, 1, ring) * 0.6


def oak(p, rng, ring, tone, r, x, shape):
    # the year begins with a few rows of wide open pores, some years fuller than others, and ends dense
    spring = early(ring, 0.26, 0.2)
    full = np.clip(0.8 + 0.3 * tone + 0.35 * noise(rng, 14, 120, shape), 0.15, 1.5)
    open_ = pores(rng, spring * full, 40, 15, 0.42, shape)
    fine = pores(rng, 0.3 + 0.3 * spring, 26, 9, 0.36, shape)
    fibre = noise(rng, 0.6, 30, shape)
    late = smooth(0.35, 0.95, ring)
    # the rays: pale slivers, where the board was sawn close to a radius
    rays = np.clip(noise(rng, 0.9, 7, shape) - 1.8, 0, 1.2)
    return 0.17 * spring * full - 0.08 * late + 0.05 * tone + 0.5 * open_ + 0.3 * fine + 0.075 * fibre - 0.09 * rays


def birch(p, rng, ring, tone, r, x, shape):
    line = smooth(0.82, 0.98, ring) * (1 - smooth(0.985, 1, ring))
    fine = pores(rng, 0.5 + 0 * ring, 24, 9, 0.36, shape)
    fibre = noise(rng, 0.8, 60, shape)
    # the flame: a sheen that lies across the fibres
    flame = noise(rng, 60, 13, shape) * np.clip(0.5 + 0.4 * noise(rng, 70, 260, shape), 0, 1)
    return 0.26 * line * (1 + 0.3 * tone) + 0.24 * fine + 0.06 * fibre + 0.026 * flame + 0.035 * tone


def cherry(p, rng, ring, tone, r, x, shape):
    line = smooth(0.45, 0.97, ring) * (1 - smooth(0.975, 1, ring))
    fine = pores(rng, 0.35 + 0.65 * early(ring, 0.4, 0.3), 24, 8, 0.36, shape)
    gum = pores(rng, 1 + 0 * ring, 0.16, 14, 0.7, shape)
    fibre = noise(rng, 0.8, 52, shape)
    return 0.24 * line * (1 + 0.35 * tone) + 0.24 * fine + 0.6 * gum + 0.055 * fibre + 0.06 * tone


def walnut(p, rng, ring, tone, r, x, shape):
    spring = early(ring, 0.42, 0.4)
    open_ = pores(rng, 0.2 + 0.8 * spring, 26, 15, 0.42, shape)
    fibre = noise(rng, 0.9, 60, shape)
    # the streaks: whole runs of years darker than others, their edges following the rings
    run = noise(rng, 30, 1e6, (1, 4096))[0]
    streak = np.interp(np.abs(r) * 5.5, np.arange(4096), run)
    line = smooth(0.7, 0.99, ring)
    return 0.3 * streak * p["streak"] + 0.2 * line + 0.5 * open_ + 0.07 * fibre + 0.08 * tone


def mahogany(p, rng, ring, tone, r, x, shape):
    open_ = pores(rng, 0.7 + 0.3 * early(ring, 0.4, 0.4), 24, 12, 0.42, shape)
    fibre = noise(rng, 0.8, 40, shape)
    # the ribbons: fibres that lean one way, then the other, catch the light in turn
    lean = noise(rng, 7, 520, shape)
    ribbon = np.tanh(lean * 1.2) * (0.8 + 0.25 * noise(rng, 2, 40, shape))
    line = smooth(0.8, 0.99, ring)
    return 0.12 * ribbon + 0.16 * line * (1 + 0.3 * tone) + 0.5 * open_ + 0.06 * fibre + 0.06 * tone


def ebony(p, rng, ring, tone, r, x, shape):
    fine = pores(rng, 0.5 + 0 * ring, 20, 11, 0.36, shape)
    fibre = noise(rng, 0.9, 80, shape)
    run = noise(rng, 22, 1e6, (1, 4096))[0]
    streak = np.interp(np.abs(r) * 5.5, np.arange(4096), run)
    return 0.3 * np.clip(streak, -2.2, 1) + 0.3 * fine + 0.12 * fibre + 0.08 * tone


# cuts: for each board, where the heart lay (in boards' widths), how far the saw passed from it, how
# much that changes along the board (the arches), where along it. The first two are the column's,
# the third the uprights', the last the shelves': sawn away from the heart, straight.
WOODS = {
    "oak": dict(draw=oak, ring=2.7, wander=2.4, ripple=0.6, fray=0.3, figure=0.05, tones=(-0.03, 0.05, 0.0, 0.01), cuts=((0.62, 17, 13, 0.1), (1.7, 24, 9, 0.55), (0.3, 26, 17, 0.8), (2.4, 30, 8, 0.3))),
    "birch": dict(draw=birch, ring=4.6, wander=4.0, ripple=1.0, fray=0.3, figure=0.05, tones=(0.0, 0.05, -0.04, 0.0), cuts=((0.4, 26, 18, 0.2), (1.5, 30, 12, 0.7), (0.75, 34, 22, 0.45), (2.2, 34, 9, 0.9))),
    "cherry": dict(draw=cherry, ring=4.2, wander=4.2, ripple=1.1, fray=0.3, figure=0.07, tones=(0.03, -0.04, 0.04, 0.0), cuts=((0.55, 22, 17, 0.6), (-0.6, 26, 12, 0.2), (0.3, 30, 21, 0.95), (2.3, 32, 9, 0.4))),
    "walnut": dict(draw=walnut, ring=4.4, wander=5.5, ripple=1.5, fray=0.35, figure=0.08, tones=(0.0, 0.06, -0.06, 0.0), streak=1.0, cuts=((0.35, 24, 18, 0.4), (1.6, 28, 13, 0.85), (0.7, 32, 22, 0.1), (2.3, 34, 10, 0.6))),
    "mahogany": dict(draw=mahogany, ring=4.8, wander=3.4, ripple=0.9, fray=0.3, figure=0.045, tones=(-0.03, 0.05, 0.0, 0.0), cuts=((0.3, 34, 14, 0.75), (1.7, 36, 10, 0.3), (-0.5, 38, 12, 0.5), (2.4, 38, 8, 0.05))),
    "ebony": dict(draw=ebony, ring=2.6, wander=2.8, ripple=0.8, fray=0.25, figure=0.06, tones=(0.0, 0.04, -0.03, 0.0), cuts=((1.6, 34, 9, 0.15), (-0.8, 38, 8, 0.65), (2.0, 40, 9, 0.4), (2.6, 40, 7, 0.9))),
}


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    folder = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "..", "src", "assets")
    for wood in sys.argv[2:] or WOODS:
        sheet = np.hstack([board(wood, k) for k in range(BOARDS)])
        # the middle of the wood at mid-grey, and its rarest darks and lights near the ends
        sheet -= np.median(sheet)
        low, high = np.percentile(sheet, 0.5), np.percentile(sheet, 99.5)
        grey = np.where(sheet > 0, 128 - sheet / high * 104, 128 + sheet / low * 74)
        picture = Image.fromarray(np.clip(grey + 0.5, 0, 255).astype(np.uint8)).convert("RGB")
        out = os.path.join(folder, f"wood-{wood}.webp")
        picture.save(out, quality=QUALITY, method=6)
        # what `textures.ts` keeps (WOOD_GREY): 1 % darker, 1 % lighter, a CSS pixel at a time
        seen = np.asarray(Image.open(out).convert("L"), dtype=float).reshape(H // 2, 2, W * BOARDS // 2, 2).mean((1, 3))
        print(f"{wood}: {os.path.getsize(out) / 1000:.0f} kB, greys {np.percentile(seen, 1):.0f} {np.percentile(seen, 99):.0f}")


QUALITY = 45
if __name__ == "__main__":
    main()
