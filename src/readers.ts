import { createContext } from "react";
import { CYCLE_COLORS } from "./library";

/** An e-reader the library knows, with the books it held when last seen (index ids). */
export interface KnownReader {
  key: string;
  name: string;
  profile: string;
  seenAt: string;
  books: number[];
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
}

/** Each reader keeps its colour: the place of its name among the readers known. */
export function readerColor(readers: KnownReader[], key: string): string {
  const index = readers.findIndex((r) => r.key === key);
  return CYCLE_COLORS[(index < 0 ? readers.length : index) % CYCLE_COLORS.length];
}

/** Book → the readers that hold it. */
export function dotsByBook(readers: KnownReader[]): Map<number, ReaderDot[]> {
  const out = new Map<number, ReaderDot[]>();
  for (const reader of readers) {
    const dot = { key: reader.key, name: reader.name, color: readerColor(readers, reader.key) };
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
