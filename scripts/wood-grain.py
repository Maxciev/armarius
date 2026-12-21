# Makes src/assets/wood-*.webp, the boards of the six woods a bookcase is made of (docs/JOURNAL.md,
# "Wood as a photograph shows it"): python scripts/wood-grain.py <photographs> [folder] [wood ...]
# Needs numpy, scipy and Pillow. Two photographs are read, which are not in the repository: 1.jpg, the
# maintainer's own oak door (twenty-two planks lying one above the other), and 2.jpg, their oak desk.
# What ships is made of their pixels; nothing else of the files is kept (no metadata is written).
#
# What a photograph gives: the figure, that is each plank's own tone and colour, its arches, its knots.
# Its light is evened out first. What it cannot give at this size (the door has one pixel for a
# millimetre, a 2x screen wants two) is drawn: pores and fibres, which run along the photograph's own
# grain and so turn round its knots. They are each wood's own, as are the figure's force and colour.
#
# A wood's file, at twice the CSS pixels:
# - above, the wood that stands, lying here on its left side, 1,024 CSS pixels long: the column (and the
#   uprights), one board 256 wide; then the back, 640 wide, one sheet of wood with no line between two
#   boards. Beside itself the back goes on without a join when moved down by 389 (BACK_STEP). Words
#   stand on both: what is rare and dark (a knot) is held back.
# - below, the shelves, one under the other: 1,280 x 44 CSS pixels each, a top of 16 then a front of 26,
#   cut from one plank whose grain goes over the edge, and a pixel more above and under. No word stands there.
# All repeat along their length with no join. Mid-grey (128) is the wood's flat colour, darker goes
# toward its grain, lighter toward the light; a pixel's own colour is how far it is from grey
# (`textures.ts` gives the colours).
import os
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor

import numpy as np
from PIL import Image
from scipy.ndimage import binary_dilation, gaussian_filter, map_coordinates, zoom

STAND_H = 2048
COLUMN_W, BACK_W = 512, 1280
BACK_STEP = 778  # how far down the back's right side meets its left one
SHELF_W, SHELF_H = 2560, 88
LUMA = np.array([0.2126, 0.7152, 0.0722])


def rng_of(*key):
    return np.random.default_rng(np.random.SeedSequence([sum(ord(c) << (i % 4 * 8) for i, c in enumerate(str(k))) for k in key]))


# ---------------------------------------------------------------- the photographs


def evened(path, degree, blur=None):
    """A photograph's logarithm, its light taken away: a smooth surface fitted to it, then (a lamp's reflection) what is broader than `blur`."""
    a = np.log(np.asarray(Image.open(path).convert("RGB"), np.float32) + 6)
    h, w = a.shape[:2]
    y, x = np.mgrid[0:h, 0:w].astype(np.float32)
    y, x = y / h * 2 - 1, x / w * 2 - 1
    few = (slice(None, None, 8), slice(None, None, 8))
    powers = [(i, j) for i in range(degree + 1) for j in range(degree + 1 - i)]
    terms = np.stack([x[few] ** i * y[few] ** j for i, j in powers], -1)
    grey = a[few].mean(2)
    wood = grey > np.percentile(grey, 2)  # (not the door's black handle)
    shares = np.linalg.lstsq(terms[wood], a[few][wood], rcond=None)[0].astype(np.float32)
    for (i, j), share in zip(powers, shares):
        a -= (x**i * y**j)[..., None] * share
    if blur:
        for c in range(3):
            a[..., c] -= zoom(gaussian_filter(a[::4, ::4, c], [b / 4 for b in blur], mode="nearest"), 4, order=1)[:h, :w]
    return a


# the door's planks: between which lines each lies, and how far along it is wood (the handle, the frame)
LINES = [48, 143, 237, 330, 422, 514, 605, 695, 785, 873, 961, 1048, 1135, 1221, 1307, 1395, 1479, 1563, 1646, 1731, 1813, 1896, 1977]
ENDS = {13: (26, 588), 14: (26, 690), 21: (30, 690)}
# the desk's boards
DESK = {"a": (4, 322), "b": (362, 546), "c": (556, 902), "d": (916, 1226), "e": (1240, 1500)}


