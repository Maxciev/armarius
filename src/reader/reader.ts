// The reader as its tools see it: the book open, where it is, what can be asked of it. Every part
// under `src/reader/` is given this one object, and nothing of the component that holds it
// (`components/BookReader.tsx`); what a tool is, is in `tools.ts`.

import type { ComponentType } from "react";
import type { Book } from "../types";
import type { BookLook, ReadingLook, ReadingStart } from "../reading";
import type { TocItem, View } from "../vendor/foliate-js/view.js";

/** Where the reader is, as the engine last said it. */
export interface Where {
  /** The part of the book read, 0 to 1. */
  fraction: number;
  /** The chapter's name, as the contents say it; and its address there. */
  label: string;
  href: string | null;
  /** The page shown and how many there are: among the files of the book, in the whole book, in the chapter. */
  page?: [number, number];
  /** Of two pages shown together, the second (a comic, a PDF). */
  pageTo?: number;
  ofBook?: [number, number];
  ofChapter?: [number, number];
}

/** A place to go to: an address of the book (`href`, a CFI), or a part of it. */
export type Target = string | { fraction: number };

/** A passage selected in a page. */
export interface Passage {
  text: string;
  /** The passage in its page. Its place in the file is `view.getCFI(index, range)`. */
  range: Range;
  doc: Document;
  /** The part of the book its page is in, as the engine counts them. */
  index: number;
  /** What shows of it, in pixels from the corner of the stage. */
  box: { left: number; top: number; right: number; bottom: number };
  /** Selected by a finger. */
  touch?: boolean;
}

export interface Reader {
  book: Book;
  /** Its card changed: the library shows it, and `book` is the new one. */
  onBook: (book: Book) => void;
  /** The format it is read in; null when it has none the reader shows. */
  format: string | null;
  /** The engine's view: null until the book's file is read, and there as soon as `ready`. */
  view: View | null;
  /** The book is open, at its place. */
  ready: boolean;
  toc: TocItem[];
  /** Its pages do not flow: a PDF, a comic, an EPUB of pages. Known once `ready`. */
  fixed: boolean;
  /** Its tab is the one shown: a book left for the library, or another book, stays open behind. */
  shown: boolean;
  /** It is read from right to left: as it says, or as was chosen for it. */
  rtl: boolean;
  at: Where;
  look: ReadingLook;
  onLook: (look: ReadingLook) => void;
  /** What was chosen for this book alone: how its pages are shown when they do not flow. */
  own: BookLook;
  onOwn: (own: BookLook) => void;
  /**
   * What was asked when the book was last opened from elsewhere (`readBook`), once its place was
   * gone to: a new object each time it is asked again. Its words (`find`) are for "Search".
   */
  start: ReadingStart | null;
  /** The panel open, by its tool's name; null for none. */
  panel: string | null;
  /** Opens a tool's panel in place of the one open, or closes it (null). */
  open: (panel: string | null) => void;
  /** Goes to a place of the book. A place that cannot be reached is said; nothing is thrown. */
  goTo: (target: Target) => Promise<void>;
  /** The next page, or the one before; a page turned forward counts as reading. */
  turn: (by: 1 | -1) => void;
  /**
   * What a tool keeps while the book is open, by its name: read by its button, its panel and what
   * it draws over the page. Forgotten when the book's tab is closed.
   */
  kept: Readonly<Record<string, unknown>>;
  keep: (tool: string, value: unknown) => void;
}

/** A part of a tool that is drawn: it is given the reader. */
export type ReaderPart = ComponentType<{ reader: Reader }>;
