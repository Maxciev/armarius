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

// Each wood's file (scripts/wood-grain.py) holds its boards as photographed, in grey around mid-grey
// with a little of their own colour: the theme tints them with its own. Above, the wood that stands,
// lying on its left side: the column's one board, then the back, with no line between two boards;
// below, the shelves, each a top and a front cut from one plank. Only the wood shown is read. Until it has loaded, or where there are no images (tests),
// the drawn shader stands in.
const GRAIN_URL: Record<Wood, string> = { oak: oakUrl, birch: birchUrl, cherry: cherryUrl, walnut: walnutUrl, mahogany: mahoganyUrl, ebony: ebonyUrl };
/** The wood that stands, in CSS pixels: across the grain, the column's board and the back; along it, both (the file is twice that, each way). */
const COLUMN = 256;
const BACK = 640;
const ALONG = 1024;
/** How far up the back is to be moved for its left side to go on from its own right one (scripts/wood-grain.py). */
const BACK_STEP = 389;
/** One shelf's piece, in CSS pixels, a pixel more above and under it, and where its front begins (`styles/15-bookcase.css`). */
const SHELF_PIECE: [number, number] = [1280, 44];
const SHELF_FRONT = 17;
/** How many shelves a wood has, no two from one plank. */
export const SHELVES = 10;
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
        // (decoded beside the page, not while it draws)
        void Promise.resolve(image.decode?.()).then(resolve, resolve);
      };
      image.onerror = () => resolve();
      image.src = GRAIN_URL[wood];
    });
    grainsLoading.set(wood, loading);
  }
  return loading;
}

/**
 * The greys of a wood's standing boards, one CSS pixel at a time (its 2 × 2 pixels averaged): 1 % of them is darker
 * than the first, 1 % lighter than the second (said by scripts/wood-grain.py as it draws them;
 * `grain.test.ts` measures them again where a canvas can read the files).
 */
export const WOOD_GREY: Record<Wood, readonly [number, number]> = {
  oak: [62, 171],
  birch: [62, 178],
  cherry: [61, 179],
  walnut: [61, 178],
  mahogany: [66, 175],
  ebony: [63, 188],
};

/** The shade a wood's grey stands for: darker than mid-grey toward the grain, lighter toward the light. */
const woodShade = (grey: number, strength: number) => ((128 - grey) / 128) * strength * 1.15;

/** The colour of a wood's grey; the darkest ones (a knot's heart, a crack) go on toward black, past the grain's colour. */
function woodColour(b: number[], g: number[], light: number[], grey: number, strength: number): number[] {
  const deep = 1 - 0.75 * Math.max(0, (52 - grey) / 52);
  return shadeColour(b, g, light, woodShade(grey, strength)).map((c) => c * deep);
}

/** How many times stronger than it is a pixel's own colour is written in the files (COLOUR in scripts/wood-grain.py). */
const COLOUR = 2;

/**
 * Pixels of a wood's file as a picture (a 24-bit BMP), as an address: read in `data` (RGBA) from `start`,
 * `right` further for the next pixel of a row, `down` for the next row. Each row takes the colours
 * `tintOf` gives for its greys, each pixel its own small difference of colour. Nothing is encoded, and
 * the page holds no text of its picture.
 */
function tinted(width: number, height: number, data: Uint8ClampedArray, start: number, right: number, down: number, tintOf: (y: number) => Float32Array): string {
  const row = Math.ceil((width * 3) / 4) * 4;
  const file = new Uint8Array(54 + row * height);
  const head = new DataView(file.buffer);
  head.setUint16(0, 0x424d); // "BM"
  head.setUint32(2, file.length, true);
  head.setUint32(10, 54, true);
  head.setUint32(14, 40, true);
  head.setInt32(18, width, true);
  head.setInt32(22, height, true);
  head.setUint16(26, 1, true);
  head.setUint16(28, 24, true);
  head.setUint32(34, row * height, true);
  const share = 1 / (128 * COLOUR);
  for (let y = 0; y < height; y++) {
    const tint = tintOf(y);
    let from = start + y * down;
    // (a BMP's rows go from the last to the first)
    let to = 54 + (height - 1 - y) * row;
    for (let x = 0; x < width; x++, from += right, to += 3) {
      const red = data[from];
      const green = data[from + 1];
      const blue = data[from + 2];
      // (54, 183 and 19 of 256: a colour's lightness)
      const grey = (red * 54 + green * 183 + blue * 19 + 128) >> 8;
      const at = grey * 3;
      const b = tint[at + 2] * (1 + (blue - grey) * share);
      const g = tint[at + 1] * (1 + (green - grey) * share);
      const r = tint[at] * (1 + (red - grey) * share);
      file[to] = b > 255 ? 255 : b;
      file[to + 1] = g > 255 ? 255 : g;
      file[to + 2] = r > 255 ? 255 : r;
    }
  }
  return `url("${URL.createObjectURL(new Blob([file], { type: "image/bmp" }))}")`;
}

