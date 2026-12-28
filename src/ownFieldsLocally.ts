// The library's own fields answered without the Rust side (docs/OWN-FIELDS.md, "The contract
// between the Rust and the window"): one stand-in for the two that hold books of their own, the
// tests' (`testing/backend.ts`) and the browser's (`devMock.ts`). It keeps the contract's limits
// and refuses what the Rust side refuses; what it answers to a word typed is the plain search's.

import { NO, YES, compares, holds, type Count, type OwnAnswers } from "./finding";
import { normalize } from "./library";
import { MOST, fieldAsked, isDay, nameAsked, plainName, withValues, type Field, type FieldChanges, type FieldFilter, type FieldKind, type FieldValue, type FieldValues } from "./ownFields";
import type { Book, CalibreColumn, ColumnsBrought } from "./types";

/** How many values of a field the filters are told, the most used first. */
const FACETS = 40;

const refused = (code: string, detail = "") => ({ code, detail });

/** A value as words to look in, and as the values a filter counts. */
const wordsOf = (value: FieldValue): string => (Array.isArray(value) ? value.join(" ") : typeof value === "string" ? value : "");
function valuesOf(kind: FieldKind, value: FieldValue | undefined): string[] {
  if (value === undefined) return [];
  if (Array.isArray(value)) return value;
  if (kind === "yesNo") return [value ? "yes" : "no"];
  return kind === "text" || kind === "choice" ? [String(value)] : [];
}

function passesOne(value: FieldValue | undefined, filter: FieldFilter): boolean {
  if ("filled" in filter) return (value !== undefined) === filter.filled;
  if (value === undefined) return false;
  if ("is" in filter) return (Array.isArray(value) ? value : [value]).some((one) => filter.is.includes(String(one)));
  if ("yes" in filter) return value === filter.yes;
  // (a day is a text that sorts as the days do)
  return (filter.from === undefined || value >= filter.from) && (filter.to === undefined || value <= filter.to);
}

/** How the plain search answers by these fields. */
export function ownAnswers(fields: readonly Field[]): OwnAnswers {
  const byId = new Map(fields.map((field) => [field.id, field]));
  return {
    // (a filter by a field the library does not have finds nothing: its shelf is another library's, or the field is gone)
    passes: (book, filters) => Object.entries(filters).every(([id, filter]) => byId.has(id) && passesOne(book.fields?.[id], filter)),
    answers(book, piece) {
      const field = piece.field ? fieldAsked(piece.field, fields) : undefined;
      if (!field) return null;
      const value = book.fields?.[field.id];
      const typed = piece.value.toLowerCase();
      if (["number", "date", "yesNo"].includes(field.kind) && (typed === "none" || typed === "any")) return (value !== undefined) === (typed === "any");
      if (field.kind === "yesNo") return YES.includes(typed) ? value === true : NO.includes(typed) ? value === false : null;
      const range = /^(.+?)\.\.(.+)$/.exec(typed);
      if (field.kind === "number") {
        if (range) return typeof value === "number" && value >= Number(range[1]) && value <= Number(range[2]);
        return compares(typed, typeof value === "number" ? value : null, (wanted, actual) => wanted === actual);
      }
      if (field.kind === "date") {
        const day = typeof value === "string" ? value : null;
        // ("2026", "2026-11": then; its end is the last day that begins so)
        if (range) return day !== null && day >= range[1] && day.slice(0, range[2].length) <= range[2];
        return /^\d{4}(-\d{2}(-\d{2})?)?$/.test(typed) ? !!day?.startsWith(typed) : null;
      }
      return value !== undefined && holds(normalize(wordsOf(value)), normalize(piece.value), piece.together);
    },
    words: (book) => normalize(fields.map((field) => wordsOf(book.fields?.[field.id] ?? "")).join(" ")),
    facets(books) {
      const counted = fields.filter((field) => field.kind !== "number" && field.kind !== "date");
      return Object.fromEntries(
        counted.map((field): [string, Count[]] => {
          const counts = new Map<string, number>();
          for (const book of books) for (const value of valuesOf(field.kind, book.fields?.[field.id])) counts.set(value, (counts.get(value) ?? 0) + 1);
          const rows = [...counts].map(([value, n]) => ({ value, books: n })).sort((a, b) => b.books - a.books || a.value.localeCompare(b.value));
          return [field.id, rows.slice(0, FACETS)];
        }),
      );
    },
  };
}

