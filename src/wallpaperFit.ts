// Hanging one's own wallpaper: where does the motif repeat?
//
// A picture of a wallpaper is nearly always a piece of it, cut anywhere: laid side by side as it
// is, its edges do not meet. A paperhanger looks for the repeat — how far along the motif comes
// back, straight across or dropped by half from one strip to the next — and cuts there. This
// file does the same on the picture's pixels: it finds the repeat along each side (findFit),
// and cuts a tile that joins with itself on every side (cutTile). Nothing here touches the page:
// plain arrays in, plain arrays out, so that it is tested without a browser (wallpapers.ts draws).

/** A picture in grey levels (0 to 255), row after row. */
export interface Gray {
  data: Float32Array;
  width: number;
  height: number;
}

/** A picture in colour (RGBA, 0 to 255), row after row. */
export interface Pixels {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}

/** What was found along one side of the picture. */
export type AxisFit =
  /**
   * The motif comes back every `period` pixels; `drop` is how far it has moved along the other side
   * by then (0: straight match). `drawn`: only its drawing comes back, its colours do not (drawnFit).
   */
  | { kind: "period"; period: number; drop: number; drawn?: true }
  /** The picture as given joins with itself (a tile made to repeat); `drop` as above. */
  | { kind: "wrap"; drop: number }
  /** Nothing changes along this side (the length of a stripe). */
  | { kind: "even" }
  /** No repeat in the picture: less than one whole motif is shown. */
  | { kind: "none" };

export interface Fit {
  x: AxisFit;
  y: AxisFit;
}

/** A move that brings the picture back onto itself differs from it by no more than this (0: the same; 1: as two places taken anywhere). */
const SAME = 0.16;
/**
 * The same, where little of the picture overlaps itself (less than this share of it, then less
 * than that one): less shown, more asked.
 */
const NARROW: [number, number][] = [
  [0.08, 0.06],
  [0.15, 0.12],
];
/** A repeat whose colours wander (a watercolour wash under a drawn line) is taken up to this, when much of the picture shows it. */
const NEARLY = 0.3;
/** Below this, all along a side, nothing changes along it. */
const EVEN = 0.03;
/** How far along a side "nothing changes" is asked for, as a share of the side. */
const REACH = 0.7;

/**
 * How much the picture differs from itself moved by (dx, dy), on average over what overlaps.
 * A light that drifts across a photograph makes the whole of one repeat a little brighter than
 * the next: that one step of level, the same everywhere, is not counted.
 */
export function shiftDifference(g: Gray, dx: number, dy: number, step = 1): number {
  const x0 = Math.max(0, -dx);
  const x1 = Math.min(g.width, g.width - dx);
  const y0 = Math.max(0, -dy);
  const y1 = Math.min(g.height, g.height - dy);
  if (x1 - x0 < 2 || y1 - y0 < 2) return Infinity;
  let level = 0;
  let count = 0;
  for (let y = y0; y < y1; y += step) {
    const row = y * g.width;
    const other = (y + dy) * g.width + dx;
    for (let x = x0; x < x1; x += step) {
      level += g.data[row + x] - g.data[other + x];
      count++;
    }
  }
  level /= count;
  let sum = 0;
  for (let y = y0; y < y1; y += step) {
    const row = y * g.width;
    const other = (y + dy) * g.width + dx;
    for (let x = x0; x < x1; x += step) sum += Math.abs(g.data[row + x] - g.data[other + x] - level);
  }
  return sum / count;
}

/**
 * How unlike itself the picture is once moved by (dx, dy): 0 when what overlaps is the same
 * drawing, 1 when it is as alike as two places taken anywhere (one less their correlation).
 * A step of level between the two is not counted, nor how strong the drawing is.
 */
export function shiftLoss(g: Gray, dx: number, dy: number, step = 1): number {
  const x0 = Math.max(0, -dx);
  const x1 = Math.min(g.width, g.width - dx);
  const y0 = Math.max(0, -dy);
  const y1 = Math.min(g.height, g.height - dy);
  if (x1 - x0 < 2 || y1 - y0 < 2) return 1;
  let n = 0;
  let sa = 0;
  let sb = 0;
  let qa = 0;
  let qb = 0;
  let ab = 0;
  for (let y = y0; y < y1; y += step) {
    const row = y * g.width;
    const other = (y + dy) * g.width + dx;
    for (let x = x0; x < x1; x += step) {
      const a = g.data[row + x];
      const b = g.data[other + x];
      sa += a;
      sb += b;
      qa += a * a;
      qb += b * b;
      ab += a * b;
      n++;
    }
  }
  const va = qa / n - (sa / n) ** 2;
  const vb = qb / n - (sb / n) ** 2;
  const both = va + vb;
  if (both < 1e-6) return 1;
  return Math.max(0, both - 2 * (ab / n - (sa / n) * (sb / n))) / both;
}

const median = (values: number[]) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.length ? sorted[sorted.length >> 1] : 0;
};

/** The picture turned so that its columns are its rows: what is done along x is then done along y. */
export function transposeGray(g: Gray): Gray {
  const out = new Float32Array(g.data.length);
  for (let y = 0; y < g.height; y++) for (let x = 0; x < g.width; x++) out[x * g.height + y] = g.data[y * g.width + x];
  return { data: out, width: g.height, height: g.width };
}

/**
 * The picture a little softened. A thin gold line that comes back half a pixel off (a repeat is
 * seldom a whole number of pixels on a picture made smaller) would not meet itself: softened, it does.
 */
export function smoothGray(g: Gray): Gray {
  const { width: w, height: h } = g;
  const bell = [1 / 16, 4 / 16, 6 / 16, 4 / 16, 1 / 16];
  const across = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let sum = 0;
      for (let i = -2; i <= 2; i++) sum += bell[i + 2] * g.data[y * w + Math.max(0, Math.min(w - 1, x + i))];
      across[y * w + x] = sum;
    }
  }
  const out = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let sum = 0;
      for (let j = -2; j <= 2; j++) sum += bell[j + 2] * across[Math.max(0, Math.min(h - 1, y + j)) * w + x];
      out[y * w + x] = sum;
    }
  }
  return { data: out, width: w, height: h };
}

/** Each place's lowest level (or its highest) among those around it, `radius` pixels each way. */
function extreme(g: Gray, radius: number, highest: boolean): Gray {
  const { width: w, height: h } = g;
  const pick = highest ? Math.max : Math.min;
  const across = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let v = g.data[y * w + x];
      for (let i = Math.max(0, x - radius); i <= Math.min(w - 1, x + radius); i++) v = pick(v, g.data[y * w + i]);
      across[y * w + x] = v;
    }
  }
  const out = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let v = across[y * w + x];
      for (let j = Math.max(0, y - radius); j <= Math.min(h - 1, y + radius); j++) v = pick(v, across[j * w + x]);
      out[y * w + x] = v;
    }
  }
  return { data: out, width: w, height: h };
}

