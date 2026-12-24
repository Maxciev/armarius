// Armarius's themes: composed from a column and a back (eight ready-made), and those people import (a small JSON file,
// often made by their own AI: what a file may say is written for it in `themeFormat.ts`). Every theme, built in or imported, is
// the same kind of file: named colours, a texture for the column and the page, the shelves'
// colours. Base light and dark stay in the stylesheet (`styles/01-values.css`, `02-base.css`); a theme paints over them, on <html>.

import { attributesOf, asWritten, DRESSES, drawingOf, numbersOf, readOwn, SETS, type Drawing, type Dress, type Written } from "./dress";
import { PAPERS, type Paper } from "./reading";
import { drawTexture, drawWallpaper, grainExtremes, WALLPAPER_GROUND, type WallpaperPattern, type Wood } from "./textures";
import { SCENES, sceneColours, sceneLayer, type Scene, type SceneKind } from "./scenes";

export type Texture = "none" | "wood" | "paper" | "brushed" | "leather" | "paint" | WallpaperPattern;
export const TEXTURES: Texture[] = ["none", "wood", "paper", "brushed", "leather", "paint", "stripes", "floral", "leopard"];
const PATTERNS: Texture[] = ["stripes", "floral", "leopard"];

export interface ThemeColors {
  bg: string;
  surface: string;
  surface2: string;
  sidebar: string;
  sidebarInk: string;
  ink: string;
  muted: string;
  line: string;
  lineStrong: string;
  accent: string;
  accentInk: string;
  /** Text on the panels and buttons, when it differs from the page's (light wood on a leather back). */
  surfaceInk?: string;
  /** The accent on the panels and the main button, when it differs from the page's (an ink on parchment, gold on the night). */
  surfaceAccent?: string;
}

/** A theme file, as imported (and as the built-in themes are written). */
export interface ThemeFile extends Omit<Written, "shape" | "marks"> {
  /** 2: the file may say how the window is drawn, value by value (`dress.ts`). A file of version 1 names a dress, or none. */
  armariusTheme: 1 | 2;
  name: string;
  dark: boolean;
  colors: ThemeColors;
  texture?: { sidebar?: Texture; sidebarGrain?: string; page?: Texture; pageGrain?: string; sidebarStrength?: number; pageStrength?: number; wood?: Wood };
  shelf?: { top: string; front: string; edge: string };
  /** A bookcase: a shelf in the column's wood under each row of covers (whatever the Design setting). */
  bookcase?: boolean;
  /** The furniture drawn around the covers: wooden shelves, wire shelves, or a printer's rule. */
  furniture?: Furniture;
  /** The colour of a metal furniture's wires. */
  wire?: string;
  /** A wallpaper of the user's own (an image kept on this device; never read from a theme file). */
  wallpaper?: { url: string; width: number; cover?: boolean };
  /** Shapes and letters: the stylesheet's named values a theme may set beside its colours. */
  shape?: ThemeShape;
  /** A drawing behind the page, in the place of its texture (`scenes.ts`). */
  scene?: Scene;
  /** What a theme adds to the page's titles and to the covers (`styles/19-themes.css`). */
  marks?: ThemeMarks;
  /** The whole application dressed: its frames, its column, its controls' shape, its marks. A set of the values of `dress.ts`. */
  dress?: Dress;
  /** The paper a book is read on while the theme is worn, until another is chosen (`reading.ts`, `lookUnder`). */
  paper?: Paper;
  /** The column in a darker manner: the user goes from one to the other by a button at its foot. */
  darkColumn?: { sidebar: string; sidebarInk: string };
}

export interface ThemeMarks {
  /** A prompt before the page's title and a cursor after it. */
  prompt?: boolean;
  /** The colour the titles and the covers shine in, as a lit sign does. */
  glow?: string;
  /** The colour of what is chosen or at work, where the drawing has a lamp for it (version 2). */
  lamp?: string;
}

/** The typefaces a theme may give the interface or its titles: those every system has, or Armarius ships. */
export type Face = "system" | "serif" | "mono" | "garamond" | "caslon" | "hyperlegible" | "chakra" | "michroma" | "oxanium" | "jetbrains";
export const FACES: Face[] = ["system", "serif", "mono", "garamond", "caslon", "hyperlegible", "chakra", "michroma", "oxanium", "jetbrains"];
// (each ends with the system's own, which draws Chinese, Japanese, Korean, Arabic and Hebrew)
const FACE_STACK: Record<Face, string> = {
  system: `"Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  serif: `"Literata", Georgia, "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  mono: `"Cascadia Mono", "SF Mono", Menlo, Consolas, "DejaVu Sans Mono", ui-monospace, monospace`,
  // (of the typefaces shipped for reading: read when a theme that has them is chosen, `facesOf`)
  garamond: `"EB Garamond", "Literata", Georgia, "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  caslon: `"Libre Caslon Text", "Literata", Georgia, "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  hyperlegible: `"Atkinson Hyperlegible Next", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  // (a technical face, its corners cut: Latin and Vietnamese. Greek and Cyrillic go to the squarest the
  // system has, the other scripts to its own. Read when a theme that has it is chosen, `displayFonts.ts`)
  chakra: `"Chakra Petch", Bahnschrift, "DIN Alternate", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  // (two for display, `displayFonts.ts`: Latin letters only; Cyrillic and the others take the system's, a technical one where it has it)
  michroma: `"Michroma", "Bahnschrift", "DIN Alternate", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  oxanium: `"Oxanium", "Bahnschrift", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", sans-serif`,
  // (a programmer's monospace, shipped, the same on the three systems: Latin and Cyrillic. The other
  // scripts take the system's own monospace, then its own letters. `displayFonts.ts`)
  jetbrains: `"JetBrains Mono", "Cascadia Mono", "SF Mono", Menlo, Consolas, "DejaVu Sans Mono", ui-monospace, monospace`,
};
const SHIPPED_FACES: Partial<Record<Face, string>> = {
  garamond: "EB Garamond",
  caslon: "Libre Caslon Text",
  hyperlegible: "Atkinson Hyperlegible Next",
  chakra: "Chakra Petch",
  michroma: "Michroma",
  oxanium: "Oxanium",
  jetbrains: "JetBrains Mono",
};

/** The families among the typefaces shipped that a theme writes in: their files are read when it is shown (theme.ts). */
export function facesOf(theme: ThemeFile): string[] {
  return [...new Set([theme.shape?.text, theme.shape?.titles].flatMap((face) => (face && SHIPPED_FACES[face]) || []))];
}