/** One of calibre's own columns, as a stand-in has it: what each book holds in it, by the book's number. */
export interface CalibreStandIn {
  label: string;
  name: string;
  /** calibre's kind: text, comments, int, float, bool, datetime, rating, enumeration, composite. */
  kind: string;
  /** What it becomes; null: not taken. */
  as: FieldKind | null;
  choices?: string[];
  values: Record<number, FieldValue>;
}

/** The library's fields and calibre's columns, as the Rust side keeps them. */
export class FieldsStandIn {
  all: Field[] = [];
  calibre: CalibreStandIn[] = [];
  private made = 0;

  /** Those not removed, in their order. */
  fields(): Field[] {
    return this.all.filter((field) => !field.gone).map((field) => ({ ...field }));
  }

  /** How the plain search answers by them now. */
  answers(): OwnAnswers {
    return ownAnswers(this.fields());
  }

  private field(id: unknown): Field {
    const field = this.all.find((one) => one.id === id && !one.gone);
    if (!field) throw refused("fieldNotFound", String(id));
    return field;
  }

  private named(name: unknown, but?: string): string {
    const plain = plainName(String(name ?? ""));
    if (!plain) throw refused("fieldName");
    // (two names the search box cannot tell apart are one)
    if (this.fields().some((field) => field.id !== but && nameAsked(field.name) === nameAsked(plain))) throw refused("fieldNameTaken", plain);
    return plain;
  }

  private chosen(kind: FieldKind, choices: unknown, name: string): string[] | undefined {
    if (kind !== "choice") return undefined;
    const values = [...new Set(((choices as string[] | null) ?? []).map(plainName))].filter(Boolean);
    if (values.length > MOST.choices) throw refused("fieldBadValue", name);
    return values;
  }

  create(name: unknown, kind: FieldKind, choices: unknown): Field[] {
    if (this.fields().length >= MOST.fields) throw refused("fieldTooMany", String(MOST.fields));
    const plain = this.named(name);
    this.add({ name: plain, kind, choices: this.chosen(kind, choices, plain) });
    return this.fields();
  }

  private add(field: Pick<Field, "name" | "kind"> & Partial<Field>): Field {
    this.made += 1;
    const at = "2026-12-28T00:00:00Z";
    const now: Field = { stars: false, calibre: null, made: at, changed: at, gone: false, ...field, id: `f-${this.made.toString(16).padStart(8, "0")}` };
    this.all = [...this.all, now];
    return now;
  }

  change(id: unknown, change: { name?: string; choices?: string[]; stars?: boolean; before?: string | null }): Field[] {
    const was = this.field(id);
    const now: Field = { ...was };
    if (change.name !== undefined) now.name = this.named(change.name, was.id);
    if (change.choices !== undefined) now.choices = this.chosen(was.kind, change.choices, was.name);
    if (change.stars !== undefined) now.stars = was.kind === "number" && change.stars;
    if (change.before === undefined) this.all = this.all.map((field) => (field.id === was.id ? now : field));
    else {
      const others = this.all.filter((field) => field.id !== was.id);
      const at = change.before === null ? others.length : others.findIndex((field) => field.id === change.before);
      this.all = [...others.slice(0, at < 0 ? others.length : at), now, ...others.slice(at < 0 ? others.length : at)];
    }
    return this.fields();
  }

  /** Marked gone: its values stay on the books' cards. */
  remove(id: unknown): Field[] {
    const was = this.field(id);
    this.all = this.all.map((field) => (field.id === was.id ? { ...field, gone: true } : field));
    return this.fields();
  }

