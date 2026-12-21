// Materials for the themes, drawn once at the screen's own resolution: wood (each wood's own grain,
// worked out by scripts/wood-grain.py and shipped in grey, or growth rings and fibres drawn here
// while it loads), paper (tooth and mottling), brushed metal and leather. Every texture is
// seamless, its noise wraps around the tile, so it repeats with no visible join. The colours are
// given here: a texture is computed from two of them, then kept for the session.

import birchUrl from "./assets/wood-birch.webp";
import cherryUrl from "./assets/wood-cherry.webp";
import ebonyUrl from "./assets/wood-ebony.webp";
import mahoganyUrl from "./assets/wood-mahogany.webp";
import oakUrl from "./assets/wood-oak.webp";
import walnutUrl from "./assets/wood-walnut.webp";

export type Material = "wood" | "paper" | "brushed" | "leather" | "paint";

// ---------------------------------------------------------------- noise that wraps around

/** A value-noise field whose lattice repeats: sampled over [0, period) it tiles without a join. */
function makeNoise(seed: number) {
  const perm = new Uint16Array(512);
  const values = new Float32Array(256);
  let s = seed * 2654435761 || 1;
  const random = () => ((s = (s ^ (s << 13)) >>> 0), (s = (s ^ (s >>> 17)) >>> 0), (s = (s ^ (s << 5)) >>> 0), s / 4294967296);
  const order = Array.from({ length: 256 }, (_, i) => i);
  for (let i = 255; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [order[i], order[j]] = [order[j], order[i]];
  }
  for (let i = 0; i < 512; i++) perm[i] = order[i & 255];
  for (let i = 0; i < 256; i++) values[i] = random();
  const at = (x: number, y: number) => values[perm[perm[x & 255] + (y & 255)]];
  const fade = (t: number) => t * t * (3 - 2 * t);
  /** Noise in [0, 1] at (x, y), repeating every `px` × `py` (whole numbers). */
  const noise = (x: number, y: number, px: number, py: number) => {
    const xi = Math.floor(x);
    const yi = Math.floor(y);
    const fx = fade(x - xi);
    const fy = fade(y - yi);
    const x0 = ((xi % px) + px) % px;
    const y0 = ((yi % py) + py) % py;
    const x1 = (x0 + 1) % px;
    const y1 = (y0 + 1) % py;
    const top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * fx;
    const bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * fx;
    return top + (bottom - top) * fy;
  };
  /** Several octaves of it, in [0, 1]; u and v run over [0, 1) of the tile. */
  const fbm = (u: number, v: number, fx: number, fy: number, octaves: number) => {
    let sum = 0;
    let amp = 0.5;
    let total = 0;
    for (let o = 0; o < octaves; o++) {
      sum += amp * noise(u * fx, v * fy, fx, fy);
      total += amp;
      fx *= 2;
      fy *= 2;
      amp *= 0.5;
    }
    return sum / total;
  };
  return { noise, fbm, random };
}

// ---------------------------------------------------------------- the materials

const channels = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));

/**
 * Each material gives, for a point (u, v) of the tile, a shade from -1 (lighter than the base) to
 * 1 (the colour of the grain). `along` is the direction the fibres run.
 */
type Shader = (u: number, v: number) => number;

