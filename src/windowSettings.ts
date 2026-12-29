// What the window keeps of the user's look and layout, under one description (session C13 of
// docs/AUDIT.md): each setting with its kind, what it may be, what it is until the user chooses,
// and where it is kept on this device. They are read, checked and written here and nowhere else;
// the modules that use them (`theme.ts`, `design.ts`, `table.ts`, `useLibraryPage.ts`,
// `useHomePage.ts`, the lists of series, authors and tags) ask for them by name.
//
// Where and how each is kept has not changed since the versions that kept their own: what an
// earlier version left is read as it was, and an earlier version reads what this one leaves
// (`windowSettings.test.ts`). Another setting is a line more in `SETTINGS`: it is then in "My
// setup" (`setup.ts`) and in what an assistant is told of the layout (`layoutSchema`).
//
// Not here: what narrows the library (its filters), which is a search and not a layout; the
// language; the themes and the wallpapers themselves (`customThemes.ts`, `wallpapers.ts`).

import { useSyncExternalStore } from "react";
import { customThemesText, storedCustomThemes } from "./customThemes";
import { desktopTheme } from "./host";
import { columnOfField, fieldOfColumn, isFieldColumn, knownFields, type Field, type FieldColumn, type FieldKind } from "./ownFields";
import { GROUPINGS, ORDERS, type BuiltInOrder, type Grouping, type Order } from "./questions";
import type { ReaderColumn } from "./readers";
import { READY_MADE_ORDER } from "./readyMade";
import type { Theme } from "./theme";
import { BUILT_IN_ORDER, COLUMN_ORDER } from "./themes";

// ---------------------------------------------------------------- what each may be

export const DENSITIES = ["xsmall", "small", "medium", "large", "xlarge"] as const;
export const ACCENTS = ["theme", "blue", "burgundy", "amber", "violet", "teal", "graphite"] as const;
export const EVENING_MODES = ["off", "scheduled", "always"] as const;
export const UI_SIZES = [100, 115, 130] as const;
export const VIEWS = ["wall", "table"] as const;
/** The orders the library is shown in ("reading" is an author's page's alone); a field of the library's is another. */
export const LIBRARY_ORDERS = ORDERS.filter((order) => order !== "reading") as readonly BuiltInOrder[];
/** Every column of the library's table, in the order they are shown; the library's own fields come after them (`ownFields.ts`). */
export const TABLE_COLUMNS = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "added", "languages", "tags", "formats", "rating"] as const;
/** Every column of the table of an e-reader's books. */
export const READER_COLUMNS: readonly ReaderColumn[] = ["title", "authors", "series", "format", "size", "library"];
/** The orders of the series, the authors and the tags: the most books first, or by name. */
export const LIST_ORDERS = ["size", "name"] as const;
/** The page Armarius opens on: the home page while a book is being read ("reading"), or one of the two for good. */
export const OPENINGS = ["reading", "home", "library"] as const;

type One<T extends readonly unknown[]> = T[number];
/** Armarius's own columns: what a column needs (a label, a width, an order, a cell) is a `Record` of them, which the compiler holds whole. */
export type BuiltInColumn = One<typeof TABLE_COLUMNS>;
/** A column of the library's table: one of Armarius's own, or a field of the library's. */
export type TableColumn = BuiltInColumn | FieldColumn;

/** The settings, by name. Flat: an assistant that arranges the window gives a name and a value. */
export interface WindowSettings {
  theme: Theme;
  darkColumn: boolean;
  accent: One<typeof ACCENTS>;
  density: One<typeof DENSITIES>;
  shelves: boolean;
  evening: One<typeof EVENING_MODES>;
  eveningFrom: string;
  eveningTo: string;
  size: One<typeof UI_SIZES>;
  highContrast: boolean;
  view: One<typeof VIEWS>;
  order: Order;
  descending: boolean;
  group: Grouping | "none";
  columns: TableColumn[];
  widths: Partial<Record<TableColumn, number>>;
  readerColumns: ReaderColumn[];
  readerWidths: Partial<Record<ReaderColumn, number>>;
  seriesOrder: One<typeof LIST_ORDERS>;
  authorsOrder: One<typeof LIST_ORDERS>;
  tagsOrder: One<typeof LIST_ORDERS>;
  opening: One<typeof OPENINGS>;
  askRating: boolean;
}
export type SettingName = keyof WindowSettings;

