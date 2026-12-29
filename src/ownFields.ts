// Fields of one's own (docs/OWN-FIELDS.md): the fields the user adds to the books of a library (a
// place bought, a loan, a number of pages), as the window has them. What a field is and what a
// book holds in it is the contract between the Rust side and the window; the list of the
// library's fields is held here, for whoever draws with it (the table, the order, the filters, the
// book's page, the forms, the settings).
//
// A library whose fields cannot be asked (a Rust side that has none yet) has no field, and
// Settings does not offer to make one: the list is then null, not empty.

import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useLibraryEvents, type LibraryEvents } from "./libraryEvents";
import { onTurned } from "./undo";

export const FIELD_KINDS = ["text", "number", "date", "yesNo", "list", "choice"] as const;
export type FieldKind = (typeof FIELD_KINDS)[number];

export interface Field {
  /** Made once, never changed: "f-" and eight hexadecimal characters. */
  id: string;
  name: string;
  kind: FieldKind;
  /** A choice's values, in the user's order. */
  choices?: string[] | null;
  /** A number shown as stars (calibre's ratings). */
  stars?: boolean;
  /** calibre's label ("#bought"), when it came from there. */
  calibre?: string | null;
  made?: string;
  changed?: string;
  gone?: boolean;
}

/** What a book holds in a field: a date is "YYYY-MM-DD", a list's values are in the user's order. */
export type FieldValue = string | number | boolean | string[];
/** A book's values, by the field's identity: a field not filled is not there. */
export type FieldValues = Record<string, FieldValue>;
/** Values to write: null empties the field; a field not named is left as it is. */
export type FieldChanges = Record<string, FieldValue | null>;

/** What a filter by a field keeps. */
export type FieldFilter =
  /** One of these (a text, a choice, a list that holds one of them). */
  | { is: string[] }
  /** Between two bounds, both included (a number, a date). */
  | { from?: number | string; to?: number | string }
  | { yes: boolean }
  /** Has a value, or has none. */
  | { filled: boolean };

/** The most a library and a field may hold (OWN-FIELDS.md, decision 11). */
export const MOST = { fields: 50, name: 40, text: 2000, list: 50, choices: 200, digits: 15 } as const;

// ---------------------------------------------------------------- the library's fields

// (undefined: not asked yet; null: they cannot be asked)
let known: readonly Field[] | null | undefined;
const watchers = new Set<() => void>();
const NONE: readonly Field[] = [];

/** The library's fields, in the user's order; none while they are not known. */
export const knownFields = (): readonly Field[] => known ?? NONE;

/** The fields as they are now (an answer of the Rust side), told to whoever draws with them; null: they cannot be asked; undefined: no library. */
export function tellFields(fields: readonly Field[] | null | undefined): void {
  // (the same list again draws nothing)
  if (JSON.stringify(fields) === JSON.stringify(known)) return;
  known = fields;
  for (const tell of [...watchers]) tell();
}

function watch(tell: () => void): () => void {
  watchers.add(tell);
  return () => void watchers.delete(tell);
}

/** The library's fields, drawn again when they change; none while they are not known. */
export function useFields(): readonly Field[] {
  return useSyncExternalStore(watch, knownFields);
}

/** Whether the library's fields are known: when they are not, none can be made. */
export function useFieldsKnown(): boolean {
  return useSyncExternalStore(watch, () => !!known);
}

/** False for an order by a field the library does not have (removed, or another library's), once its fields are asked. */
export function useOrderKnown(order: string): boolean {
  return useSyncExternalStore(watch, () => known === undefined || !isFieldColumn(order) || !!fieldOfColumn(order));
}

/**
 * Asks the library's fields when the library is answered (another one, or the same read again),
 * when their file changed otherwise than by this window, and when a gesture was taken back
 * (calibre's columns brought in are one). Set once, by `App.tsx`.
 */