/**
 * The lines of a picture, without its colours: what is thinner than a few pixels and stands out
 * from what is on both sides of it (100 for a light line, -100 for a dark one, 0 elsewhere). A wash
 * of colour that fills a shape is gone, and so is its grain, too faint to count. Some papers
 * repeat their drawing and never their colours (scales drawn in gold, each filled with its own
 * watercolour): their repeat is found on this.
 */
export function linesOf(g: Gray): Gray {
  const radius = Math.max(1, Math.round(Math.max(g.width, g.height) / 340));
  // what is left of the picture once all that is thinner than the window is rubbed out: light things, then dark ones
  const opened = extreme(extreme(g, radius, false), radius, true);
  const closed = extreme(extreme(g, radius, true), radius, false);
  const out = new Float32Array(g.data.length);
  for (let i = 0; i < out.length; i++) out[i] = 2 * g.data[i] - opened.data[i] - closed.data[i];
  // how strong the strongest lines are (all but a few places are weaker)
  const stride = Math.max(1, Math.floor(out.length / 20000));
  const strengths: number[] = [];
  for (let i = 0; i < out.length; i += stride) strengths.push(Math.abs(out[i]));
  strengths.sort((a, b) => a - b);
  const strong = strengths[Math.floor(strengths.length * 0.97)];
  if (!(strong > 1)) return { data: out.fill(0), width: g.width, height: g.height };
  for (let i = 0; i < out.length; i++) {
    const strength = Math.min(1, Math.max(0, (Math.abs(out[i]) - 0.25 * strong) / (0.35 * strong)));
    out[i] = out[i] < 0 ? -100 * strength : 100 * strength;
  }
  return { data: out, width: g.width, height: g.height };
}

/** The picture `times` smaller, each of its places the average of a square of the larger one. */
export function shrinkGray(g: Gray, times: number): Gray {
  if (times <= 1) return g;
  const w = Math.floor(g.width / times);
  const h = Math.floor(g.height / times);
  const out = new Float32Array(w * h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      let sum = 0;
      for (let j = 0; j < times; j++) for (let i = 0; i < times; i++) sum += g.data[(y * times + j) * g.width + x * times + i];
      out[y * w + x] = sum / (times * times);
    }
  }
  return { data: out, width: w, height: h };
}

/**
 * Whether the picture's right edge continues into its left one (moved down by `drop`): a tile
 * made to repeat. The edge must differ from what follows it no more than neighbouring columns do
 * inside the picture — and that must not be something two columns taken anywhere would do as
 * well: on a paper of plain panels, two columns of the same panel join and prove nothing.
 */
export function wrapsAlongX(g: Gray, drop = 0): boolean {
  const { width: w, height: h } = g;
  if (w < 8 || h < 8) return false;
  const between = (a: number, b: number, down: number) => {
    let sum = 0;
    for (let y = 0; y < h; y++) sum += Math.abs(g.data[y * w + a] - g.data[((y + down) % h) * w + b]);
    return sum / h;
  };
  const columns: number[] = [];
  for (let x = 0; x < w - 1; x++) columns.push(between(x, x + 1, 0));
  const seam = between(w - 1, 0, drop);
  const sorted = [...columns].sort((a, b) => a - b);
  const middle = sorted[sorted.length >> 1];
  const high = sorted[Math.floor(sorted.length * 0.9)];
  // as quiet as most columns, or no louder than the picture's busier ones
  if (!(seam <= middle * 2.5 + 0.75 || seam <= high)) return false;
  // columns far from each other: how often would they join as well by chance?
  const apart: number[] = [];
  const stride = Math.max(1, Math.floor(w / 48));
  for (let a = 0; a < w; a += stride) {
    for (const share of [0.23, 0.37, 0.5, 0.63, 0.77]) apart.push(between(a, (a + Math.round(w * share)) % w, drop));
  }
  apart.sort((a, b) => a - b);
  return seam < apart[Math.floor(apart.length * 0.04)] * 0.8;
}

/**
 * Whether the picture's opposite edges are as quiet against each other as neighbouring columns
 * and rows are inside it, and quieter than nearly any two columns taken apart. Nothing proves
 * then that it is a tile made to repeat (wrapsAlongX asks for more), but it may well be one: it
 * is worth showing repeated as it is.
 */
export function edgesMeet(g: Gray): boolean {
  const quiet = (p: Gray) => {
    const { width: w, height: h } = p;
    if (w < 8 || h < 8) return false;
    const between = (a: number, b: number) => {
      let sum = 0;
      for (let y = 0; y < h; y++) sum += Math.abs(p.data[y * w + a] - p.data[y * w + b]);
      return sum / h;
    };
    const columns: number[] = [];
    for (let x = 0; x < w - 1; x++) columns.push(between(x, x + 1));
    const seam = between(w - 1, 0);
    // (a tile cut along a line of its drawing is loud there, but no louder than the columns on either side of the cut)
    if (seam > Math.max(median(columns), columns[0], columns[columns.length - 1]) * 2.5 + 0.75) return false;
    // a paper of fine texture is quiet from any column to any other: its edges meeting says nothing
    const apart: number[] = [];
    const stride = Math.max(1, Math.floor(w / 48));
    for (let a = 0; a < w; a += stride) {
      for (const share of [0.23, 0.37, 0.5, 0.63, 0.77]) apart.push(between(a, (a + Math.round(w * share)) % w));
    }
    apart.sort((a, b) => a - b);
    return seam < apart[Math.floor(apart.length * 0.1)];
  };
  return quiet(g) && quiet(transposeGray(g));
}

// ---------------------------------------------------------------- every move of the picture along itself, at once

/** A fast Fourier transform, in place (the length is a power of two). */
function fourier(re: Float64Array, im: Float64Array): void {
  const n = re.length;
  for (let i = 1, j = 0; i < n; i++) {
    let bit = n >> 1;
    for (; j & bit; bit >>= 1) j ^= bit;
    j ^= bit;
    if (i < j) {
      const r = re[i];
      re[i] = re[j];
      re[j] = r;
      const m = im[i];
      im[i] = im[j];
      im[j] = m;
    }
  }
  for (let size = 2; size <= n; size <<= 1) {
    const half = size >> 1;
    const angle = (-2 * Math.PI) / size;
    const turnRe = Math.cos(angle);
    const turnIm = Math.sin(angle);
    for (let start = 0; start < n; start += size) {
      let wRe = 1;
      let wIm = 0;
      for (let k = 0; k < half; k++) {
        const a = start + k;
        const b = a + half;
        const tRe = re[b] * wRe - im[b] * wIm;
        const tIm = re[b] * wIm + im[b] * wRe;
        re[b] = re[a] - tRe;
        im[b] = im[a] - tIm;
        re[a] += tRe;
        im[a] += tIm;
        const next = wRe * turnRe - wIm * turnIm;
        wIm = wRe * turnIm + wIm * turnRe;
        wRe = next;
      }
    }
  }
}