function woodShader(seed: number, along: "vertical" | "horizontal"): Shader {
  const { fbm, random } = makeNoise(seed);
  // solid wood is glued up from boards: a panel shows three side by side, a shelf is one board
  const boards = along === "vertical" ? 3 : 1;
  const smooth = (a: number, b: number, x: number) => {
    const t = Math.max(0, Math.min(1, (x - a) / (b - a)));
    return t * t * (3 - 2 * t);
  };
  // each board was sawn from its own log: where the heart lay, how close the saw passed, its tone
  const cut = Array.from({ length: boards }, () => ({
    heart: -0.4 + random() * 1.8, // across the board, in board widths
    near: 0.12 + random() * 0.7, // the saw's distance to the heart: close → arches, far → straight lines
    sway: 0.04 + random() * 0.16, // how the log tapers along the board: the arches' height
    waves: 1,
    phase: random(),
    rings: 16 + random() * 14,
    tone: (random() - 0.5) * 0.28,
  }));
  return (u0, v0) => {
    // the board is drawn with its fibres along v; turned for a shelf's plank
    const [u, v] = along === "vertical" ? [u0, v0] : [v0, u0];
    const at = u * boards;
    const b = Math.min(boards - 1, Math.floor(at));
    const x = at - b;
    const c = cut[b];
    // a growth ring is a cylinder around the heart; the flat face of the board cuts it into arches
    // (stretched along the fibres: what wanders, wanders slowly along the board)
    const depth = c.near + c.sway * Math.sin(2 * Math.PI * (v * c.waves + c.phase)) + (fbm(u, v, 2, 1, 2) - 0.5) * 0.05;
    const r = Math.hypot(x - c.heart, depth) * c.rings + (fbm(u, v, 8, 1, 3) - 0.5) * 0.5 + (fbm(u, v, 40, 4, 2) - 0.5) * 0.12;
    const ring = r - Math.floor(r);
    // springwood: a band of open pores, darker; then the dense summerwood, paler toward its end
    const spring = 1 - smooth(0.0, 0.32, ring);
    const summer = smooth(0.32, 1, ring);
    const pores = Math.max(0, fbm(u, v, 380, 18, 2) - 0.5) * 2.4 * (0.35 + spring);
    const fibres = fbm(u, v, 220, 3, 2) - 0.5;
    // the figure: broad, soft variations of tone along the board
    const figure = fbm(u, v, 2, 3, 3) - 0.5;
    // the glue line between two boards: hardly a line, more a change of tone
    const joint = boards > 1 ? Math.max(0, 1 - Math.min(x, 1 - x) * boards * 160) * 0.35 : 0;
    const shade = spring * 0.26 - summer * 0.1 + pores * 0.6 + fibres * 0.45 + figure * 0.45 + c.tone + joint - 0.06;
    return Math.max(-1, Math.min(1, shade));
  };
}

function paperShader(seed: number): Shader {
  const { fbm } = makeNoise(seed);
  return (u, v) => {
    const tooth = fbm(u, v, 160, 160, 2) - 0.5;
    const fibres = fbm(u, v, 40, 160, 2) - 0.5 + (fbm(u, v, 160, 40, 2) - 0.5);
    const mottle = fbm(u, v, 4, 4, 4) - 0.5;
    return tooth * 1.3 + fibres * 0.5 + mottle * 0.8;
  };
}

function brushedShader(seed: number): Shader {
  const { fbm } = makeNoise(seed);
  return (u, v) => {
    // long horizontal strokes, close in value: polish rather than scratches
    const strokes = fbm(u, v, 2, 420, 3) - 0.5;
    const fine = fbm(u, v, 8, 900, 1) - 0.5;
    const sheen = fbm(u, v, 1, 2, 2) - 0.5;
    // here and there a longer, brighter scratch, as on a sheet that has been handled
    const scratch = Math.max(0, fbm(u, v, 3, 700, 1) - 0.76) * 1.4;
    return strokes * 0.75 + fine * 0.35 + sheen * 0.45 - scratch;
  };
}

/** Wall paint: the roller's stipple, a little orange peel, faint lanes where the roller went. */
function paintShader(seed: number): Shader {
  const { fbm } = makeNoise(seed);
  return (u, v) => {
    const stipple = fbm(u, v, 220, 220, 2) - 0.5;
    const peel = fbm(u, v, 60, 60, 2) - 0.5;
    const lanes = fbm(u, v, 5, 1, 2) - 0.5;
    const mottle = fbm(u, v, 3, 3, 3) - 0.5;
    return stipple * 0.9 + peel * 0.6 + lanes * 0.45 + mottle * 0.5;
  };
}