def plank(photos, name):
    """A plank of the photographs, its fibres across, as (lightness and colour) in log units around its photograph's mean."""
    door, desk = photos
    if isinstance(name, str):
        y0, y1 = DESK[name]
        return desk[y0:y1, 10:1880]
    x0, x1 = ENDS.get(name, (26, 758))
    return door[LINES[name] + 2 : LINES[name + 1] - 2, x0:x1]


def healed(a):
    """A plank without its knots, for the woods that have none: the fibres on either side carried across them."""
    grey = a @ LUMA
    # (a knot is a spot: darker than what is around it both ways, a line of the figure is not)
    fine = gaussian_filter(grey, 1.2)
    around = np.minimum(gaussian_filter(grey, (2, 26)), gaussian_filter(grey, (16, 16)))
    spot = gaussian_filter((around - fine > 0.1).astype(np.float32), 1.5) > 0.35
    spot |= gaussian_filter(grey, 5) < np.median(grey) - 0.2
    spot = binary_dilation(spot, iterations=5)
    out = a.copy()
    x = np.arange(a.shape[1])
    for y in range(a.shape[0]):
        if spot[y].any() and not spot[y].all():
            for c in range(3):
                line = gaussian_filter(a[y, :, c], 1.0)
                out[y, spot[y], c] = np.interp(x[spot[y]], x[~spot[y]], line[~spot[y]])
    soft_ = np.stack([gaussian_filter(out[..., c], (2.0, 3.0)) for c in range(3)], -1)
    share = gaussian_filter(spot.astype(np.float32), 2)[..., None]
    return out * (1 - share) + soft_ * share


def resized(a, height, width):
    channels = [np.asarray(Image.fromarray(a[..., c]).resize((width, height), Image.LANCZOS)) for c in range(a.shape[2])]
    return np.stack(channels, -1)


def joined(parts, width, over):
    """Planks end to end, each turned to its neighbours' tone at its ends, cut along the least visible line, the last to the first too."""
    n = len(parts)
    end = 160
    tones = [(gaussian_filter(p[:, :end].mean(1), (9, 0)), gaussian_filter(p[:, -end:].mean(1), (9, 0))) for p in parts]
    ready = []
    for i, p in enumerate(parts):
        t = np.linspace(0, 1, p.shape[1])[None, :, None]
        before = (tones[i - 1][1] - tones[i][0]) / 2
        after = (tones[(i + 1) % n][0] - tones[i][1]) / 2
        ease = lambda s: np.clip(1 - s * 1.7, 0, 1) ** 2
        ready.append(p + before[:, None] * ease(t) + after[:, None] * ease(1 - t))
    out = np.zeros((parts[0].shape[0], width, 3), np.float32)
    at = 0
    for i, p in enumerate(ready):
        body = p[:, over:].copy() if i else p.copy()
        if i:
            out[:, at - over : at] = blended(out[:, at - over : at], p[:, :over])
        out[:, at : at + body.shape[1]] = body[:, : width + over - at] if at + body.shape[1] > width else body
        at += body.shape[1]
        if at >= width:
            break
    return out, ready


def blended(a, b, ring=False):
    """From `a` to `b` across their width: a crooked cut where they differ least, softened (`ring`: their height repeats, the cut too)."""
    h, w = a.shape[:2]
    if ring:  # (cut over three heights, the middle one kept)
        return blended(np.concatenate([a] * 3), np.concatenate([b] * 3))[h : 2 * h]
    cost = gaussian_filter(((a - b) ** 2).sum(2), 1.5)
    cost += 0.3 * cost.mean() * np.abs(np.linspace(-1, 1, w))[None, :]
    total = cost.copy()
    for y in range(1, h):
        up = np.pad(total[y - 1], 2, constant_values=np.inf)
        total[y] += np.min([up[k : k + w] for k in range(5)], 0)
    cut = np.empty(h, int)
    cut[-1] = total[-1].argmin()
    for y in range(h - 2, -1, -1):
        lo = max(0, cut[y + 1] - 2)
        cut[y] = lo + total[y, lo : cut[y + 1] + 3].argmin()
    m = 1 / (1 + np.exp(-(np.arange(w)[None, :] - cut[:, None]) / 5.0))
    m = (m * np.clip(np.arange(w) / 8, 0, 1) + np.clip((np.arange(w) - w + 9) / 8, 0, 1)).clip(0, 1)
    return a * (1 - m[..., None]) + b * m[..., None]