export function useAskFields(hasLibrary: boolean, events: LibraryEvents): void {
  const turn = useRef(0);
  // (what is out when the library goes is dropped; not when it comes: its first event has asked already)
  useEffect(() => {
    if (hasLibrary) return;
    turn.current += 1;
    tellFields(undefined);
  }, [hasLibrary]);
  const ask = useCallback(() => {
    const mine = ++turn.current;
    invoke<Field[] | null>("fields").then(
      (fields) => mine === turn.current && tellFields(fields),
      // (a library whose fields cannot be read has none to show; its books keep theirs)
      () => mine === turn.current && tellFields(null),
    );
  }, []);
  useLibraryEvents(events, (event) => {
    if (event.kind === "whole") ask();
  });
  useEffect(() => {
    const listening = listen("fields-changed", ask);
    const stop = onTurned(ask);
    return () => {
      stop();
      void listening.then((unlisten) => unlisten());
    };
  }, [ask]);
}

// ---------------------------------------------------------------- a field as a column, and as an order

/** A field as a column of the table, or as an order: "field:f-3a9c01de". */
export type FieldColumn = `field:${string}`;

const COLUMN = /^field:f-[0-9a-f]{8}$/;
export const isFieldColumn = (value: unknown): value is FieldColumn => typeof value === "string" && COLUMN.test(value);
export const columnOfField = (field: Pick<Field, "id">): FieldColumn => `field:${field.id}`;
export const fieldIdOf = (column: FieldColumn): string => column.slice("field:".length);
/** The field of a column, when the library has it. */
export const fieldOfColumn = (column: string, fields: readonly Field[] = knownFields()): Field | undefined =>
  isFieldColumn(column) ? fields.find((field) => field.id === fieldIdOf(column)) : undefined;

/** The field a card's line is of ("fields.f-3a9c01de"), where two versions of a card are compared and where a value comes from. */
export const fieldOfCard = (name: string, fields: readonly Field[] = knownFields()): Field | undefined => fields.find((field) => name === `fields.${field.id}`);
/** Whether a card's line is of a field of the user's, known or not. */
export const isOwnLine = (name: string): boolean => name.startsWith("fields.");

// ---------------------------------------------------------------- what a value says

/** The words, the dates and the numbers of the language shown. */
export interface FieldWords {
  yes: string;
  no: string;
  language: string;
}

const formats = new Map<string, { date: Intl.DateTimeFormat; number: Intl.NumberFormat; list: Intl.ListFormat }>();
function formatsOf(language: string) {
  let own = formats.get(language);
  if (!own) {
    own = {
      // (a day, whatever the clock of this computer: read and said in the same one)
      date: new Intl.DateTimeFormat(language, { dateStyle: "medium", timeZone: "UTC" }),
      number: new Intl.NumberFormat(language, { maximumFractionDigits: 10, useGrouping: "min2" as unknown as boolean }),
      list: new Intl.ListFormat(language, { type: "unit", style: "short" }),
    };
    formats.set(language, own);
  }
  return own;
}

const DAY = /^(\d{4})-(\d{2})-(\d{2})$/;

/** Whether a text is a day there is, "YYYY-MM-DD". */
export function isDay(text: string): boolean {
  const m = DAY.exec(text);
  if (!m) return false;
  const day = new Date(`${text}T00:00:00Z`);
  return !Number.isNaN(day.getTime()) && day.toISOString().slice(0, 10) === text;
}

/** A day in the words of a language; as it is when it is not one. */
export function dayText(day: string, language: string): string {
  return isDay(day) ? formatsOf(language).date.format(new Date(`${day}T00:00:00Z`)) : day;
}

export const numberText = (value: number, language: string): string => formatsOf(language).number.format(value);

/** What a field says of a book, in words; empty for a field not filled, or filled with what its kind does not hold. */
export function fieldText(field: Pick<Field, "kind" | "stars">, value: FieldValue | null | undefined, { yes, no, language }: FieldWords): string {
  if (value === null || value === undefined) return "";
  switch (field.kind) {
    case "text":
    case "choice":
      return typeof value === "string" ? value : "";
    case "number":
      if (typeof value !== "number") return "";
      return field.stars && value > 0 ? "★".repeat(Math.max(1, Math.min(5, Math.round(value)))) : numberText(value, language);
    case "date":
      return typeof value === "string" ? dayText(value, language) : "";
    case "yesNo":
      return typeof value === "boolean" ? (value ? yes : no) : "";
    case "list":
      return Array.isArray(value) ? value.join(", ") : "";
  }
}

