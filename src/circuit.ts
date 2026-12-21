// The scene "circuit" (`scenes.ts`): a dotted plan crossed by lit traces, gauges at its edges, a
// six-sided dial, and at its foot a ruled floor running to the horizon. As every scene it is drawn
// from its three colours alone, each written in full, so that what a word may stand on is measured.

// (themes.ts reads this file through scenes.ts: only a function is taken from it, when it is drawn)
import { mix } from "./themes";

const W = 1600;
const H = 1000;
const n = (v: number) => String(Math.round(v * 10) / 10);
const stroke = (d: string, colour: string, width: number, more = "") => `<path d="${d}" fill="none" stroke="${colour}" stroke-width="${width}"${more}/>`;
const fill = (d: string, colour: string) => `<path d="${d}" fill="${colour}"/>`;
const box = (x: number, y: number, w: number, h: number) => `M${n(x)} ${n(y)}h${n(w)}v${n(h)}h${n(-w)}z`;
/** A hexagon standing on a side, as a path. */
const hexagon = (x: number, y: number, r: number) => "M" + [0, 1, 2, 3, 4, 5].map((k) => `${n(x + r * Math.cos((k * Math.PI) / 3))} ${n(y + r * Math.sin((k * Math.PI) / 3))}`).join("L") + "Z";

/** The traces: where each starts, then its runs, straight ahead or on the slant (dx, dy). */
const TRACES: [number, number, ...[number, number][]][] = [
  [0, 96, [310, 0], [26, 26], [250, 0]],
  [0, 118, [180, 0], [20, 20], [96, 0]],
  [W, 70, [-420, 0], [-34, 34], [-210, 0], [-20, -20], [-90, 0]],
  [W, 92, [-300, 0], [-26, 26], [-96, 0]],
  [0, 700, [150, 0], [44, -44], [300, 0], [22, 22], [130, 0]],
  [0, 722, [100, 0], [18, 18], [170, 0]],
  [W, 640, [-120, 0], [-56, 56], [-260, 0]],
  [W, 664, [-60, 0], [-50, 50], [-150, 0]],
];

/** How far each gauge of the left edge is filled, of sixteen steps. */
const GAUGES = [7, 12, 4, 15, 9, 6, 13, 3, 10, 14, 5, 11];

export function circuit(bg: string, line: string, light: string): string {
  const faint = mix(bg, line, 0.5);
  const level = 770;
  let out =
    `<defs><linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${bg}"/><stop offset="1" stop-color="${mix(bg, line, 0.55)}"/></linearGradient>` +
    `<linearGradient id="b" x1="0" y1="${level}" x2="0" y2="${H}" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="${line}"/><stop offset=".25" stop-color="${light}"/><stop offset="1" stop-color="${line}"/></linearGradient></defs>`;
  out += `<rect x="0" y="0" width="${W}" height="${H}" fill="${bg}"/>`;
  out += `<rect x="0" y="${level - 260}" width="${W}" height="260" fill="url(#a)"/>`;
  // the plan: a point every forty, a cross every two hundred
  let dots = "";
  let crosses = "";
  for (let y = 20; y < level - 30; y += 40)
    for (let x = 20; x < W; x += 40) {
      if (x % 200 === 100 && y % 200 === 100) crosses += `M${x - 5} ${y}h10M${x} ${y - 5}v10`;
      else dots += `M${x - 1} ${y}h2`;
    }
  out += stroke(dots, light, 2) + stroke(crosses, light, 1);
  // a comb of hexagons, faint, at the upper right
  let comb = "";
  for (let c = 0; c < 9; c++) for (let r = 0; r < 5; r++) if ((c * 7 + r * 5) % 4) comb += hexagon(1010 + c * 66, 190 + r * 76 + (c % 2) * 38, 42);
  out += stroke(comb, faint, 1);
  // the dial: six plates round an empty middle, one of them lit
  const [cx, cy] = [1240, 490];
  for (let k = 0; k < 6; k++) {
    const at = (r: number, a: number) => `${n(cx + r * Math.cos(a))} ${n(cy + r * Math.sin(a))}`;
    const [a, b] = [(k * Math.PI) / 3 + 0.05, ((k + 1) * Math.PI) / 3 - 0.05];
    const plate = `M${at(236, a)}L${at(236, b)}L${at(140, b - 0.03)}L${at(140, a + 0.03)}Z`;
    out += `<path d="${plate}" fill="${k === 0 ? line : mix(bg, line, 0.35)}" stroke="${light}" stroke-width="1.4"/>`;
  }
  out += stroke(hexagon(cx, cy, 256) + hexagon(cx, cy, 122), line, 1, ` stroke-dasharray="4 4"`);
  out += stroke(`M${cx - 330} ${cy}H${cx - 262}M${cx + 262} ${cy}H${cx + 330}M${cx} ${cy - 60}V${cy + 60}`, line, 1, ` stroke-dasharray="4 4"`);
  // the gauges, down the left edge
  let empty = "";
  let full = "";
  GAUGES.forEach((lit, k) => {
    for (let s = 0; s < 16; s++) {
      const step = box(60 + k * 22, 560 - s * 20, 7, 10);
      if (s < lit) full += step;
      else empty += step;
    }
  });
  out += fill(empty, faint) + fill(full, line);
  // the traces and their ends
  for (const [x0, y0, ...runs] of TRACES) {
    let [x, y] = [x0, y0];
    let d = `M${x} ${y}`;
    for (const [dx, dy] of runs) d += `L${(x += dx)} ${(y += dy)}`;
    out += stroke(d, light, 1.5) + `<circle cx="${x}" cy="${y}" r="4" fill="${bg}" stroke="${light}" stroke-width="2"/>`;
  }
  // the floor
  out += `<rect x="0" y="${level}" width="${W}" height="${H - level}" fill="${mix(bg, "#000000", 0.35)}"/>`;
  let floor = "";
  for (let k = -24; k <= 24; k++) floor += `M${n(800 + k * 22)} ${level}L${n(800 + k * 190)} ${H}`;
  for (let k = 0; k < 9; k++) floor += `M0 ${n(level + 4 * 1.62 ** k)}H${W}`;
  out += stroke(floor, "url(#b)", 1.3);
  return out + `<rect x="0" y="${level - 1}" width="${W}" height="2" fill="${light}"/>`;
}