def ring(parts, width, over):
    """`joined`, and closed on itself: `width` pixels which repeat."""
    long = sum(p.shape[1] for p in parts) - over * (len(parts) - 1)
    line, _ = joined(parts, long, over)
    out = line[:, :width].copy()
    tail = line[:, width : width + over]
    out[:, :over] = blended(tail, out[:, :over])
    return out


# ---------------------------------------------------------------- pores and fibres, along the grain


def flow(grey):
    """Which way the fibres run at each pixel (down for one across), from the photograph's own figure; it repeats along its length."""
    g = gaussian_filter(grey, 2.2, mode=("nearest", "wrap"))
    gy, gx = np.gradient(g)
    blur = lambda v: gaussian_filter(v, (9, 14), mode=("nearest", "wrap"))
    yy, xx, xy = blur(gy * gy), blur(gx * gx), blur(gx * gy)
    even = np.median(yy) * 1.2 + 1e-9  # where there is nothing to follow, along the board
    angle = 0.5 * np.arctan2(-2 * xy, yy - xx + even)
    slope = np.tan(np.clip(angle, -0.95, 0.95))
    return gaussian_filter(slope, (4, 8), mode=("nearest", "wrap")).astype(np.float32)


def drawn_along(source, slope, reach):
    """`source` smeared along the fibres, `reach` pixels each way."""
    h, w = source.shape
    y0, x0 = np.mgrid[0:h, 0:w].astype(np.float32)
    out = source.copy()
    total = 1.0
    stride = 1.5
    for way in (1, -1):
        y, x = y0.copy(), x0.copy()
        for k in range(1, int(reach / stride) + 1):
            s = slope[np.rint(y).astype(np.int32) % h, np.rint(x).astype(np.int32) % w]
            run = stride / np.sqrt(1 + s * s)
            y += way * run * s
            x += way * run
            weight = 0.5 + 0.5 * np.cos(np.pi * k * stride / (reach + stride))
            out += weight * map_coordinates(source, (y, x), order=1, mode="grid-wrap", prefilter=False)
            total += weight / 2
    return out / total


def detail(rng, grey, spec):
    """Pores (dark dashes, thicker in the dark lines of the figure) and fibres, in log units."""
    slope = flow(grey)
    dark = np.clip((gaussian_filter(grey, 30, mode=("nearest", "wrap")) - gaussian_filter(grey, 1.5, mode=("nearest", "wrap"))) / 0.05, -1, 2)
    density, reach, depth, fibre, long = spec
    dots = (rng.random(grey.shape) < density * (0.55 + 0.45 * dark).clip(0.12, 1.6)) * rng.uniform(0.3, 1.0, grey.shape)
    pores = drawn_along(dots.astype(np.float32), slope, reach)
    pores = np.clip(pores / (np.percentile(pores, 98) + 1e-9), 0, 1.5)
    threads = drawn_along(rng.standard_normal(grey.shape).astype(np.float32), slope, long)
    threads /= threads.std()
    return -depth * pores**1.3 + fibre * threads + depth * 0.25


def sharpened(a, amount, radius):
    out = a.copy()
    for c in range(3):
        out[..., c] += amount * (a[..., c] - gaussian_filter(a[..., c], radius, mode=("nearest", "wrap")))
    return out


# ---------------------------------------------------------------- the woods