/** The colours of a wood's 256 greys, tinted (red, green, blue, one grey after the other; half a step added: they are cut to whole numbers). */
function tints(base: string, grain: string, strength: number): Float32Array {
  const b = channels(base);
  const g = channels(grain);
  const light = lightOf(b);
  const out = new Float32Array(256 * 3);
  for (let grey = 0; grey < 256; grey++)
    out.set(
      woodColour(b, g, light, grey, strength).map((c) => c + 0.5),
      grey * 3,
    );
  return out;
}

/**
 * What a canvas holds, or null where the system refuses to give it back: Safari does on a Mac whose
 * graphics card is a virtual one, and the page being drawn (Settings, for its samples) stopped there.
 */
function pixelsOf(context: CanvasRenderingContext2D, { width, height }: HTMLCanvasElement): ImageData | null {
  try {
    return context.getImageData(0, 0, width, height);
  } catch {
    return null;
  }
}

/** A wood's file at one resolution, as pixels (RGBA). */
interface Sheet {
  key: string;
  ratio: number;
  width: number;
  data: Uint8ClampedArray;
}
// one theme draws all its wood in one go: the file is decoded once, its pixels kept until it is done, no longer
let sheet: Sheet | null = null;

function sheetOf(wood: Wood, image: HTMLImageElement, asked: number): Sheet | null {
  const key = `${wood}|${asked}`;
  if (sheet?.key === key) return sheet;
  // (an eighth at the finest: every board is then a whole number of pixels)
  const ratio = Math.max(1, Math.ceil(asked * 8)) / 8;
  const canvas = document.createElement("canvas");
  canvas.width = SHELF_PIECE[0] * ratio;
  canvas.height = (COLUMN + BACK + SHELVES * SHELF_PIECE[1]) * ratio;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return null;
  context.imageSmoothingQuality = "high";
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  // (refused: the wood is drawn without its file)
  const pixels = pixelsOf(context, canvas);
  if (!pixels) return null;
  sheet = { key, ratio, width: canvas.width, data: pixels.data };
  setTimeout(() => (sheet = null), 0);
  return sheet;
}

/** Wood that stands, `from` so far down the file and `across` wide, tinted: its length, which lies in the file, goes down, its upper side to the left. */
function standing({ data, ratio, width }: Sheet, from: number, across: number, tint: Float32Array): string {
  return tinted(across * ratio, ALONG * ratio, data, from * ratio * width * 4, width * 4, 4, () => tint);
}

/** All the shelves, one under the other, tinted: each one's top in `top`'s colours, its front in `front`'s. */
function shelvesOf({ data, ratio, width }: Sheet, top: Float32Array, front: Float32Array): string {
  const tall = SHELF_PIECE[1] * ratio;
  return tinted(width, SHELVES * tall, data, (COLUMN + BACK) * ratio * width * 4, 4, width * 4, (y) => (y % tall < SHELF_FRONT * ratio ? top : front));
}

/**
 * The shelf of a row, by its place on the wall: which of the wood's shelves, and where along it it is
 * cut. The shelves are dealt five by five, one half of them then the other, each hand in an order of
 * its own: one comes back after six rows at the soonest, at no step the eye could follow, and cut
 * elsewhere. The same row always has the same shelf, however the wall scrolls.
 */
export function shelfOf(row: number): { strip: number; cut: number } {
  const half = SHELVES / 2;
  const hand = Math.floor(row / half);
  let s = (hand + 1) * 2654435761;
  const random = () => ((s = Math.imul(s ^ (s >>> 15), 2246822519) ^ 0x9e3779b9), (s ^= s >>> 13), (s >>> 0) / 4294967296);
  const order = Array.from({ length: half }, (_, i) => i);
  for (let i = half - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [order[i], order[j]] = [order[j], order[i]];
  }
  return { strip: (hand % 2) * half + order[row % half], cut: Math.round((row * 0.618034 * SHELF_PIECE[0]) % SHELF_PIECE[0]) };
}