// ---------------------------------------------------------------- what is typed

const plain = (text: string) => text.trim().replace(/\s+/g, " ");

/** A field's name as it is kept: no spaces at its ends, one between two words. */
export const plainName = plain;

/** The values typed in one box, a comma or a line between two (the commas of every script). */
export function valuesTyped(text: string): string[] {
  return [...new Set(text.split(/[,\n、，،]/).map(plain))].filter(Boolean);
}

/** What the form shows of a value, as it is typed. */
export function typedOf(kind: FieldKind, value: FieldValue | null | undefined): string {
  if (value === null || value === undefined) return "";
  if (Array.isArray(value)) return value.join(", ");
  if (kind === "yesNo") return value === true ? "yes" : value === false ? "no" : "";
  return String(value);
}

/** The number typed, a comma or a point before its decimals; not a number for anything else. */
export const numberTyped = (typed: string): number => (typed.trim() ? Number(typed.replace(/[\s\u00a0\u202f]/g, "").replace(",", ".")) : NaN);

/**
 * The value typed: null for a field emptied, undefined for what is not a value of this kind (a
 * number that is none, a day there is not, a list too long, a
 * whole number of more digits than are kept: a card's number would come back as another).
 */
export function valueTyped(kind: FieldKind, typed: string): FieldValue | null | undefined {
  const text = typed.trim();
  if (!text) return null;
  switch (kind) {
    case "text":
      return text.length <= MOST.text ? text : undefined;
    case "choice":
      return text;
    case "number": {
      const number = numberTyped(text);
      if (!Number.isFinite(number)) return undefined;
      // (kept to fifteen digits, as the Rust side does: decimals beyond them are nothing, digits are)
      const kept = Number(number.toPrecision(MOST.digits));
      return Number.isInteger(number) && kept !== number ? undefined : kept;
    }
    case "date":
      return isDay(text) ? text : undefined;
    case "yesNo":
      return text === "yes" ? true : text === "no" ? false : undefined;
    case "list": {
      const values = valuesTyped(text);
      return !values.length ? null : values.length <= MOST.list ? values : undefined;
    }
  }
}

/** Two values, the same thing said. */
export const sameValue = (a: FieldValue | null | undefined, b: FieldValue | null | undefined): boolean => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/** What is typed in the boxes of a form, by field. */
export type Drafts = Record<string, string>;

export const draftsOf = (fields: readonly Field[], values: FieldValues | undefined): Drafts => Object.fromEntries(fields.map((field) => [field.id, typedOf(field.kind, values?.[field.id])]));

/** What the drafts change of a book's values: a box left as it was sends nothing. */
export function draftedChanges(fields: readonly Field[], values: FieldValues | undefined, drafts: Drafts): FieldChanges {
  const changes: FieldChanges = {};
  for (const field of fields) {
    const typed = drafts[field.id];
    if (typed === undefined || typed === typedOf(field.kind, values?.[field.id])) continue;
    const value = valueTyped(field.kind, typed);
    if (value !== undefined && !sameValue(value, values?.[field.id])) changes[field.id] = value;
  }
  return changes;
}

/** What the drafts of the dialog of several books change: a field not named is left alone, an empty one is emptied. */
export function manyChanges(fields: readonly Field[], drafts: Drafts): FieldChanges {
  const changes: FieldChanges = {};
  for (const field of fields) {
    const typed = drafts[field.id];
    const value = typed === undefined ? undefined : valueTyped(field.kind, typed);
    if (value !== undefined) changes[field.id] = value;
  }
  return changes;
}

/** A book's values once these are written; absent when none is left, as on its line. */
export function withValues(values: FieldValues | undefined, changes: FieldChanges | undefined): FieldValues | undefined {
  if (!changes || !Object.keys(changes).length) return values;
  const next: FieldValues = { ...values };
  for (const [id, value] of Object.entries(changes)) {
    if (value === null || value === "" || (Array.isArray(value) && !value.length)) delete next[id];
    else next[id] = value;
  }
  return Object.keys(next).length ? next : undefined;
}

// ---------------------------------------------------------------- what is asked

