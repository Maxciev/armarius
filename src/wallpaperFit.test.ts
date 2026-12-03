import { describe, expect, it } from "vitest";
import {
  cutTile,
  drawnFit,
  dropStrips,
  edgesMeet,
  findDrawing,
  findFit,
  fitQuality,
  linesOf,
  matchKind,
  matches,
  mirrorSpan,
  refineFit,
  soundFit,
  tileSize,
  type Fit,
  type Gray,
  type Pixels,
} from "./wallpaperFit";

// A wallpaper drawn from waves that all come back after (px, drop) and (0, py): a straight match
// when drop is 0, a half-drop when it is py / 2. Lines are added so that it is not all soft.
function motif(px: number, py: number, drop: number) {
  const tau = Math.PI * 2;
  // the waves of the lattice: m along x, n along y
  const wave = (m: number, n: number) => (x: number, y: number) => Math.cos(tau * (((m - (n * drop) / py) * x) / px + (n * y) / py));
  const waves: [number, (x: number, y: number) => number][] = [
    [40, wave(1, 1)],
    [30, wave(0, 1)],
    [22, wave(2, 1)],
    [18, wave(1, 2)],
    [14, wave(3, 2)],
    [20, wave(1, 0)],
  ];
  return (x: number, y: number) => {
    let v = 128;
    for (const [amount, w] of waves) v += amount * w(x, y);
    // a thin line where one wave crosses zero, like a gold fillet
    const line = Math.abs(wave(1, 1)(x, y) + 0.4 * wave(2, 1)(x, y));
    if (line < 0.08) v += 70;
    return Math.max(0, Math.min(255, v));
  };
}

// a little grain, the same every run
function grain(seed: number) {
  let s = seed;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 2 ** 32 - 0.5;
  };
}

function picture(width: number, height: number, at: (x: number, y: number) => number, options: { noise?: number; offset?: [number, number]; light?: number } = {}): Gray {
  const noise = grain(7);
  const [ox, oy] = options.offset ?? [13, 29];
  const data = new Float32Array(width * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      // `light`: a light that drifts across a photograph
      data[y * width + x] = at(x + ox, y + oy) + (options.noise ?? 0) * noise() * 2 + (options.light ?? 0) * (x / width + y / height);
    }
  }
  return { data, width, height };
}

const colour = (g: Gray): Pixels => {
  const data = new Uint8ClampedArray(g.width * g.height * 4);
  for (let i = 0; i < g.data.length; i++) {
    data[i * 4] = g.data[i];
    data[i * 4 + 1] = g.data[i] * 0.8;
    data[i * 4 + 2] = 255 - g.data[i];
    data[i * 4 + 3] = 255;
  }
  return { data, width: g.width, height: g.height };
};

/** The largest jump of a tile across its own edges, against the jumps between neighbours inside it. */
function seams(tile: Pixels): { x: number; y: number; inside: number } {
  const { width: w, height: h, data } = tile;
  const red = (x: number, y: number) => data[(y * w + x) * 4];
  let x = 0;
  let y = 0;
  let inside = 0;
  for (let j = 0; j < h; j++) x += Math.abs(red(w - 1, j) - red(0, j)) / h;
  for (let i = 0; i < w; i++) y += Math.abs(red(i, h - 1) - red(i, 0)) / w;
  for (let j = 0; j < h; j++) for (let i = 0; i < w - 1; i++) inside += Math.abs(red(i, j) - red(i + 1, j)) / (h * (w - 1));
  return { x, y, inside };
}