/** The same along both sides of a table of `wide` by `high`. */
function fourier2(re: Float64Array, im: Float64Array, wide: number, high: number): void {
  for (let y = 0; y < high; y++) fourier(re.subarray(y * wide, (y + 1) * wide), im.subarray(y * wide, (y + 1) * wide));
  const columnRe = new Float64Array(high);
  const columnIm = new Float64Array(high);
  for (let x = 0; x < wide; x++) {
    for (let y = 0; y < high; y++) {
      columnRe[y] = re[y * wide + x];
      columnIm[y] = im[y * wide + x];
    }
    fourier(columnRe, columnIm);
    for (let y = 0; y < high; y++) {
      re[y * wide + x] = columnRe[y];
      im[y * wide + x] = columnIm[y];
    }
  }
}

/** For every move (dx, dy) of the picture along itself, how unlike itself it then is (see shiftLoss), and how much of it overlaps. */
interface Moves {
  /** How much the picture's levels vary (their variance). */
  variance: number;
  /** NaN where too little overlaps, or where what overlaps shows no drawing. */
  loss(dx: number, dy: number): number;
  overlap(dx: number, dy: number): number;
}

/**
 * Tries every move at once. Sliding the picture along itself one move at a time costs as many
 * passes as there are moves; the product of the picture by itself moved is read here, for all
 * moves together, from one Fourier transform — which lets the picture be slid nearly off itself,
 * where a repeat hardly shorter than the picture shows.
 */
function everyMove(g: Gray): Moves {
  const { width: w, height: h } = g;
  let wide = 1;
  while (wide < 2 * w) wide *= 2;
  let high = 1;
  while (high < 2 * h) high *= 2;
  let mean = 0;
  for (let i = 0; i < g.data.length; i++) mean += g.data[i];
  mean /= g.data.length;
  const re = new Float64Array(wide * high);
  const im = new Float64Array(wide * high);
  // the sums of the levels and of their squares over any rectangle
  const sums = new Float64Array((w + 1) * (h + 1));
  const squares = new Float64Array((w + 1) * (h + 1));
  for (let y = 0; y < h; y++) {
    let row = 0;
    let rowSquares = 0;
    for (let x = 0; x < w; x++) {
      const v = g.data[y * w + x] - mean;
      re[y * wide + x] = v;
      row += v;
      rowSquares += v * v;
      sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
      squares[(y + 1) * (w + 1) + x + 1] = squares[y * (w + 1) + x + 1] + rowSquares;
    }
  }
  const variance = squares[(w + 1) * (h + 1) - 1] / (w * h);
  fourier2(re, im, wide, high);
  for (let i = 0; i < re.length; i++) {
    re[i] = re[i] * re[i] + im[i] * im[i];
    im[i] = 0;
  }
  fourier2(re, im, wide, high);
  const scale = 1 / (wide * high);
  const box = (table: Float64Array, x0: number, y0: number, x1: number, y1: number) =>
    table[y1 * (w + 1) + x1] - table[y0 * (w + 1) + x1] - table[y1 * (w + 1) + x0] + table[y0 * (w + 1) + x0];
  const least = Math.max(3, Math.round(Math.min(w, h) / 40));
  const rows = 2 * h - 1;
  const table = new Float32Array(rows * w).fill(NaN);
  for (let dy = -(h - 1); dy < h; dy++) {
    const y0 = Math.max(0, -dy);
    const y1 = Math.min(h, h - dy);
    if (y1 - y0 < least) continue;
    for (let dx = 0; dx < w; dx++) {
      const across = w - dx;
      const n = across * (y1 - y0);
      if (across < least || n < 0.03 * w * h) continue;
      const sa = box(sums, 0, y0, across, y1) / n;
      const sb = box(sums, dx, y0 + dy, w, y1 + dy) / n;
      const va = box(squares, 0, y0, across, y1) / n - sa * sa;
      const vb = box(squares, dx, y0 + dy, w, y1 + dy) / n - sb * sb;
      // two plain places overlapping: they are alike, and show nothing
      if (va + vb < 0.3 * variance) continue;
      const product = (re[((dy + high) % high) * wide + dx] * scale) / n - sa * sb;
      table[(dy + h - 1) * w + dx] = Math.max(0, va + vb - 2 * product) / (va + vb);
    }
  }
  // moving by (-dx, -dy) is moving by (dx, dy) seen from the other picture
  const at = (dx: number, dy: number) => (dx < 0 ? [-dx, -dy] : [dx, dy]);
  return {
    variance,
    loss(dx, dy) {
      const [x, y] = at(dx, dy);
      return x >= w || Math.abs(y) >= h ? NaN : table[(y + h - 1) * w + x];
    },
    overlap(dx, dy) {
      const [x, y] = at(dx, dy);
      return (Math.max(0, w - x) * Math.max(0, h - Math.abs(y))) / (w * h);
    },
  };
}

/**
 * How a move holds place by place: the overlap is cut in small squares, each judged for itself.
 * `matching`: the share of the squares showing some drawing that are the same on both pictures;
 * `drawn`: how many show some; `best`: the loss over the better two thirds of the squares (a
 * wash of colour that wanders takes a few squares away; a wrong move takes most).
 */
function placeByPlace(g: Gray, variance: number, dx: number, dy: number): { matching: number; drawn: number; best: number } {
  const { width: w, height: h } = g;
  const side = Math.max(3, Math.min(8, Math.round(Math.sqrt(w * h) / 32)));
  const x0 = Math.max(0, -dx);
  const x1 = Math.min(w, w - dx);
  const y0 = Math.max(0, -dy);
  const y1 = Math.min(h, h - dy);
  const across = Math.floor((x1 - x0) / side);
  const down = Math.floor((y1 - y0) / side);
  if (across < 1 || down < 1) return { matching: 0, drawn: 0, best: 1 };
  let level = 0;
  for (let y = y0; y < y0 + down * side; y++) for (let x = x0; x < x0 + across * side; x++) level += g.data[y * w + x] - g.data[(y + dy) * w + x + dx];
  level /= across * down * side * side;
  const squares: { apart: number; drawing: number }[] = [];
  for (let j = 0; j < down; j++) {
    for (let i = 0; i < across; i++) {
      let sa = 0;
      let sb = 0;
      let qa = 0;
      let qb = 0;
      let apart = 0;
      for (let y = y0 + j * side; y < y0 + (j + 1) * side; y++) {
        for (let x = x0 + i * side; x < x0 + (i + 1) * side; x++) {
          const a = g.data[y * w + x];
          const b = g.data[(y + dy) * w + x + dx];
          sa += a;
          sb += b;
          qa += a * a;
          qb += b * b;
          apart += (a - b - level) ** 2;
        }
      }
      const n = side * side;
      squares.push({ apart: apart / n, drawing: qa / n - (sa / n) ** 2 + qb / n - (sb / n) ** 2 });
    }
  }
  let drawn = 0;
  let same = 0;
  for (const s of squares) {
    if (s.drawing < 0.2 * variance) continue;
    drawn++;
    if (s.apart <= 0.35 * s.drawing + 0.02 * variance) same++;
  }
  const ordered = [...squares].sort((a, b) => a.apart / (a.drawing + 0.05 * variance) - b.apart / (b.drawing + 0.05 * variance));
  const kept = ordered.slice(0, Math.max(1, Math.floor(ordered.length * 0.65)));
  const apart = kept.reduce((sum, s) => sum + s.apart, 0);
  const drawing = kept.reduce((sum, s) => sum + s.drawing, 0);
  return { matching: drawn ? same / drawn : 0, drawn, best: drawing > 0 ? apart / drawing : 1 };
}

