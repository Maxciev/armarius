// Scenes for the themes: a drawing behind the page, made of lines and flat colours, sharp at any
// size, drawn from three colours when the theme is chosen (an SVG of a few kB, nothing shipped,
// nothing fetched). A theme names one in its file ("scene", themes.ts), one made by someone else as
// well as those shipped with Armarius (`readyMade/`).
//
// Words stand on them, so a scene is measured as it is drawn: every colour in it is written in full
// in the SVG ("#rrggbb", no opacity, no blur: a gradient goes from one of them to another), and
// `sceneColours` reads them back. `themes.ts` softens a scene whose words would not read on it.

// (themes.ts reads this file too: only a function is taken from it, when a scene is drawn)
import { mix } from "./themes";
import { circuit } from "./circuit";
import { traces } from "./traces";

export type SceneKind = "bars" | "skyline" | "horizon" | "sky" | "arcade" | "circuit" | "traces" | "pixels";
export const SCENES: SceneKind[] = ["bars", "skyline", "horizon", "sky", "arcade", "circuit", "traces", "pixels"];

/** What a theme file says of its scene: what is drawn, and its two colours (the ground is the page's). */
export interface Scene {
  kind: SceneKind;
  /** The colour of the drawing. */
  line: string;
  /** The colour of what shines in it: windows, stars, daylight. */
  light: string;
}

/** The same numbers at every start: a scene does not change from one day to the next. */
function numbers(seed: number): () => number {
  let s = seed;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 4294967296;
  };
}
const n = (v: number) => String(Math.round(v * 10) / 10);
const rect = (x: number, y: number, w: number, h: number, fill: string, more = "") => `<rect x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" fill="${fill}"${more}/>`;
const lines = (d: string, stroke: string, width: number) => `<path d="${d}" fill="none" stroke="${stroke}" stroke-width="${width}"/>`;
const circle = (x: number, y: number, r: number, fill: string) => `<circle cx="${n(x)}" cy="${n(y)}" r="${n(r)}" fill="${fill}"/>`;
const ring = (x: number, y: number, r: number, stroke: string, width: number) => `<circle cx="${n(x)}" cy="${n(y)}" r="${n(r)}" fill="none" stroke="${stroke}" stroke-width="${width}"/>`;

/** The large scenes' picture: it covers the window, its foot and its right edge always seen. */
const W = 1600;
const H = 1000;

/** Listing paper: pale bands across the page. */
function bars(bg: string, line: string): string {
  return rect(0, 0, 64, 32, line) + rect(0, 32, 64, 32, bg);
}
/** …and the holes the printer pulls it by, down its right edge. */
function holes(bg: string, line: string): string {
  const edge = mix(line, "#000000", 0.14);
  return `<circle cx="10" cy="16" r="5" fill="${mix(bg, "#000000", 0.05)}" stroke="${edge}" stroke-width="1"/>`;
}

/** A city at night, seen from across the water: three rows of towers, their windows and signs, and what the water keeps of them. */
function skyline(bg: string, line: string, light: string): string {
  const random = numbers(41);
  const shore = 850;
  const haze = mix(bg, line, 0.4);
  let out = `<defs><linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset=".25" stop-color="${bg}"/><stop offset="1" stop-color="${haze}"/></linearGradient></defs>`;
  out += rect(0, 0, W, shore, "url(#a)");
  const row = (fill: string, low: number, high: number, wide: number, lit: number, sign: number) => {
    for (let x = -20; x < W;) {
      const w = wide * (0.6 + random() * 0.9);
      const h = low + (high - low) * random() ** 1.6;
      const top = shore - h;
      out += rect(x, top, w, h, fill);
      // (some narrow towards the top, some carry a mast)
      if (random() < 0.35) out += rect(x + w * 0.25, top - h * 0.09, w * 0.5, h * 0.09 + 1, fill);
      if (random() < 0.25) out += rect(x + w / 2 - 1, top - h * 0.24, 2, h * 0.24, fill);
      if (lit) {
        for (let wy = top + 12; wy < shore - 14; wy += 13) for (let wx = x + 7; wx < x + w - 9; wx += 11) if (random() < lit) out += rect(wx, wy, 5, 6, random() < 0.7 ? mix(fill, light, 0.75) : line);
      }
      if (random() < sign) {
        const sx = x + w * (0.2 + random() * 0.4);
        const sh = 46 + random() * 60;
        const colour = random() < 0.6 ? line : light;
        out += `<rect x="${n(sx)}" y="${n(top + 22)}" width="17" height="${n(sh)}" rx="4" fill="${fill}" stroke="${colour}" stroke-width="2.5"/>`;
        for (let k = 0; k < Math.floor(sh / 15) - 1; k++) out += rect(sx + 5, top + 30 + k * 15, 7, 8, colour);
      }
      x += w + 2 + random() * 5;
    }
  };
  row(mix(bg, line, 0.24), 160, 430, 92, 0, 0);
  row(mix(bg, line, 0.13), 110, 330, 82, 0.1, 0.12);
  row(mix(bg, "#000000", 0.35), 50, 190, 104, 0.2, 0.38);
  // the water: dark, crossed by what shines above it
  out += rect(0, shore, W, H - shore, mix(bg, "#000000", 0.25));
  for (let k = 0; k < 90; k++) {
    const x = random() * W;
    const colour = random() < 0.55 ? line : light;
    const deep = random();
    out += rect(x, shore + 5 + deep * 130, 14 + random() * 52, 2, mix(mix(bg, "#000000", 0.25), colour, 0.75 - deep * 0.55));
  }
  return out;
}

