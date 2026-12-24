// The themes the user imported, kept on this device: a list of theme files (`themes.ts` reads and
// checks each), beside the choice of the one worn, which `windowSettings.ts` keeps.

import { useSyncExternalStore } from "react";
import { readThemeFile, type ThemeFile } from "./themes";

/**
 * The themes whose file is of version 1. Every Armarius reads this list, and one up to 0.9.3 writes
 * it back with only what it reads: nothing of a later version may stay here.
 */
export const CUSTOM_THEMES_KEY = "armarius.customThemes";
/**
 * The themes of version 2 and later, under a key those Armarius do not know, and so leave alone:
 * `{ order, themes }`, the order being that of both lists together, by their ids.
 */
export const LATER_THEMES_KEY = "armarius.customThemes.later";

/** A theme the user imported, kept on this device. */
export interface CustomTheme {
  id: string;
  file: ThemeFile;
}

/** A theme as it is kept, before it is read. */
interface Entry {
  id: string;
  file: unknown;
}

const isEntry = (raw: unknown): raw is Entry => typeof (raw as Entry | null)?.id === "string";
const entriesOf = (raw: unknown): Entry[] => (Array.isArray(raw) ? raw.filter(isEntry) : []);
const versionOf = (file: unknown): number => {
  const version = (file as { armariusTheme?: unknown } | null)?.armariusTheme;
  return typeof version === "number" ? version : 0;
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
export const customThemesText = (): string => JSON.stringify([textAt(CUSTOM_THEMES_KEY), textAt(LATER_THEMES_KEY)]);

/** Both lists as one, in the order the themes were kept in. */
function kept(): Entry[] {
  const later = (parsedAt(LATER_THEMES_KEY) ?? {}) as { order?: unknown; themes?: unknown };
  const all = new Map<string, Entry>();
  // (one of version 2 still in the first list, left there by a trial of this format, is taken from there)
  for (const entry of [...entriesOf(later.themes), ...entriesOf(parsedAt(CUSTOM_THEMES_KEY))]) if (!all.has(entry.id)) all.set(entry.id, entry);
  // what the order does not name was kept since, by an Armarius that does not know of it: last
  const order = new Map((Array.isArray(later.order) ? later.order : []).map((id: unknown, at) => [id, at]));
  const place = ({ id }: Entry) => order.get(id) ?? order.size;
  return [...all.values()].sort((one, other) => place(one) - place(other));
}

/** The list read last, and the text it was read from. */
let last: { text: string; themes: CustomTheme[] } = { text: "", themes: [] };

/** The user's themes (the same list until it changes). */
export function storedCustomThemes(): CustomTheme[] {
  const text = customThemesText();
  // read again on every start: a file changed by hand is checked like a new one
  if (text !== last.text) last = { text, themes: kept().flatMap(read) };
  return last.themes;
}

function read({ id, file }: Entry): CustomTheme[] {
  const said = readThemeFile(file);
  return "theme" in said ? [{ id, file: said.theme }] : [];
}

const watchers = new Set<() => void>();
const watch = (tell: () => void) => {
  watchers.add(tell);
  return () => void watchers.delete(tell);
};

/** The user's themes, drawn again when one is kept or taken away from anywhere (the connector keeps some). */
export const useCustomThemes = (): CustomTheme[] => useSyncExternalStore(watch, storedCustomThemes);

/** Writes the list changed. What a later Armarius kept, of a version this one does not read, stays as it is: not shown, and not lost. */
function change(to: (entries: Entry[]) => Entry[]) {
  const entries = to(kept().flatMap((entry) => (versionOf(entry.file) > 2 ? [entry] : read(entry))));
  const isLater = ({ file }: Entry) => versionOf(file) > 1;
  const later = entries.filter(isLater);
  try {
    // (this key first: a theme on its way from the other is never in neither)
    if (later.length) localStorage.setItem(LATER_THEMES_KEY, JSON.stringify({ order: entries.map((entry) => entry.id), themes: later }));
    else localStorage.removeItem(LATER_THEMES_KEY);
    localStorage.setItem(CUSTOM_THEMES_KEY, JSON.stringify(entries.filter((entry) => !isLater(entry))));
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
  change((entries) => [...entries, { id, file }]);
  return id;
}

export function removeCustomTheme(id: string) {
  change((entries) => entries.filter((entry) => entry.id !== id));
}