/** What a theme may change of the shapes (`styles/01-values.css`); anything left out keeps the stylesheet's. */
export interface ThemeShape {
  /** The three roundings, small, medium and large, in pixels (0 to 24): 0, 0, 0 for square corners. */
  radius?: [number, number, number];
  /** The interface's typeface. */
  text?: Face;
  /** The titles' typeface. */
  titles?: Face;
  /** The size of the window's small text, for a wide typeface (version 2). */
  size?: Drawing["shape.size"];
}

/** A theme file's shape, kept only as far as it is understood. */
function readShape(raw: unknown): ThemeShape | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const given = raw as Record<string, unknown>;
  const shape: ThemeShape = {};
  const r = given.radius;
  if (Array.isArray(r) && r.length === 3 && r.every((n) => typeof n === "number" && Number.isFinite(n))) {
    shape.radius = r.map((n: number) => Math.round(Math.min(24, Math.max(0, n)))) as [number, number, number];
  }
  if (FACES.includes(given.text as Face)) shape.text = given.text as Face;
  if (FACES.includes(given.titles as Face)) shape.titles = given.titles as Face;
  return Object.keys(shape).length ? shape : undefined;
}

/** The named values a theme's shape sets (the stylesheet keeps the others). */
export function shapeVars(shape: ThemeShape | undefined): Record<string, string> {
  if (!shape) return {};
  const vars: Record<string, string> = {};
  if (shape.radius) [vars["--radius-s"], vars["--radius-m"], vars["--radius-l"]] = shape.radius.map((n) => `${n}px`);
  if (shape.text) vars["--font-ui"] = FACE_STACK[shape.text];
  if (shape.titles) vars["--font-title"] = FACE_STACK[shape.titles];
  return vars;
}

export type Furniture = "wood" | "metal" | "paper" | "screen" | "light";
/** The furniture a theme file may name (a wooden bookcase is its "bookcase", as before): a printer's rule under each row, a line of light, or nothing. */
export const FILE_FURNITURE: Furniture[] = ["paper", "light", "screen"];

/** The wood a theme is made of, whose grain is then drawn; an imported one's is oak. None: no wood in it. */
export function woodOf(theme: ThemeFile): Wood | null {
  const t = theme.texture;
  return t?.sidebar === "wood" || t?.page === "wood" ? (t.wood ?? "oak") : null;
}

export const COLOR_KEYS: (keyof ThemeColors)[] = ["bg", "surface", "surface2", "sidebar", "sidebarInk", "ink", "muted", "line", "lineStrong", "accent", "accentInk"];
const COLOR = /^#[0-9a-f]{6}$/i;

// ---------------------------------------------------------------- colours

const channels = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16) / 255);

/** Relative luminance (WCAG). */
export function luminance(c: string): number {
  const [r, g, b] = channels(c).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Contrast ratio between two colours (WCAG), from 1 to 21. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}