/** Lines of light: a floor ruled to the horizon, and the glow behind it. */
function horizon(bg: string, line: string, light: string): string {
  const level = 590;
  const cx = 860;
  const far = mix(bg, line, 0.55);
  let out =
    `<defs><linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${bg}"/><stop offset="1" stop-color="${far}"/></linearGradient>` +
    `<linearGradient id="b" x1="0" y1="${level}" x2="0" y2="${H}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="${mix(bg, line, 0.75)}"/><stop offset=".3" stop-color="${line}"/><stop offset="1" stop-color="${mix(bg, line, 0.6)}"/></linearGradient></defs>`;
  out += rect(0, level - 210, W, 210, "url(#a)");
  out += rect(0, level, W, H - level, mix(bg, "#000000", 0.3));
  let d = "";
  // (toward the one point on the horizon)
  for (let k = -26; k <= 26; k++) d += `M${n(cx + k * 9)} ${level}L${n(cx + k * 190)} ${H}`;
  for (let k = 0; k < 13; k++) d += `M0 ${n(level + (H - level) * 0.012 * 1.45 ** k)}H${W}`;
  out += lines(d, "url(#b)", 1.4);
  out += rect(0, level - 1, W, 2, light);
  // three towers of outlines on it, like a drawing not yet filled
  const tower = (x: number, w: number, h: number) =>
    lines(`M${x} ${level}v${-h}h${w}v${h}M${x + w} ${level - h}l${w * 0.35} ${-w * 0.16}v${h + w * 0.16}M${x} ${level - h}l${w * 0.35} ${-w * 0.16}h${w}`, line, 1.4);
  return out + tower(1180, 84, 120) + tower(1310, 58, 190) + tower(420, 70, 90);
}