/** A move that brings the picture back onto itself. */
interface Move {
  dx: number;
  dy: number;
  loss: number;
}

/**
 * How many strips it takes for a drop to come back level: 2 for a half-drop, 3 for a third, 4 for
 * a quarter — and the drop as that exact share of the repeat. Null for a drop that is none of these.
 */
export function dropStrips(drop: number, period: number): { strips: number; drop: number } | null {
  const within = Math.max(1.5, period * 0.04);
  for (let strips = 2; strips <= 4; strips++) {
    for (let k = 1; k < strips; k++) {
      if (strips === 4 && k === 2) continue;
      if (Math.abs(drop - (period * k) / strips) <= within) return { strips, drop: Math.round((period * k) / strips) };
    }
  }
  return null;
}

/**
 * From two moves that bring the picture back onto itself, how it is hung. The two span every
 * place the motif comes back to (a lattice). A paperhanger needs it said as: the motif comes back
 * every so much along one side, straight — and along the other every so much, straight or moved
 * by a share of the first. Of the ways to say it, the one that needs the least of the picture is
 * taken: a brick bond whose full height is more than the picture shows is still hung from one
 * course of it.
 */
function hangLattice(a: Move, b: Move, w: number, h: number): { x: AxisFit | null; y: AxisFit | null } {
  const nearX = Math.max(1.5, w * 0.012);
  const nearY = Math.max(1.5, h * 0.012);
  const places: { x: number; y: number; far: number }[] = [];
  for (let m = -4; m <= 4; m++) {
    for (let n = -4; n <= 4; n++) {
      if (!m && !n) continue;
      const x = m * a.dx + n * b.dx;
      const y = m * a.dy + n * b.dy;
      places.push({ x, y, far: Math.max(1, (Math.abs(m) + Math.abs(n)) / 2) });
    }
  }
  // the shortest way straight across, and straight down
  let px = Infinity;
  let py = Infinity;
  for (const p of places) {
    if (Math.abs(p.y) <= nearY * p.far && p.x > nearX * p.far && p.x < px) px = p.x;
    if (Math.abs(p.x) <= nearX * p.far && p.y > nearY * p.far && p.y < py) py = p.y;
  }
  const cell = Math.abs(a.dx * b.dy - a.dy * b.dx);
  const ways: { x: AxisFit; y: AxisFit; room: number }[] = [];
  const room = (wide: number, high: number) => Math.min(w / wide, h / high);
  const straight = (period: number): AxisFit => ({ kind: "period", period: Math.round(period), drop: 0 });
  if (Number.isFinite(px) && Number.isFinite(py)) ways.push({ x: straight(px), y: straight(py), room: room(px, py) * (px * py <= cell * 1.2 ? 1.05 : 1) });
  if (Number.isFinite(py) && px * py > cell * 1.2) {
    // strips narrower than the straight repeat, each dropped against the last
    const strip = cell / py;
    const next = places.find((p) => Math.abs(p.x - strip) <= nearX * 2 * p.far);
    const dropped = next && dropStrips((((next.y % py) + py) % py), py);
    if (dropped) ways.push({ x: { kind: "period", period: Math.round(strip), drop: dropped.drop }, y: straight(py), room: room(strip, py) });
  }
  if (Number.isFinite(px) && px * py > cell * 1.2) {
    // courses lower than the straight repeat, each moved along against the last (a brick bond)
    const course = cell / px;
    const next = places.find((p) => Math.abs(p.y - course) <= nearY * 2 * p.far);
    const moved = next && dropStrips((((next.x % px) + px) % px), px);
    if (moved) ways.push({ x: straight(px), y: { kind: "period", period: Math.round(course), drop: moved.drop }, room: room(px, course) });
  }
  // the picture must show a little more than what is cut from it
  const fitting = ways.filter((way) => way.room >= 1.02).sort((p, q) => q.room - p.room);
  if (fitting.length) return { x: fitting[0].x, y: fitting[0].y };
  // the motif comes back both ways, but the picture shows a whole repeat along one side only
  return { x: px * 1.02 <= w ? straight(px) : null, y: py * 1.02 <= h ? straight(py) : null };
}

/**
 * Finds the repeat along each side of a small picture (about 250 pixels a side: every move of the
 * picture along itself is tried). refineFit then follows it on the picture at its full size.
 * `drawing`: the picture is one of lines alone (linesOf), drawn by a hand that never lays the same
 * line twice at the same place to the pixel: its repeat is taken where the lines mostly meet.
 */