/** `fields`: or a field of the library's, "field:f-3a9c01de" (`ownFields.ts`). */
type Kind =
  /** One of these. */
  | { kind: "one"; of: readonly (string | number)[]; fields?: true }
  | { kind: "yesNo" }
  /** An hour of the day, "HH:MM". */
  | { kind: "time" }
  /** Some of these, one at least, always in this order. */
  | { kind: "some"; of: readonly string[]; fields?: true }
  /** A share (a number above 0) for any of these; none given: the usual ones. */
  | { kind: "shares"; of: readonly string[]; fields?: true }
  | { kind: "theme" };

/** A setting as it is described. */
type Described<T> = Kind & {
  /** What it is, in one line of English: an assistant reads it. */
  says: string;
  /** What it is until the user chooses. */
  usual: T;
  /** The key it is kept under on this device, and where in the JSON kept there (`at`, dotted) when it shares it. */
  key: string;
  at?: string;
  /** How it is written there: as it is, "on" or nothing, or (when not said) JSON. */
  as?: "text" | "on";
  /** Nothing is kept while it is as usual. */
  unkept?: true;
  /** A theme's: what an assistant changes by a theme tried, not by the layout. */
  themes?: true;
};

export const SETTINGS: { [N in SettingName]: Described<WindowSettings[N]> } = {
  theme: {
    kind: "theme",
    // (the system's light or dark; on a desktop that has a theme of its own here, that one: `host.ts`)
    get usual(): Theme {
      return desktopTheme() ?? "system";
    },
    key: "armarius.theme",
    as: "text",
    unkept: true,
    themes: true,
    says: "The theme the window wears.",
  },
  darkColumn: { kind: "yesNo", usual: false, key: "armarius.darkColumn", as: "on", unkept: true, themes: true, says: "The menu's column dark, in a theme that has it both ways." },

  density: { kind: "one", of: DENSITIES, usual: "medium", key: "armarius.design", at: "density", says: "How large the covers are, on every page that shows some." },
  accent: { kind: "one", of: ACCENTS, usual: "theme", key: "armarius.design", at: "accent", says: "The colour of buttons and links; theme keeps the theme's own." },
  evening: { kind: "one", of: EVENING_MODES, usual: "off", key: "armarius.design", at: "evening.mode", says: "Warmer, dimmer colours: never, between eveningFrom and eveningTo, or always." },
  eveningFrom: { kind: "time", usual: "21:00", key: "armarius.design", at: "evening.from", says: "When the evening's colours come, if evening is scheduled." },
  eveningTo: { kind: "time", usual: "07:00", key: "armarius.design", at: "evening.to", says: "When the evening's colours go, if evening is scheduled; may be past midnight." },
  shelves: { kind: "yesNo", usual: false, key: "armarius.design", at: "shelves", says: "Covers standing on shelves; a bookcase theme always has them." },
  size: { kind: "one", of: UI_SIZES, usual: 100, key: "armarius.design", at: "size", says: "The size of the whole interface, in percent." },
  highContrast: { kind: "yesNo", usual: false, key: "armarius.design", at: "highContrast", says: "Stronger text and lines." },

  view: { kind: "one", of: VIEWS, usual: "wall", key: "armarius.library.view", as: "text", says: "The library as a wall of covers or as a table." },
  order: { kind: "one", of: LIBRARY_ORDERS, fields: true, usual: "added", key: "armarius.library.order", at: "order", says: "What the library's books are ordered by, on the wall and in the table." },
  descending: { kind: "yesNo", usual: true, key: "armarius.library.order", at: "descending", says: "That order the other way round: the latest, the last or the highest first." },
  group: { kind: "one", of: ["none", ...GROUPINGS], usual: "none", key: "armarius.library.group", as: "text", unkept: true, says: "What the wall is grouped by; the table is never grouped." },
  columns: {
    kind: "some",
    of: TABLE_COLUMNS,
    fields: true,
    usual: ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "formats"],
    key: "armarius.table.columns",
    says: "The columns of the library's table; a window too narrow for them shows fewer.",
  },
  widths: {
    kind: "shares",
    of: TABLE_COLUMNS,
    fields: true,
    usual: {},
    key: "armarius.table.widths",
    unkept: true,
    says: "The widths of those columns, as shares of the table's width; empty: the usual widths.",
  },
  readerColumns: { kind: "some", of: READER_COLUMNS, usual: [...READER_COLUMNS], key: "armarius.readerTable.columns", says: "The columns of the table of an e-reader's books." },
  readerWidths: {
    kind: "shares",
    of: READER_COLUMNS,
    usual: {},
    key: "armarius.readerTable.widths",
    unkept: true,
    says: "The widths of those columns, as shares of the table's width; empty: the usual widths.",
  },
  seriesOrder: { kind: "one", of: LIST_ORDERS, usual: "size", key: "armarius.series.order", as: "text", says: "The series with the most books first (size), or by name." },
  authorsOrder: { kind: "one", of: LIST_ORDERS, usual: "name", key: "armarius.authors.order", as: "text", says: "The authors with the most books first (size), or by name." },
  tagsOrder: { kind: "one", of: LIST_ORDERS, usual: "size", key: "armarius.tags.order", as: "text", says: "The tags with the most books first (size), or by name." },
  opening: {
    kind: "one",
    of: OPENINGS,
    usual: "reading",
    key: "armarius.opening",
    as: "text",
    unkept: true,
    says: "The page Armarius opens on: home while a book is being read and else the library (reading), or one of the two always.",
  },
  askRating: { kind: "yesNo", usual: true, key: "armarius.askRating", unkept: true, says: "A small card asks the rating and the day when a book is finished." },
};
export const SETTING_NAMES = Object.keys(SETTINGS) as SettingName[];

