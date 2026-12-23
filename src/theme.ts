// The theme: light or dark (the system's choice by default, or the user's own on this device),
// or one of Armarius's themes, or one the user imported. A theme from themes.ts paints its
// colours and textures over the light or dark base it belongs to.

import { releaseTextures, woodGrainReady } from "./textures";
import { ATTRIBUTES } from "./dress";
import {
  BUILT_IN,
  BUILT_IN_ORDER,
  COLUMNS,
  TERMINAL,
  barOf,
  composeTheme,
  drawnMarks,
  facesOf,
  isBack,
  patterned,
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
import { storedCustomThemes } from "./customThemes";
import { keepSettings, windowSetting } from "./windowSettings";

/** Plain light or dark, the terminal, one of the four of `readyMade/`, a ready-made bookcase, a bookcase composed in Design ("compose:oak:green"), or an imported one. */
export type Theme = "system" | "light" | "dark" | "terminal" | ReadyMade | BuiltInTheme | `compose:${string}` | `custom:${string}`;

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

export const storedTheme = (): Theme => windowSetting("theme");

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

/** Whether the user has the column dark, in a theme that has it both ways (`darkColumn`). */
const columnDark = (): boolean => windowSetting("darkColumn");

const watchers = new Set<() => void>();
/** What the column's button shows: "light" or "dark", or nothing where the theme has one column alone. */
export const columnShown = (): "light" | "dark" | null => (fileOf(shownTheme)?.darkColumn ? (columnDark() ? "dark" : "light") : null);
export function watchColumn(watch: () => void): () => void {
  watchers.add(watch);
  return () => void watchers.delete(watch);
}
/** The column from one to the other, kept on this device. */
export function turnColumn() {
  keepSettings({ darkColumn: !columnDark() });
  void paint();
}

// what is painted now: the theme, and the design choices a theme must follow (accent, contrast)
let shownTheme: Theme = "system";
let shownOptions: { accent?: string; highContrast?: boolean; tried?: boolean } = {};
let painted: string[] = [];
let painting = 0;

// the reading typefaces a theme writes its titles in, among those shipped: their rules are added
// when such a theme is first shown, and the browser reads the files its letters need
const facesHere = new Set<string>();
async function bringFaces(file: ThemeFile) {
  const missing = facesOf(file).filter((family) => !facesHere.has(family));
  if (!missing.length) return;
  for (const family of missing) facesHere.add(family);
  await Promise.all([import("./readingPage"), import("./displayFonts")]).then(
    ([{ fontFaces }, { displayFaces }]) => {
      const style = document.createElement("style");
      style.textContent = [fontFaces(undefined, missing), displayFaces(missing)].join("\n");
      document.head.append(style);
    },
    // (the titles keep the next typeface of their list; asked for again at the next theme)
    () => missing.forEach((family) => facesHere.delete(family)),
  );
}

const MARKS = ["scene", "prompt", "glow", ...ATTRIBUTES];
/** What the stylesheet draws for a theme's scene, marks (`styles/19-themes.css`) and drawing (`styles/20-grid.css`), by name on <html>. */
function markRoot(root: HTMLElement, file: ThemeFile | null) {
  const marks: Partial<Record<string, string>> = { ...drawnMarks(file), scene: file?.scene?.kind, prompt: file?.marks?.prompt ? "on" : undefined, glow: file?.marks?.glow ? "on" : undefined };
  for (const name of MARKS) {
    const value = marks[name];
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

/** The theme tried on, and who draws the page that shows a trial (`components/Trial.tsx`), a theme's or a layout's: see `tryOn`, and `tryLayout` in `design.ts`. */
let tried: ThemeFile | null = null;
const trialWatchers = new Set<() => void>();
export const themeTried = (): ThemeFile | null => tried;
export function watchTrial(watch: () => void): () => void {
  trialWatchers.add(watch);
  return () => void trialWatchers.delete(watch);
}
export const tellTrial = () => trialWatchers.forEach((watch) => watch());

/**
 * A theme worn as a trial (null: no longer): painted over the one chosen, in its own accent, and
 * written nowhere, neither the choice nor the frame the next opening begins with. What is chosen
 * meanwhile (the system's shade, a setting) is painted once the trial is over. Settled once its
 * materials and its typefaces have come.
 */
export function tryOn(file: ThemeFile | null): Promise<void> {
  tried = file;
  tellTrial();
  return paint();
}

/** The theme's file as it is painted now. */
const paintedFile = (): ThemeFile | null => tried ?? themeFile(shownTheme);

/** Paints the theme; settled once its textures and its typefaces are there. */
async function paint(): Promise<void> {
  const root = document.documentElement;
  for (const name of painted) root.style.removeProperty(name);
  painted = [];
  const turn = ++painting;
  const file = paintedFile();
  markRoot(root, file);
  watchers.forEach((watch) => watch());
  // (the day and the version, which such a drawing writes over a page's title)
  if (barOf(file) === "stamp") void import("./stamp").then((m) => m.keepStamp());
  if (!file) {
    wear({});
    delete root.dataset.skin;
    delete root.dataset.furniture;
    delete root.dataset.back;
    if (shownTheme === "system") delete root.dataset.theme;
    else root.dataset.theme = shownTheme === "dark" ? "dark" : "light";
    if (!shownOptions.tried) keepFrame(frameShown(shownTheme === "system"));
    return;
  }
  root.dataset.theme = file.dark ? "dark" : "light";
  root.dataset.skin = tried ? "trial" : shownTheme;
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
  set(themeVars(file, tried ? { highContrast: shownOptions.highContrast } : shownOptions));
  // (its colours, for the next opening: see `frame.ts`)
  if (!tried && !shownOptions.tried) keepFrame(frameShown(false));
  // the materials take a moment to draw, one's own wallpaper a moment to read: the colours show
  // at once, the textures right after (the theme is read again: the wallpaper's image is there now)
  const wood = woodOf(file);
  const faces = bringFaces(file);
  await Promise.all([wood ? woodGrainReady(wood) : null, file.wallpaper ? wallpapersReady() : null]);
  if (turn !== painting) return;
  const textures = themeTextures(paintedFile() ?? file);
  set(textures);
  wear(textures);
  await faces;
}

/** The user's accent and contrast, which a theme's own colours give way to (see design.ts); `tried`: a trial's, not kept for the next opening. */
export function themeOptions(options: { accent?: string; highContrast?: boolean; tried?: boolean }) {
  shownOptions = options;
  void paint();
}

/** Shows the theme and remembers it ("system" forgets the user's choice). */
export function applyTheme(theme: Theme) {
  shownTheme = theme;
  void paint();
  keepSettings({ theme });
}