/** A night sky as an old chart of it: the circles, their degrees, figures of stars joined by lines, the moon's faces. */
function sky(bg: string, line: string, light: string): string {
  const random = numbers(7);
  const [cx, cy] = [1130, 640];
  let out = `<defs><radialGradient id="a" cx="${cx}" cy="${cy}" r="900" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="${mix(bg, line, 0.3)}"/><stop offset="1" stop-color="${bg}"/></radialGradient></defs>`;
  out += rect(0, 0, W, H, "url(#a)");
  for (let k = 0; k < 260; k++) out += circle(random() * W, random() * H, 0.6 + random() ** 4 * 1.8, random() < 0.4 ? light : line);
  for (const [r, w] of [
    [520, 2],
    [502, 1],
    [470, 1],
    [318, 1.4],
    [190, 1],
    [178, 1],
  ])
    out += ring(cx, cy, r, line, w);
  // the degrees, between the two outer circles, and the twelve houses
  let d = "";
  for (let k = 0; k < 180; k++) {
    const a = (k * Math.PI) / 90;
    const from = k % 15 === 0 ? 190 : k % 5 === 0 ? 482 : 492;
    d += `M${n(cx + Math.cos(a) * from)} ${n(cy + Math.sin(a) * from)}L${n(cx + Math.cos(a) * 502)} ${n(cy + Math.sin(a) * 502)}`;
  }
  out += lines(d, mix(bg, line, 0.7), 1);
  // the path of the sun, off the centre
  out += ring(cx + 74, cy - 40, 344, mix(bg, line, 0.8), 1);
  // figures of stars: Armarius's own, a lamp, an open book, a key
  const figure = (x: number, y: number, size: number, points: [number, number][], joined: string) => {
    const at = points.map(([px, py]) => [x + px * size, y + py * size]);
    out += lines(
      joined
        .split(" ")
        .map((run) => "M" + [...run].map((c) => at[parseInt(c, 36)].map(n).join(" ")).join("L"))
        .join(""),
      line,
      1.4,
    );
    at.forEach(([px, py], i) => (out += circle(px, py, i % 3 ? 2.6 : 4, light)));
  };
  figure(
    860,
    420,
    150,
    [
      [0, 0.2],
      [0.5, 0.32],
      [1, 0.2],
      [1, 0.85],
      [0.5, 1],
      [0, 0.85],
    ],
    "012345 14 05",
  );
  figure(
    1290,
    330,
    130,
    [
      [0.35, 0],
      [0.65, 0],
      [1, 0.5],
      [0, 0.5],
      [0.5, 0.5],
      [0.5, 1],
      [0.2, 1.08],
      [0.8, 1.08],
    ],
    "0123 01 30 45 657",
  );
  figure(
    1180,
    830,
    120,
    [
      [0, 0.3],
      [0.22, 0],
      [0.45, 0.3],
      [0.22, 0.58],
      [1.1, 0.3],
      [1.5, 0.3],
      [1.1, 0.62],
      [1.42, 0.66],
    ],
    "01230 245 46 57",
  );
  // the moon, from new to full and back, down the page's right margin: filled and as large as letters,
  // it was read through the words it stood behind (until 2027-01-02 a row of them was at the foot)
  const r = 9;
  for (let k = 0; k < 7; k++) {
    const x = W - 21;
    const y = 74 + k * 38;
    const lit = [0, 0.33, 0.66, 1, 0.66, 0.33, 0][k];
    out += ring(x, y, r, line, 1.2);
    if (!lit) continue;
    const bulge = Math.abs(lit - 0.5) * 2 * r;
    const right = k <= 3;
    out += `<path d="M${x} ${y - r}A${r} ${r} 0 0 ${right ? 1 : 0} ${x} ${y + r}A${n(bulge)} ${r} 0 0 ${right === lit > 0.5 ? 1 : 0} ${x} ${y - r}" fill="${line}"/>`;
  }
  return out;
}

/** A tall room to read in: a wall of arched windows, a lamp hung at every other pillar, the panels under them. */
function arcade(bg: string, line: string, light: string): string {
  const step = 400;
  const joint = mix(bg, line, 0.55);
  const deep = mix(line, "#000000", 0.06);
  let out =
    `<defs><linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${light}"/><stop offset="1" stop-color="${mix(light, bg, 0.75)}"/></linearGradient>` +
    `<linearGradient id="b" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${bg}"/><stop offset="1" stop-color="${mix(bg, line, 0.45)}"/></linearGradient></defs>`;
  out += rect(0, 0, W, H, "url(#b)");
  // the cornice
  out += rect(0, 52, W, 3, joint) + rect(0, 62, W, 9, joint) + rect(0, 78, W, 2, joint);
  for (let k = 0; k < W / step; k++) {
    const x = k * step + 90;
    const w = 180;
    const [top, foot] = [300, 760];
    const arch = (g: number) => `M${x - g} ${foot + g}V${top}a${w / 2 + g} ${w / 2 + g} 0 0 1 ${w + 2 * g} 0V${foot + g}Z`;
    out += `<path d="${arch(20)}" fill="${mix(bg, line, 0.3)}" stroke="${joint}" stroke-width="2"/>`;
    out += `<path d="${arch(0)}" fill="url(#a)" stroke="${deep}" stroke-width="3"/>`;
    // the panes, and the fan in the arch
    let d = `M${x + w / 2} ${top - w / 2}V${foot}`;
    for (let y = top; y < foot; y += 115) d += `M${x} ${y}h${w}`;
    for (const a of [45, 135]) d += `M${x + w / 2} ${top}l${n(Math.cos((a * Math.PI) / 180) * (w / 2))} ${n(-Math.sin((a * Math.PI) / 180) * (w / 2))}`;
    out += lines(d, line, 2);
    out += ring(x + w / 2, top, 34, line, 2);
    // the sill, and the pilaster to the next window
    out += rect(x - 34, foot + 20, w + 68, 10, joint);
    const px = x + w + 98;
    out += rect(px, 128, 24, 662, mix(bg, line, 0.22)) + rect(px - 7, 118, 38, 10, joint) + lines(`M${px + 8} 140V780M${px + 16} 140V780`, joint, 1);
    if (k % 2) continue;
    // (a lamp: the light round it, the chain, the shade, the bulb under it)
    const lx = px + 12;
    out += circle(lx, 240, 78, mix(bg, light, 0.6));
    out += rect(lx - 1, 0, 2, 190, deep) + rect(lx - 7, 186, 14, 10, deep);
    out += `<path d="M${lx - 52} 236C${lx - 50} 206 ${lx - 24} 196 ${lx} 196S${lx + 50} 206 ${lx + 52} 236Z" fill="${mix(line, "#000000", 0.03)}" stroke="${deep}" stroke-width="2"/>`;
    out += `<path d="M${lx - 15} 237a15 13 0 0 0 30 0Z" fill="${light}" stroke="${deep}" stroke-width="1.5"/>`;
  }
  // the panels of the wall's foot
  out += rect(0, 812, W, H - 812, mix(bg, line, 0.42)) + rect(0, 812, W, 7, joint);
  for (let x = 16; x < W; x += 160) out += `<rect x="${x}" y="846" width="128" height="180" fill="none" stroke="${deep}" stroke-width="2"/>`;
  return out;
}