/** A field's filter without what is not set; nothing when nothing of it is. */
export function tidyFieldFilter(filter: FieldFilter | undefined): FieldFilter | undefined {
  if (!filter) return undefined;
  if ("is" in filter) return filter.is.length ? filter : undefined;
  if ("yes" in filter || "filled" in filter) return filter;
  const set = (bound: number | string | undefined) => bound !== undefined && bound !== "" && !(typeof bound === "number" && !Number.isFinite(bound));
  const bounds = { ...(set(filter.from) ? { from: filter.from } : {}), ...(set(filter.to) ? { to: filter.to } : {}) };
  return Object.keys(bounds).length ? bounds : undefined;
}

/** The filters by field without what is not set; nothing when none is. */
export function tidyFieldFilters(filters: Record<string, FieldFilter> | undefined): Record<string, FieldFilter> | undefined {
  const set = Object.entries(filters ?? {})
    .map(([id, filter]) => [id, tidyFieldFilter(filter)] as const)
    .filter((entry): entry is readonly [string, FieldFilter] => !!entry[1])
    // (one order, whichever was set first: a search is the same said either way)
    .sort(([a], [b]) => (a < b ? -1 : 1));
  return set.length ? Object.fromEntries(set) : undefined;
}

/** The filters with this field's changed, or taken away. */
export function withFieldFilter(filters: Record<string, FieldFilter> | undefined, id: string, filter: FieldFilter | undefined): Record<string, FieldFilter> | undefined {
  const { [id]: _, ...others } = filters ?? {};
  return tidyFieldFilters(filter ? { ...others, [id]: filter } : others);
}

/** A colon as the language writes it: with a space before it in French, a wide one in Chinese and Japanese. */
export const colon = (language: string) => (/^fr/.test(language) ? "\u00a0: " : /^(zh|ja)/.test(language) ? "：" : ": ");

/** A field's filter in words, one label for each value chosen, with the filter that label takes away. */
export function filterSaid(field: Field, filter: FieldFilter, words: FieldWords & { filled: string; notFilled: string }): { said: string; without: FieldFilter | undefined }[] {
  const name = `${field.name}${colon(words.language)}`;
  if ("is" in filter) return filter.is.map((value) => ({ said: `${name}${value}`, without: { is: filter.is.filter((other) => other !== value) } }));
  if ("yes" in filter) return [{ said: `${name}${filter.yes ? words.yes : words.no}`, without: undefined }];
  if ("filled" in filter) return [{ said: `${name}${filter.filled ? words.filled : words.notFilled}`, without: undefined }];
  const bound = (value: number | string) => (typeof value === "number" ? numberText(value, words.language) : dayText(value, words.language));
  const { from, to } = filter;
  const between = from !== undefined && to !== undefined ? `${bound(from)} – ${bound(to)}` : from !== undefined ? `≥ ${bound(from)}` : `≤ ${bound(to!)}`;
  return [{ said: `${name}${between}`, without: undefined }];
}

/** The words of the search box that name a field of Armarius's own (`find.rs`): a user's field of that name is asked with a "#". */
const TAKEN = new Set("title author authors series cycle tag tags publisher isbn id summary about format lang language rating read year organized added".split(" "));

/** A name as it is asked before a colon, and what two fields cannot share: its letters and digits, small and without accents (`fields::key`). */
export function nameAsked(name: string): string {
  const small = name.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  // (a name of nothing but signs is itself)
  return small.replace(/[^\p{L}\p{N}]+/gu, "") || name.toLowerCase();
}

/** The field asked by what stands before a colon: one of Armarius's own words needs its "#", another name may have one. */
export function fieldAsked(typed: string, fields: readonly Field[]): Field | undefined {
  const marked = typed.startsWith("#");
  const name = nameAsked(marked ? typed.slice(1) : typed);
  return !marked && TAKEN.has(name) ? undefined : fields.find((field) => nameAsked(field.name) === name);
}

/** What is typed before the colon to ask a field: "bought", or "#tags" for a name of Armarius's own. */
export function askedAs(field: Pick<Field, "name">): string {
  const name = nameAsked(field.name);
  return TAKEN.has(name) ? `#${name}` : name;
}
