// The bookcase readable (session 53): the words standing on a texture are measured against the
// texture as it is drawn, its darkest and its lightest grain, not against one flat colour. Each
// material is drawn (its shader sampled over the tile, each wood's boards by their measured greys),
// in every bookcase there is, with each accent and with high contrast, and the worst contrast of the
// column's small words and of the titles' lines under the covers must reach 4.5 to 1.

import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { describe, expect, it } from "vitest";
import { READY_MADE_ORDER, readyMade } from "./readyMade";
import { SHELVES, WOOD_GREY, grainExtremes, shelfOf, type Wood } from "./textures";
import {
  ACCENT_VALUES,
  BUILT_IN,
  COLUMN_ORDER,
  LEATHER_ORDER,
  PAINT_ORDER,
  TERMINAL,
  WALLPAPER_ORDER,
  composeTheme,
  contrast,
  readThemeFile,
  themeGrounds,
  themeVars,
  type Back,
  type ThemeFile,
} from "./themes";

const BACKS: Back[] = [
  "same",
  ...LEATHER_ORDER,
  ...PAINT_ORDER.map((p) => `paint-${p}` as Back),
  // one's own paints: a mid grey, a pale yellow, a deep blue
  "paint-#808080",
  "paint-#f2e6a0",
  "paint-#1a2a6c",
  ...WALLPAPER_ORDER.map((w) => `wall-${w}` as Back),
  "wall-own-a1",
];

// a theme made by someone's own AI, with textures of its own on both sides
const IMPORTED = readThemeFile({
  armariusTheme: 1,
  name: "Kraft and leather",
  dark: false,
  colors: {
    bg: "#c8a77c",
    surface: "#ead9bf",
    surface2: "#f1e4cf",
    sidebar: "#5a3a22",
    sidebarInk: "#f6ecdc",
    ink: "#1a120a",
    muted: "#4a3a28",
    line: "#a88a62",
    lineStrong: "#8a6c46",
    accent: "#2f4a2a",
    accentInk: "#ffffff",
  },
  texture: { sidebar: "leather", page: "paper", sidebarStrength: 1, pageStrength: 1 },
});

function themes(): { name: string; theme: ThemeFile }[] {
  const out: { name: string; theme: ThemeFile }[] = [];
  for (const column of COLUMN_ORDER)
    for (const back of BACKS) out.push({ name: `${column}:${back}`, theme: composeTheme(column, back, undefined, back === "wall-own-a1" ? { url: "", width: 300, average: "#7d6b55" } : null) });
  for (const [id, theme] of Object.entries(BUILT_IN)) out.push({ name: id, theme });
  out.push({ name: "terminal", theme: TERMINAL });
  // (their words stand on their scene too: every colour it is drawn in, `themeGrounds`)
  for (const id of READY_MADE_ORDER) out.push({ name: id, theme: readyMade(id) });
  if ("theme" in IMPORTED) out.push({ name: "imported", theme: IMPORTED.theme });
  return out;
}

/** The worst contrast of each kind of word, on the grounds it stands on. */
function worst(theme: ThemeFile, options: { accent?: string; highContrast?: boolean }) {
  const vars = themeVars(theme, options);
  const grounds = themeGrounds(theme);
  const low = (ink: string, on: string[]) => Math.min(...on.map((g) => contrast(ink, g)));
  return {
    // under each cover: the title in the page's ink, the series in its secondary ink
    title: low(vars["--ink"], grounds.page),
    series: low(vars["--muted"], grounds.page),
    link: low(vars["--accent"], grounds.page),
    // the column's entries, its counts and small words, its logo
    entry: low(vars["--sidebar-ink"], grounds.column),
    count: low(vars["--sidebar-muted"], grounds.column),
    logo: low(vars["--sidebar-accent"], grounds.column),
  };
}