const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

/** Whether a theme's name is one this window can wear: a theme imported, only while it is kept. */
function isTheme(value: unknown): value is Theme {
  if (typeof value !== "string") return false;
  if (["system", "light", "dark", "terminal", ...BUILT_IN_ORDER, ...READY_MADE_ORDER].includes(value)) return true;
  const [kind, column] = value.split(":");
  // (a back this version does not know, or a wallpaper no longer kept, is the column's own material: see `composition`)
  if (kind === "compose") return (COLUMN_ORDER as string[]).includes(column);
  return kind === "custom" && storedCustomThemes().some((t) => `custom:${t.id}` === value);
}

/**
 * A value as this version understands it, whoever wrote it: a column it does not know is left
 * out, the others kept. Nothing when there is nothing to keep of it. A field's column is kept
 * whichever library is open: another library's, or one not asked yet, is not shown, and comes back
 * with its library.
 */
export function understood<N extends SettingName>(name: N, raw: unknown): WindowSettings[N] | undefined {
  const read = (is: Kind): unknown => {
    switch (is.kind) {
      case "one":
        return is.of.includes(raw as string) || (is.fields && isFieldColumn(raw)) ? raw : undefined;
      case "yesNo":
        return typeof raw === "boolean" ? raw : undefined;
      case "time":
        return typeof raw === "string" && TIME.test(raw) ? raw : undefined;
      case "some": {
        if (!Array.isArray(raw)) return undefined;
        const known = [...is.of.filter((one) => raw.includes(one)), ...(is.fields ? new Set(raw.filter(isFieldColumn)) : [])];
        return known.length ? known : undefined;
      }
      case "shares": {
        if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
        const given = raw as Record<string, unknown>;
        return Object.fromEntries([...is.of, ...(is.fields ? Object.keys(given).filter(isFieldColumn) : [])].flatMap((one) => (isShare(given[one]) ? [[one, given[one]]] : [])));
      }
      case "theme":
        return isTheme(raw) ? raw : undefined;
    }
  };
  return read(SETTINGS[name]) as WindowSettings[N] | undefined;
}
const isShare = (value: unknown) => typeof value === "number" && Number.isFinite(value) && value > 0;

// ---------------------------------------------------------------- kept on this device

/** What could not be written (no room, no storage): it holds until the window closes. */
const unwritten = new Map<string, string | null>();