describe("finding where a wallpaper repeats", () => {
  it("finds a straight match, to the pixel", () => {
    const g = picture(120, 110, motif(46, 38, 0), { noise: 3 });
    const fit = findFit(g);
    expect(fit).toEqual({ x: { kind: "period", period: 46, drop: 0 }, y: { kind: "period", period: 38, drop: 0 } });
    expect(matchKind(fit)).toBe("straight");
  });

  it("finds a half-drop match when the picture is too narrow to show two strips", () => {
    // 64 wide for a strip of 44: the motif never comes back straight across
    const g = picture(64, 120, motif(44, 40, 20), { noise: 3 });
    const fit = findFit(g);
    expect(fit.y).toEqual({ kind: "period", period: 40, drop: 0 });
    expect(fit.x).toEqual({ kind: "period", period: 44, drop: 20 });
    expect(matchKind(fit)).toBe("drop");
  });

  it("hangs a half-drop from one strip, even when the picture shows two", () => {
    // (two strips side by side would join as well: one strip needs less of the picture)
    const g = picture(128, 120, motif(36, 40, 20), { noise: 3 });
    const fit = findFit(g);
    expect(fit.x).toEqual({ kind: "period", period: 36, drop: 20 });
    expect(fit.y).toEqual({ kind: "period", period: 40, drop: 0 });
  });

  it("finds a brick bond when the picture is too low to show the motif come back straight down", () => {
    // the half-drop turned a quarter: courses of 44, each moved along by half the repeat of 40
    const turned = motif(44, 40, 20);
    const g = picture(120, 64, (x, y) => turned(y, x), { noise: 3 });
    const fit = findFit(g);
    expect(fit.x).toEqual({ kind: "period", period: 40, drop: 0 });
    expect(fit.y).toEqual({ kind: "period", period: 44, drop: 20 });
    expect(matchKind(fit)).toBe("drop");
    const tile = cutTile(colour(g), fit, "match");
    expect([tile.width, tile.height]).toEqual([40, 88]);
    const s = seams(tile);
    expect(s.x).toBeLessThan(s.inside * 2);
    expect(s.y).toBeLessThan(s.inside * 2);
  });

  it("finds a repeat hardly shorter than the picture", () => {
    // a capture of a little more than one motif: 92 by 84 seen through 110 by 100
    const fit = findFit(picture(110, 100, motif(92, 84, 0), { noise: 3 }));
    expect(fit).toEqual({ x: { kind: "period", period: 92, drop: 0 }, y: { kind: "period", period: 84, drop: 0 } });
  });

  it("finds a third-drop, and lays its three strips side by side", () => {
    const g = picture(64, 120, motif(42, 45, 15), { noise: 2 });
    const fit = findFit(g);
    expect(fit.x).toEqual({ kind: "period", period: 42, drop: 15 });
    expect(fit.y).toEqual({ kind: "period", period: 45, drop: 0 });
    expect(dropStrips(15, 45)).toEqual({ strips: 3, drop: 15 });
    expect(dropStrips(20, 40)).toEqual({ strips: 2, drop: 20 });
    expect(dropStrips(7, 45)).toBeNull();
    expect(tileSize(64, 120, fit, "match")).toEqual([126, 45]);
    const tile = cutTile(colour(g), fit, "match");
    expect([tile.width, tile.height]).toEqual([126, 45]);
    const s = seams(tile);
    expect(s.x).toBeLessThan(s.inside * 2);
    expect(s.y).toBeLessThan(s.inside * 2);
  });

  it("is not taken in by a half that only looks like the whole", () => {
    // every other column of motifs is a little different: the repeat is 60, not 30
    const at = (x: number, y: number) =>
      128 + 60 * Math.cos((Math.PI * 2 * x) / 30) * Math.cos((Math.PI * 2 * y) / 34) + 14 * Math.cos((Math.PI * 2 * x) / 60) + 10 * Math.sin((Math.PI * 2 * (x + y)) / 60 + (Math.PI * 2 * y) / 34);
    const fit = findFit(picture(126, 112, at, { noise: 2 }));
    expect(fit.x).toMatchObject({ kind: "period", period: 60 });
  });

  it("knows stripes: a repeat across, nothing changing along", () => {
    const stripes = (x: number) => 128 + 90 * Math.sign(Math.cos((Math.PI * 2 * x) / 24)) + 20 * Math.cos((Math.PI * 2 * x) / 12);
    const fit = findFit(picture(110, 100, stripes, { noise: 2 }));
    expect(fit.x).toMatchObject({ kind: "period", period: 24 });
    expect(fit.y).toEqual({ kind: "even" });
    expect(matches(fit)).toBe(true);
  });

  it("says so when the picture shows less than one whole motif", () => {
    // a repeat of 300 by 260 seen through a window of 120 by 110
    const fit = findFit(picture(120, 110, motif(300, 260, 0), { noise: 3 }));
    expect(fit).toEqual({ x: { kind: "none" }, y: { kind: "none" } });
    expect(matchKind(fit)).toBe("none");
  });

  it("finds the repeat down a strip that is too narrow to show one across", () => {
    const fit = findFit(picture(70, 120, motif(300, 44, 0), { noise: 3 }));
    expect(fit.y).toMatchObject({ kind: "period", period: 44 });
    expect(fit.x).toEqual({ kind: "none" });
  });

  it("takes a tile made to repeat as it is", () => {
    // exactly one repeat: nothing comes back inside it, but its edges meet
    const fit = findFit(picture(96, 80, motif(96, 80, 0)));
    expect(fit).toEqual({ x: { kind: "wrap", drop: 0 }, y: { kind: "wrap", drop: 0 } });
    expect(matchKind(fit)).toBe("ready");
  });

  it("does not take a piece cut anywhere for such a tile", () => {
    const fit = findFit(picture(96, 80, motif(131, 117, 0)));
    expect(fit).toEqual({ x: { kind: "none" }, y: { kind: "none" } });
  });

  it("lays a flat colour any way", () => {
    expect(findFit(picture(60, 60, () => 90))).toEqual({ x: { kind: "even" }, y: { kind: "even" } });
  });

  it("follows the repeat onto the picture at its full size", () => {
    // found on a picture four times smaller (184 by 152, seen as 46 by 38)
    const at = motif(184, 152, 0);
    const small = picture(120, 110, (x, y) => at(x * 4, y * 4), { offset: [3, 7] });
    const large = picture(480, 440, at, { noise: 3, offset: [12, 28] });
    const fit = refineFit(large, findFit(small), 4);
    expect(fit).toEqual({ x: { kind: "period", period: 184, drop: 0 }, y: { kind: "period", period: 152, drop: 0 } });
    expect(fitQuality(large, fit)).toBeLessThan(0.2);
  });

  it("measures a wrong repeat as no better than chance", () => {
    const large = picture(300, 280, motif(131, 117, 0), { noise: 3 });
    const wrong: Fit = { x: { kind: "period", period: 90, drop: 0 }, y: { kind: "period", period: 70, drop: 0 } };
    expect(fitQuality(large, wrong)).toBeGreaterThan(0.6);
  });
});

