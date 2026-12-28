// The library's own fields in the browser's test mode (`devMock.ts`): one of each kind, filled for
// most books, and calibre's columns as a library that came from calibre has them. What they are
// asked is answered by the stand-in the tests use (`ownFieldsLocally.ts`).
//
// In the address: ?nofields, a library with no field yet; ?fieldsold, a Rust side that has none
// (nothing of it is offered); ?columns=none, no column in calibre's file.

import type { FieldValue, FieldValues } from "./ownFields";
import { FieldsStandIn, type CalibreStandIn } from "./ownFieldsLocally";
import type { Book } from "./types";

/** The books of the test library are numbered from 1: values are made up for as many. */
const BOOKS = 2000;

function some(value: (id: number) => FieldValue | null): Record<number, FieldValue> {
  const out: Record<number, FieldValue> = {};
  for (let id = 1; id <= BOOKS; id += 1) {
    const one = value(id);
    if (one !== null) out[id] = one;
  }
  return out;
}

const two = (n: number) => String(n).padStart(2, "0");
const SHOPS = ["Harbour Books", "The Paper Lantern", "Quai des Livres", "Online"];
const MOODS = ["quiet", "sad", "funny", "slow", "tense"];
const SHELVES = ["Study", "Bedroom", "Living room", "Attic"];

const COLUMNS: CalibreStandIn[] = [
  { label: "shelves", name: "Shelves", kind: "text", as: "list", values: some((id) => (id % 3 === 0 ? [SHELVES[id % 4], ...(id % 2 ? ["To lend"] : [])] : null)) },
  { label: "read_on", name: "Read on", kind: "datetime", as: "date", values: some((id) => (id % 4 === 0 ? `2025-${two((id % 12) + 1)}-${two((id % 27) + 1)}` : null)) },
  { label: "owned", name: "Owned on paper", kind: "bool", as: "yesNo", values: some((id) => (id % 5 === 0 ? id % 2 === 0 : null)) },
  { label: "liked", name: "Liked", kind: "rating", as: "number", values: some((id) => (id % 6 === 0 ? (id % 5) + 1 : null)) },
  { label: "abandoned", name: "Abandoned", kind: "text", as: "text", values: {} },
  { label: "words", name: "Words a page", kind: "composite", as: null, values: {} },
];

export class DevFields extends FieldsStandIn {
  private filled: Record<string, (id: number) => FieldValue | null> = {};
  readonly old: boolean;

  constructor(asked: URLSearchParams) {
    super();
    this.old = asked.has("fieldsold");
    if (asked.get("columns") !== "none") this.calibre = this.old ? COLUMNS.slice(0, 3) : COLUMNS;
    if (this.old || asked.has("nofields")) return;
    this.make("Bought at", "text", (id) => (id % 5 === 0 ? null : SHOPS[id % SHOPS.length]));
    this.make("Pages", "number", (id) => (id % 9 === 0 ? null : 120 + ((id * 137) % 1100)));
    this.make("Bought on", "date", (id) => (id % 4 === 0 ? null : `20${two(18 + (id % 8))}-${two((id % 12) + 1)}-${two((id % 27) + 1)}`));
    this.make("Signed", "yesNo", (id) => (id % 3 === 0 ? null : id % 7 === 0));
    this.make("Moods", "list", (id) => (id % 4 === 1 ? null : [MOODS[id % 5], ...(id % 3 === 0 ? [MOODS[(id + 2) % 5]] : [])]));
    this.create("Kept in", "choice", SHELVES);
    this.filled[this.all[this.all.length - 1].id] = (id) => (id % 6 === 0 ? null : SHELVES[id % 4]);
  }

  private make(name: string, kind: "text" | "number" | "date" | "yesNo" | "list", value: (id: number) => FieldValue | null) {
    this.create(name, kind, null);
    this.filled[this.all[this.all.length - 1].id] = value;
  }

  /** A book's line with the values made up for it. */
  line<B extends { id: number }>(book: B): B & Pick<Book, "fields"> {
    const fields: FieldValues = {};
    for (const [id, value] of Object.entries(this.filled)) {
      const one = value(book.id);
      if (one !== null) fields[id] = one;
    }
    return Object.keys(fields).length ? { ...book, fields } : book;
  }

  /** As a Rust side older than the fields answers: calibre's columns say nothing of what they become, the rest is not known. */
  override answer(cmd: string, args: Record<string, unknown>, books: readonly Book[]) {
    if (!this.old) return super.answer(cmd, args, books);
    if (cmd !== "calibre_columns") return undefined;
    return { said: this.calibre.map(({ label, name, kind, values }) => ({ label, name, kind, books: Object.keys(values).length })) };
  }
}