export function findFit(picture: Gray, drawing = false): Fit {
  const { width: w, height: h } = picture;
  const none: AxisFit = { kind: "none" };
  if (w < 12 || h < 12) return { x: none, y: none };
  const g = smoothGray(picture);
  const moves = everyMove(g);
  // one flat colour: it joins any way it is laid
  if (moves.variance < 0.36) return { x: { kind: "even" }, y: { kind: "even" } };

  // a side along which the picture never stops looking like itself: the length of a stripe
  const still = (along: (i: number) => number, max: number) => {
    for (let i = 1; i <= max; i++) if (!(along(i) <= EVEN)) return false;
    return true;
  };
  const evenX = still((dx) => moves.loss(dx, 0), Math.floor(w * REACH));
  const evenY = still((dy) => moves.loss(0, dy), Math.floor(h * REACH));

  // The most the picture differed from itself on its way to a move. A repeat is a place it comes
  // back to after having left: near where it started it has not left yet, and along a side where
  // little ever changes (tall arches seen moving up) "little" is measured against that side.
  const onTheWay = (dx: number, dy: number) => {
    const steps = Math.max(Math.abs(dx), Math.abs(dy));
    let most = 0;
    for (let i = 1; i < steps; i++) {
      const v = moves.loss(Math.round((dx * i) / steps), Math.round((dy * i) / steps));
      if (v > most) most = v;
    }
    return most;
  };

  // how much lower than its lowest point a hollow goes between that point and its two neighbours (a parabola through the three)
  const between = (before: number, lowest: number, after: number) => {
    const bend = before - 2 * lowest + after;
    return bend > 1e-9 ? (before - after) ** 2 / (8 * bend) : 0;
  };

  // every move that brings the picture back onto itself: deep, and deeper than all around it
  const around = Math.min(w, h) < 160 ? 2 : 3;
  const found: Move[] = [];
  for (let dy = -(h - 1); dy < h; dy++) {
    for (let dx = 0; dx < w; dx++) {
      if (dx === 0 && dy <= 0) continue;
      if (Math.abs(dx) <= 1 && Math.abs(dy) <= 1) continue;
      // along a side where nothing changes, every move is the same: only the other side is looked at
      if ((evenY && dy !== 0) || (evenX && dx !== 0)) continue;
      const whole = moves.loss(dx, dy);
      if (!(whole <= NEARLY * 1.5)) continue;
      let lowest = true;
      for (let j = -around; j <= around && lowest; j++) {
        for (let i = -around; i <= around && lowest; i++) {
          if (moves.loss(dx + (evenX ? 0 : i), dy + (evenY ? 0 : j)) < whole) lowest = false;
        }
      }
      if (!lowest) continue;
      // A repeat is seldom a whole number of pixels: the true bottom of the hollow lies between
      // two moves, lower than either (a thin line half a pixel off itself only half meets itself).
      const v = Math.max(whole / 2, whole - between(moves.loss(dx - 1, dy), whole, moves.loss(dx + 1, dy)) - between(moves.loss(dx, dy - 1), whole, moves.loss(dx, dy + 1)));
      if (v > NEARLY) continue;
      const overlap = moves.overlap(dx, dy);
      const sure = v <= (NARROW.find(([share]) => overlap < share)?.[1] ?? SAME);
      if (!sure && overlap < 0.3) continue;
      if (v > onTheWay(dx, dy) * (sure ? 0.3 : 0.5)) continue;
      // A little further or a little short, the picture must no longer meet itself. Slid nearly
      // off itself, what still overlaps may be a few upright lines and nothing else: they meet
      // wherever they are slid along themselves, and say nothing of a repeat.
      const length = Math.hypot(dx, dy);
      const off = Math.max(3, length * 0.1);
      const beside = [1, -1].map((sign) => moves.loss(Math.round(dx + (sign * off * dx) / length), Math.round(dy + (sign * off * dy) / length))).filter((l) => !Number.isNaN(l));
      if (!beside.length || Math.min(...beside) < (sure ? Math.max(4 * v, 0.08) : 2 * v)) continue;
      const places = placeByPlace(g, moves.variance, dx, dy);
      if (sure) {
        // on a narrow overlap, a few squares of drawing must show it
        if (overlap < 0.15 && (places.drawn < 6 || places.matching < 0.6)) continue;
      } else if (places.best > 0.25 || places.matching < 0.55) continue;
      found.push({ dx, dy, loss: v });
    }
  }
  // Where the picture changes slowly along a side, a match is a long hollow with more than one
  // low place in it: of two moves that are nearly the same move, only the better is one.
  found.sort((p, q) => p.loss - q.loss);
  const apart: Move[] = [];
  for (const m of found) {
    const length = Math.hypot(m.dx, m.dy);
    const near = (k: Move, sign: number) => Math.hypot(m.dx - sign * k.dx, m.dy - sign * k.dy) <= 0.2 * Math.min(length, Math.hypot(k.dx, k.dy));
    if (!apart.some((k) => near(k, 1) || near(k, -1))) apart.push(m);
  }
  // a half-repeat that only looks alike is passed over: only the moves about as good as the best are kept
  const best = apart.length ? apart[0].loss : Infinity;
  // (not on a drawing of lines: its shortest repeat never meets itself as well as the longer one that brings back the very same lines)
  const good = apart.filter((m) => drawing || m.loss <= Math.max(best * 3, best + 0.05)).sort((p, q) => Math.hypot(p.dx, p.dy) - Math.hypot(q.dx, q.dy));

  let x: AxisFit | null = evenX ? { kind: "even" } : null;
  let y: AxisFit | null = evenY ? { kind: "even" } : null;
  const a = good[0];
  if (a && (evenX || evenY)) {
    if (!evenX && a.dy === 0) x = { kind: "period", period: a.dx, drop: 0 };
    if (!evenY && a.dx === 0) y = { kind: "period", period: a.dy, drop: 0 };
  } else if (a) {
    // the shortest move, and the shortest that is not along it: the two span every place the motif comes back to
    const b = good.find((m) => Math.abs(a.dx * m.dy - a.dy * m.dx) >= 0.2 * Math.hypot(a.dx, a.dy) * Math.hypot(m.dx, m.dy));
    if (b) {
      const hung = hangLattice(a, b, w, h);
      x = hung.x;
      y = hung.y;
    } else if (Math.abs(a.dy) <= Math.max(1.5, h * 0.012)) x = { kind: "period", period: a.dx, drop: 0 };
    else if (Math.abs(a.dx) <= Math.max(1.5, w * 0.012)) y = { kind: "period", period: Math.abs(a.dy), drop: 0 };
  }

  // no repeat inside the picture, but the picture itself may be the tile
  // (a tile made for a half-drop match joins its neighbour half its height lower: only looked
  // for when the picture does join with itself the other way)
  const turned = !x || !y ? transposeGray(picture) : picture;
  const wrapsX = !x && wrapsAlongX(picture);
  const wrapsY = !y && wrapsAlongX(turned);
  if (!x) x = wrapsX ? { kind: "wrap", drop: 0 } : wrapsY && wrapsAlongX(picture, Math.round(h / 2)) ? { kind: "wrap", drop: Math.round(h / 2) } : none;
  if (!y) y = wrapsY ? { kind: "wrap", drop: 0 } : wrapsX && wrapsAlongX(turned, Math.round(w / 2)) ? { kind: "wrap", drop: Math.round(w / 2) } : none;
  return { x, y };
}

/**
 * Follows a fit found on a small picture onto the same picture `factor` times larger: each repeat
 * is looked for again around where it should be, to the pixel.
 */
export function refineFit(g: Gray, fit: Fit, factor: number): Fit {
  const step = Math.max(1, Math.floor(Math.min(g.width, g.height) / 160));
  const reach = Math.ceil(factor) + 1;
  const sharpen = (axis: AxisFit, along: "x" | "y", otherSide: number): AxisFit => {
    if (axis.kind === "wrap") return { kind: "wrap", drop: axis.drop ? Math.round(otherSide / 2) : 0 };
    if (axis.kind !== "period") return axis;
    const period = axis.period * factor;
    const drop = axis.drop * factor;
    let best = { period: Math.round(period), drop: Math.round(drop), value: Infinity };
    for (let p = Math.round(period) - reach; p <= Math.round(period) + reach; p++) {
      if (p < 2) continue;
      for (let d = axis.drop ? Math.round(drop) - reach : 0; d <= (axis.drop ? Math.round(drop) + reach : 0); d++) {
        const value = along === "x" ? shiftDifference(g, p, d, step) : shiftDifference(g, d, p, step);
        if (value < best.value) best = { period: p, drop: d, value };
      }
    }
    return { ...axis, period: best.period, drop: best.drop };
  };
  const x = sharpen(fit.x, "x", g.height);
  const y = sharpen(fit.y, "y", g.width);
  // a half-drop is half the other repeat, exactly (a third-drop a third): the last strip must fall back on the first
  if (x.kind === "period" && x.drop && y.kind === "period") x.drop = dropStrips(x.drop, y.period)?.drop ?? Math.round(y.period / 2);
  if (y.kind === "period" && y.drop && x.kind === "period") y.drop = dropStrips(y.drop, x.period)?.drop ?? Math.round(x.period / 2);
  return { x, y };
}