describe("cutting the tile", () => {
  it("cuts one repeat that joins with itself on every side, even under a drifting light", () => {
    const g = picture(120, 110, motif(46, 38, 0), { light: 30 });
    const fit = findFit(g);
    const tile = cutTile(colour(g), fit, "match");
    expect([tile.width, tile.height]).toEqual([46, 38]);
    const s = seams(tile);
    expect(s.x).toBeLessThan(s.inside * 2);
    expect(s.y).toBeLessThan(s.inside * 2);
  });

  it("lays two strips of a half-drop side by side", () => {
    const g = picture(64, 120, motif(44, 40, 20));
    const tile = cutTile(colour(g), findFit(g), "match");
    expect([tile.width, tile.height]).toEqual([88, 40]);
    const s = seams(tile);
    expect(s.x).toBeLessThan(s.inside * 2);
    expect(s.y).toBeLessThan(s.inside * 2);
    // the middle of the tile, where the two strips meet, joins too
    let middle = 0;
    for (let y = 0; y < 40; y++) middle += Math.abs(tile.data[(y * 88 + 43) * 4] - tile.data[(y * 88 + 44) * 4]) / 40;
    expect(middle).toBeLessThan(s.inside * 2);
  });

  it("mirrors a picture that has no repeat, so that its edges still meet", () => {
    const g = picture(120, 110, motif(300, 260, 0));
    const tile = cutTile(colour(g), findFit(g), "mirror");
    // (nearly the whole picture, twice: it is turned over a hair inside its edges, or where its drawing is its own mirror)
    expect(tile.width).toBeLessThanOrEqual(240);
    expect(tile.width).toBeGreaterThan(120);
    expect(tile.height).toBeLessThanOrEqual(220);
    expect(tile.height).toBeGreaterThan(110);
    const s = seams(tile);
    expect(s.x).toBe(0);
    expect(s.y).toBe(0);
  });

  it("turns a picture over where its drawing is its own mirror", () => {
    // a fan around column 150, the same on both sides of it; nothing of the kind near the left edge
    const at = (x: number, y: number) => (Math.abs(x - 149.5) < 30 ? 128 + 80 * Math.cos((x - 149.5) / 5) * Math.cos(y / 17) : 128 + 60 * Math.sin(x / 7 + y / 13) + 30 * Math.cos(x / 3.1));
    const g = picture(200, 90, at, { offset: [0, 0] });
    expect(mirrorSpan(colour(g))).toEqual([2, 150]);
    const tile = cutTile(colour(g), { x: { kind: "none" }, y: { kind: "even" } }, "mirror");
    expect(tile.width).toBe(296);
  });

  it("leaves a tile made to repeat untouched", () => {
    const g = picture(96, 80, motif(96, 80, 0));
    const source = colour(g);
    const tile = cutTile(source, findFit(g), "match");
    expect(tile.data).toEqual(source.data);
  });

  it("says beforehand how large the tile will be", () => {
    const straight: Fit = { x: { kind: "period", period: 46, drop: 0 }, y: { kind: "period", period: 38, drop: 0 } };
    const dropped: Fit = { x: { kind: "period", period: 44, drop: 20 }, y: { kind: "period", period: 40, drop: 0 } };
    const none: Fit = { x: { kind: "none" }, y: { kind: "none" } };
    expect(tileSize(120, 110, straight, "match")).toEqual([46, 38]);
    expect(tileSize(64, 120, dropped, "match")).toEqual([88, 40]);
    expect(tileSize(120, 110, none, "mirror")).toEqual([240, 220]);
    expect(tileSize(120, 110, none, "match")).toEqual([120, 110]);
  });
});