/** `a` moved toward `b` by `share` (0 to 1). */
export function mix(a: string, b: string, share: number): string {
  const to = channels(b);
  return `#${channels(a)
    .map((v, i) =>
      Math.round((v * (1 - share) + to[i] * share) * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

// ---------------------------------------------------------------- composing one's bookcase

/** What the column — the bookcase's left upright — can be made of. */
export type ColumnMaterial = "oak" | "birch" | "cherry" | "walnut" | "mahogany" | "ebony" | "steel" | "alu" | "bronze" | "cream" | "kraft";
/** The leathers the back of a wooden bookcase can be lined with. */
export type Leather = "green" | "burgundy" | "navy" | "cognac" | "black";
/** Wall paints of the moment, for the back of a wooden bookcase (or one's own colour, "paint-#rrggbb"). */
export type Paint = "terracotta" | "olive" | "duck" | "sage" | "griotte";
export const PAINTS: Record<Paint, string> = { terracotta: "#b4583a", olive: "#6e6b3d", duck: "#1e5a62", sage: "#9aab8f", griotte: "#7a1f2b" };
export const PAINT_ORDER = Object.keys(PAINTS) as Paint[];
/** Wallpapers: three drawn ones, and the user's own images ("wall-own-<id>", each kept on this device; "wall-own" is the single one of the first versions). */
export const WALLPAPER_ORDER: WallpaperPattern[] = ["stripes", "floral", "leopard"];
export type Back = "same" | Leather | `paint-${string}` | `wall-${WallpaperPattern | "own"}` | `wall-own-${string}`;

/** Whether a back is one Armarius knows (a stored choice may be old or hand-edited). */
export function isBack(value: string): value is Back {
  if (value === "same" || value in LEATHERS) return true;
  const paint = /^paint-(.+)$/.exec(value)?.[1];
  if (paint) return paint in PAINTS || COLOR.test(paint);
  const wall = /^wall-(.+)$/.exec(value)?.[1];
  return !!wall && (/^own(-[a-z0-9]+)?$/.test(wall) || (WALLPAPER_ORDER as string[]).includes(wall));
}

/** A wall's colour, moved as little as needed for text to read on it (a mid tone reads in neither black nor white). */
export function wallColour(colour: string): string {
  const steps = [0, 0.08, 0.16, 0.24, 0.32, 0.4, 0.5];
  const tries = steps.flatMap((share) => [mix(colour, "#000000", share), mix(colour, "#ffffff", share)]);
  return tries.find((c) => Math.max(contrast("#000000", c), contrast("#ffffff", c)) >= 7.6) ?? mix(colour, "#000000", 0.6);
}

/** One of the user's own wallpapers, as kept on the device (wallpapers.ts). Its image may come a moment after its colour: `url` is then empty. */
export interface OwnWallpaper {
  url: string;
  /** The width of one tile, in CSS pixels. */
  width: number;
  average: string;
  /** Hung once over the whole back, not repeated. */
  cover?: boolean;
}

export const COLUMNS: Record<ColumnMaterial, { family: Furniture; base: string; grain: string; strength: number; accent: string; wire?: string }> = {
  oak: { family: "wood", base: "#d8b98d", grain: "#8a5a2c", strength: 0.6, accent: "#2f5a3a" },
  birch: { family: "wood", base: "#e6dac4", grain: "#ad946c", strength: 0.6, accent: "#4f6b4b" },
  cherry: { family: "wood", base: "#d39a72", grain: "#743617", strength: 0.7, accent: "#1f5f63" },
  walnut: { family: "wood", base: "#3a2719", grain: "#120903", strength: 0.85, accent: "#c9a15a" },
  mahogany: { family: "wood", base: "#5a2419", grain: "#1e0803", strength: 0.8, accent: "#d6b06a" },
  ebony: { family: "wood", base: "#1c1816", grain: "#000000", strength: 0.9, accent: "#e8dcc2" },
  steel: { family: "metal", base: "#34373c", grain: "#5b6068", strength: 0.42, accent: "#c27a4e", wire: "#9aa0a8" },
  alu: { family: "metal", base: "#c4c8cd", grain: "#868b92", strength: 0.42, accent: "#1f5fa8", wire: "#7d838b" },
  bronze: { family: "metal", base: "#56452f", grain: "#b0925f", strength: 0.55, accent: "#e2b46a", wire: "#c9a86c" },
  cream: { family: "paper", base: "#f3ead9", grain: "#9c855f", strength: 0.34, accent: "#8e2c2c" },
  kraft: { family: "paper", base: "#cfae84", grain: "#6d5434", strength: 0.4, accent: "#2f4a2a" },
};
export const COLUMN_ORDER = Object.keys(COLUMNS) as ColumnMaterial[];

export const LEATHERS: Record<Leather, { base: string; grain: string }> = {
  green: { base: "#1d3027", grain: "#0a140f" },
  burgundy: { base: "#3e161b", grain: "#1a0609" },
  navy: { base: "#19233a", grain: "#080d18" },
  cognac: { base: "#6e4122", grain: "#2c1508" },
  black: { base: "#181615", grain: "#000000" },
};
export const LEATHER_ORDER = Object.keys(LEATHERS) as Leather[];

/** The first colour that reads on `bg` at `min` contrast, or the one that reads best. */
function readable(bg: string, min: number, ...candidates: string[]): string {
  return candidates.find((c) => contrast(c, bg) >= min) ?? candidates.reduce((best, c) => (contrast(c, bg) > contrast(best, bg) ? c : best));
}

/** A column and a back → a whole theme: every colour follows from the two materials. */
export function composeTheme(column: ColumnMaterial, back: Back, name = `${column}:${back}`, own?: OwnWallpaper | null): ThemeFile {
  const col = COLUMNS[column];
  // what lines the back of a wooden bookcase when it is not the same wood: leather, paint, wallpaper
  const lining = col.family === "wood" && back !== "same" ? liningOf(back, own) : null;
  // the back of a bookcase is recessed, in the furniture's shade; a page of paper is not
  // (as deep as the text still reads on it)
  const shades = col.family === "paper" ? [0] : col.family === "wood" ? [0.2, 0.16, 0.12, 0.08] : [0.1];
  const backs = shades.map((share) => mix(col.base, "#000000", share));
  const bg = lining ? lining.bg : (backs.find((b) => Math.max(contrast("#000000", b), contrast("#ffffff", b)) >= 7.6) ?? backs[backs.length - 1]);
  const dark = luminance(bg) < 0.18;
  // the panels and buttons: on a lined back they are the furniture's wood, its own text on them
  const woodPanel = luminance(col.base) < 0.18 ? mix(col.base, "#ffffff", 0.08) : mix(col.base, "#ffffff", 0.45);
  const woodInk = readable(woodPanel, 7, luminance(col.base) < 0.18 ? "#f2ebe0" : "#22180e", luminance(col.base) < 0.18 ? "#ffffff" : "#000000");
  const surface = lining ? woodPanel : dark ? mix(bg, "#ffffff", 0.07) : mix(bg, "#ffffff", 0.7);
  // the text must read on the page and on the panels: on a dark page the panels are the harder
  const ink = readable(dark && !lining ? surface : bg, 7, dark ? "#f2ebe0" : "#22180e", dark ? "#ffffff" : "#000000");
  // the palest secondary text that still reads
  const muted = [0.4, 0.34, 0.28, 0.22, 0.16, 0.1].map((share) => mix(ink, bg, share)).find((c) => contrast(c, bg) >= 4.5) ?? ink;
  // the accent, the main button's colour: the one chosen for the column's material (COLUMNS), darkened
  // as little as needed to reach 3 to 1 on a light back (what a theme file must), and moved again by
  // `themeVars` to read on the back's grain and on the panels. On a back of the other light (a gold
  // meant for dark wood, on a pale paint) the plain green or gold. (Until session 61 a light back took
  // the navy whenever the column's own colour was under 3 to 1 on it: the oak's and the cherry's main
  // buttons were navy, and black, without anyone choosing it.)
  const accent = dark ? readable(bg, 3, col.accent, "#d6b06a", "#e8dcc2") : readingOn(luminance(col.accent) < 0.18 ? col.accent : "#2f5a3a", 3, bg);
  // the shelves are the column's wood: their top catches the light, their front is the column's face
  const top = luminance(col.base) < 0.18 ? 0.14 : 0.22;
  const front = luminance(col.base) < 0.18 ? 0.04 : 0.03;
  const material = col.family === "wood" ? "wood" : col.family === "metal" ? "brushed" : "paper";
  return {
    armariusTheme: 1,
    name,
    dark,
    colors: {
      bg,
      surface,
      surface2: lining ? mix(woodPanel, "#ffffff", 0.06) : dark ? mix(bg, "#ffffff", 0.11) : mix(bg, "#ffffff", 0.5),
      sidebar: col.base,
      sidebarInk: readable(col.base, 7, luminance(col.base) < 0.18 ? "#f2ebe0" : "#22180e", luminance(col.base) < 0.18 ? "#ffffff" : "#000000"),
      ink,
      muted,
      line: mix(ink, bg, 0.85),
      lineStrong: mix(ink, bg, 0.7),
      accent,
      accentInk: readable(accent, 4.5, "#ffffff", "#141210"),
      ...(lining ? { surfaceInk: woodInk } : {}),
    },
    texture: {
      sidebar: material,
      sidebarGrain: col.grain,
      sidebarStrength: col.strength,
      page: lining ? lining.page : material,
      pageGrain: lining ? lining.grain : col.grain,
      pageStrength: lining ? lining.strength : col.family === "wood" ? 0.42 : col.strength * 0.8,
      ...(col.family === "wood" ? { wood: column as Wood } : {}),
    },
    shelf: { top: mix(col.base, "#ffffff", top), front: mix(col.base, "#ffffff", front), edge: mix(col.base, "#000000", 0.4) },
    bookcase: col.family === "wood",
    furniture: col.family,
    wire: col.wire,
    ...(lining?.wallpaper ? { wallpaper: lining.wallpaper } : {}),
  };
}

/** The back's colour (for the text on it) and its texture. */
function liningOf(back: Back, own?: OwnWallpaper | null): { bg: string; page: Texture; grain: string; strength: number; wallpaper?: { url: string; width: number; cover?: boolean } } {
  if (back in LEATHERS) {
    const leather = LEATHERS[back as Leather];
    return { bg: leather.base, page: "leather", grain: leather.grain, strength: 0.7 };
  }
  const paint = /^paint-(.+)$/.exec(back)?.[1];
  if (paint) {
    const bg = wallColour(paint in PAINTS ? PAINTS[paint as Paint] : COLOR.test(paint) ? paint.toLowerCase() : PAINTS.sage);
    return { bg, page: "paint", grain: mix(bg, "#000000", 0.45), strength: 0.16 };
  }
  const wall = /^wall-(.+)$/.exec(back)?.[1];
  if (wall?.startsWith("own") && own)
    return { bg: wallColour(own.average), page: "none", grain: own.average, strength: 0, wallpaper: { url: own.url, width: own.width, ...(own.cover ? { cover: true } : {}) } };
  const pattern = (WALLPAPER_ORDER as string[]).includes(wall ?? "") ? (wall as WallpaperPattern) : "stripes";
  return { bg: WALLPAPER_GROUND[pattern], page: pattern, grain: WALLPAPER_GROUND[pattern], strength: 1 };
}

/** Whether the back is busy (a wallpaper): the text standing on it gets a soft halo (`styles/16-dialogs.css`). */
export function patterned(theme: ThemeFile): boolean {
  return !!theme.wallpaper || PATTERNS.includes(theme.texture?.page ?? "none");
}

// ---------------------------------------------------------------- the terminal, for those who code

/**
 * White and green phosphor on black: no furniture, everything in monospace (`styles/15-bookcase.css`). The main
 * text is white, the secondary text and the accent green: the colours the first, all-green
 * version took under "higher contrast", which is how the maintainer saw it and liked it.
 */
export const TERMINAL: ThemeFile = {
  armariusTheme: 1,
  name: "Terminal",
  dark: true,
  colors: {
    bg: "#050a06",
    surface: "#0a140c",
    surface2: "#0f1d12",
    sidebar: "#020503",
    sidebarInk: "#ffffff",
    ink: "#ffffff",
    muted: "#85d6a0",
    line: "#4d6e56",
    lineStrong: "#6d9c78",
    accent: "#3dff7a",
    accentInk: "#021006",
  },
  furniture: "screen",
};

// ---------------------------------------------------------------- the eight made with the app

export type BuiltInTheme = "oak" | "walnut" | "steel" | "paper" | "english" | "birch" | "cherry" | "ebony";
export const BUILT_IN_ORDER: BuiltInTheme[] = ["oak", "paper", "birch", "cherry", "walnut", "steel", "english", "ebony"];

/** Each of the eight is a column and a back. */
export const PRESETS: Record<BuiltInTheme, [ColumnMaterial, Back]> = {
  oak: ["oak", "same"],
  paper: ["cream", "same"],
  birch: ["birch", "same"],
  cherry: ["cherry", "same"],
  walnut: ["walnut", "same"],
  steel: ["steel", "same"],
  english: ["mahogany", "green"],
  ebony: ["ebony", "same"],
};

export const BUILT_IN = Object.fromEntries(BUILT_IN_ORDER.map((id) => [id, composeTheme(...PRESETS[id], id)])) as Record<BuiltInTheme, ThemeFile>;

/** What a theme must reach to be readable; checked on import. */
export const CONTRAST_CHECKS: { key: string; fg: keyof ThemeColors; bg: keyof ThemeColors; min: number }[] = [
  { key: "ink", fg: "ink", bg: "bg", min: 7 },
  { key: "inkSurface", fg: "ink", bg: "surface", min: 7 },
  { key: "muted", fg: "muted", bg: "bg", min: 4.5 },
  { key: "sidebar", fg: "sidebarInk", bg: "sidebar", min: 7 },
  { key: "accentInk", fg: "accentInk", bg: "accent", min: 4.5 },
  { key: "accent", fg: "accent", bg: "bg", min: 3 },
];

export type ThemeProblem = { kind: "format"; detail: string } | { kind: "contrast"; check: string; ratio: number; min: number };

/**
 * Reads a theme file: anything but the keys known is dropped, every colour must be "#rrggbb",
 * and the text must be readable. Returns the clean theme, or what is wrong with it.
 */
export function readThemeFile(raw: unknown): { theme: ThemeFile } | { problems: ThemeProblem[] } {
  const file = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<string, unknown>>;
  const problems: ThemeProblem[] = [];
  const version = file.armariusTheme === 1 || file.armariusTheme === 2 ? file.armariusTheme : null;
  if (!version) problems.push({ kind: "format", detail: "armariusTheme" });
  const given = (file.colors && typeof file.colors === "object" ? file.colors : {}) as Record<string, unknown>;
  const colors = {} as ThemeColors;
  for (const key of COLOR_KEYS) {
    const value = given[key];
    if (typeof value === "string" && COLOR.test(value)) colors[key] = value.toLowerCase();
    else problems.push({ kind: "format", detail: key });
  }
  if (typeof given.surfaceInk === "string" && COLOR.test(given.surfaceInk)) colors.surfaceInk = given.surfaceInk.toLowerCase();
  if (typeof given.surfaceAccent === "string" && COLOR.test(given.surfaceAccent)) colors.surfaceAccent = given.surfaceAccent.toLowerCase();
  if (!version || problems.length) return { problems };
  for (const check of CONTRAST_CHECKS) {
    const fg = check.key === "inkSurface" ? (colors.surfaceInk ?? colors.ink) : colors[check.fg]!;
    const ratio = contrast(fg, colors[check.bg]!);
    if (ratio < check.min) problems.push({ kind: "contrast", check: check.key, ratio: Math.floor(ratio * 10) / 10, min: check.min });
  }
  if (problems.length) return { problems };

  const t = (file.texture && typeof file.texture === "object" ? file.texture : {}) as Record<string, unknown>;
  const kind = (value: unknown): Texture => (TEXTURES.includes(value as Texture) ? (value as Texture) : "none");
  const grain = (value: unknown, fallback: string) => (typeof value === "string" && COLOR.test(value) ? value.toLowerCase() : fallback);
  const strength = (value: unknown) => (typeof value === "number" && Number.isFinite(value) ? Math.min(1, Math.max(0, value)) : undefined);
  const s = (file.shelf && typeof file.shelf === "object" ? file.shelf : {}) as Record<string, unknown>;
  const dark = luminance(colors.bg) < 0.2;
  // (a file of version 1 says nothing of the drawing but a dress's name: it is read as it always was)
  const own = version === 2 ? readOwn(file) : {};
  // the bright states are kept where they read
  if (own.states === "bright" && !brightReads([colors.bg, colors.surface])) delete own.states;
  const { shape: ownShape, ...written } = asWritten(own);
  const shape = { ...readShape(file.shape), ...ownShape };
  const shelf = ["top", "front", "edge"].every((k) => typeof s[k] === "string" && COLOR.test(s[k] as string))
    ? { top: (s.top as string).toLowerCase(), front: (s.front as string).toLowerCase(), edge: (s.edge as string).toLowerCase() }
    : undefined;
  return {
    theme: {
      armariusTheme: version,
      name: (typeof file.name === "string" && file.name.trim() ? file.name.trim() : "Theme").slice(0, 60),
      // what the colours say, rather than what the file says
      dark,
      colors,
      texture: {
        sidebar: kind(t.sidebar),
        sidebarGrain: grain(t.sidebarGrain, mix(colors.sidebar, dark ? "#000000" : "#5a3c1e", 0.5)),
        page: kind(t.page),
        pageGrain: grain(t.pageGrain, mix(colors.bg, dark ? "#000000" : "#5a3c1e", 0.5)),
        sidebarStrength: strength(t.sidebarStrength),
        pageStrength: strength(t.pageStrength),
      },
      shelf,
      bookcase: file.bookcase === true,
      furniture: file.bookcase === true ? "wood" : FILE_FURNITURE.find((f) => f === file.furniture),
      shape: Object.keys(shape).length ? shape : undefined,
      ...readScene(file.scene),
      ...readMarks(file.marks, version === 2 ? [colors.bg, colors.surface] : null),
      ...written,
      ...(DRESSES.includes(file.dress as Dress) ? { dress: file.dress as Dress } : {}),
      ...(PAPERS.includes(file.paper as Paper) ? { paper: file.paper as Paper } : {}),
      ...readDarkColumn(file.darkColumn),
    },
  };
}

/** A theme file's other column: two colours, left out when one cannot be read on the other. */
function readDarkColumn(value: unknown): Pick<ThemeFile, "darkColumn"> {
  const { sidebar, sidebarInk } = (value && typeof value === "object" ? value : {}) as Record<string, unknown>;
  if (typeof sidebar !== "string" || typeof sidebarInk !== "string" || !COLOR.test(sidebar) || !COLOR.test(sidebarInk) || contrast(sidebarInk, sidebar) < 7) return {};
  return { darkColumn: { sidebar: sidebar.toLowerCase(), sidebarInk: sidebarInk.toLowerCase() } };
}

/** A theme file's scene: one of those there are, in two colours ("light" may be left out). */
function readScene(raw: unknown): { scene?: Scene } {
  const given = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const colour = (value: unknown) => (typeof value === "string" && COLOR.test(value) ? value.toLowerCase() : undefined);
  const line = colour(given.line);
  if (!line || !SCENES.includes(given.kind as SceneKind)) return {};
  return { scene: { kind: given.kind as SceneKind, line, light: colour(given.light) ?? line } };
}

/** A theme file's marks, kept only as far as they are understood. A lamp must read on the page and on the panels (`grounds`; none: a file that has no lamp). */
function readMarks(raw: unknown, grounds: string[] | null): { marks?: ThemeMarks } {
  const given = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const marks: ThemeMarks = {
    ...(given.prompt === true ? { prompt: true } : {}),
    ...(typeof given.glow === "string" && COLOR.test(given.glow) ? { glow: given.glow.toLowerCase() } : {}),
    ...(grounds && typeof given.lamp === "string" && COLOR.test(given.lamp) && grounds.every((ground) => contrast(given.lamp as string, ground) >= 4.5) ? { lamp: given.lamp.toLowerCase() } : {}),
  };
  return Object.keys(marks).length ? { marks } : {};
}

/** How a theme draws the window (`dress.ts`): its dress's set, with what a file of version 2 says over it. None: the window as it is drawn plainly. */
function drawnBy(theme: ThemeFile): { drawing: Drawing; own: boolean } | null {
  const own = theme.armariusTheme === 2 ? { ...readOwn(theme), ...(theme.marks?.lamp ? { "marks.lamp": theme.marks.lamp } : {}) } : {};
  if (!theme.dress && !Object.keys(own).length) return null;
  const drawing = drawingOf(theme.dress, own);
  // (a dress brings its own states, drawn for its own dark: on another file's grounds they may not read)
  if (theme.armariusTheme === 2 && drawing.states === "bright" && !brightReads([theme.colors.bg, theme.colors.surface])) drawing.states = "usual";
  return { drawing, own: theme.armariusTheme === 2 };
}

/** The states of `states: "bright"`, as `21-neon.css` writes them: each with the ground it is written on in its own block. */
const BRIGHT = { ok: "#5fe9f8", warn: "#ffc940", error: "#ff6a5e" };
const brightReads = (grounds: string[]) => Object.values(BRIGHT).every((ink) => grounds.every((ground) => contrast(ink, ground) >= 4.5));

/** A theme as a file of version 1 says it: its colours and its materials, without the values of its drawing. */
export function inVersion1(theme: ThemeFile): ThemeFile | null {
  // (nor a dress whose own states would not read on its grounds: `drawnBy` sees to that in version 2 alone)
  const unread = theme.dress && SETS[theme.dress].states === "bright" && !brightReads([theme.colors.bg, theme.colors.surface]);
  const read = readThemeFile({ ...theme, armariusTheme: 1, ...(unread ? { dress: undefined } : {}) });
  return "theme" in read ? read.theme : null;
}

/** What <html> says of a theme's drawing, for the stylesheet: its attributes, by their names in `dataset`. */
export function drawnMarks(theme: ThemeFile | null): Record<string, string> {
  const drawn = theme && drawnBy(theme);
  return drawn ? attributesOf(drawn.drawing, theme.dress, { own: drawn.own, light: theme.furniture === "light" }) : {};
}

/** What stands over the window or over the page, said by a component: a theme's `window.bar`. */
export const barOf = (theme: ThemeFile | null | undefined): Drawing["window.bar"] => (theme && drawnBy(theme)?.drawing["window.bar"]) || "none";

/** The custom properties of a theme's drawing, over its colours as they are worn (`vars`). */
function drawnVars(theme: ThemeFile, vars: Record<string, string>): Record<string, string> {
  const drawn = drawnBy(theme);
  if (!drawn) return {};
  const numbers = numbersOf(drawn.drawing);
  if (!drawn.own) return numbers;
  const inks = [vars["--accent-ink"], "#201200", "#ffffff"];
  const inkOn = (...grounds: string[]) => inks.find((ink) => grounds.every((ground) => contrast(ink, ground) >= 4.5)) ?? readable(grounds[0], 4.5, "#201200", "#ffffff");
  // what takes something away: the console's red on the dark, the theme's own for what failed on the light
  // (it stands on a panel, which may be light on a dark page)
  const surface = vars["--surface"];
  const failed = drawn.drawing.states === "bright" ? BRIGHT.error : vars["--surface-error-ink"];
  const alarm = luminance(surface) < 0.18 && contrast("#ff6f52", surface) >= 4.5 ? "#ff6f52" : failed;
  const grounds = [vars["--bg"], surface];
  const glow = theme.marks?.glow ?? vars["--accent"];
  // the open entry's light: as strong as its words allow
  const litOn = (ground: string, ...words: string[]) => [38, 30, 22, 18, 14, 10, 6, 3].find((share) => words.every((ink) => contrast(ink, mix(ground, glow, share / 100)) >= 4.5)) ?? 0;
  const lit = Math.min(22, litOn(vars["--sidebar"], vars["--sidebar-ink"], vars["--sidebar-muted"]));
  const litPanel = litOn(surface, vars["--surface-ink"]);
  // (the amber is for the dark: on the light the lamp is the accent, unless the file says one)
  const lampOn = (...on: string[]) => [drawn.drawing["marks.lamp"], vars["--accent"], vars["--surface-accent"]].find((colour) => on.every((ground) => contrast(colour, ground) >= 4.5));
  const lamp = lampOn(...grounds) ?? lampOn(vars["--bg"]) ?? vars["--ink"];
  const panelLamp = lampOn(...grounds) ?? lampOn(surface) ?? vars["--surface-ink"];
  return {
    ...numbers,
    // (a dress's frames stand on The Grid's own black, a file's on its page)
    "--grid-ground": "var(--bg)",
    "--surface-ground": "var(--surface-page)",
    "--search-away": "var(--surface)",
    "--lamp": lamp,
    "--lamp-ink": readable(lamp, 4.5, "#201200", "#ffffff"),
    "--surface-lamp": panelLamp,
    "--surface-lamp-ink": readable(panelLamp, 4.5, "#201200", "#ffffff"),
    // (what the column opens on a slab is a panel)
    "--slab-ink": "var(--surface-ink)",
    "--slab-muted": "var(--surface-muted)",
    // the second colour as an ink, for the titles written in it: on the page, and on a panel
    "--second-ink": readingOn(glow, 4.5, vars["--bg"], ...themeGrounds(theme).page.slice(1)),
    "--surface-second-ink": readingOn(glow, 4.5, surface),
    "--alarm": alarm,
    "--alarm-ink": inkOn(alarm, failed),
    "--lit": `${lit}%`,
    "--lit-page": `${Math.min(22, litOn(vars["--bg"], vars["--ink"]), litPanel)}%`,
    "--lit-track": `${litPanel}%`,
    "--track-ground": "var(--surface-page)",
    // (a frame on the page is filled as a panel where the page's words read on it)
    "--files-ground": [vars["--ink"], vars["--muted"], vars["--accent"]].every((ink) => contrast(ink, surface) >= 4.5) ? "var(--surface)" : "var(--bg)",
    "--surface-files-ground": "var(--surface)",
    "--lit-over": `${Math.min(10, lit)}%`,
  };
}

// ---------------------------------------------------------------- textures

/** How far each material goes from its base toward its grain, when the file does not say. */
const STRENGTH: Record<Exclude<Texture, "none">, number> = { wood: 0.7, paper: 0.3, brushed: 0.4, leather: 0.6, paint: 0.16, stripes: 1, floral: 1, leopard: 1 };

/** What a word on a texture needs: 4.5 to 1 on its flat colour and on its darkest and lightest grain. */
const ON_GRAIN = 4.5;

/**
 * How strongly a material is drawn under words: as the theme asks, unless no ink at all (black nor
 * white) would read at 4.5 on its grain, the cherry's column for one. Then the grain is softened
 * just enough, rather than leave its small words unreadable.
 */
function drawnStrength(material: Exclude<Texture, "none" | WallpaperPattern>, base: string, grain: string, strength: number, page: boolean, wood?: Wood): number {
  const reads = (s: number) => {
    const grounds = [base, ...grainExtremes(material, base, grain, s, { seed: page ? 3 : 0, wood })];
    return ["#000000", "#ffffff"].some((ink) => grounds.every((g) => contrast(ink, g) >= ON_GRAIN + 0.02));
  };
  let s = strength;
  while (s > 0.05 && !reads(s)) s -= 0.02;
  return s;
}

/** A texture as a CSS background layer, or "none". The page gets less of it than the column unless told. */
export function textureImage(kind: Texture | undefined, base: string, grain: string, strength?: number, page = false, scale?: number, wood?: Wood): string {
  if (!kind || kind === "none") return "none";
  if (PATTERNS.includes(kind)) return drawWallpaper(kind as WallpaperPattern, { scale });
  const material = kind as Exclude<Texture, "none" | WallpaperPattern>;
  return drawTexture(material, base, grain, drawnStrength(material, base, grain, strength ?? (page ? STRENGTH[material] * 0.6 : STRENGTH[material]), page, wood), {
    scale,
    seed: page ? 3 : 0,
    wood,
    page,
  });
}

/** A texture's darkest and lightest grain, as `textureImage` draws it (none for a flat colour or a wallpaper). */
function grainOf(kind: Texture | undefined, base: string, grain: string, strength: number | undefined, page: boolean, wood?: Wood): string[] {
  if (!kind || kind === "none" || PATTERNS.includes(kind)) return [];
  const material = kind as Exclude<Texture, "none" | WallpaperPattern>;
  const drawn = drawnStrength(material, base, grain, strength ?? (page ? STRENGTH[material] * 0.6 : STRENGTH[material]), page, wood);
  return grainExtremes(material, base, grain, drawn, { seed: page ? 3 : 0, wood });
}

const scenes = new Map<string, Scene>();

/**
 * A theme's scene as it is drawn under words: in its own colours, unless the theme's text or its
 * secondary text would not read at 4.5 on one of them. Then the whole of it goes toward the page's
 * colour, just enough.
 */
export function drawnScene(theme: ThemeFile): Scene | null {
  if (!theme.scene) return null;
  const { bg, ink, muted } = theme.colors;
  const { kind, line, light } = theme.scene;
  const key = [kind, bg, ink, muted, line, light].join("|");
  let drawn = scenes.get(key);
  for (let share = 0; !drawn; share += 0.05) {
    const scene = { kind, line: mix(line, bg, Math.min(1, share)), light: mix(light, bg, Math.min(1, share)) };
    if (share >= 1 || sceneColours(scene, bg).every((g) => contrast(ink, g) >= ON_GRAIN && contrast(muted, g) >= ON_GRAIN)) drawn = scene;
  }
  scenes.set(key, drawn);
  return drawn;
}

/**
 * What the words of the page and of the column stand on: the flat colour, and the darkest and
 * lightest grain of the texture drawn over it. On a busy wallpaper (the user's own too) the words
 * stand on labels of its ground (`styles/16-dialogs.css`): the flat colour is what they read on.
 */
export function themeGrounds(theme: ThemeFile): { page: string[]; column: string[] } {
  const c = theme.colors;
  const t = theme.texture ?? {};
  const wood = woodOf(theme) ?? undefined;
  const scene = drawnScene(theme);
  return {
    // (a scene: every colour it is drawn in)
    page: scene ? [c.bg, ...sceneColours(scene, c.bg)] : theme.wallpaper ? [c.bg] : [c.bg, ...grainOf(t.page, c.bg, t.pageGrain ?? c.line, t.pageStrength, true, wood)],
    column: [c.sidebar, ...grainOf(t.sidebar, c.sidebar, t.sidebarGrain ?? c.line, t.sidebarStrength, false, wood)],
  };
}

/** One's own wallpaper as a background layer: its tile repeated from the top left corner, or the picture once over the whole back. */
export function ownWallpaperLayer(wallpaper: { url: string; width: number; cover?: boolean }): string {
  if (!wallpaper.url) return "none";
  return wallpaper.cover ? `url("${wallpaper.url}") center / cover no-repeat` : `url("${wallpaper.url}") 0 0 / ${wallpaper.width}px auto`;
}

/** The textures of a theme (slow to draw: a fraction of a second), apart from its colours. */
export function themeTextures(theme: ThemeFile, scale?: number): Record<string, string> {
  const c = theme.colors;
  const t = theme.texture ?? {};
  const own = woodOf(theme) ?? undefined;
  const scene = drawnScene(theme);
  const out: Record<string, string> = {
    "--sidebar-texture": textureImage(t.sidebar, c.sidebar, t.sidebarGrain ?? c.line, t.sidebarStrength, false, scale, own),
    "--bg-texture": scene
      ? sceneLayer(scene, c.bg, scale !== undefined)
      : theme.wallpaper
        ? ownWallpaperLayer(theme.wallpaper)
        : textureImage(t.page, c.bg, t.pageGrain ?? c.line, t.pageStrength, true, scale, own),
  };
  // the shelves: a plank of the column's wood (the page's when the column is not wood), grain along it
  const wood = t.sidebar === "wood" ? t.sidebarGrain : t.page === "wood" ? t.pageGrain : undefined;
  // the furniture's pieces, as images the bookcase sizes itself (`styles/15-bookcase.css`): the shelves' front and
  // top (grain along them), and the uprights' inner faces
  const metal = theme.furniture === "metal";
  if (theme.shelf && (wood || metal)) {
    const kind = wood ? "wood" : "brushed";
    const grain = wood ?? t.sidebarGrain ?? c.line;
    const strength = wood ? 0.7 : 0.42;
    const url = (layer: string) => (layer === "none" ? "none" : layer.slice(0, layer.indexOf('")') + 2));
    out["--plank"] = url(drawTexture(kind, theme.shelf.front, grain, strength, { along: "horizontal", scale, wood: own, top: wood ? theme.shelf.top : undefined }));
    // (a wooden shelf's top is in the same picture as its front: one plank)
    if (metal) out["--plank-top"] = url(drawTexture(kind, theme.shelf.top, grain, strength * 0.85, { along: "horizontal", scale, seed: 3, wood: own }));
    // (a wooden one is the column's own board: the same picture, not one more)
    out["--side"] = own && t.sidebar === "wood" ? url(out["--sidebar-texture"]) : url(drawTexture(kind, c.sidebar, grain, strength, { scale, seed: 5, wood: own }));
  }
  return out;
}

// ---------------------------------------------------------------- what <html> gets

/** The user's accent, when not the theme's own: [light, dark] value and ink (same as `styles/14-design.css`). */
export const ACCENT_VALUES: Record<string, [[string, string], [string, string]]> = {
  blue: [
    ["#1f5fa8", "#ffffff"],
    ["#82b6ee", "#0d1b2b"],
  ],
  burgundy: [
    ["#8e2c3a", "#ffffff"],
    ["#ec97a3", "#2b0f15"],
  ],
  amber: [
    ["#9a4d0e", "#ffffff"],
    ["#f2a865", "#2b1605"],
  ],
  violet: [
    ["#5d3f9e", "#ffffff"],
    ["#b7a2ec", "#1d1433"],
  ],
  teal: [
    ["#0f6f78", "#ffffff"],
    ["#6fd0d9", "#0a2427"],
  ],
  graphite: [
    ["#3d3a35", "#ffffff"],
    ["#d3cec5", "#1c1b19"],
  ],
};

/**
 * `colour` as near as it can stay to itself while reading at `min` on every one of `grounds`:
 * moved toward black on light grounds, toward white on dark ones, as little as needed.
 */
export function readingOn(colour: string, min: number, ...grounds: string[]): string {
  const pole = luminance(grounds[0]) < 0.18 ? "#ffffff" : "#000000";
  for (let share = 0; share <= 1.0001; share += 0.04) {
    const c = mix(colour, pole, Math.min(1, share));
    if (grounds.every((g) => contrast(c, g) >= min)) return c;
  }
  return pole;
}

/** `colour` moved as little as it must to read at `min` on `grounds`, and at 4.5 on `grain` too. */
function readingOnGrain(colour: string, min: number, grounds: string[], grain: string[]): string {
  const pole = luminance(grounds[0]) < 0.18 ? "#ffffff" : "#000000";
  for (let share = 0; share <= 1.0001; share += 0.04) {
    const c = mix(colour, pole, Math.min(1, share));
    if (grounds.every((g) => contrast(c, g) >= min) && grain.every((g) => contrast(c, g) >= ON_GRAIN)) return c;
  }
  return pole;
}

/** The palest secondary text that still reads at 4.5 to 1 on every one of `grounds`. */
function mutedOn(ink: string, toward: string, ...grounds: string[]): string {
  return [0.4, 0.34, 0.28, 0.22, 0.16, 0.1, 0.05].map((share) => mix(ink, toward, share)).find((m) => grounds.every((g) => contrast(m, g) >= 4.5)) ?? ink;
}

/** What says that something went well, needs a look, or failed (the stylesheet's --ok-*, --warn-*, --error-*), as they read on `ground`. */
const STATES = {
  ok: ["#0a5c42", "#8fdcbf"],
  warn: ["#8a4a00", "#f0bd78"],
  error: ["#8f2119", "#f2a59e"],
} as const;

/**
 * The states' inks and grounds made for one ground: each ink reads at 4.5 on the ground and on its
 * own tinted ground (a chosen cover, an alert), whatever the theme's colours. `prefix` names them
 * ("--" for the page, "--surface-" for the panels).
 */
function statesOn(ground: string, prefix: string, grain: string[] = []): Record<string, string> {
  const dark = luminance(ground) < 0.18;
  const out: Record<string, string> = {};
  for (const [state, [light, darkInk]] of Object.entries(STATES)) {
    const first = readingOn(dark ? darkInk : light, 4.5, ground, ...grain);
    const tint = mix(ground, first, 0.16);
    out[`${prefix}${state}-ink`] = readingOn(first, 4.5, ground, tint, ...grain);
    out[`${prefix}${state}-bg`] = tint;
  }
  return out;
}

/**
 * The inks of the panels and buttons (`styles/14-design.css`, "Panels…"): the theme's own when it has one, else
 * the page's, each made to read on the panel's two grounds. A ground and its inks go together:
 * whatever is drawn on a panel takes these. The accent is the one chosen (`chosen`), moved as little as
 * needed to read on the panels: the main button stands on the wood as a panel does
 * (`styles/04-controls.css`), filled with it.
 */
function surfaceVars(c: ThemeColors, chosen: string): Record<string, string> {
  const ink = c.surfaceInk ?? c.ink;
  const grounds = [c.surface, c.surface2];
  const accent = readingOn(chosen, 4.5, ...grounds);
  return {
    "--surface-ink": readingOn(ink, 7, ...grounds),
    "--surface-muted": mutedOn(ink, c.surface, ...grounds),
    "--surface-line": c.surfaceInk ? mix(ink, c.surface, 0.85) : c.line,
    "--surface-line-strong": c.surfaceInk ? mix(ink, c.surface, 0.7) : c.lineStrong,
    "--surface-page": c.surface,
    // (what the system draws on them, a round to choose or a list: on Grimoire's pale paper the
    // ones not chosen were filled with black, as if they were)
    "--surface-scheme": luminance(c.surface) < 0.18 ? "dark" : "light",
    "--surface-accent": accent,
    "--surface-accent-ink": readable(accent, 4.5, c.accentInk, "#ffffff", "#141210"),
    ...statesOn(c.surface, "--surface-"),
  };
}

/** The colours a theme sets (its textures: themeTextures), with the user's accent and contrast choices on top. */
export function themeVars(theme: ThemeFile, options: { accent?: string; highContrast?: boolean } = {}): Record<string, string> {
  const c = { ...theme.colors };
  const accent = options.accent ? ACCENT_VALUES[options.accent] : undefined;
  if (accent) [c.accent, c.accentInk] = accent[theme.dark ? 1 : 0];
  if (options.highContrast) {
    // each text goes all the way to black or white, by what it stands on
    const strongOn = (background: string) => (luminance(background) < 0.18 ? "#ffffff" : "#000000");
    const strong = strongOn(c.bg);
    c.ink = strong;
    c.sidebarInk = strongOn(c.sidebar);
    if (c.surfaceInk) c.surfaceInk = strongOn(c.surface);
    c.muted = mix(c.muted, strong, 0.45);
    c.line = mix(c.line, strong, 0.25);
    c.lineStrong = mix(c.lineStrong, strong, 0.35);
  }
  // the words of the page and of the column stand on a texture: they read on its flat colour, and
  // at 4.5 on its darkest and its lightest grain (`themeGrounds`)
  const grounds = themeGrounds(theme);
  const pageGrain = grounds.page.slice(1);
  const columnGrain = grounds.column.slice(1);
  c.ink = readingOnGrain(c.ink, 7, [c.bg], pageGrain);
  c.muted = readingOnGrain(c.muted, 4.5, [c.bg], pageGrain);
  c.sidebarInk = readingOnGrain(c.sidebarInk, 7, [c.sidebar], columnGrain);
  // the accent is also an ink (a link, a count, a state): it reads on the page as words must,
  // and the words on it read on it. (The panels and the main button take it as chosen, before the grain
  // moved it: on a light wood's darkest grain no colour but a near black reads at 4.5.)
  const chosenAccent = c.accent;
  c.accent = readingOnGrain(c.accent, 4.5, [c.bg], pageGrain);
  c.accentInk = readable(c.accent, 4.5, c.accentInk, "#ffffff", "#141210");
  const shelf = theme.shelf;
  // The logo stands on the column, and the accent is chosen to read on the page: gold on a dark
  // wallpaper vanishes on a column of light oak. There it is the accent when it reads, else the
  // chosen accent's value for the other light, else the plain green or gold of a composed theme.
  const sidebarAccent =
    [c.accent, ...(accent ? [accent[theme.dark ? 0 : 1][0]] : []), luminance(c.sidebar) < 0.18 ? "#d6b06a" : "#2f5a3a"].find((a) => grounds.column.every((g) => contrast(a, g) >= 4.5)) ?? c.sidebarInk;
  const sidebarSurface = mix(c.sidebar, "#ffffff", luminance(c.sidebar) < 0.18 ? 0.08 : 0.55);
  const vars: Record<string, string> = {
    "--sidebar-accent": sidebarAccent,
    "--bg": c.bg,
    "--surface": c.surface,
    "--surface-2": c.surface2,
    "--sidebar": c.sidebar,
    "--sidebar-ink": c.sidebarInk,
    // the column's small words (the counts, "Library folder watched") read on its colour as on its fields
    "--sidebar-muted": mutedOn(c.sidebarInk, c.sidebar, c.sidebar, sidebarSurface, ...columnGrain),
    "--sidebar-line": mix(c.sidebarInk, c.sidebar, 0.78),
    "--sidebar-surface": sidebarSurface,
    "--sidebar-surface-2": mix(c.sidebar, "#ffffff", luminance(c.sidebar) < 0.18 ? 0.12 : 0.4),
    "--ink": c.ink,
    "--muted": c.muted,
    "--line": c.line,
    "--line-strong": c.lineStrong,
    "--accent": c.accent,
    "--accent-ink": c.accentInk,
    ...statesOn(c.bg, "--", pageGrain),
    ...surfaceVars(c, (accent ? undefined : c.surfaceAccent) ?? chosenAccent),
    ...(shelf ? { "--shelf-top": shelf.top, "--shelf-front": shelf.front, "--shelf-edge": shelf.edge } : {}),
    "--upright-front": mix(c.sidebar, "#000000", 0.08),
    ...(theme.wire ? { "--wire": theme.wire } : {}),
    ...(theme.marks?.glow ? { "--glow": theme.marks.glow } : {}),
    ...shapeVars(theme.shape),
  };
  return { ...vars, ...drawnVars(theme, vars) };
}