function leatherShader(seed: number): Shader {
  const { fbm, random } = makeNoise(seed);
  // pebbles: the distance to the nearest of points scattered on a wrapping grid
  const cells = 44;
  const points = Array.from({ length: cells * cells }, () => [random(), random()]);
  return (u, v) => {
    const gx = u * cells;
    const gy = v * cells;
    const cx = Math.floor(gx);
    const cy = Math.floor(gy);
    let near = 9;
    let second = 9;
    for (let dy = -1; dy <= 1; dy++) {
      for (let dx = -1; dx <= 1; dx++) {
        const x = cx + dx;
        const y = cy + dy;
        const p = points[(((y % cells) + cells) % cells) * cells + (((x % cells) + cells) % cells)];
        const d = Math.hypot(x + p[0] - gx, y + p[1] - gy);
        if (d < near) [second, near] = [near, d];
        else if (d < second) second = d;
      }
    }
    // creases between pebbles, a soft dome on each, and the hide's mottling
    const crease = Math.max(0, 1 - (second - near) * 7);
    const dome = near * 0.45;
    const mottle = fbm(u, v, 5, 5, 4) - 0.5;
    const pores = fbm(u, v, 180, 180, 1) - 0.5;
    return crease * 0.45 + dome - 0.25 + mottle * 1.1 + pores * 0.35;
  };
}

// ---------------------------------------------------------------- the grain of each wood

/** The woods that have a grain of their own. */
export type Wood = "oak" | "birch" | "cherry" | "walnut" | "mahogany" | "ebony";

// Each wood's file (scripts/wood-grain.py) holds four boards side by side, their fibres down, in
// grey around mid-grey: the theme tints them with its own colours. Only the wood shown is read.
// Until it has loaded, or where there are no images (tests), the drawn shader stands in.
const GRAIN_URL: Record<Wood, string> = { oak: oakUrl, birch: birchUrl, cherry: cherryUrl, walnut: walnutUrl, mahogany: mahoganyUrl, ebony: ebonyUrl };
/** One board, in CSS pixels: across the grain × along it (the file is twice that, each way). */
const BOARD: [number, number] = [128, 1024];
const BOARDS = 4;
const grains = new Map<Wood, HTMLImageElement>();
const grainsLoading = new Map<Wood, Promise<void>>();

/** Resolves once a wood's grain is loaded (or could not be): the textures can then be drawn from it. */
export function woodGrainReady(wood: Wood): Promise<void> {
  if (typeof Image === "undefined" || typeof document === "undefined") return Promise.resolve();
  let loading = grainsLoading.get(wood);
  if (!loading) {
    loading = new Promise<void>((resolve) => {
      const image = new Image();
      image.onload = () => {
        grains.set(wood, image);
        resolve();
      };
      image.onerror = () => resolve();
      image.src = GRAIN_URL[wood];
    });
    grainsLoading.set(wood, loading);
  }
  return loading;
}

/**
 * A wood's greys, one CSS pixel at a time (its 2 × 2 pixels averaged): 1 % of the boards is darker
 * than the first, 1 % lighter than the second (said by scripts/wood-grain.py as it draws them;
 * `grain.test.ts` measures them again where a canvas can read the files).
 */
export const WOOD_GREY: Record<Wood, readonly [number, number]> = {
  oak: [52, 191],
  birch: [53, 191],
  cherry: [44, 194],
  walnut: [38, 195],
  mahogany: [52, 194],
  ebony: [37, 196],
};

/** The shade a wood's grey stands for: darker than mid-grey toward the grain, lighter toward the light. */
const woodShade = (grey: number, strength: number) => ((128 - grey) / 128) * strength * 1.15;

