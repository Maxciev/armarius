import { createContext } from "react";
import i18n from "i18next";
import { CYCLE_COLORS } from "./library";
import { contrast } from "./themes";

/** An e-reader the library knows, with the books it held when last seen (index ids). */
export interface KnownReader {
  key: string;
  name: string;
  profile: string;
  /** When it was last plugged in; empty for one added by hand. */
  seenAt: string;
  books: number[];
  /** The colour its owner chose for its mark ("#rrggbb"), or none: the app gives one. */
  color?: string | null;
  /** Whose it is: a first name, or none. */
  owner?: string | null;
  /** Whose it is, among the people of the library (`people.ts`); none: nobody said. */
  person?: string | null;
  /** Nobody's, in a library that has, or had, several people: what it says was read is not kept. */
  nobodys?: boolean;
  /** The address books are sent to by mail ("…@kindle.com"), or none. */
  address?: string | null;
  /** What it takes by mail, best first; empty while it has no address. */
  mailFormats?: string[];
  /** A Kobo's own sync with Armarius (docs/NETWORK.md); null for a reader that is not a Kobo. */
  sync?: ReaderSync | null;
}

export interface ReaderSync {
  on: boolean;
  /** The shelf it takes the books of; null: the whole library. */
  shelf: string | null;
  /** When it last asked for its books; null: not yet. */
  asked: string | null;
}

/** How the key of a reader added by hand begins: one never plugged in, sent to by mail only. */
const BY_HAND = "mail:";

export function addedByHand(reader: Pick<KnownReader, "key">): boolean {
  return reader.key.startsWith(BY_HAND);
}

/** One book found on an e-reader. */
export interface ReaderBook {
  /** Path of the file on the reader. */
  path: string;
  title: string;
  authors: string[];
  /** The book of the library it is, when Armarius recognises it. */
  book: number | null;
  /** Who put it there. */
  source: "armarius" | "calibre" | "other";
  read: { status: "reading" | "read" | "aside"; percent: number | null; date: string | null } | null;
  /** Stars given on the reader (KOReader), 1 to 5. */
  rating?: number;
  /** What the library changed since this copy was made. */
  outdated: ("title" | "authors" | "series" | "cover")[];
  /** Its series and the number in it, as the reader's lists say, else as the library does. */
  series?: string | null;
  seriesIndex?: number | null;
  /** "EPUB", "KEPUB", "AZW3"…, from the file's name; empty when Armarius does not know it. */
  format?: string;
  /** The file's size in bytes, when the reader says it. */
  size?: number | null;
}

// ---- What a reader holds, seen as a table (session 65 of the audit)

/** The columns of the table of a reader's books. */
export type ReaderColumn = "title" | "authors" | "series" | "format" | "size" | "library";

/** One row of that table: a book of the reader, by a number that stays its own while the page is open. */
export interface ReaderRow {
  id: number;
  path: string;
  title: string;
  authors: string[];
  series: string | null;
  seriesIndex: number | null;
  format: string;
  size: number | null;
  /** The library has this book. */
  mine: boolean;
}

/** The rows of a reader's books; `number` gives each file its number (the same for the same file). */
export function readerRows(books: readonly ReaderBook[], number: (path: string) => number): ReaderRow[] {
  return books.map((b) => ({
    id: number(b.path),
    path: b.path,
    title: b.title,
    authors: b.authors,
    series: b.series ?? null,
    seriesIndex: b.series ? (b.seriesIndex ?? null) : null,
    format: b.format ?? "",
    size: b.size ?? null,
    mine: b.book !== null,
  }));
}

/**
 * The rows in the order of a column, in the language's own order for words ("Book 2" before
 * "Book 10"); the title, then the path, part the rows a column holds alike. An empty value comes
 * last whichever way the column is turned. "In the library": the books it does not have first.
 */
export function sortedRows(rows: readonly ReaderRow[], column: ReaderColumn, descending: boolean, language: string): ReaderRow[] {
  const words = new Intl.Collator(language, { numeric: true, sensitivity: "base" });
  const text = (row: ReaderRow): string => {
    switch (column) {
      case "title":
        return row.title;
      case "authors":
        return row.authors.join(", ");
      case "series":
        return row.series ?? "";
      case "format":
        return row.format;
      default:
        return "";
    }
  };
  const compare = (a: ReaderRow, b: ReaderRow): number => {
    if (column === "size") return (a.size ?? -1) - (b.size ?? -1);
    if (column === "library") return Number(a.mine) - Number(b.mine);
    const [x, y] = [text(a), text(b)];
    const by = words.compare(x, y);
    // (a book without a number after those of its series that have one)
    return by || (column === "series" ? (a.seriesIndex ?? Number.MAX_VALUE) - (b.seriesIndex ?? Number.MAX_VALUE) : 0);
  };
  const empty = (row: ReaderRow) => (column === "size" ? row.size === null : column === "library" ? false : !text(row));
  return [...rows].sort((a, b) => {
    if (empty(a) !== empty(b)) return empty(a) ? 1 : -1;
    const by = compare(a, b) * (descending ? -1 : 1);
    return by || words.compare(a.title, b.title) || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  });
}