/** How good each side's repeat is on a picture (0: the same drawing comes back; 1: no better than two places taken anywhere). */
function sideQuality(g: Gray, fit: Fit): { x: number; y: number } {
  const step = Math.max(1, Math.floor(Math.min(g.width, g.height) / 200));
  return {
    x: fit.x.kind === "period" ? shiftLoss(g, fit.x.period, fit.x.drop, step) : 0,
    y: fit.y.kind === "period" ? shiftLoss(g, fit.y.drop, fit.y.period, step) : 0,
  };
}

/** How good a repeat is on a picture: the worse of its two sides (0: perfect; 1: no better than chance). */
export function fitQuality(g: Gray, fit: Fit): number {
  const q = sideQuality(g, fit);
  return Math.max(q.x, q.y);
}

/**
 * The fit, less what does not hold on a larger picture: a repeat seen on the small picture that
 * the large one does not confirm is given up (that side then has none), and with it a drop that
 * leaned on it.
 */
export function soundFit(g: Gray, fit: Fit, bar = 0.4): Fit {
  const q = sideQuality(g, fit);
  const none: AxisFit = { kind: "none" };
  let x = q.x > bar ? none : fit.x;
  let y = q.y > bar ? none : fit.y;
  if (x.kind === "period" && x.drop && y.kind !== "period") x = none;
  if (y.kind === "period" && y.drop && x.kind !== "period") y = none;
  return { x, y };
}

/**
 * The repeat of a picture's drawing alone, whatever its colours do: found on its lines, on a small
 * copy, then followed on a larger one.
 */
export function findDrawing(picture: Gray): Fit {
  const longest = Math.max(picture.width, picture.height);
  const halved = Math.max(1, Math.ceil(longest / 1024));
  const lines = linesOf(shrinkGray(picture, halved));
  const times = Math.max(1, Math.ceil(Math.max(lines.width, lines.height) / 256));
  let fit = findFit(shrinkGray(lines, times), true);
  if (times > 1) fit = refineFit(smoothGray(lines), fit, times);
  // (a hand-drawn line is not to the pixel: on the picture at its full size, the repeat is as many times longer, and no closer look is taken)
  const larger = (axis: AxisFit): AxisFit => (axis.kind === "period" ? { ...axis, period: axis.period * halved, drop: axis.drop * halved } : axis);
  return { x: larger(fit.x), y: larger(fit.y) };
}

/**
 * How a paper whose drawing repeats, but not its colours, is hung. `fit` is what the picture
 * shows with its colours, `drawing` what its drawing alone shows (findDrawing). Along a side where
 * the colours never come back, the paper is cut at the drawing's repeat — as many motifs as the
 * picture shows, to keep the most of its colours, less one: the cut needs it to find its way
 * along the lines (cutTile). Null when the drawing adds nothing.
 */
export function drawnFit(fit: Fit, drawing: Fit, width: number, height: number): Fit | null {
  const side = (own: AxisFit, drawn: AxisFit, length: number, other: AxisFit): AxisFit | null => {
    if (own.kind !== "none" || drawn.kind !== "period") return own;
    // courses moved along against each other come back level every two, three or four of them
    const strips = drawn.drop ? ((other.kind === "period" ? dropStrips(drawn.drop, other.period)?.strips : null) ?? 2) : 1;
    const groups = (left: number) => Math.floor((length - left * drawn.period) / (drawn.period * strips));
    const motifs = (groups(1.25) || groups(0.3)) * strips;
    if (motifs < 1) return strips > 1 ? null : { kind: "period", period: drawn.period, drop: 0, drawn: true };
    return { kind: "period", period: motifs * drawn.period, drop: 0, drawn: true };
  };
  const x = side(fit.x, drawing.x, width, drawing.y);
  const y = side(fit.y, drawing.y, height, drawing.x);
  // too little of the picture for the courses to come back level: one motif of the drawing, hung as it repeats
  if (!x || !y) return drawing.x.kind === "period" && drawing.y.kind === "period" ? drawing : null;
  return x === fit.x && y === fit.y ? null : { x, y };
}

/** How many strips of a dropped match are laid side by side before they repeat straight (1 for a straight match). */
function stripsOf(drop: number, other: AxisFit, otherLength: number): number {
  if (!drop) return 1;
  return dropStrips(drop, other.kind === "period" ? Math.min(other.period, otherLength) : otherLength)?.strips ?? 2;
}

/** How large the tile cut by cutTile will be, in pixels, for a picture of this size. */
export function tileSize(width: number, height: number, fit: Fit, hanging: Hanging): [number, number] {
  const side = (axis: AxisFit, length: number, other: AxisFit, otherLength: number) => {
    if (axis.kind === "period") return Math.min(axis.period, length) * stripsOf(axis.drop, other, otherLength);
    if (axis.kind === "wrap") return length * (axis.drop ? 2 : 1);
    if (axis.kind === "even") return Math.max(1, Math.floor(length * 0.7));
    return hanging === "mirror" ? length * 2 : length;
  };
  return [side(fit.x, width, fit.y, height), side(fit.y, height, fit.x, width)];
}

// ---------------------------------------------------------------- cutting the tile

/** How the picture is hung. */
export type Hanging = "match" | "mirror";

function transpose(p: Pixels): Pixels {
  const out = new Uint8ClampedArray(p.data.length);
  for (let y = 0; y < p.height; y++) {
    for (let x = 0; x < p.width; x++) {
      const from = (y * p.width + x) * 4;
      const to = (x * p.height + y) * 4;
      out[to] = p.data[from];
      out[to + 1] = p.data[from + 1];
      out[to + 2] = p.data[from + 2];
      out[to + 3] = p.data[from + 3];
    }
  }
  return { data: out, width: p.height, height: p.width };
}

/**
 * One repeat cut out of the picture along x. Where the picture goes on past the repeat, the cut's
 * first columns are faded from what follows its last one into themselves: both show the same part
 * of the motif, so nothing blurs, and a light that drifts across a photograph leaves no step.
 */
function cutAlongX(p: Pixels, period: number, drop: number): Pixels {
  const { width: w, height: h } = p;
  const length = Math.min(period, w);
  const fade = Math.max(0, Math.min(w - length, Math.round(length * 0.2)));
  const start = Math.floor((w - length - fade) / 2);
  const out = new Uint8ClampedArray(length * h * 4);
  for (let y = 0; y < h; y++) {
    // what follows the cut's last column is the motif one repeat on: moved by `drop` down the strip
    const yy = (((y + drop) % h) + h) % h;
    for (let x = 0; x < length; x++) {
      const to = (y * length + x) * 4;
      const own = (y * w + start + x) * 4;
      if (x < fade) {
        const next = (yy * w + start + length + x) * 4;
        const share = (x + 0.5) / fade;
        for (let c = 0; c < 4; c++) out[to + c] = p.data[next + c] * (1 - share) + p.data[own + c] * share;
      } else {
        for (let c = 0; c < 4; c++) out[to + c] = p.data[own + c];
      }
    }
  }
  return { data: out, width: length, height: h };
}

