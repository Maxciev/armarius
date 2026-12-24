// The themes the user imported, kept on this device: a list of theme files (`themes.ts` reads and
// checks each), beside the choice of the one worn, which `windowSettings.ts` keeps.

import { useSyncExternalStore } from "react";
import { inVersion1, readThemeFile, type ThemeFile } from "./themes";

/**
 * Every theme, whole, whatever the version of its file: the list this Armarius reads. An older one (up
 * to 0.9.3) does not know this key, and so leaves it alone.
 */
export const WHOLE_THEMES_KEY = "armarius.customThemes.later";
/**
 * What an older Armarius reads, and writes back with only what it understands: a copy, under the same
 * ids, each theme in a file of version 1. What it spoils there costs nothing here.
 */
export const COPIES_KEY = "armarius.customThemes";

/** A theme the user imported, kept on this device. */
export interface CustomTheme {
  id: string;
  file: ThemeFile;
}

/** A theme as it is kept. */
interface Entry {
  id: string;
  /** Its file, as it was written: what this version does not understand of it is kept too. */
  file: unknown;
  /** What is shown of it. Nothing: a file of a later version, without a copy that reads. */
  theme: ThemeFile | null;
}

/** The files of a list, by their ids. */
function filesOf(list: unknown): Map<string, unknown> {
  const files = new Map<string, unknown>();
  for (const entry of Array.isArray(list) ? list : []) if (typeof entry?.id === "string" && !files.has(entry.id)) files.set(entry.id, entry.file);
  return files;
}
const versionOf = (file: unknown): number => {
  const version = (file as { armariusTheme?: unknown } | null | undefined)?.armariusTheme;
  return typeof version === "number" ? version : 0;
};
const themeOf = (file: unknown): ThemeFile | null => {
  const read = readThemeFile(file);
  return "theme" in read ? read.theme : null;
};

function textAt(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function parsedAt(key: string): unknown {
  try {
    return JSON.parse(textAt(key) ?? "null");
  } catch {
    return null; // (not a list that reads: written anew)
  }
}

/** The text the user's themes are read from: another one, and they have changed. */
export const customThemesText = (): string => JSON.stringify([textAt(WHOLE_THEMES_KEY), textAt(COPIES_KEY)]);

/**
 * Every theme once, in the order they were kept in; a theme whole goes before its copy. One that is in
 * the copies alone was added by an older Armarius, or kept before there were two lists: last.
 */
function kept(): Entry[] {
  const whole = (parsedAt(WHOLE_THEMES_KEY) ?? {}) as { order?: unknown; themes?: unknown };
  const [files, copies] = [filesOf(whole.themes), filesOf(parsedAt(COPIES_KEY))];
  const entries = [...new Set([...files.keys(), ...copies.keys()])].flatMap((id): Entry[] => {
    const both = [files.get(id), copies.get(id)].map((file) => ({ id, file, theme: themeOf(file) }));
    const entry = both.find(({ file, theme }) => theme || versionOf(file) > 2);
    // (of a version later than this one's: shown by its copy, as an older Armarius shows it)
    return entry ? [{ ...entry, theme: entry.theme ?? both[1].theme }] : [];
  });
  // (a trial of this format kept the files of version 1 in the other list alone, and the order of both here)
  const order = new Map((Array.isArray(whole.order) ? whole.order : []).map((id: unknown, at) => [id, at]));
  const place = ({ id }: Entry) => order.get(id) ?? order.size;
  return entries.sort((one, other) => place(one) - place(other));
}

/** The list read last, and the text it was read from. */
let last: { text: string; themes: CustomTheme[] } = { text: "", themes: [] };

/** The user's themes (the same list until it changes). */
export function storedCustomThemes(): CustomTheme[] {
  const text = customThemesText();
  // read again on every start: a file changed by hand is checked like a new one
  if (text !== last.text) last = { text, themes: kept().flatMap(({ id, theme }) => (theme ? [{ id, file: theme }] : [])) };
  return last.themes;
}

const watchers = new Set<() => void>();
const watch = (tell: () => void) => {
  watchers.add(tell);
  return () => void watchers.delete(tell);
};

/** The user's themes, drawn again when one is kept or taken away from anywhere (the connector keeps some). */
export const useCustomThemes = (): CustomTheme[] => useSyncExternalStore(watch, storedCustomThemes);

/** What an older Armarius is given of a theme: a file of version 1 as it is, another one as version 1 says it. */
const copyOf = ({ file, theme }: Entry): unknown => (versionOf(file) === 1 ? file : theme && inVersion1(theme));

/** Writes the list changed, then its copy. What a later Armarius kept stays as it is, shown or not. */
function change(to: (entries: Entry[]) => Entry[]) {
  const entries = to(kept());
  const copies = entries.map((entry) => ({ id: entry.id, file: copyOf(entry) })).filter(({ file }) => file);
  try {
    // (this key first: a theme on its way from the other is never in neither)
    localStorage.setItem(WHOLE_THEMES_KEY, JSON.stringify({ themes: entries.map(({ id, file }) => ({ id, file })) }));
    localStorage.setItem(COPIES_KEY, JSON.stringify(copies));
  } catch {
    // kept until the window closes
  }
  watchers.forEach((tell) => tell());
}

/** Keeps an imported theme (already read by readThemeFile) and returns its id. */
export function addCustomTheme(file: ThemeFile): string {
  const made = `${
    file.name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "")
      .slice(0, 30) || "theme"
  }-${Date.now().toString(36)}`;
  // (a setup brings several at once: two of one name, in one millisecond, are still two)
  const taken = new Set(kept().map((entry) => entry.id));
  let id = made;
  for (let n = 2; taken.has(id); n++) id = `${made}-${n}`;
  change((entries) => [...entries, { id, file, theme: file }]);
  return id;
}

export function removeCustomTheme(id: string) {
  change((entries) => entries.filter((entry) => entry.id !== id));
}