describe("papers that are hard to read", () => {
  // tall panels between thin lines, an arch closing each: moved up or down, the picture hardly changes
  const arches = (x: number, y: number) => {
    const column = Math.floor(x / 20) % 2;
    const inColumn = x % 20;
    const top = (y + column * 17) % 46;
    if (inColumn < 2) return 200;
    if (top < 2 && inColumn > 3) return 200;
    return column ? 52 : 60;
  };

  it("finds the repeat along a side where little ever changes", () => {
    const fit = findFit(picture(110, 120, arches, { noise: 1 }));
    expect(fit.x).toEqual({ kind: "period", period: 40, drop: 0 });
    expect(fit.y).toEqual({ kind: "period", period: 46, drop: 0 });
  });

  it("finds the repeat under a light that drifts across the picture", () => {
    const fit = findFit(picture(120, 110, motif(46, 38, 0), { noise: 2, light: 60 }));
    expect(fit).toEqual({ x: { kind: "period", period: 46, drop: 0 }, y: { kind: "period", period: 38, drop: 0 } });
  });

  it("does not take two columns of the same plain panel for the edges of a tile", () => {
    // panels of two shades, cut anywhere: the left and right edges fall in panels of the same shade
    const panels = (x: number, y: number) => {
      const edges = [0, 23, 41, 77, 96, 131, 160];
      const panel = edges.findIndex((e) => x < e) - 1;
      if (edges.some((e) => Math.abs(x - e) < 1.5)) return 200;
      return (panel % 2 ? 70 : 52) + 30 * Math.cos((y + panel * 31) / 23);
    };
    const g = picture(96, 90, panels, { offset: [3, 0] });
    expect(findFit(g).x).toEqual({ kind: "none" });
  });

  it("gives up a repeat that the picture at its full size does not confirm", () => {
    const large = picture(300, 280, motif(131, 117, 0), { noise: 3 });
    const wrong: Fit = { x: { kind: "period", period: 90, drop: 35 }, y: { kind: "period", period: 117, drop: 0 } };
    // the repeat down is right; the one across is not, and its half-drop goes with it
    expect(soundFit(large, wrong)).toEqual({ x: { kind: "none" }, y: { kind: "period", period: 117, drop: 0 } });
    const right: Fit = { x: { kind: "period", period: 131, drop: 0 }, y: { kind: "period", period: 117, drop: 0 } };
    expect(soundFit(large, right)).toEqual(right);
  });

  it("is not taken in by upright lines that meet wherever they are slid", () => {
    // panels between upright lines, one arch in each at its own height: slid nearly off itself
    // up or down, the picture shows only the lines, which meet however far it is slid
    const tops = [31, 77, 12, 55, 93, 40];
    const panels = (x: number, y: number) => {
      const panel = Math.floor(x / 20) % 6;
      if (x % 20 < 2) return 200;
      return Math.abs(y - tops[panel]) < 1.5 && x % 20 > 3 ? 200 : 56;
    };
    const fit = findFit(picture(120, 110, panels, { offset: [0, 0] }));
    expect(fit.y.kind).not.toBe("period");
  });

  it("sees that the edges of a picture may meet, without proof of a tile", () => {
    expect(edgesMeet(picture(96, 80, motif(96, 80, 0)))).toBe(true);
    expect(edgesMeet(picture(96, 80, motif(131, 117, 0)))).toBe(false);
  });
});