/**
 * The cheapest way down a table of costs, from its first row to its last, going from a place to
 * any of the eight around it (it may wander sideways, and back up). `through`: the column it
 * must start from and end in; null for any.
 */
function cheapestWay(cost: Float32Array, wide: number, high: number, through: number | null): { way: number[]; cost: number } {
  const reached = new Float32Array(wide * high).fill(Infinity);
  const from = new Int32Array(wide * high).fill(-1);
  const settled = new Uint8Array(wide * high);
  // the places still to settle, the nearest first (a heap of pairs: how far, where)
  const far: number[] = [];
  const where: number[] = [];
  const push = (d: number, at: number) => {
    let i = far.length;
    far.push(d);
    where.push(at);
    while (i > 0) {
      const up = (i - 1) >> 1;
      if (far[up] <= d) break;
      far[i] = far[up];
      where[i] = where[up];
      i = up;
    }
    far[i] = d;
    where[i] = at;
  };
  const pop = (): number => {
    const top = where[0];
    const d = far.pop()!;
    const at = where.pop()!;
    const n = far.length;
    if (n) {
      let i = 0;
      for (;;) {
        let low = 2 * i + 1;
        if (low >= n) break;
        if (low + 1 < n && far[low + 1] < far[low]) low++;
        if (far[low] >= d) break;
        far[i] = far[low];
        where[i] = where[low];
        i = low;
      }
      far[i] = d;
      where[i] = at;
    }
    return top;
  };
  for (let x = 0; x < wide; x++) {
    if (through !== null && x !== through) continue;
    reached[x] = cost[x];
    push(cost[x], x);
  }
  let end = -1;
  while (far.length) {
    const at = pop();
    if (settled[at]) continue;
    settled[at] = 1;
    const x = at % wide;
    const y = (at - x) / wide;
    if (y === high - 1 && (through === null || x === through)) {
      end = at;
      break;
    }
    for (let j = -1; j <= 1; j++) {
      const yy = y + j;
      if (yy < 0 || yy >= high) continue;
      for (let i = -1; i <= 1; i++) {
        const xx = x + i;
        if ((!i && !j) || xx < 0 || xx >= wide) continue;
        const next = yy * wide + xx;
        if (settled[next]) continue;
        const d = reached[at] + cost[next] * (i && j ? 1.41 : 1);
        if (d < reached[next]) {
          reached[next] = d;
          from[next] = at;
          push(d, next);
        }
      }
    }
  }
  const way: number[] = [];
  for (let at = end; at >= 0; at = from[at]) way.push(at);
  return { way: way.reverse(), cost: end < 0 ? Infinity : reached[end] };
}

/**
 * One repeat cut out of the picture along x, where only the drawing comes back: the same lines,
 * filled with other colours. Faded into each other, the two sides of the cut would show every
 * line twice (a hand never draws it at the very same place) and each shape in a mix of two
 * colours. The cut is hidden instead, as a paperhanger hides a join in the drawing: it finds its
 * way down the picture through the places where both sides are alike — along the lines, which
 * both sides have — so that each shape keeps one colour, its own or its neighbour's.
 * `closed`: the picture already repeats down itself; the cut must end where it began.
 */
function cutAlongLines(p: Pixels, period: number, closed: boolean): Pixels {
  const { width: w, height: h } = p;
  const length = Math.min(period, w);
  const band = Math.min(w - length, Math.round(length * 0.5));
  if (band < 6 || h < 6) return cutAlongX(p, period, 0);
  const start = Math.floor((w - length - band) / 2);
  // the way is looked for on squares of a few pixels when the picture is large
  const grain = Math.max(1, Math.ceil(Math.sqrt((band * h) / 250000)));
  const wide = Math.floor(band / grain);
  const high = Math.ceil(h / grain);
  const cost = new Float32Array(wide * high);
  for (let j = 0; j < high; j++) {
    for (let i = 0; i < wide; i++) {
      let apart = 0;
      let count = 0;
      for (let y = j * grain; y < Math.min(h, (j + 1) * grain); y++) {
        for (let x = i * grain; x < (i + 1) * grain; x++) {
          const own = (y * w + start + x) * 4;
          const next = own + length * 4;
          apart += Math.abs(p.data[own] - p.data[next]) + Math.abs(p.data[own + 1] - p.data[next + 1]) + Math.abs(p.data[own + 2] - p.data[next + 2]);
          count++;
        }
      }
      // (a little for every step: where all is alike, the shortest way)
      cost[j * wide + i] = (apart / (count * 24)) ** 2 + 0.3;
    }
  }
  let found = cheapestWay(cost, wide, high, null);
  if (closed && found.way.length) {
    const first = found.way[0] % wide;
    const last = found.way[found.way.length - 1] % wide;
    if (Math.abs(first - last) > 1) {
      const a = cheapestWay(cost, wide, high, first);
      const b = cheapestWay(cost, wide, high, last);
      found = a.cost <= b.cost ? a : b;
    }
  }
  if (!found.way.length) return cutAlongX(p, period, 0);
  // what is left of the way: reached from the left edge without crossing it
  const side = new Uint8Array(wide * high);
  for (const at of found.way) side[at] = 2;
  const todo: number[] = [];
  for (let j = 0; j < high; j++) {
    if (!side[j * wide]) {
      side[j * wide] = 1;
      todo.push(j * wide);
    }
  }
  while (todo.length) {
    const at = todo.pop()!;
    const x = at % wide;
    for (const next of [x > 0 ? at - 1 : -1, x < wide - 1 ? at + 1 : -1, at - wide, at + wide]) {
      if (next < 0 || next >= side.length || side[next]) continue;
      side[next] = 1;
      todo.push(next);
    }
  }
  // how much of its own each place of the band shows (0: what follows the cut; 1: its own), softened over a few pixels
  const soft = grain + 1;
  let share = new Float32Array(band * h);
  for (let y = 0; y < h; y++) {
    const j = Math.min(high - 1, Math.floor(y / grain));
    for (let x = 0; x < band; x++) {
      const i = Math.floor(x / grain);
      share[y * band + x] = i < wide && side[j * wide + i] === 1 ? 0 : 1;
    }
  }
  for (const [stepX, stepY] of [
    [1, 0],
    [0, 1],
  ]) {
    const blurred = new Float32Array(band * h);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < band; x++) {
        let sum = 0;
        for (let k = -soft; k <= soft; k++) {
          const xx = Math.max(0, Math.min(band - 1, x + k * stepX));
          const yy = Math.max(0, Math.min(h - 1, y + k * stepY));
          sum += share[yy * band + xx];
        }
        blurred[y * band + x] = sum / (2 * soft + 1);
      }
    }
    share = blurred;
  }
  const out = new Uint8ClampedArray(length * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < length; x++) {
      const to = (y * length + x) * 4;
      const own = (y * w + start + x) * 4;
      const mine = x < band ? share[y * band + x] : 1;
      if (mine >= 1) {
        for (let c = 0; c < 4; c++) out[to + c] = p.data[own + c];
      } else {
        const next = own + length * 4;
        for (let c = 0; c < 4; c++) out[to + c] = p.data[next + c] * (1 - mine) + p.data[own + c] * mine;
      }
    }
  }
  return { data: out, width: length, height: h };
}