# the column's board, then the back's, side by side: (plank, turned over across, along, where along it it starts)
COLUMN = ("a", 1, 1, 0.45)
BACK = [("d", 0, 1, 0.5), (5, 0, 0, 0.0), ("c", 1, 0, 0.2), ("a", 0, 0, 0.1), (10, 1, 1, 0.3)]
# shelves: ((plank, turned), (plank, turned), where across the planks it is cut: -1 the upper side, 1 the lower).
OAK_SHELVES = [
    ((5, 0), (2, 0), 0.0),
    ((17, 0), (13, 0), 0.4),
    ((6, 0), (20, 0), 0.6),
    ((19, 0), (9, 0), 0.4),
    ((12, 0), (18, 0), 0.0),
    ((3, 0), (4, 1), 0.6),
    ((15, 0), (14, 0), 0.5),
    ((11, 0), (0, 0), 0.0),
    ((7, 0), (10, 1), 0.0),
    ((16, 1), (21, 0), 0.3),
]
WOODS = {
    # figure: the photograph's force; colour: its colours' force; pores: how many, how long, how deep, fibres' force and length
    # knots: kept or not; drawn: how much longer its arches are than the oak's (one plank a shelf from 2 on)
    # streaks: whole runs of years darker than others; ribbon: bands turning from dark to light, narrow
    "oak": dict(figure=1.0, colour=1.0, pores=(0.012, 15, 0.1, 0.022, 26)),
    "walnut": dict(figure=1.15, colour=1.0, pores=(0.01, 16, 0.085, 0.02, 34), streaks=0.055),
    # even and pale, its pores hardly seen
    "birch": dict(figure=0.5, colour=0.7, pores=(0.012, 6, 0.03, 0.014, 40), knots=False, drawn=1.3),
    # fine and smooth, long quiet arches, here and there a dark fleck of gum
    "cherry": dict(figure=0.75, colour=0.6, pores=(0.015, 6, 0.035, 0.014, 34), knots=False, drawn=1.5, streaks=0.02, flecks=0.16),
    # straight, long open pores, and the ribbon of a grain that leans one way then the other
    "mahogany": dict(figure=0.5, colour=0.6, pores=(0.014, 14, 0.09, 0.018, 28), knots=False, drawn=2.2, streaks=0.02, ribbon=0.05),
    # very straight and dense, streaked brown on black
    "ebony": dict(figure=0.45, colour=0.6, pores=(0.012, 10, 0.03, 0.022, 44), knots=False, drawn=3.0, streaks=0.05, ribbon=0.045),
}


def source(photos, name, wood):
    a = plank(photos, name)
    return a if WOODS[wood].get("knots", True) else healed(a)


def finished(rng, a, wood):
    """A board's lightness and colour, at the file's size: the photograph's figure, and the wood's own matter over it."""
    p = WOODS[wood]
    grey = a @ LUMA
    colour = (a - grey[..., None]) * p["colour"]
    fine = detail(rng, grey, p["pores"])
    if p.get("streaks"):
        # whole runs of years darker than others, along the fibres
        run = gaussian_filter(rng.standard_normal(grey.shape), (7, 260), mode="wrap")
        run2 = gaussian_filter(rng.standard_normal(grey.shape), (24, 400), mode="wrap")
        grey = grey + p["streaks"] * (np.tanh(run / run.std()) * 0.5 + run2 / run2.std() * 0.8)
    over = np.zeros_like(grey)
    noise = lambda across, along: (lambda v: v / v.std())(gaussian_filter(rng.standard_normal(grey.shape), (across, along), mode="wrap"))
    if p.get("ribbon"):
        over += p["ribbon"] * np.tanh(1.4 * noise(5, 330)) * (0.6 + 0.4 * np.tanh(noise(60, 160)))
    if p.get("flecks"):
        spots = gaussian_filter((rng.random(grey.shape) < 0.00004).astype(float), (0.9, 7), mode="wrap")
        over -= p["flecks"] * np.clip(spots / (spots.max() + 1e-9) * 1.6, 0, 1)
    return grey * p["figure"] + fine + over, colour


def board(photos, wood, name, over, turned, start, width):
    """A plank as a board that stands, lying here: `width` pixels across (0: at the size it has beside the others), its length repeating."""
    a = source(photos, name, wood)
    overlap = 110
    crisp = isinstance(name, str)
    scale = width / a.shape[0] if width else (1.16 if crisp else 3.2)
    long = min(a.shape[1], int((STAND_H + overlap) / scale / WOODS[wood].get("drawn", 1)))
    x0 = int((a.shape[1] - long) * start)
    a = resized(a[:, x0 : x0 + long], width or int(a.shape[0] * scale), STAND_H + overlap)
    a = a[::-1] if over else a
    a = a[:, ::-1] if turned else a
    a = ring([a.astype(np.float32)], STAND_H, overlap)
    return a if crisp and not width else sharpened(a, 0.5 if crisp else 0.9, 3)