function textAt(key: string): string | null {
  const held = unwritten.get(key);
  if (held !== undefined) return held;
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** The library's order as the wall kept its own, before session 35 of the audit. */
const OLD_WALL_KEY = "armarius.library.sort";
const OLD_WALL = new Map([
  ["title", { order: "title", descending: false }],
  ["author", { order: "author", descending: false }],
  ["pubdate", { order: "published", descending: false }],
]);

/** What else a key's settings are read from. */
const LEANS_ON: Record<string, () => string | null> = {
  "armarius.theme": () => JSON.stringify([customThemesText(), desktopTheme()]),
  "armarius.library.order": () => textAt(OLD_WALL_KEY),
};

/** What is kept under a key, before it is checked. */
function keptAt(key: string, as: Described<unknown>["as"]): unknown {
  const text = textAt(key);
  if (as === "text") return text;
  if (as === "on") return text === "on";
  let kept: unknown = null;
  try {
    kept = JSON.parse(text ?? "null");
  } catch {
    // something unreadable: as nothing kept
  }
  if (key === "armarius.library.order") {
    // the order and its way go together: an order not known takes neither, but what the wall kept before
    const { order, descending } = (kept ?? {}) as Record<string, unknown>;
    if (understood("order", order) !== undefined) return { order, descending: !!descending };
    return OLD_WALL.get(textAt(OLD_WALL_KEY) ?? "");
  }
  return kept;
}

const within = (whole: unknown, at: string | undefined): unknown =>
  at === undefined ? whole : at.split(".").reduce<unknown>((part, name) => (part && typeof part === "object" ? (part as Record<string, unknown>)[name] : undefined), whole);

/** The names kept under each key, in the order they are written. */
const BY_KEY = new Map<string, SettingName[]>();
for (const name of SETTING_NAMES) BY_KEY.set(SETTINGS[name].key, [...(BY_KEY.get(SETTINGS[name].key) ?? []), name]);

// each key read once until what is kept there changes: a list that did not change stays the same list
const read = new Map<string, { from: string; values: Partial<WindowSettings> }>();
let last = {} as WindowSettings;

/** Every setting as it is now: what is kept on this device, the usual for the rest. The same object until one changes. */
export function windowSettings(): WindowSettings {
  let changed = false;
  for (const [key, names] of BY_KEY) {
    const from = JSON.stringify([textAt(key), LEANS_ON[key]?.() ?? null]);
    if (read.get(key)?.from === from) continue;
    const kept = keptAt(key, SETTINGS[names[0]].as);
    const values = Object.fromEntries(names.map((name) => [name, understood(name, within(kept, SETTINGS[name].at)) ?? SETTINGS[name].usual]));
    read.set(key, { from, values });
    changed = true;
  }
  if (changed) last = Object.assign({}, ...[...read.values()].map((r) => r.values)) as WindowSettings;
  return last;
}

export const windowSetting = <N extends SettingName>(name: N): WindowSettings[N] => windowSettings()[name];

/** What is written under a key for these settings; nothing: the key goes. */
function written(key: string, all: WindowSettings): string | null {
  const names = BY_KEY.get(key)!;
  const { at, as, unkept, usual } = SETTINGS[names[0]] as Described<unknown>;
  if (at === undefined) {
    const value = all[names[0]];
    if (unkept && JSON.stringify(value) === JSON.stringify(usual)) return null;
    return as === "on" ? "on" : as === "text" ? String(value) : JSON.stringify(value);
  }
  const whole: Record<string, unknown> = {};
  for (const name of names) {
    const path = SETTINGS[name].at!.split(".");
    const end = path.pop()!;
    path.reduce((part, step) => (part[step] ??= {}) as Record<string, unknown>, whole)[end] = all[name];
  }
  return JSON.stringify(whole);
}

const watchers = new Set<() => void>();
export function watchWindowSettings(tell: () => void): () => void {
  watchers.add(tell);
  return () => void watchers.delete(tell);
}

/** Keeps these settings on this device, the others as they are, and tells whoever draws with them. */
export function keepSettings(values: Partial<WindowSettings>): void {
  const all = { ...windowSettings(), ...values };
  for (const key of new Set((Object.keys(values) as SettingName[]).map((name) => SETTINGS[name].key))) {
    const text = written(key, all);
    try {
      if (text === null) localStorage.removeItem(key);
      else localStorage.setItem(key, text);
      unwritten.delete(key);
    } catch {
      unwritten.set(key, text);
    }
  }
  for (const tell of [...watchers]) tell();
}

/** A setting, drawn again when it changes, whoever changed it. */
export function useWindowSetting<N extends SettingName>(name: N): WindowSettings[N] {
  return useSyncExternalStore(watchWindowSettings, () => windowSetting(name));
}

// ---------------------------------------------------------------- said to others, and taken from them

/** The settings an assistant arranges as the layout: all but the theme's own (session C14). */
export const LAYOUT_NAMES = SETTING_NAMES.filter((name) => !SETTINGS[name].themes);

/**
 * What a setting may be, as JSON Schema says it: with the fields of the library open, by their
 * columns. No name of a field's is in it: a name is the user's word, or the word of whoever made the
 * library, and an assistant is given it apart (`layoutFields`), never among Armarius's own.
 */
export function schemaOf(name: SettingName, own: readonly Field[] = knownFields()): Record<string, unknown> {
  const is = SETTINGS[name] as Described<unknown>;
  const fields = "fields" in is && is.fields ? own : [];
  const columns = fields.map(columnOfField);
  const bounds = (): Record<string, unknown> => {
    switch (is.kind) {
      case "one":
        return { enum: [...is.of, ...columns] };
      case "yesNo":
        return { type: "boolean" };
      case "time":
        return { type: "string", pattern: TIME.source };
      case "some":
        return { type: "array", items: { enum: [...is.of, ...columns] }, minItems: 1, uniqueItems: true };
      case "shares":
        return { type: "object", properties: Object.fromEntries([...is.of, ...columns].map((one) => [one, { type: "number", exclusiveMinimum: 0 }])), additionalProperties: false };
      case "theme":
        return { type: "string" };
    }
  };
  return { ...bounds(), description: fields.length ? `${is.says} The user's own fields too, each by its column: ` + "`fields` says their names." : is.says, default: is.usual };
}

/** The layout's settings, as JSON Schema: every one may be left out. */
export function layoutSchema(): Record<string, unknown> {
  return { type: "object", properties: Object.fromEntries(LAYOUT_NAMES.map((name) => [name, schemaOf(name)])), additionalProperties: false };
}

/** The fields of the library open, each by the column that shows it, with the name the user gave it. */
export function layoutFields(): { column: FieldColumn; name: string; kind: FieldKind }[] {
  return knownFields().map((field) => ({ column: columnOfField(field), name: field.name, kind: field.kind }));
}

/** The field of a column or an order the library open does not have. */
const isStranger = (one: unknown) => isFieldColumn(one) && !fieldOfColumn(one);

/** What the library open shows of a setting: a column or an order by a field it does not have is not said, nor taken from an assistant. */
function ofThisLibrary(name: SettingName, value: unknown): unknown {
  if (name === "order") return isStranger(value) ? SETTINGS.order.usual : value;
  if (name === "columns") {
    const known = (value as TableColumn[]).filter((column) => !isStranger(column));
    return known.length ? known : SETTINGS.columns.usual;
  }
  if (name === "widths") return Object.fromEntries(Object.entries(value as object).filter(([column]) => !isStranger(column)));
  return value;
}

/** The layout as it is now. */
export function layoutValues(): Partial<WindowSettings> {
  const all = windowSettings();
  return Object.fromEntries(LAYOUT_NAMES.map((name) => [name, ofThisLibrary(name, all[name])]));
}

/** What is wrong with a value given: the setting, what it may be (nothing for a name that is not a setting), and what was given. */
export interface SettingProblem {
  key: string;
  wanted?: Record<string, unknown>;
  got: unknown;
}

/** Values given for the layout, checked to the letter: one out of its bounds is refused with them, where what is kept is only understood as far as it can be. */
export function layoutGiven(raw: unknown): { values: Partial<WindowSettings>; problems: SettingProblem[] } {
  const values: Record<string, unknown> = {};
  const problems: SettingProblem[] = [];
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return { values, problems: [{ key: "", got: raw }] };
  for (const [key, got] of Object.entries(raw)) {
    if (!(LAYOUT_NAMES as string[]).includes(key)) {
      problems.push({ key, got });
      continue;
    }
    const name = key as SettingName;
    const value = understood(name, got);
    // (nothing of it left out: as many columns, as many widths as were given)
    const whole =
      value !== undefined &&
      (typeof got !== "object" || Object.keys(got as object).length === Object.keys(value as object).length) &&
      JSON.stringify(ofThisLibrary(name, value)) === JSON.stringify(value);
    if (whole) values[name] = value;
    else problems.push({ key, wanted: schemaOf(name), got });
  }
  return { values: values as Partial<WindowSettings>, problems };
}