/**
 * The tile beside itself moved down by `drop`, as many times as it takes to come back level: the
 * two strips of a half-drop match (three of a third-drop), which then repeat straight.
 */
function besideDropped(p: Pixels, drop: number): Pixels {
  const { width: w, height: h } = p;
  const strips = dropStrips(drop, h)?.strips ?? 2;
  const out = new Uint8ClampedArray(w * strips * h * 4);
  for (let strip = 0; strip < strips; strip++) {
    for (let y = 0; y < h; y++) {
      const from = (((y - strip * drop) % h) + h) % h;
      for (let x = 0; x < w; x++) {
        const a = (from * w + x) * 4;
        const to = (y * w * strips + strip * w + x) * 4;
        for (let c = 0; c < 4; c++) out[to + c] = p.data[a + c];
      }
    }
  }
  return { data: out, width: w * strips, height: h };
}

/** The picture beside itself turned over: every other strip mirrored, so the edges always meet. */
function besideMirrored(p: Pixels): Pixels {
  const { width: w, height: h } = p;
  const out = new Uint8ClampedArray(w * 2 * h * 4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const from = (y * w + x) * 4;
      const left = (y * w * 2 + x) * 4;
      const right = (y * w * 2 + (2 * w - 1 - x)) * 4;
      for (let c = 0; c < 4; c++) {
        out[left + c] = p.data[from + c];
        out[right + c] = p.data[from + c];
      }
    }
  }
  return { data: out, width: w * 2, height: h };
}

/**
 * Where a picture with no repeat along x is best turned over. Mirrored at its edge, a drawing
 * breaks: every line that reaches the edge on a slant comes back as a corner. Where the drawing
 * is its own mirror (the middle of an arch, of a fan: Art Deco papers are full of such places),
 * turning it over there continues it as it was drawn. Such a place is looked for near each edge;
 * the picture is cut there, or at its edge when there is none.
 */
export function mirrorSpan(p: Pixels): [number, number] {
  const { width: w, height: h } = p;
  const band = Math.max(4, Math.round(w * 0.06));
  const reach = Math.floor(w * 0.25);
  if (w < 48 || reach <= band) return [0, w];
  const whole: [number, number] = [Math.round(w * 0.01), w - Math.round(w * 0.01)];
  // the picture's levels, on a hundred rows or so
  const rows = Math.min(h, 120);
  const light = new Float32Array(rows * w);
  for (let j = 0; j < rows; j++) {
    const y = Math.floor(((j + 0.5) * h) / rows);
    for (let x = 0; x < w; x++) {
      const at = (y * w + x) * 4;
      light[j * w + x] = 0.299 * p.data[at] + 0.587 * p.data[at + 1] + 0.114 * p.data[at + 2];
    }
  }
  // how unlike its own mirror the picture is around the line between columns c - 1 and c
  const unlike = (c: number) => {
    let sum = 0;
    for (let j = 0; j < rows; j++) for (let t = 0; t < band; t++) sum += Math.abs(light[j * w + c - 1 - t] - light[j * w + c + t]);
    return sum / (rows * band);
  };
  const all: number[] = [];
  const stride = Math.max(1, Math.floor(w / 200));
  for (let c = band; c <= w - band; c += stride) all.push(unlike(c));
  const usual = median(all);
  if (!(usual > 0.5)) return whole;
  const best = (from: number, to: number) => {
    let at = -1;
    let least = usual * 0.3;
    for (let c = from; c <= to; c++) {
      const u = unlike(c);
      if (u < least) {
        least = u;
        at = c;
      }
    }
    return at;
  };
  const left = best(band, reach);
  const right = best(w - reach, w - band);
  // (a capture often keeps a line of what was around the picture: with no such place, the cut is a hair inside the edge)
  return [left < 0 ? whole[0] : left, right < 0 ? whole[1] : right];
}

/** The columns from `from` to `to` of a picture. */
function columns(p: Pixels, from: number, to: number): Pixels {
  if (from <= 0 && to >= p.width) return p;
  const wide = to - from;
  const out = new Uint8ClampedArray(wide * p.height * 4);
  for (let y = 0; y < p.height; y++) out.set(p.data.subarray((y * p.width + from) * 4, (y * p.width + to) * 4), y * wide * 4);
  return { data: out, width: wide, height: p.height };
}

function hangAlongX(p: Pixels, axis: AxisFit, hanging: Hanging, second: boolean): Pixels {
  if (axis.kind === "period") {
    if (axis.drawn && !axis.drop) return cutAlongLines(p, axis.period, second);
    const cut = cutAlongX(p, axis.period, axis.drop);
    return axis.drop ? besideDropped(cut, axis.drop) : cut;
  }
  if (axis.kind === "wrap") return axis.drop ? besideDropped(p, axis.drop) : p;
  // along a stripe any cut joins: most of the length, the rest faded in
  if (axis.kind === "even") return cutAlongX(p, Math.max(1, Math.floor(p.width * 0.7)), 0);
  return hanging === "mirror" ? besideMirrored(columns(p, ...mirrorSpan(p))) : p;
}

/**
 * The tile that repeats without a seam: one repeat along each side that has one (cut along the
 * lines where only the drawing repeats), the picture and its mirror along a side that has none
 * (when hung "mirror"). The side matched straight is cut
 * first, so that a half-drop along the other finds it already joining with itself.
 */
export function cutTile(p: Pixels, fit: Fit, hanging: Hanging): Pixels {
  const dropsAlongX = (fit.x.kind === "period" || fit.x.kind === "wrap") && fit.x.drop !== 0;
  // (the side cut second finds the picture already repeating along the other)
  const alongY = (q: Pixels, second: boolean) => transpose(hangAlongX(transpose(q), fit.y, hanging, second));
  const alongX = (q: Pixels, second: boolean) => hangAlongX(q, fit.x, hanging, second);
  return dropsAlongX ? alongX(alongY(p, false), true) : alongY(alongX(p, false), true);
}

/** Whether a fit joins on every side with no mirror: a true match. */
export function matches(fit: Fit): boolean {
  return fit.x.kind !== "none" && fit.y.kind !== "none";
}

/** A straight match, a half-drop one, or the picture already made to repeat. */
export function matchKind(fit: Fit): "straight" | "drop" | "ready" | "none" {
  if (!matches(fit)) return "none";
  const dropped = [fit.x, fit.y].some((a) => (a.kind === "period" || a.kind === "wrap") && a.drop !== 0);
  if (dropped) return "drop";
  return fit.x.kind === "wrap" && fit.y.kind === "wrap" ? "ready" : "straight";
}