/** A wood's boards at one resolution, as rows of greys written from the last to the first (a BMP's order). */
interface Sheet {
  key: string;
  width: number;
  height: number;
  boards: Uint8Array[];
  /** The last board laid along the shelves. */
  plank: Uint8Array;
}
// one theme draws all its wood in one go: the greys are kept until it is done, no longer
let sheet: Sheet | null = null;

function sheetOf(wood: Wood, image: HTMLImageElement, ratio: number): Sheet | null {
  const key = `${wood}|${ratio}`;
  if (sheet?.key === key) return sheet;
  // (a BMP's rows are whole groups of four pixels)
  const width = Math.max(4, Math.round((BOARD[0] * ratio) / 4) * 4);
  const height = Math.max(4, Math.round((BOARD[1] * ratio) / 4) * 4);
  const canvas = document.createElement("canvas");
  canvas.width = width * BOARDS;
  canvas.height = height;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return null;
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, canvas.width, height);
  const data = context.getImageData(0, 0, canvas.width, height).data;
  const boards = Array.from({ length: BOARDS }, () => new Uint8Array(width * height));
  for (let y = 0; y < height; y++) {
    const to = (height - 1 - y) * width;
    for (let k = 0; k < BOARDS; k++) for (let x = 0, from = (y * canvas.width + k * width) * 4; x < width; x++, from += 4) boards[k][to + x] = data[from];
  }
  const last = boards[BOARDS - 1];
  const plank = new Uint8Array(width * height);
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) plank[x * height + y] = last[y * width + x];
  sheet = { key, width, height, boards, plank };
  setTimeout(() => (sheet = null), 0);
  return sheet;
}

/**
 * A picture in 256 shades (an 8-bit BMP), as an address: its pixels are the wood's greys as they are,
 * and its palette is the tint. Nothing is worked out for each pixel, nothing is encoded, and the
 * page holds no text of its picture.
 */
function tinted(greys: Uint8Array, width: number, height: number, b: number[], g: number[], light: number[], strength: number): string {
  const head = new DataView(new ArrayBuffer(54 + 1024));
  head.setUint16(0, 0x424d); // "BM"
  head.setUint32(2, head.byteLength + greys.length, true);
  head.setUint32(10, head.byteLength, true);
  head.setUint32(14, 40, true);
  head.setInt32(18, width, true);
  head.setInt32(22, height, true);
  head.setUint16(26, 1, true);
  head.setUint16(28, 8, true);
  head.setUint32(34, greys.length, true);
  head.setUint32(46, 256, true);
  for (let grey = 0; grey < 256; grey++) {
    const [red, green, blue] = shadeColour(b, g, light, woodShade(grey, strength)).map(Math.round);
    head.setUint32(54 + grey * 4, ((blue << 24) | (green << 16) | (red << 8)) >>> 0);
  }
  return `url("${URL.createObjectURL(new Blob([head, greys as Uint8Array<ArrayBuffer>], { type: "image/bmp" }))}")`;
}

/** How far to the right boards are laid one by one, no two alike side by side; beyond (a wall of screens) one repeats. */
const LAID = 3840;

/**
 * Boards standing side by side as CSS layers: the few boards of `which`, each used many times and never
 * at the same height, so that no arch comes back on a line, nor at a step the eye could follow.
 */
function standing(urls: string[], from: number, to: number): string {
  const [w, h] = BOARD;
  const layers: string[] = [];
  let turn = 0;
  for (let i = 0; from + i * w < to; i++) {
    // through the boards in order, one skipped now and then
    if (i % urls.length === 0 && i > 0) turn += urls.length > 2 ? 1 : 0;
    layers.push(`${urls[(i + turn) % urls.length]} ${from + i * w}px ${-((i * 389 + turn * 151) % h)}px / ${w}px ${h}px repeat-y`);
  }
  return [...layers, `${urls[urls.length - 1]} 0 0 / ${w}px ${h}px`].join(", ");
}

// ---------------------------------------------------------------- the grain's darkest and lightest