/** How far to the right the back is laid by sheets at different heights; beyond (a wall of screens) one repeats. */
const LAID = 3840;

/**
 * The back as CSS layers: its one sheet laid beside itself, each time further up by `BACK_STEP`, where
 * its left side goes on from the right side of the one before. No join shows, nor the same arch on a line.
 */
function laidBack(url: string): string {
  const [w, h] = [BACK, ALONG];
  const layers: string[] = [];
  for (let i = 0; i * w < LAID; i++) layers.push(`${url} ${i * w}px ${-((i * BACK_STEP) % h)}px / ${w}px ${h}px repeat-y`);
  return [...layers, `${url} 0 0 / ${w}px ${h}px`].join(", ");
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
    const found = WOOD_GREY[options.wood ?? "oak"].map((grey) => hex(woodColour(b, g, light, grey, strength))) as [string, string];
    extremes.set(key, found);
    return found;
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
/** The kept pictures drawn at the window's own size, for a theme shown (the samples of Settings are small, and stay). */
const large = new Set<string>();

const addressIn = (layer: string) => /url\("([^"]+)"\)/.exec(layer)?.[1];

/**
 * Lets go of the large pictures that `shown` (the layers the window wears) does not use. A wood's
 * weigh some 18 MB: every theme and material looked at, one after the other, left 200 MB held.
 * A theme come back to is drawn again.
 */
export function releaseTextures(shown: Iterable<string>) {
  const worn = new Set([...shown].map(addressIn));
  for (const key of large) {
    const address = addressIn(cache.get(key) ?? "");
    if (address && worn.has(address)) continue;
    large.delete(key);
    cache.delete(key);
    if (address?.startsWith("blob:")) URL.revokeObjectURL(address);
  }
}

/**
 * A texture as a CSS image (with its size), or "none" where there is no canvas (tests).
 * `strength` scales how far the shade goes from the base toward the grain colour.
 * A wood whose grain is loaded (`wood`, `woodGrainReady`) is drawn from its file: standing, the
 * column's one board or a page's back (`page`), or, lying, all its shelves one under the other, their tops in the colour `top` (their address,
 * `styles/15-bookcase.css` places them and `shelfOf` says whose is which).
 */
export function drawTexture(
  material: Material,
  base: string,
  grain: string,
  strength: number,
  options: { along?: "vertical" | "horizontal"; scale?: number; seed?: number; wood?: Wood; page?: boolean; top?: string } = {},
): string {
  const along = options.along ?? "vertical";
  const [w0, h0] = material === "wood" && along === "horizontal" ? [TILE.wood[1], 120] : TILE[material];
  const ratio = options.scale ?? Math.min(2, Math.max(1, typeof window !== "undefined" ? window.devicePixelRatio || 1 : 1));
  const image0 = material === "wood" && options.wood ? grains.get(options.wood) : undefined;
  const key = [material, image0 ? options.wood : "drawn", base, grain, strength.toFixed(3), along, ratio, options.seed ?? 0, options.page ?? "", options.top ?? ""].join("|");
  const kept = cache.get(key);
  if (kept) return kept;
  if (typeof document === "undefined") return "none";
  if (options.scale === undefined) large.add(key);
  const boards = image0 && options.wood ? sheetOf(options.wood, image0, ratio) : null;
  if (boards) {
    const tint = tints(base, grain, strength);
    let css: string;
    // each shelf's top in its own colour, its front in the other
    if (along === "horizontal") css = shelvesOf(boards, tints(options.top ?? base, grain, strength * 0.85), tint);
    else if (options.page) css = laidBack(standing(boards, COLUMN, BACK, tint));
    // (the column is 248 pixels wide: its board is hardly wider)
    else css = `${standing(boards, 0, COLUMN, tint)} -4px 0 / ${COLUMN}px ${ALONG}px`;
    cache.set(key, css);
    return css;
  }
  const b = channels(base);
  const g = channels(grain);
  const light = lightOf(b);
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
  if (options.scale === undefined) large.add(key);
  const [W, H] = WALL_TILE[kind];
  const canvas = document.createElement("canvas");
  canvas.width = Math.round(W * ratio);
  canvas.height = Math.round(H * ratio);
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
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

  // the paper: a little grain over all of it (none where its pixels are refused)
  const image = pixelsOf(ctx, canvas);
  if (image) {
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
  }
  const css = `url("${canvas.toDataURL("image/jpeg", 0.9)}") 0 0 / ${W}px ${H}px`;
  cache.set(key, css);
  return css;
}
