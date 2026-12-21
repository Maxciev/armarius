// The theme: light or dark (the system's choice by default, or the user's own on this device),
// or one of Armarius's themes, or one the user imported. A theme from themes.ts paints its
// colours and textures over the light or dark base it belongs to.

import { releaseTextures, woodGrainReady } from "./textures";
import {
  BUILT_IN,
  BUILT_IN_ORDER,
  COLUMNS,
  TERMINAL,
  composeTheme,
  facesOf,
  isBack,
  patterned,
  readThemeFile,
  themeTextures,
  themeVars,
  woodOf,
  type Back,
  type BuiltInTheme,
  type ColumnMaterial,
  type ThemeFile,
} from "./themes";
import { wallpaperOfBack, wallpapersReady } from "./wallpapers";
import { frameShown, keepFrame } from "./frame";
import { isReadyMade, readyMade, type ReadyMade } from "./readyMade";

/** Plain light or dark, the terminal, one of the four of `readyMade/`, a ready-made bookcase, a bookcase composed in Design ("compose:oak:green"), or an imported one. */
export type Theme = "system" | "light" | "dark" | "terminal" | ReadyMade | BuiltInTheme | `compose:${string}` | `custom:${string}`;

const KEY = "armarius.theme";
const CUSTOM_KEY = "armarius.customThemes";

/** A theme the user imported, kept on this device. */
export interface CustomTheme {
  id: string;
  file: ThemeFile;
}

export function storedCustomThemes(): CustomTheme[] {
  try {
    const raw = JSON.parse(localStorage.getItem(CUSTOM_KEY) ?? "[]");
    if (!Array.isArray(raw)) return [];
    // read again on every start: a file changed by hand is checked like a new one
    return raw.flatMap((entry) => {
      const read = entry && typeof entry.id === "string" ? readThemeFile(entry.file) : null;
      return read && "theme" in read ? [{ id: entry.id as string, file: read.theme }] : [];
    });
  } catch {
    return [];
  }
}

function saveCustomThemes(themes: CustomTheme[]) {
  try {
    localStorage.setItem(CUSTOM_KEY, JSON.stringify(themes));
  } catch {
    // kept until the window closes
  }
}

/** Keeps an imported theme (already read by readThemeFile) and returns its id. */
export function addCustomTheme(file: ThemeFile): string {
  const id = `${
    file.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 30) || "theme"
  }-${Date.now().toString(36)}`;
  saveCustomThemes([...storedCustomThemes(), { id, file }]);
  return id;
}

export function removeCustomTheme(id: string) {
  saveCustomThemes(storedCustomThemes().filter((t) => t.id !== id));
}

const isBuiltIn = (value: string): value is BuiltInTheme => (BUILT_IN_ORDER as string[]).includes(value);

/** A composed bookcase's column and back, when the choice is one ("compose:column:back"). */
export function composition(theme: Theme): [ColumnMaterial, Back] | null {
  const [kind, column, back] = theme.split(":");
  if (kind !== "compose" || !(column in COLUMNS)) return null;
  const wood = COLUMNS[column as ColumnMaterial].family === "wood";
  if (!wood || !back || !isBack(back)) return [column as ColumnMaterial, "same"];
  // one's own wallpaper only while it is kept
  if (back.startsWith("wall-own") && !wallpaperOfBack(back)) return [column as ColumnMaterial, "same"];
  return [column as ColumnMaterial, back];
}

export function storedTheme(): Theme {
  try {
    const value = localStorage.getItem(KEY);
    if (value === "light" || value === "dark" || value === "terminal") return value;
    if (value && (isBuiltIn(value) || isReadyMade(value))) return value;
    if (value && composition(value as Theme)) return value as Theme;
    if (value?.startsWith("custom:") && storedCustomThemes().some((t) => `custom:${t.id}` === value)) return value as Theme;
    return "system";
  } catch {
    return "system";
  }
}

/** The theme file a choice stands for (none for the plain light, dark and system's), its column as the user has it. */
export function themeFile(theme: Theme): ThemeFile | null {
  const file = fileOf(theme);
  return file?.darkColumn && columnDark() ? { ...file, colors: { ...file.colors, ...file.darkColumn } } : file;
}

function fileOf(theme: Theme): ThemeFile | null {
  if (theme === "terminal") return TERMINAL;
  if (isReadyMade(theme)) return readyMade(theme);
  if (isBuiltIn(theme)) return BUILT_IN[theme];
  const composed = composition(theme);
  if (composed) return composeTheme(composed[0], composed[1], `${composed[0]}:${composed[1]}`, wallpaperOfBack(composed[1]));
  if (theme.startsWith("custom:")) return storedCustomThemes().find((t) => `custom:${t.id}` === theme)?.file ?? null;
  return null;
}

