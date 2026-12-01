// The theme: light or dark (the system's choice by default, or the user's own on this device),
// or one of Armarius's themes, or one the user imported. A theme from themes.ts paints its
// colours and textures over the light or dark base it belongs to.

import { woodGrainReady } from "./textures";
import { BUILT_IN, BUILT_IN_ORDER, COLUMNS, TERMINAL, composeTheme, isBack, patterned, type OwnWallpaper, readThemeFile, themeTextures, themeVars, type Back, type BuiltInTheme, type ColumnMaterial, type ThemeFile } from "./themes";

/** Plain light or dark, a ready-made theme, a bookcase composed in Design ("compose:oak:green"), or an imported one. */
export type Theme = "system" | "light" | "dark" | "terminal" | BuiltInTheme | `compose:${string}` | `custom:${string}`;

const KEY = "armarius.theme";
const WALLPAPER_KEY = "armarius.wallpaper";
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
  const id = `${file.name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 30) || "theme"}-${Date.now().toString(36)}`;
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
  if (back === "wall-own" && !storedWallpaper()) return [column as ColumnMaterial, "same"];
  return [column as ColumnMaterial, back];
}

export function storedTheme(): Theme {
  try {
    const value = localStorage.getItem(KEY);
    if (value === "light" || value === "dark" || value === "terminal") return value;
    if (value && isBuiltIn(value)) return value;
    if (value && composition(value as Theme)) return value as Theme;
    if (value?.startsWith("custom:") && storedCustomThemes().some((t) => `custom:${t.id}` === value)) return value as Theme;
    return "system";
  } catch {
    return "system";
  }
}

/** The theme file a choice stands for (none for the plain light, dark and system's). */
export function themeFile(theme: Theme): ThemeFile | null {
  if (theme === "terminal") return TERMINAL;
  if (isBuiltIn(theme)) return BUILT_IN[theme];
  const composed = composition(theme);
  if (composed) return composeTheme(composed[0], composed[1], `${composed[0]}:${composed[1]}`, storedWallpaper());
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

// what is painted now: the theme, and the design choices a theme must follow (accent, contrast)
let shownTheme: Theme = "system";
let shownOptions: { accent?: string; highContrast?: boolean } = {};
let painted: string[] = [];
let painting = 0;

function paint() {
  const root = document.documentElement;
  for (const name of painted) root.style.removeProperty(name);
  painted = [];
  const turn = ++painting;
  const file = themeFile(shownTheme);
  if (!file) {
    delete root.dataset.skin;
    delete root.dataset.furniture;
    delete root.dataset.back;
    if (shownTheme === "system") delete root.dataset.theme;
    else root.dataset.theme = shownTheme === "dark" ? "dark" : "light";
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
  // the materials take a moment to draw: the colours show at once, the textures right after
  void woodGrainReady().then(() => {
    if (turn === painting) set(themeTextures(file));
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

// ---------------------------------------------------------------- one's own wallpaper

/** The wallpaper the user imported, kept on this device (one at a time). */
export function storedWallpaper(): OwnWallpaper | null {
  try {
    const raw = JSON.parse(localStorage.getItem(WALLPAPER_KEY) ?? "null");
    return raw && typeof raw.url === "string" && raw.url.startsWith("data:image/") && typeof raw.width === "number" && /^#[0-9a-f]{6}$/.test(raw.average) ? raw : null;
  } catch {
    return null;
  }
}

/**
 * Reads an image as a wallpaper: brought down to at most 900 pixels a side (shown at half that,
 * sharp on a high-density screen), kept as JPEG, with its average colour for the text on it.
 * Returns null when it is not an image the webview can read.
 */
export async function importWallpaper(file: File): Promise<OwnWallpaper | null> {
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    await new Promise<void>((resolve, reject) => {
      image.onload = () => resolve();
      image.onerror = () => reject(new Error("not an image"));
      image.src = url;
    });
    const fit = Math.min(1, 900 / Math.max(image.naturalWidth, image.naturalHeight));
    const width = Math.max(1, Math.round(image.naturalWidth * fit));
    const height = Math.max(1, Math.round(image.naturalHeight * fit));
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    if (!context) return null;
    context.drawImage(image, 0, 0, width, height);
    // its average colour: the whole picture drawn into one pixel
    const one = document.createElement("canvas");
    one.width = one.height = 1;
    const dot = one.getContext("2d");
    dot?.drawImage(canvas, 0, 0, 1, 1);
    const [r, g, b] = dot ? Array.from(dot.getImageData(0, 0, 1, 1).data) : [128, 128, 128];
    const average = `#${[r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
    const wallpaper: OwnWallpaper = { url: canvas.toDataURL("image/jpeg", 0.85), width: Math.round(width / 2), average };
    localStorage.setItem(WALLPAPER_KEY, JSON.stringify(wallpaper));
    return wallpaper;
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(url);
  }
}
