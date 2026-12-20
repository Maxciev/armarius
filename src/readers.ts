import { createContext } from "react";
import i18n from "i18next";
import { CYCLE_COLORS } from "./library";

/** An e-reader the library knows, with the books it held when last seen (index ids). */
export interface KnownReader {
  key: string;
  name: string;
  profile: string;
  seenAt: string;
  books: number[];
  /** The colour its owner chose for its mark ("#rrggbb"), or none: the app gives one. */
  color?: string | null;
  /** Whose it is: a first name, or none. */
  owner?: string | null;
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
  read: { status: "reading" | "read"; percent: number | null; date: string | null } | null;
  /** Stars given on the reader (KOReader), 1 to 5. */
  rating?: number;
  /** What the library changed since this copy was made. */
  outdated: ("title" | "authors" | "series" | "cover")[];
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
