// "My setup": the window's look and layout in one file, to bring back here or on another computer
// (session C13 of docs/AUDIT.md; Settings › Look, `components/MySetup.tsx`). It holds every setting
// of `windowSettings.ts`, the themes the user imported and their wallpapers, images included.
// Nothing of the library is in it, nor any key, address or account.
//
// Brought back, each thing is read as if it came from anyone: a setting by its description, a theme
// as an imported one, a wallpaper's image only when it is one. What this version does not
// understand is left out, and said; what the device had already is not kept twice.

import { addCustomTheme, storedCustomThemes } from "./customThemes";
import { applyDesign, storedDesign } from "./design";
import { applyTheme } from "./theme";
import { readThemeFile } from "./themes";
import { SETTING_NAMES, keepSettings, understood, windowSetting, windowSettings, type WindowSettings } from "./windowSettings";
import { COLOUR, LEGACY_ID, blobOfDataUrl, keepWallpaper, keptWallpapers, wallpaperImage, type KeptWallpaper } from "./wallpapers";

/** The file: 1 is its format; what a later version adds is one key more. */
export interface SetupFile {
  armariusSetup: 1;
  settings: Record<string, unknown>;
  themes: { id: string; file: unknown }[];
  wallpapers: (KeptWallpaper & { image: string })[];
}

/** No setup is larger: each wallpaper is one tile, a few hundred kB. */
export const LARGEST = 100_000_000;

const dataUrl = (image: Blob) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(image);
  });

/** The setup as it is now, as the file's text. */
export async function setupText(): Promise<string> {
  const wallpapers: SetupFile["wallpapers"] = [];
  for (const about of keptWallpapers()) {
    const image = await wallpaperImage(about.id);
    if (image) wallpapers.push({ ...about, image: await dataUrl(image) });
  }
  const file: SetupFile = { armariusSetup: 1, settings: { ...windowSettings() }, themes: storedCustomThemes(), wallpapers };
  return JSON.stringify(file, null, 1);
}

const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === "object" && !Array.isArray(value);

/** A file's text read as a setup, or nothing when it is not one. */
export function readSetup(text: string): SetupFile | null {
  let raw: unknown;
  try {
    raw = JSON.parse(text.replace(/^\uFEFF/, ""));
  } catch {
    return null;
  }
  if (!isObject(raw) || raw.armariusSetup !== 1 || !isObject(raw.settings)) return null;
  const list = <T>(value: unknown) => (Array.isArray(value) ? value.filter(isObject) : []) as T[];
  return { armariusSetup: 1, settings: raw.settings, themes: list(raw.themes), wallpapers: list(raw.wallpapers) };
}

/** Keeps these settings and shows them at once: for whoever changes them from elsewhere than their own buttons. */
export function wearSettings(values: Partial<WindowSettings>): void {
  keepSettings(values);
  applyTheme(windowSetting("theme"));
  applyDesign(storedDesign());
}

/** The file's themes kept here, each under the name it has here. Those that are no theme are counted. */
function bringThemes(themes: SetupFile["themes"]): { names: Map<string, string>; left: number } {
  const names = new Map<string, string>();
  let left = 0;
  for (const { id, file } of themes) {
    const read = readThemeFile(file);
    if (typeof id !== "string" || !("theme" in read)) {
      left++;
      continue;
    }
    const same = JSON.stringify(read.theme);
    names.set(id, storedCustomThemes().find((t) => JSON.stringify(t.file) === same)?.id ?? addCustomTheme(read.theme));
  }
  return { names, left };
}

const IMAGE = /^data:image\/(png|jpeg|webp|avif);base64,/;

/** The file's wallpapers kept here, each under the name it has here. Those that could not be are counted. */
async function bringWallpapers(wallpapers: SetupFile["wallpapers"]): Promise<{ names: Map<string, string>; left: number }> {
  const names = new Map<string, string>();
  let left = 0;
  for (const { id, name, width, average, cover, image } of wallpapers) {
    let kept: KeptWallpaper | null = null;
    if (typeof id === "string" && typeof width === "number" && width >= 0 && COLOUR.test(String(average)) && IMAGE.test(String(image))) {
      try {
        const blob = blobOfDataUrl(image);
        const about = { name: typeof name === "string" ? name.slice(0, 80) : "", width, average, ...(cover === true ? { cover: true } : {}) };
        kept = (await alreadyHere(about, blob)) ?? (await keepWallpaper(blob, about));
      } catch {
        // an image cut short: left out
      }
    }
    if (kept) names.set(id, kept.id);
    else left++;
  }
  return { names, left };
}

/** The wallpaper kept here with the same image, if there is one. */
async function alreadyHere(about: Omit<KeptWallpaper, "id">, image: Blob): Promise<KeptWallpaper | null> {
  const wanted = await dataUrl(image);
  for (const w of keptWallpapers()) {
    if (w.width !== about.width || !!w.cover !== !!about.cover) continue;
    const here = await wallpaperImage(w.id);
    if (here && here.size === image.size && (await dataUrl(here)) === wanted) return w;
  }
  return null;
}

/** The theme a setup names, under the names its themes and wallpapers have here. */
function renamed(theme: unknown, themes: Map<string, string>, wallpapers: Map<string, string>): unknown {
  if (typeof theme !== "string") return theme;
  if (theme.startsWith("custom:")) {
    const here = themes.get(theme.slice("custom:".length));
    return here && `custom:${here}`;
  }
  const own = /^(compose:[a-z]+:wall-own)(?:-([a-z0-9]+))?$/.exec(theme);
  if (!own) return theme;
  const here = wallpapers.get(own[2] ?? LEGACY_ID);
  return here ? `${own[1]}-${here}` : theme;
}

/**
 * Brings a setup back: its themes and wallpapers are kept beside those here, its settings take the
 * place of these, at once. A setting the file does not name stays as it is. Answers the settings
 * there were before, and how many things of the file this version left out.
 */
export async function bringSetup(setup: SetupFile): Promise<{ before: WindowSettings; left: number }> {
  const before = windowSettings();
  const themes = bringThemes(setup.themes);
  const wallpapers = await bringWallpapers(setup.wallpapers);
  let left = themes.left + wallpapers.left;
  const given: Record<string, unknown> = { ...setup.settings };
  if ("theme" in given) given.theme = renamed(given.theme, themes.names, wallpapers.names);
  const values: Record<string, unknown> = {};
  for (const [name, raw] of Object.entries(given)) {
    const value = (SETTING_NAMES as string[]).includes(name) ? understood(name as keyof WindowSettings, raw) : undefined;
    if (value === undefined) left++;
    else values[name] = value;
  }
  wearSettings(values as Partial<WindowSettings>);
  return { before, left };
}
