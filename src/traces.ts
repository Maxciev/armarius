// The scene "traces" (scenes.ts): the back of a circuit board seen close, behind the page. Bundles of
// traces that turn at 45 degrees and end in rings, plates with their corners cut, a chip and its pins,
// a band of hatching. Drawn for Armarius, line by line, from the theme's three colours.

// (themes.ts reads this file through scenes.ts: only a function is taken from it, when a scene is drawn)
import { mix } from "./themes";

type Point = [number, number];
const n = (v: number) => String(Math.round(v * 10) / 10);
const path = (points: Point[]) => "M" + points.map(([x, y]) => `${n(x)} ${n(y)}`).join("L");

/** The same run of points moved `by` pixels to its left all along, its bends kept parallel. */
function beside(points: Point[], by: number): Point[] {
  const normals = points.slice(1).map(([x, y], i): Point => {
    const [dx, dy] = [x - points[i][0], y - points[i][1]];
    const length = Math.hypot(dx, dy);
    return [dy / length, -dx / length];
  });
  return points.map(([x, y], i) => {
    const [a, b] = [normals[Math.max(0, i - 1)], normals[Math.min(normals.length - 1, i)]];
    const share = by / (1 + a[0] * b[0] + a[1] * b[1]);
    return [x + (a[0] + b[0]) * share, y + (a[1] + b[1]) * share];
  });
}

/** Traces side by side along one run: each stops a little before the last, in a ring or a full dot. */
function bundle(points: Point[], count: number, gap: number, colour: string, width: number, bg: string, step = 26): string {
  let lines = "";
  let ends = "";
  for (let k = 0; k < count; k++) {
    const run = beside(points, (k - (count - 1) / 2) * gap);
    const [from, to] = [run[run.length - 2], run[run.length - 1]];
    const length = Math.hypot(to[0] - from[0], to[1] - from[1]);
    const back = Math.min(length * 0.8, ((k * 2) % (count + 1)) * step);
    const end: Point = [to[0] - ((to[0] - from[0]) / length) * back, to[1] - ((to[1] - from[1]) / length) * back];
    lines += path([...run.slice(0, -1), end]);
    ends += `<circle cx="${n(end[0])}" cy="${n(end[1])}" r="${k % 3 === 1 ? 4 : 5.5}" fill="${k % 3 === 1 ? colour : bg}" stroke="${colour}" stroke-width="${width}"/>`;
  }
  return `<path d="${lines}" fill="none" stroke="${colour}" stroke-width="${width}"/>${ends}`;
}

/** The whole drawing, 1,600 by 1,000. */
export function traces(bg: string, line: string, light: string): string {
  const plate = mix(bg, line, 0.2);
  const faint = mix(bg, line, 0.5);
  let out = "";
  // the plates, under everything: flat, their corners cut, one edge lit
  const plates: Point[][] = [
    [
      [1120, 0],
      [1600, 0],
      [1600, 470],
      [1470, 470],
      [1392, 392],
      [1392, 210],
      [1250, 68],
      [1120, 68],
    ],
    [
      [0, 620],
      [210, 620],
      [300, 710],
      [300, 1000],
      [0, 1000],
    ],
    [
      [640, 1000],
      [640, 900],
      [716, 824],
      [1040, 824],
      [1130, 914],
      [1130, 1000],
    ],
  ];
  for (const points of plates) out += `<path d="${path(points)}Z" fill="${plate}"/>`;
  out += `<path d="M1392 392L1470 470H1600M210 620L300 710V1000M640 900L716 824H1040L1130 914" fill="none" stroke="${faint}" stroke-width="2"/>`;
  // the grid of small holes
  let holes = "";
  for (let y = 0; y < 9; y++) for (let x = 0; x < 16; x++) if ((x * 7 + y * 5) % 11) holes += `M${430 + x * 24} ${540 + y * 24}h2`;
  out += `<path d="${holes}" stroke="${faint}" stroke-width="2"/>`;
  // the bundles
  out += bundle(
    [
      [1600, 130],
      [1500, 130],
      [1300, 330],
      [1300, 560],
      [1230, 630],
      [1130, 630],
    ],
    7,
    13,
    line,
    1.6,
    bg,
  );
  out += bundle(
    [
      [0, 300],
      [180, 300],
      [330, 450],
      [330, 640],
    ],
    5,
    13,
    line,
    1.6,
    bg,
  );
  out += bundle(
    [
      [760, 0],
      [760, 90],
      [860, 190],
      [960, 190],
    ],
    4,
    14,
    line,
    1.6,
    bg,
  );
  out += bundle(
    [
      [1600, 760],
      [1480, 760],
      [1390, 850],
      [1390, 1000],
    ],
    6,
    13,
    line,
    1.6,
    bg,
  );
  out += bundle(
    [
      [1600, 610],
      [1440, 610],
      [1410, 640],
    ],
    3,
    14,
    faint,
    1.6,
    bg,
    12,
  );
  out += bundle(
    [
      [90, 0],
      [90, 110],
      [200, 220],
      [430, 220],
    ],
    3,
    14,
    faint,
    1.6,
    bg,
  );
  out += bundle(
    [
      [440, 1000],
      [440, 930],
      [560, 810],
      [560, 760],
    ],
    4,
    14,
    faint,
    1.6,
    bg,
    10,
  );
  // two traces that carry the light
  out += bundle(
    [
      [1600, 236],
      [1530, 236],
      [1375, 391],
      [1375, 600],
      [1240, 735],
      [1080, 735],
    ],
    1,
    1,
    light,
    2.6,
    bg,
  );
  out += bundle(
    [
      [0, 392],
      [150, 392],
      [266, 508],
      [266, 575],
    ],
    1,
    1,
    light,
    2.6,
    bg,
  );
  // the chip, its pins and the notch of its first
  let pins = "";
  for (let k = 0; k < 8; k++) pins += `M${1180 + k * 18} 846v-14M${1180 + k * 18} 936v14`;
  out += `<path d="${pins}" stroke="${faint}" stroke-width="5"/>`;
  out += `<path d="M1164 846H1306L1322 862V936H1164Z" fill="${bg}" stroke="${line}" stroke-width="2"/><path d="M1178 860h26l-26 26Z" fill="${light}"/>`;
  // the hatching along the foot
  let hatch = "";
  for (let k = 0; k < 22; k++) hatch += `M${1150 + k * 21} 1000l24-24h11l-24 24Z`;
  return out + `<path d="${hatch}" fill="${light}"/>`;
}