  booksWith(id: unknown, books: readonly Book[]): number {
    const { id: known } = this.field(id);
    return books.filter((book) => book.fields?.[known] !== undefined).length;
  }

  /** The book with these values written; refused when one is not of its field's kind. */
  written<B extends Book>(book: B, changes: FieldChanges | undefined): B {
    for (const [id, value] of Object.entries(changes ?? {})) {
      const field = this.field(id);
      if (value !== null && !this.holds(field, value)) throw refused("fieldBadValue", field.name);
    }
    const fields = withValues(book.fields, changes);
    if (fields === book.fields) return book;
    const { fields: _, ...rest } = book;
    return (fields ? { ...rest, fields } : rest) as B;
  }

  private holds(field: Field, value: FieldValue): boolean {
    switch (field.kind) {
      case "text":
        return typeof value === "string" && value.length <= MOST.text;
      case "choice":
        return typeof value === "string" && !!field.choices?.includes(value);
      case "number":
        return typeof value === "number" && Number.isFinite(value) && (!field.stars || (value >= 0 && value <= 5));
      case "date":
        return typeof value === "string" && isDay(value);
      case "yesNo":
        return typeof value === "boolean";
      case "list":
        return Array.isArray(value) && value.length <= MOST.list;
    }
  }

  /** calibre's columns, each with what it would become and the field it became already. */
  columns(books: readonly Book[] = []): CalibreColumn[] {
    const there = new Set(books.map((book) => book.id));
    return this.calibre.map(({ label, name, kind, as, values }) => ({
      label,
      name,
      kind,
      books: kind === "composite" ? null : Object.keys(values).filter((id) => !there.size || there.has(Number(id))).length,
      as,
      field: this.fields().find((field) => field.calibre === `#${label}`)?.id ?? null,
    }));
  }

  /** Brings calibre's columns in: a field for each, its values on the books. The books changed are given back. */
  bring(labels: readonly string[], books: readonly Book[]): { answer: ColumnsBrought; changed: Book[] } {
    const taken = this.calibre.filter((column) => labels.includes(column.label) && column.as && !this.fields().some((field) => field.calibre === `#${column.label}`));
    const now = new Map<number, FieldValues>();
    for (const column of taken) {
      const names = this.fields().map((field) => nameAsked(field.name));
      const name = names.includes(nameAsked(column.name)) ? `${column.name} 2` : column.name;
      const field = this.add({ name, kind: column.as!, choices: column.choices, stars: column.kind === "rating", calibre: `#${column.label}` });
      for (const [id, value] of Object.entries(column.values)) now.set(Number(id), { ...now.get(Number(id)), [field.id]: value });
    }
    const changed = books.filter((book) => now.has(book.id)).map((book): Book => ({ ...book, fields: { ...book.fields, ...now.get(book.id) } }));
    return { answer: { fields: this.fields(), books: changed.length, failed: 0, cut: 0, stopped: false, changed }, changed };
  }

  /** What is kept, for a gesture taken back. */
  kept(): Field[] {
    return this.all.map((field) => ({ ...field }));
  }

  /** The contract's commands, answered for these books; nothing for another command. `changed`: the books that hold something else now. */
  answer(cmd: string, args: Record<string, unknown>, books: readonly Book[]): { said: unknown; changed?: Book[] } | undefined {
    switch (cmd) {
      case "fields":
        return { said: this.fields() };
      case "field_create":
        return { said: this.create(args.name, args.kind as FieldKind, args.choices) };
      case "field_change":
        return { said: this.change(args.id, args.change as Parameters<FieldsStandIn["change"]>[1]) };
      case "field_remove":
        return { said: this.remove(args.id) };
      case "field_books":
        return { said: this.booksWith(args.id, books) };
      case "calibre_columns":
        return { said: this.columns(books) };
      case "calibre_columns_bring": {
        const { answer, changed } = this.bring(args.labels as string[], books);
        return { said: answer, changed };
      }
    }
    return undefined;
  }
}