/**
 * The question asked before books are removed from a reader, as the keys of its sentences: how
 * many, and which of them the library does not have (removed from the reader, they are nowhere
 * on this computer). Nothing is removed before the answer.
 */
export function removeQuestion(rows: readonly ReaderRow[]): { key: string; count: number; strangers: number; kept: number }[] {
  const strangers = rows.filter((r) => !r.mine).length;
  const kept = rows.length - strangers;
  const parts = [{ key: "readerBooks.ask", count: rows.length, strangers, kept }];
  if (strangers === rows.length) parts.push({ key: "readerBooks.askNoneMine", count: rows.length, strangers, kept });
  else if (strangers > 0) parts.push({ key: "readerBooks.askSomeMine", count: strangers, strangers, kept });
  else parts.push({ key: "readerBooks.askAllMine", count: rows.length, strangers, kept });
  parts.push({ key: "readerBooks.forGood", count: rows.length, strangers, kept });
  return parts;
}

/** The mark of a reader on the cover of a book it holds. */
export interface ReaderDot {
  key: string;
  name: string;
  color: string;
  owner?: string | null;
  /** The letter in its dot (see `readerLetters`). */
  letter: string;
}

/** A reader as people call it: "Léa's Kobo Libra 2" when someone owns it, else its own name. */
export function readerLabel(reader: { name: string; owner?: string | null }, fallback = ""): string {
  const device = reader.name || fallback;
  return reader.owner ? i18n.t("reader.ofOwner", { owner: reader.owner, device }) : device;
}

/** The letter shown in a reader's dot in Settings: its owner's initial (helps when two colours look alike). */
export function readerInitial(owner?: string | null): string {
  return owner ? (Array.from(owner.trim())[0]?.toLocaleUpperCase() ?? "") : "";
}

/**
 * The letter in each reader's dot on a cover and in the library's key: a dot never says its
 * reader by its colour alone (two colours may look alike, or be one to someone, and the system's
 * contrast themes take colours away). Its owner's initial, else its name's; one another reader
 * has already: the first letter of a word of its owner's name or its own, else any of their
 * letters, not taken (a Kobo "K", the Kindle beside it "I").
 */
export function readerLetters(readers: readonly Pick<KnownReader, "key" | "name" | "owner">[]): Map<string, string> {
  const taken = new Set<string>();
  const out = new Map<string, string>();
  for (const reader of readers) {
    const words = [reader.owner ?? "", reader.name].join(" ").trim();
    const letters = (text: string) => Array.from(text.toLocaleUpperCase()).filter((c) => /\p{L}|\p{N}/u.test(c));
    const initials = words.split(/\s+/).flatMap((w) => letters(w).slice(0, 1));
    const letter = [...initials, ...letters(words)].find((c) => !taken.has(c)) ?? initials[0] ?? "";
    taken.add(letter);
    out.set(reader.key, letter);
  }
  return out;
}

/** The colours a reader's owner can choose from: those of the cycles, and four more. */
export const READER_COLORS = [...CYCLE_COLORS, "#e06c9f", "#5f9e2f", "#3949ab", "#4b4b4b"];

/** The ink of a letter on one of these colours, or on any other: white where it reads (4.5 to 1), else black, which then does. */
export const letterOn = (color: string): string => (contrast("#ffffff", color) >= 4.5 ? "#ffffff" : "#000000");

/** A reader's dot that holds a letter. */
export const dotStyle = (color: string) => ({ background: color, color: letterOn(color) });

/** The colour the app gives a reader nobody chose one for: the place of its name among the readers known. */
export function autoReaderColor(readers: KnownReader[], key: string): string {
  const index = readers.findIndex((r) => r.key === key);
  return READER_COLORS[(index < 0 ? readers.length : index) % READER_COLORS.length];
}

/** Each reader keeps its colour: the one its owner chose, or the one the app gives. */
export function readerColor(readers: KnownReader[], key: string): string {
  return readers.find((r) => r.key === key)?.color || autoReaderColor(readers, key);
}

/** Book → the readers that hold it. */
export function dotsByBook(readers: KnownReader[]): Map<number, ReaderDot[]> {
  const out = new Map<number, ReaderDot[]>();
  const letters = readerLetters(readers);
  for (const reader of readers) {
    const dot = { key: reader.key, name: reader.name, color: readerColor(readers, reader.key), owner: reader.owner, letter: letters.get(reader.key) ?? "" };
    for (const book of reader.books) {
      const dots = out.get(book);
      if (dots) dots.push(dot);
      else out.set(book, [dot]);
    }
  }
  return out;
}

/** The readers holding each book, for every cover drawn anywhere in the app. */
export const ReaderDots = createContext<Map<number, ReaderDot[]>>(new Map());

/**
 * How many books a reader holds, and how many of them are the library's: what was read on it,
 * plus the books sent since that were not on it already (a book sent again replaces its copy).
 */
export function heldCount(books: ReaderBook[], sentSince: Iterable<number>): { all: number; mine: number } {
  const mine = books.filter((b) => b.book !== null);
  const there = new Set(mine.map((b) => b.book));
  let added = 0;
  for (const id of new Set(sentSince)) if (!there.has(id)) added += 1;
  return { all: books.length + added, mine: mine.length + added };
}