/** What the system asks for. */
export function systemIsDark(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/** The theme actually shown, light or dark. */
export function effectiveTheme(theme: Theme): "light" | "dark" {
  const file = themeFile(theme);
  if (file) return file.dark ? "dark" : "light";
  return theme === "system" ? (systemIsDark() ? "dark" : "light") : theme === "dark" ? "dark" : "light";
}

/** Light and dark of one look: the button at the column's foot goes from one to the other. */
const PAIRS: Partial<Record<Theme, Theme>> = { light: "dark", dark: "light", terminal: "printout", printout: "terminal" };
/** The theme shown, in its other shade (none where a look has one alone). Following the system: the one the system does not show. */
export const otherShade = (theme: Theme): Theme | null => PAIRS[theme === "system" ? effectiveTheme(theme) : theme] ?? null;

const COLUMN_KEY = "armarius.darkColumn";
let darkColumn: boolean | null = null;
/** Whether the user has the column dark, in a theme that has it both ways (`darkColumn`). */
function columnDark(): boolean {
  if (darkColumn === null) {
    try {
      darkColumn = localStorage.getItem(COLUMN_KEY) === "on";
    } catch {
      darkColumn = false;
    }
  }
  return darkColumn;
}

const watchers = new Set<() => void>();
/** What the column's button shows: "light" or "dark", or nothing where the theme has one column alone. */
export const columnShown = (): "light" | "dark" | null => (fileOf(shownTheme)?.darkColumn ? (columnDark() ? "dark" : "light") : null);
export function watchColumn(watch: () => void): () => void {
  watchers.add(watch);
  return () => void watchers.delete(watch);
}
/** The column from one to the other, kept on this device. */
export function turnColumn() {
  darkColumn = !columnDark();
  try {
    if (darkColumn) localStorage.setItem(COLUMN_KEY, "on");
    else localStorage.removeItem(COLUMN_KEY);
  } catch {
    // the choice simply lasts until the window closes
  }
  paint();
}

// what is painted now: the theme, and the design choices a theme must follow (accent, contrast)
let shownTheme: Theme = "system";
let shownOptions: { accent?: string; highContrast?: boolean } = {};
let painted: string[] = [];
let painting = 0;

// the reading typefaces a theme writes its titles in, among those shipped: their rules are added
// when such a theme is first shown, and the browser reads the files its letters need
const facesHere = new Set<string>();
function bringFaces(file: ThemeFile) {
  const missing = facesOf(file).filter((family) => !facesHere.has(family));
  if (!missing.length) return;
  for (const family of missing) facesHere.add(family);
  void Promise.all([import("./readingPage"), import("./displayFonts")]).then(
    ([{ fontFaces }, { displayFaces }]) => {
      const style = document.createElement("style");
      style.textContent = [fontFaces(undefined, missing), displayFaces(missing)].join("\n");
      document.head.append(style);
    },
    // (the titles keep the next typeface of their list; asked for again at the next theme)
    () => missing.forEach((family) => facesHere.delete(family)),
  );
}

/** What the stylesheet draws for a theme's scene, marks (`styles/19-themes.css`) and dress (`styles/20-grid.css`), by name on <html>. */
function markRoot(root: HTMLElement, file: ThemeFile | null) {
  const marks = { scene: file?.scene?.kind, prompt: file?.marks?.prompt ? "on" : undefined, glow: file?.marks?.glow ? "on" : undefined, dress: file?.dress };
  for (const [name, value] of Object.entries(marks)) {
    if (value) root.dataset[name] = value;
    else delete root.dataset[name];
  }
}

/** The textures the window wears; those of the theme before are let go a moment after it is left (its last frame drawn). */
let worn: string[] = [];
let releasing: ReturnType<typeof setTimeout> | undefined;
function wear(textures: Record<string, string>) {
  worn = Object.values(textures);
  clearTimeout(releasing);
  releasing = setTimeout(() => releaseTextures(worn), 1000);
}

function paint() {
  const root = document.documentElement;
  for (const name of painted) root.style.removeProperty(name);
  painted = [];
  const turn = ++painting;
  const file = themeFile(shownTheme);
  markRoot(root, file);
  watchers.forEach((watch) => watch());
  // (the day and the version, which this dress writes over a page's title)
  if (file?.dress === "street") void import("./stamp").then((m) => m.keepStamp());
  if (file) bringFaces(file);
  if (!file) {
    wear({});
    delete root.dataset.skin;
    delete root.dataset.furniture;
    delete root.dataset.back;
    if (shownTheme === "system") delete root.dataset.theme;
    else root.dataset.theme = shownTheme === "dark" ? "dark" : "light";
    keepFrame(frameShown(shownTheme === "system"));
    return;
  }
  root.dataset.theme = file.dark ? "dark" : "light";
  root.dataset.skin = shownTheme;
  if (file.furniture) root.dataset.furniture = file.furniture;
  else delete root.dataset.furniture;
  if (patterned(file)) root.dataset.back = "pattern";
  else delete root.dataset.back;
  const set = (vars: Record<string, string>) => {
    for (const [name, value] of Object.entries(vars)) {
      root.style.setProperty(name, value);
      painted.push(name);
    }
  };
  set(themeVars(file, shownOptions));
  // (its colours, for the next opening: see `frame.ts`)
  keepFrame(frameShown(false));
  // the materials take a moment to draw, one's own wallpaper a moment to read: the colours show
  // at once, the textures right after (the theme is read again: the wallpaper's image is there now)
  const wood = woodOf(file);
  void Promise.all([wood ? woodGrainReady(wood) : null, file.wallpaper ? wallpapersReady() : null]).then(() => {
    if (turn !== painting) return;
    const textures = themeTextures(themeFile(shownTheme) ?? file);
    set(textures);
    wear(textures);
  });
}

/** The user's accent and contrast, which a theme's own colours give way to (see design.ts). */
export function themeOptions(options: { accent?: string; highContrast?: boolean }) {
  shownOptions = options;
  paint();
}

/** Shows the theme and remembers it ("system" forgets the user's choice). */
export function applyTheme(theme: Theme) {
  shownTheme = theme;
  paint();
  try {
    if (theme === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, theme);
  } catch {
    // the choice simply lasts until the window closes
  }
}