/** The colour a texture gives a point of shade `s` (-1, toward the light, to 1, the grain's colour). */
function shadeColour(b: number[], g: number[], light: number[], s: number): number[] {
  return b.map((c, i) => (s >= 0 ? c + (g[i] - c) * Math.min(1, s) : c + (light[i] - c) * Math.min(1, -s)));
}

/** The light side of a base: toward white on a light base, only a little on a dark one. */
function lightOf(b: number[]): number[] {
  const lum = (0.2126 * b[0] + 0.7152 * b[1] + 0.0722 * b[2]) / 255;
  return b.map((c) => c + (255 - c) * (lum > 0.4 ? 0.55 : 0.22));
}

const hex = (rgb: number[]) =>
  `#${rgb
    .map((c) =>
      Math.round(Math.max(0, Math.min(255, c)))
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
const extremes = new Map<string, [string, string]>();

/**
 * What a word standing on a texture may stand on: the colour of its darkest grain and of its
 * lightest, leaving out the rarest 1 % at each end (a pore, a scratch), as `drawTexture` draws them.
 * Wood is its boards' greys (whichever way they run); the other materials are their shader, sampled
 * over the tile.
 */
export function grainExtremes(material: Material, base: string, grain: string, strength: number, options: { seed?: number; wood?: Wood } = {}): [string, string] {
  const key = [material, base, grain, strength.toFixed(3), options.seed ?? 0, options.wood ?? ""].join("|");
  const kept = extremes.get(key);
  if (kept) return kept;
  const b = channels(base);
  const g = channels(grain);
  const light = lightOf(b);
  let low: number;
  let high: number;
  if (material === "wood") {
    [high, low] = WOOD_GREY[options.wood ?? "oak"].map((grey) => woodShade(grey, strength));
  } else {
    const seed = 7 + (options.seed ?? 0);
    const shade = material === "paper" ? paperShader(seed) : material === "brushed" ? brushedShader(seed) : material === "paint" ? paintShader(seed) : leatherShader(seed);
    // a grid over the tile, its points some two CSS pixels apart
    const n = 160;
    const shades = new Float32Array(n * n);
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) shades[y * n + x] = shade((x + 0.5) / n, (y + 0.5) / n) * strength;
    shades.sort();
    low = shades[Math.floor(shades.length * 0.01)];
    high = shades[Math.ceil(shades.length * 0.99) - 1];
  }
  const found: [string, string] = [hex(shadeColour(b, g, light, high)), hex(shadeColour(b, g, light, low))];
  extremes.set(key, found);
  return found;
}

// ---------------------------------------------------------------- drawing and keeping

/** The size of one tile, in CSS pixels, for each material. */
const TILE: Record<Material, [number, number]> = { wood: [360, 1080], paper: [320, 320], brushed: [640, 360], leather: [360, 360], paint: [360, 360] };
const cache = new Map<string, string>();

/**
 * A texture as a CSS image (with its size), or "none" where there is no canvas (tests).
 * `strength` scales how far the shade goes from the base toward the grain colour.
 * A wood whose grain is loaded (`wood`, `woodGrainReady`) is drawn from its boards: standing from the
 * left edge of what they cover, the column's two boards or the four of a page (`page`), or, along a
 * shelf, one board lying (its address, `styles/15-bookcase.css` places it).
 */
export function drawTexture(
  material: Material,
  base: string,
  grain: string,
  strength: number,
  options: { along?: "vertical" | "horizontal"; scale?: number; seed?: number; wood?: Wood; page?: boolean } = {},
): string {
  const along = options.along ?? "vertical";
  const [w0, h0] = material === "wood" && along === "horizontal" ? [TILE.wood[1], 120] : TILE[material];
  const ratio = options.scale ?? Math.min(2, Math.max(1, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1));
  const image0 = material === "wood" && options.wood ? grains.get(options.wood) : undefined;
  const key = [material, image0 ? options.wood : "drawn", base, grain, strength.toFixed(3), along, ratio, options.seed ?? 0, options.page ?? ""].join("|");
  const kept = cache.get(key);
  if (kept) return kept;
  if (typeof document === "undefined") return "none";
  const b = channels(base);
  const g = channels(grain);
  const light = lightOf(b);
  const boards = image0 && options.wood ? sheetOf(options.wood, image0, ratio) : null;
  if (boards) {
    const { width, height } = boards;
    const tint = (greys: Uint8Array, w: number, h: number) => tinted(greys, w, h, b, g, light, strength);
    const css =
      along === "horizontal"
        ? tint(boards.plank, height, width)
        : options.page
          ? standing(
              [2, 3, 0, 1].map((k) => tint(boards.boards[k], width, height)),
              0,
              LAID,
            )
          : // the column is 248 pixels wide: its two boards end with it
            standing(
              [1, 0].map((k) => tint(boards.boards[k], width, height)),
              -8,
              248,
            );
    cache.set(key, css);
    return css;
  }
  const canvas = document.createElement("canvas");
  const width = Math.round(w0 * ratio);
  const height = Math.round(h0 * ratio);
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) return "none";
  const seed = 7 + (options.seed ?? 0);
  const shade =
    material === "wood"
      ? woodShader(seed, along)
      : material === "paper"
        ? paperShader(seed)
        : material === "brushed"
          ? brushedShader(seed)
          : material === "paint"
            ? paintShader(seed)
            : leatherShader(seed);
  const image = context.createImageData(width, height);
  const data = image.data;
  for (let y = 0; y < height; y++) {
    const v = y / height;
    for (let x = 0; x < width; x++) {
      const s = shade(x / width, v) * strength;
      const i = (y * width + x) * 4;
      for (let c = 0; c < 3; c++) data[i + c] = s >= 0 ? b[c] + (g[c] - b[c]) * Math.min(1, s) : b[c] + (light[c] - b[c]) * Math.min(1, -s);
      data[i + 3] = 255;
    }
  }
  context.putImageData(image, 0, 0);
  const css = `url("${canvas.toDataURL("image/png")}") 0 0 / ${w0}px ${h0}px`;
  cache.set(key, css);
  return css;
}

// ---------------------------------------------------------------- wallpapers

export type WallpaperPattern = "stripes" | "floral" | "leopard";

/** The colour of each wallpaper's ground: what the text on it must read on. */
export const WALLPAPER_GROUND: Record<WallpaperPattern, string> = { stripes: "#e9dfcc", floral: "#1d3a37", leopard: "#c9a26b" };
/** Each wallpaper's tile, in CSS pixels. */
const WALL_TILE: Record<WallpaperPattern, [number, number]> = { stripes: [252, 252], floral: [300, 300], leopard: [320, 320] };

/**
 * A wallpaper, drawn as a seamless tile (every motif that crosses an edge comes back on the other
 * side), on paper with a little grain: coloured vertical stripes, a botanical floral on deep green,
 * leopard rosettes. Returns a CSS layer, as drawTexture does.
 */
export function drawWallpaper(kind: WallpaperPattern, options: { scale?: number } = {}): string {
  const ratio = options.scale ?? Math.min(2, Math.max(1, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1));
  const key = ["wallpaper", kind, ratio].join("|");
  const kept = cache.get(key);
  if (kept) return kept;
  if (typeof document === "undefined") return "none";
  const [W, H] = WALL_TILE[kind];
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(W * ratio);
  canvas.height = Math.round(H * ratio);
  const ctx = canvas.getContext("2d");
  if (!ctx) return "none";
  ctx.scale(ratio, ratio);
  const { random, fbm } = makeNoise(kind === "stripes" ? 11 : kind === "floral" ? 23 : 37);
  // draws the motifs nine times around the tile, so that whatever crosses an edge wraps
  const wrapped = (draw: () => void) => {
    for (const ox of [-W, 0, W])
      for (const oy of [-H, 0, H]) {
        ctx.save();
        ctx.translate(ox, oy);
        draw();
        ctx.restore();
      }
  };
  ctx.fillStyle = WALLPAPER_GROUND[kind];
  ctx.fillRect(0, 0, W, H);

  if (kind === "stripes") {
    // wide cream bands between stripes of sage, terracotta, ochre and slate, some doubled
    const bands: [number, string][] = [
      [30, "#e9dfcc"],
      [16, "#9aab8f"],
      [4, "#e9dfcc"],
      [4, "#9aab8f"],
      [34, "#e9dfcc"],
      [8, "#c97b5a"],
      [26, "#e9dfcc"],
      [20, "#5f7f86"],
      [30, "#e9dfcc"],
      [6, "#d9a441"],
      [5, "#e9dfcc"],
      [6, "#d9a441"],
      [32, "#e9dfcc"],
      [14, "#c97b5a"],
      [17, "#e9dfcc"],
    ];
    let x = 0;
    for (const [width, colour] of bands) {
      ctx.fillStyle = colour;
      ctx.fillRect(x, 0, width, H);
      x += width;
    }
  } else if (kind === "floral") {
    const leaf = (x: number, y: number, angle: number, length: number, colour: string) => {
      ctx.save();
      ctx.translate(x, y);
      ctx.rotate(angle);
      ctx.beginPath();
      ctx.moveTo(0, 0);
      ctx.quadraticCurveTo(length * 0.5, -length * 0.36, length, 0);
      ctx.quadraticCurveTo(length * 0.5, length * 0.36, 0, 0);
      ctx.fillStyle = colour;
      ctx.fill();
      ctx.strokeStyle = "rgba(0, 0, 0, 0.2)";
      ctx.lineWidth = 0.8;
      ctx.beginPath();
      ctx.moveTo(1, 0);
      ctx.lineTo(length * 0.88, 0);
      ctx.stroke();
      ctx.restore();
    };
    const flower = (x: number, y: number, r: number, petal: string, heart: string, turn: number) => {
      for (let k = 0; k < 5; k++) {
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(turn + (k * 2 * Math.PI) / 5);
        ctx.beginPath();
        ctx.ellipse(r * 0.55, 0, r * 0.55, r * 0.34, 0, 0, 2 * Math.PI);
        ctx.fillStyle = petal;
        ctx.fill();
        ctx.strokeStyle = "rgba(0, 0, 0, 0.12)";
        ctx.lineWidth = 0.7;
        ctx.stroke();
        ctx.restore();
      }
      ctx.beginPath();
      ctx.arc(x, y, r * 0.24, 0, 2 * Math.PI);
      ctx.fillStyle = heart;
      ctx.fill();
    };
    const petals = ["#e9a291", "#e7c27d", "#f1e4d0", "#d98a7a"];
    const greens = ["#4f7d5c", "#6b9a6a", "#3f6b50"];
    // sprays in a half-drop: each a stem, its leaves, a flower and a bud
    const sprays = [
      [40, 50],
      [190, 30],
      [115, 140],
      [265, 160],
      [30, 220],
      [180, 250],
    ].map(([x, y]) => ({
      x: x + (random() - 0.5) * 16,
      y: y + (random() - 0.5) * 16,
      turn: random() * Math.PI * 2,
      r: 15 + random() * 8,
      petal: petals[Math.floor(random() * petals.length)],
    }));
    wrapped(() => {
      for (const s of sprays) {
        const bend = Math.cos(s.turn);
        ctx.strokeStyle = "#3f6b50";
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(s.x, s.y);
        ctx.quadraticCurveTo(s.x + bend * 24, s.y + 30, s.x + bend * 10, s.y + 52);
        ctx.stroke();
        leaf(s.x + bend * 14, s.y + 26, 0.5, 22, greens[0]);
        leaf(s.x + bend * 12, s.y + 38, Math.PI - 0.6, 20, greens[1]);
        leaf(s.x + bend * 10, s.y + 50, 0.9, 16, greens[2]);
        flower(s.x, s.y, s.r, s.petal, "#a4462e", s.turn);
        // a bud on its own short stem
        ctx.beginPath();
        ctx.ellipse(s.x + 26, s.y - 18, 4, 6, 0.6, 0, 2 * Math.PI);
        ctx.fillStyle = s.petal;
        ctx.fill();
        leaf(s.x + 22, s.y - 12, 2.3, 10, greens[1]);
      }
      // tiny blossoms between the sprays
      for (const [x, y] of [
        [100, 60],
        [250, 95],
        [70, 160],
        [140, 210],
        [250, 260],
        [10, 120],
      ])
        flower(x, y, 5, "#e7c27d", "#a4462e", x);
    });
  } else {
    // leopard: rosettes on a jittered grid, each a darker heart in a broken ring of dark blots
    const cells = 4;
    const rosettes = [] as { x: number; y: number; r: number; turn: number; blots: { a: number; long: number; wide: number }[] }[];
    for (let i = 0; i < cells; i++)
      for (let j = 0; j < cells; j++) {
        const turn = random() * Math.PI * 2;
        // three or four blots of uneven length, and an opening: a leopard's rosette is never closed
        const count = 3 + Math.floor(random() * 2);
        rosettes.push({
          x: (i + 0.5 + (random() - 0.5) * 0.5) * (W / cells),
          y: (j + 0.5 + (random() - 0.5) * 0.5) * (H / cells),
          r: 14 + random() * 8,
          turn,
          blots: Array.from({ length: count }, (_, k) => ({ a: turn + (k / (count + 0.8)) * 2 * Math.PI + (random() - 0.5) * 0.4, long: 0.4 + random() * 0.35, wide: 0.16 + random() * 0.1 })),
        });
      }
    const spots = Array.from({ length: 14 }, () => ({ x: random() * W, y: random() * H, r: 1.6 + random() * 2.4, turn: random() * Math.PI }));
    wrapped(() => {
      for (const r of rosettes) {
        ctx.beginPath();
        ctx.ellipse(r.x, r.y, r.r * 0.9, r.r * 0.72, r.turn, 0, 2 * Math.PI);
        ctx.fillStyle = "#b8874f";
        ctx.fill();
        for (const { a, long, wide } of r.blots) {
          ctx.beginPath();
          ctx.ellipse(r.x + Math.cos(a) * r.r, r.y + Math.sin(a) * r.r * 0.8, r.r * long, r.r * wide, a + Math.PI / 2 + (long - 0.55) * 0.6, 0, 2 * Math.PI);
          ctx.fillStyle = "#4e301b";
          ctx.fill();
        }
      }
      for (const s of spots) {
        ctx.beginPath();
        ctx.ellipse(s.x, s.y, s.r, s.r * 0.75, s.turn, 0, 2 * Math.PI);
        ctx.fillStyle = "#553620";
        ctx.fill();
      }
    });
  }

  // the paper: a little grain over all of it
  const image = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const data = image.data;
  for (let y = 0; y < canvas.height; y++) {
    for (let x = 0; x < canvas.width; x++) {
      const u = x / canvas.width;
      const v = y / canvas.height;
      const g = (fbm(u, v, 140, 140, 2) - 0.5) * 22 + (fbm(u, v, 4, 4, 2) - 0.5) * 10;
      const i = (y * canvas.width + x) * 4;
      data[i] += g;
      data[i + 1] += g;
      data[i + 2] += g;
    }
  }
  ctx.putImageData(image, 0, 0);
  const css = `url("${canvas.toDataURL("image/jpeg", 0.9)}") 0 0 / ${W}px ${H}px`;
  cache.set(key, css);
  return css;
}
