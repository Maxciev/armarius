// The themes the user imported, kept on this device: a list of theme files (`themes.ts` reads and
// checks each), beside the choice of the one worn, which `windowSettings.ts` keeps.

import { useSyncExternalStore } from "react";
import { readThemeFile, type ThemeFile } from "./themes";

export const CUSTOM_THEMES_KEY = "armarius.customThemes";

/** A theme the user imported, kept on this device. */
export interface CustomTheme {
  id: string;
  file: ThemeFile;
}

/** The list read last, and the text it was read from. */
let last: { text: string; themes: CustomTheme[] } = { text: "[]", themes: [] };

/** The user's themes (the same list until it changes). */
export function storedCustomThemes(): CustomTheme[] {
  try {
    const text = localStorage.getItem(CUSTOM_THEMES_KEY) ?? "[]";
    if (text !== last.text) last = { text, themes: readList(JSON.parse(text)) };
    return last.themes;
  } catch {
    return [];
  }
}

function readList(raw: unknown): CustomTheme[] {
  if (!Array.isArray(raw)) return [];
  // read again on every start: a file changed by hand is checked like a new one
  return raw.flatMap((entry) => {
    const read = entry && typeof entry.id === "string" ? readThemeFile(entry.file) : null;
    return read && "theme" in read ? [{ id: entry.id as string, file: read.theme }] : [];
  });
}

const watchers = new Set<() => void>();
const watch = (tell: () => void) => {
  watchers.add(tell);
  return () => void watchers.delete(tell);
};

/** The user's themes, drawn again when one is kept or taken away from anywhere (the connector keeps some). */
export const useCustomThemes = (): CustomTheme[] => useSyncExternalStore(watch, storedCustomThemes);

/** What a later Armarius kept here, of a version of the format this one does not read: not shown, and not lost. */
function ofLater(): unknown[] {
  const raw: unknown = JSON.parse(localStorage.getItem(CUSTOM_THEMES_KEY) ?? "[]");
  if (!Array.isArray(raw)) return [];
  return raw.filter((entry) => typeof entry?.id === "string" && typeof entry.file?.armariusTheme === "number" && entry.file.armariusTheme > 2);
}

function saveCustomThemes(themes: CustomTheme[]) {
  let later: unknown[] = [];
  try {
    later = ofLater();
  } catch {
    // (not a list that reads: written anew)
  }
  try {
    localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify([...themes, ...later]));
  } catch {
    // kept until the window closes
  }
  watchers.forEach((tell) => tell());
}

/** Keeps an imported theme (already read by readThemeFile) and returns its id. */
export function addCustomTheme(file: ThemeFile): string {
  const kept = storedCustomThemes();
  const made = `${
    file.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 30) || "theme"
  }-${Date.now().toString(36)}`;
  // (a setup brings several at once: two of one name, in one millisecond, are still two)
  let id = made;
  for (let n = 2; kept.some((t) => t.id === id); n++) id = `${made}-${n}`;
  saveCustomThemes([...kept, { id, file }]);
  return id;
}

export function removeCustomTheme(id: string) {
  saveCustomThemes(storedCustomThemes().filter((t) => t.id !== id));
}