def side_by_side(boards, over):
    """Boards as one: each brought to its neighbours' tone at its sides, its fibres taken over by theirs along a line nobody sees."""
    boards = [np.swapaxes(b, 0, 1) for b in boards]
    side = lambda b, part: gaussian_filter(b[:, part].mean(1), (90, 0), mode="wrap")
    ends = [(side(b, slice(0, over)), side(b, slice(-over, None))) for b in boards]
    out = None
    n = len(boards)
    for i, b in enumerate(boards):
        t = np.linspace(0, 1, b.shape[1])[None, :, None]
        ease = lambda s: np.clip(1 - s * 1.3, 0, 1) ** 1.5
        if i:
            b = b + ((ends[i - 1][1] - ends[i][0]) / 2)[:, None] * ease(t)
        if i < n - 1:
            b = b + ((ends[i + 1][0] - ends[i][1]) / 2)[:, None] * ease(1 - t)
        out = b if out is None else np.concatenate([out[:, :-over], blended(out[:, -over:], b[:, :over], True), b[:, over:]], 1)
    return np.swapaxes(out, 0, 1)


def standing(photos, wood, k):
    """The column's board (0) or the back (1)."""
    rng = rng_of(wood, "standing", k)
    if k == 0:
        return finished(rng, board(photos, wood, *COLUMN, COLUMN_W), wood)
    over = 72
    a = side_by_side([board(photos, wood, *b, 0) for b in BACK], over)[: BACK_W + over]
    assert a.shape[0] == BACK_W + over, a.shape
    grey, colour = finished(rng, a, wood)
    # its right side goes on into its left one, moved down
    a = np.swapaxes(np.dstack([grey, colour]), 0, 1)
    left = np.roll(a[:, :over], -BACK_STEP, 0)
    right = a[:, BACK_W:]
    tone = gaussian_filter((right - left).mean(1), (90, 0), mode="wrap")[:, None]
    ease = (np.clip(1 - np.arange(400) / 400, 0, 1) ** 1.5)[None, :, None]
    a = a[:, :BACK_W].copy()
    a[:, :400] += np.roll(tone, BACK_STEP, 0) * ease
    left = np.roll(a[:, :over], -BACK_STEP, 0)
    a[:, :over] = np.roll(blended(right, left, True), BACK_STEP, 0)
    a = np.swapaxes(a, 0, 1)
    return a[..., 0], a[..., 1:]


def shelf(photos, wood, k):
    *pieces, where = OAK_SHELVES[k]
    if WOODS[wood].get("drawn", 1) >= 2:
        pieces = pieces[:1]
    rng = rng_of(wood, "shelf", k)
    overlap = 120
    each = SHELF_W / len(pieces) + overlap
    parts = []
    for name, turned in pieces:
        a = source(photos, name, wood)
        a = a[:, ::-1] if turned else a
        tall = 62  # of its 80 to 90 millimetres
        y0 = int(round((a.shape[0] - tall) * (0.5 + where / 2)))
        parts.append(a[y0 : y0 + tall])
    lengths = np.array([p.shape[1] for p in parts], float)
    widths = np.round(lengths / lengths.sum() * each * len(pieces)).astype(int)
    parts = [resized(p, SHELF_H, int(w)).astype(np.float32) for p, w in zip(parts, widths)]
    a = ring(parts, SHELF_W, overlap)
    # (seen from farther than a door, among covers: each shelf's own tone, and its figure, said louder)
    a = sharpened(1.35 * a + 1.1 * a.mean((0, 1)), 0.8, 2.2)
    return finished(rng, a, wood)


def soft(x, limit, room=0.35):
    """`x`, what goes beyond `limit` held back and never past 1.35 times it (or 1 + `room`)."""
    over = np.maximum(0, x - limit)
    room = room * limit
    return np.minimum(x, limit) + room * (1 - np.exp(-over / room))