describe("a drawing that repeats under colours that do not", () => {
  // A wall of bricks drawn in light lines, each brick filled with a level of its own that never
  // comes back: 40 by 16, every other course moved along by 20.
  const LINE = 235;
  const level = (i: number, j: number) => 50 + ((((i * 73856093) ^ (j * 19349663)) >>> 0) % 12) * 10;
  const bricks = (x: number, y: number) => {
    const course = Math.floor(y / 16);
    const along = x + (course % 2 ? 20 : 0);
    if (y % 16 < 2 || along % 40 < 2) return LINE;
    return level(Math.floor(along / 40), course);
  };
  const wall = picture(220, 150, bricks, { offset: [7, 5] });

  it("keeps the lines of a picture, and none of what fills its shapes", () => {
    const lines = linesOf(wall);
    let onLines = 0;
    let onFills = 0;
    for (let y = 4; y < 146; y++) {
      for (let x = 4; x < 216; x++) {
        const strength = Math.abs(lines.data[y * 220 + x]);
        if (wall.data[y * 220 + x] === LINE) onLines = Math.max(onLines, 100 - strength);
        else onFills = Math.max(onFills, strength);
      }
    }
    // (a line between two light bricks stands out a little less than one between two dark ones)
    expect(onLines).toBeLessThan(25);
    expect(onFills).toBe(0);
  });

  it("finds no repeat with the colours, and the bricks' with the drawing alone", () => {
    const fit = findFit(wall);
    expect(matches(fit)).toBe(false);
    const drawing = findDrawing(wall);
    expect(drawing.x).toEqual({ kind: "period", period: 40, drop: 0 });
    expect(drawing.y).toEqual({ kind: "period", period: 16, drop: 20 });
  });

  it("cuts as many motifs as the picture shows, less one for the cut to find its way", () => {
    const none: Fit = { x: { kind: "none" }, y: { kind: "none" } };
    const drawing: Fit = { x: { kind: "period", period: 40, drop: 0 }, y: { kind: "period", period: 16, drop: 20 } };
    // (the courses come back level every two: an even number of them)
    expect(drawnFit(none, drawing, 220, 150)).toEqual({ x: { kind: "period", period: 160, drop: 0, drawn: true }, y: { kind: "period", period: 128, drop: 0, drawn: true } });
    // a side whose colours do repeat keeps its repeat
    const across: Fit = { x: { kind: "period", period: 1070, drop: 0 }, y: { kind: "none" } };
    expect(drawnFit(across, { x: { kind: "period", period: 268, drop: 0 }, y: { kind: "period", period: 232, drop: 0 } }, 2000, 810)).toEqual({
      x: { kind: "period", period: 1070, drop: 0 },
      y: { kind: "period", period: 464, drop: 0, drawn: true },
    });
    // nothing to add where the drawing shows no more than the colours
    expect(drawnFit(across, { x: { kind: "period", period: 268, drop: 0 }, y: { kind: "none" } }, 2000, 810)).toBeNull();
  });

  it("hides the cut along the lines: every brick keeps one colour", () => {
    const drawn = drawnFit({ x: { kind: "none" }, y: { kind: "none" } }, findDrawing(wall), 220, 150)!;
    const tile = cutTile(colour(wall), drawn, "mirror");
    expect([tile.width, tile.height]).toEqual([160, 128]);
    const red = (x: number, y: number) => tile.data[(((y + tile.height) % tile.height) * tile.width + ((x + tile.width) % tile.width)) * 4];
    const filled = (v: number) => v < 200 && (v - 50) % 10 === 0;
    // faded into each other, the two sides of a cut would show levels that no brick has
    let mixed = 0;
    // and a brick cut through would show two levels side by side with no line between them
    let broken = 0;
    for (let y = 0; y < tile.height; y++) {
      for (let x = 0; x < tile.width; x++) {
        const v = red(x, y);
        if (v !== LINE && !filled(v)) mixed++;
        for (const next of [red(x + 1, y), red(x, y + 1)]) if (filled(v) && filled(next) && next !== v) broken++;
      }
    }
    expect(mixed / (tile.width * tile.height)).toBeLessThan(0.02);
    expect(broken / (tile.width * tile.height)).toBeLessThan(0.01);
  });
});