/** Small squares on a grid, as a screen of few pixels: scattered, thicker toward the window's foot and its sides, a few of them lit. */
function pixels(bg: string, line: string, light: string): string {
  const random = numbers(73);
  const step = 22;
  const side = 11;
  const faint = mix(bg, line, 0.55);
  let out = "";
  for (let y = 0; y < H; y += step) {
    for (let x = 0; x < W; x += step) {
      const down = y / H;
      const out_ = Math.abs(x - W / 2) / (W / 2);
      const [chance, shade] = [random(), random()];
      if (chance >= 0.012 + 0.5 * down ** 5 + 0.08 * out_ ** 5) continue;
      // (the lit ones are at the foot, where the field is thick)
      out += rect(x + 5, y + 5, side, side, shade < 0.5 ? faint : shade < 0.93 - 0.2 * down ? line : light);
    }
  }
  return out;
}

const svg = (width: number, height: number, body: string, how = "") =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}"${how}>${body}</svg>`;
const url = (picture: string) => `url("data:image/svg+xml,${encodeURIComponent(picture)}")`;

/** The scene's pictures: one that covers the window, or tiles. */
function pictures(scene: Scene, bg: string): string[] {
  const { kind, line, light } = scene;
  if (kind === "bars") return [svg(20, 32, holes(bg, line)), svg(64, 64, bars(bg, line))];
  const draw = { skyline, horizon, sky, arcade, circuit, traces, pixels }[kind];
  return [svg(W, H, draw(bg, line, light), ` preserveAspectRatio="xMaxYMax slice"`)];
}

// a scene is drawn once for its three colours
const kept = new Map<string, string[]>();
function drawn(scene: Scene, bg: string): string[] {
  const key = [scene.kind, bg, scene.line, scene.light].join("|");
  let found = kept.get(key);
  if (!found) kept.set(key, (found = pictures(scene, bg)));
  return found;
}

/** Every colour of a scene as it is drawn: what a word may stand on. */
export function sceneColours(scene: Scene, bg: string): string[] {
  return [...new Set(drawn(scene, bg).flatMap((picture) => picture.match(/#[0-9a-f]{6}\b/g) ?? []))];
}

/**
 * A scene as background layers. The large ones have the window's size and hang from its lower
 * right corner, so that the wall and a book's page over it (`.book-layer`, beside the column) show
 * the same place of it. `small`: the theme's little picture in Settings.
 */
export function sceneLayer(scene: Scene, bg: string, small = false): string {
  const drawings = drawn(scene, bg).map(url);
  if (scene.kind === "bars") return small ? `${drawings[1]} 0 0 / 16px 16px` : `${drawings[0]} right 14px top 0 / 20px 32px repeat-y, ${drawings[1]} 0 0 / 64px 64px`;
  return small ? `${drawings[0]} right bottom / cover no-repeat` : `${drawings[0]} right bottom / 100vw 100vh no-repeat`;
}