def encoded(grey, colour, force):
    level = 128 + grey * force
    # a pixel's colour is written beside its grey (`textures.ts` reads it back: COLOUR), and weighs nothing in it
    # (a knot's is a photograph's noise, enlarged: softened, and no stronger than wood's)
    colour = gaussian_filter(colour, (2.5, 2.5, 0))
    colour = 0.13 * np.tanh(colour / 0.13)
    colour = colour - (colour @ LUMA)[..., None]
    return np.clip(level[..., None] + colour * 128 * COLOUR + 0.5, 0, 255).astype(np.uint8)


COLOUR = 2.0  # a pixel's colour is written this many times as strong as it is, to outlive the encoding
QUALITY = 40


PHOTOS = []


def piece(args):
    """One board or one shelf, for a process of its own; the photographs, their light evened out, are shared by all."""
    shared, wood, kind, k = args
    if not PHOTOS:
        PHOTOS.extend(np.load(os.path.join(shared, f"{n}.npy"), mmap_mode="r") for n in ("door", "desk"))
    return (standing if kind == "standing" else shelf)(PHOTOS, wood, k)


def make(folder, wood, boards, planks):
    grey = np.vstack([b[0] for b in boards])
    colour = np.vstack([b[1] for b in boards])
    middle = np.median(grey)
    grey -= middle
    low, high = -np.percentile(grey, 3), np.percentile(grey, 97)
    # one force for all the wood; the standing boards' knots and glints are held back for the words
    force = 62 / max(low, high)
    # (what is broad and dark is lifted, the lines in it kept: a knot stays a knot, not a stain)
    broad = gaussian_filter(grey, 7)
    grey += np.where(broad < 0, -soft(-broad, low * 0.55, 0.4), broad) - broad
    # (and it is grey, as in the photograph: lifted alone, it would turn orange)
    knot = np.clip((-broad / low - 0.45) / 0.6, 0, 1)[..., None]
    colour = colour * (1 - knot) + knot * np.array([-0.03, 0.0, 0.045])
    grey = np.where(grey < 0, -soft(-grey, low), soft(grey, high))
    top = encoded(grey, colour, force)
    tall = np.vstack([b[0] for b in planks])
    tall -= np.median(tall)
    tall = np.where(tall < 0, -soft(-tall, low, 0.9), soft(tall, high * 1.3, 0.3))
    below = encoded(tall, np.vstack([b[1] for b in planks]), force)
    width = max(top.shape[1], below.shape[1])
    sheet = np.full((top.shape[0] + below.shape[0], width, 3), 128, np.uint8)
    sheet[: top.shape[0], : top.shape[1]] = top
    sheet[top.shape[0] :, : below.shape[1]] = below
    out = os.path.join(folder, f"wood-{wood}.webp")
    Image.fromarray(sheet).save(out, quality=QUALITY, method=6)
    # what `textures.ts` keeps (WOOD_GREY): 1 % of the standing boards darker, 1 % lighter, a CSS pixel at a time
    seen = (np.asarray(Image.open(out), float)[: top.shape[0], : top.shape[1]] @ LUMA).reshape(top.shape[0] // 2, 2, -1, 2).mean((1, 3))
    return f"{wood}: {os.path.getsize(out) / 1000:.0f} kB {sheet.shape}, greys {np.percentile(seen, 1):.0f} {np.percentile(seen, 50):.0f} {np.percentile(seen, 99):.0f}"


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    source = sys.argv[1]
    folder = sys.argv[2] if len(sys.argv) > 2 else os.path.join(here, "..", "src", "assets")
    woods = sys.argv[3:] or list(WOODS)
    stand, lie = 2, len(OAK_SHELVES)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as shared:
        np.save(os.path.join(shared, "door.npy"), evened(os.path.join(source, "1.jpg"), 3))
        np.save(os.path.join(shared, "desk.npy"), evened(os.path.join(source, "2.jpg"), 6, (150, 190)))
        asked = [(shared, wood, kind, k) for wood in woods for kind, n in (("standing", stand), ("shelf", lie)) for k in range(n)]
        with ProcessPoolExecutor(min(6, max(1, (os.cpu_count() or 2) // 2))) as pool:
            drawn = list(pool.map(piece, asked))
    for i, wood in enumerate(woods):
        mine = drawn[i * (stand + lie) :][: stand + lie]
        print(make(folder, wood, mine[:stand], mine[stand:]))