describe("the bookcase readable", () => {
  it("draws each material and finds its darkest and lightest grain", () => {
    // oak: the column's darker grain is darker than its flat colour, its lighter grain lighter
    const [dark, light] = grainExtremes("wood", "#d8b98d", "#8a5a2c", 0.75, { wood: "oak" });
    expect(contrast(dark, "#ffffff")).toBeGreaterThan(contrast("#d8b98d", "#ffffff"));
    expect(contrast(light, "#000000")).toBeGreaterThan(contrast("#d8b98d", "#000000"));
    for (const material of ["paper", "brushed", "leather", "paint"] as const) {
      const [d, l] = grainExtremes(material, "#808080", "#202020", 0.6);
      expect(d, material).not.toBe(l);
    }
    // no grain at all: the flat colour
    expect(grainExtremes("leather", "#808080", "#202020", 0)).toEqual(["#808080", "#808080"]);
  });

  it("measures each wood's boards as the constants say, where a canvas can read them", async () => {
    interface Picture {
      width: number;
      height: number;
    }
    interface Drawn {
      getContext(kind: "2d"): { drawImage(image: Picture, x: number, y: number): void; getImageData(x: number, y: number, w: number, h: number): { data: Uint8ClampedArray } };
    }
    let canvas: { createCanvas: (w: number, h: number) => Drawn; loadImage: (b: Buffer) => Promise<Picture> };
    try {
      // (pdf.js brings it, where its platform has one)
      const fromPdf = createRequire(createRequire(import.meta.url).resolve("pdfjs-dist/package.json"));
      canvas = fromPdf("@napi-rs/canvas");
    } catch {
      return; // no canvas on this machine: the constants stand as measured
    }
    for (const wood of Object.keys(WOOD_GREY) as Wood[]) {
      const image = await canvas.loadImage(readFileSync(new URL(`./assets/wood-${wood}.webp`, import.meta.url)));
      // the wood that stands, the column's 512 and the back's 1,280, 2,048 long (no word stands on the shelves, below it)
      const [width, height] = [2048, 512 + 1280];
      expect([image.width, image.height], wood).toEqual([2560, height + SHELVES * 88]);
      const c = canvas.createCanvas(width, height);
      const context = c.getContext("2d");
      context.drawImage(image, 0, 0);
      const data = context.getImageData(0, 0, width, height).data;
      const grey = (i: number) => 0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2];
      // how many CSS pixels (the mean of 2 × 2) are of each grey
      const count = new Uint32Array(256);
      for (let y = 0; y < height; y += 2)
        for (let x = 0; x < width; x += 2) {
          const i = (y * width + x) * 4;
          const j = i + width * 4;
          count[Math.round((grey(i) + grey(i + 4) + grey(j) + grey(j + 4)) / 4)]++;
        }
      const at = (p: number) => {
        let left = (width * height * p) / 4;
        return count.findIndex((n) => (left -= n) < 0);
      };
      expect(Math.abs(at(0.01) - WOOD_GREY[wood][0]), wood).toBeLessThanOrEqual(3);
      expect(Math.abs(at(0.99) - WOOD_GREY[wood][1]), wood).toBeLessThanOrEqual(3);
      // the middle of the wood is its flat colour: what is chosen against it is chosen against the wood
      expect(Math.abs(at(0.5) - 128), wood).toBeLessThanOrEqual(3);
    }
  });

  it("gives each row its own shelf, none like those near it", () => {
    const rows = Array.from({ length: 2000 }, (_, row) => shelfOf(row));
    // the same one each time the wall comes back to it
    expect(rows).toEqual(rows.map((_, row) => shelfOf(row)));
    expect(new Set(rows.map((r) => r.strip)).size).toBe(SHELVES);
    for (let row = 0; row < rows.length; row++) for (let d = 1; d <= 5 && row + d < rows.length; d++) expect(rows[row + d].strip, `rows ${row} and ${row + d}`).not.toBe(rows[row].strip);
    // no step at which the wall repeats itself
    for (let step = 1; step <= 200; step++) {
      const same = rows.filter((r, i) => i + step < rows.length && r.strip === rows[i + step].strip).length;
      expect(same / (rows.length - step), `every ${step} rows`).toBeLessThan(0.4);
    }
  });

  it("gives the titles' lines and the column's small words 4.5 to 1 on the grain, in every bookcase", () => {
    const all = themes();
    expect(all.length).toBeGreaterThan(200);
    const low: string[] = [];
    for (const { name, theme } of all)
      for (const highContrast of [false, true])
        for (const accent of [undefined, ...Object.keys(ACCENT_VALUES)]) {
          for (const [word, ratio] of Object.entries(worst(theme, { accent, highContrast })))
            if (ratio < 4.5) low.push(`${name}${accent ? ` + ${accent}` : ""}${highContrast ? " (high)" : ""}: ${word} ${ratio.toFixed(2)}`);
        }
    expect(low).toEqual([]);
  });

  it("softens a grain no ink can read on, rather than leave its words unreadable", () => {
    // the cherry's column, its grain asked as strong as it goes: not even black reads at 4.5 on its darkest
    const cherry = composeTheme("cherry", "same");
    cherry.texture!.sidebarStrength = 1;
    const [, ...grain] = themeGrounds(cherry).column;
    expect(Math.min(...grain.map((g) => contrast("#000000", g)))).toBeGreaterThanOrEqual(4.5);
    expect(Math.min(...grainExtremes("wood", cherry.colors.sidebar, "#743617", 1, { wood: "cherry" }).map((g) => contrast("#000000", g)))).toBeLessThan(4.5);
  });
});
