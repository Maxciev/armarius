// The lines of the books the wall and the table draw (session 25 of the audit): asked of the index
// by their numbers (`library_lines`), a few at a time, as the page scrolls; kept, up to
// `LINES_KEPT`; drawn in place of the place each one holds until it comes. The list itself (the
// numbers in order) is the question's (`asking.ts`); a line is what one book shows.

import { useMemo, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Book } from "./types";

/**
 * How many lines are kept. A screen of the wall holds some 20 covers, of the table some 25
 * rows; with a screen ahead and behind, 2,000 lines are many screens of each, a few hundred
 * kilobytes, and the lines of a long scroll back come again at once.
 */
export const LINES_KEPT = 2000;

/** Where lines come from: the index, or the books a page already holds. */
export interface LineSource<R = Book> {
  /** The line of a book, when it is there. */
  get(id: number): R | undefined;
  /** These lines are wanted soon (drawn, or a screen away): asked when they are not there. `who`: the list that wants them. */
  need(ids: readonly number[], who?: string): void;
  subscribe(listener: () => void): () => void;
  /** Changes each time a line comes or changes. */
  version(): number;
}

/** The lines of a list the page holds whole (a series, an author's books): nothing to ask. */
export function heldLines<R extends { id: number } = Book>(books: readonly R[]): LineSource<R> {
  const byId = new Map(books.map((b) => [b.id, b]));
  return { get: (id) => byId.get(id), need: () => {}, subscribe: () => () => {}, version: () => 0 };
}

/** What asks for lines: `library_lines` in the application, something else in a test. */
export type AskLines = (ids: number[]) => Promise<Book[]>;

export const askIndexLines: AskLines = (ids) => invoke<Book[]>("library_lines", { ids });

/** How many lines one question asks when many books are wanted at once (an action on a whole series). */
const LINES_ASKED = 500;

/**
 * The lines kept. Each line asked is asked once while it is out; the lines wanted in one drawing
 * are asked together (one question for a screen). When there are more than `LINES_KEPT`, the
 * lines asked longest ago go, never those wanted last.
 */
export class Lines implements LineSource {
  private lines = new Map<number, Book>();
  private out = new Set<number>();
  private wanted: number[] = [];
  private queued = false;
  private listeners = new Set<() => void>();
  private stamp = 0;
  /** The lines each list wanted last: kept whatever else comes. */
  private recent = new Map<string, Set<number>>();
  /** Changes when the library changes whole: what was out before is not kept. */
  private turn = 0;

  constructor(
    private ask: AskLines,
    private kept = LINES_KEPT,
  ) {}

  get(id: number): Book | undefined {
    return this.lines.get(id);
  }

  /**
   * The lines of these books, in their order, for an action on them (books chosen, a series'
   * menu): those kept, the others asked of the index and not kept (an action on 5,000 books does
   * not push out the lines drawn). A book the index does not hold is left out.
   */
  async all(ids: readonly number[]): Promise<Book[]> {
    const missing = ids.filter((id) => !this.lines.has(id));
    const asked = new Map<number, Book>();
    for (let from = 0; from < missing.length; from += LINES_ASKED) for (const book of await this.ask(missing.slice(from, from + LINES_ASKED))) asked.set(book.id, book);
    return ids.flatMap((id) => this.lines.get(id) ?? asked.get(id) ?? []);
  }

  /** How many lines are kept now. */
  get size(): number {
    return this.lines.size;
  }

  need(ids: readonly number[], who = "list") {
    this.recent.set(who, new Set(ids));
    for (const id of ids) {
      const line = this.lines.get(id);
      if (line) {
        // (kept longer: asked last)
        this.lines.delete(id);
        this.lines.set(id, line);
      } else if (!this.out.has(id)) {
        this.out.add(id);
        this.wanted.push(id);
      }
    }
    if (this.wanted.length && !this.queued) {
      this.queued = true;
      queueMicrotask(() => this.send());
    }
  }

  /** Asks again for lines kept (a cover made, a book changed with no card given back). */
  again(ids: readonly number[]) {
    for (const id of ids) {
      if (!this.out.has(id)) {
        this.out.add(id);
        this.wanted.push(id);
      }
    }
    if (this.wanted.length && !this.queued) {
      this.queued = true;
      queueMicrotask(() => this.send());
    }
  }

  /**
   * Books as a command gave them back: their lines now. What the window knows of a line beside
   * the book (its readers) stays.
   */
  put(books: readonly Book[]) {
    if (!books.length) return;
    for (const book of books) {
      const was = this.lines.get(book.id) as (Book & { readers?: string[] }) | undefined;
      this.lines.delete(book.id);
      this.lines.set(book.id, was && "readers" in was && !("readers" in book) ? ({ ...book, readers: was.readers } as Book) : book);
    }
    this.trim();
    this.changed();
  }

  /** Books gone: their lines go. */
  drop(ids: readonly number[]) {
    let any = false;
    for (const id of ids) any = this.lines.delete(id) || any;
    if (any) this.changed();
  }

  /** Another library, or the same read again whole: every line is asked again. */
  clear() {
    this.turn += 1;
    this.lines.clear();
    this.out.clear();
    this.wanted = [];
    this.changed();
  }

  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  version = () => this.stamp;

  private changed() {
    this.stamp += 1;
    for (const listener of this.listeners) listener();
  }

  private send() {
    this.queued = false;
    const ids = this.wanted;
    this.wanted = [];
    if (!ids.length) return;
    const turn = this.turn;
    const settle = (books: Book[]) => {
      if (turn !== this.turn) return;
      for (const id of ids) this.out.delete(id);
      for (const book of books) {
        this.lines.delete(book.id);
        this.lines.set(book.id, book);
      }
      this.trim();
      this.changed();
    };
    // (lines that could not be asked are asked again when next wanted: at the next drawing, not
    // at once, which would ask an index that cannot answer over and over)
    this.ask(ids).then(settle, () => {
      if (turn === this.turn) for (const id of ids) this.out.delete(id);
    });
  }

  private trim() {
    if (this.lines.size <= this.kept) return;
    const wanted = [...this.recent.values()];
    for (const id of this.lines.keys()) {
      if (this.lines.size <= this.kept) break;
      if (!wanted.some((some) => some.has(id))) this.lines.delete(id);
    }
  }
}

/** Draws again when a line comes or changes. */
export function useLines(source: LineSource<unknown>): number {
  return useSyncExternalStore(source.subscribe, source.version);
}

/**
 * The lines of these books, drawn again only when one of them comes or changes: not at each line
 * the wall asks while it scrolls (what holds the reading tabs is the whole window).
 */
export function useLinesOf(source: LineSource, ids: readonly number[]): ReadonlyMap<number, Book> {
  const some = useMemo(() => new SomeLines(source, ids), [source, ids]);
  return useSyncExternalStore(source.subscribe, some.snapshot);
}

/** The lines of some books, the same map for as long as none of them changes. */
class SomeLines {
  private last = new Map<number, Book>();

  constructor(
    private source: LineSource,
    private ids: readonly number[],
  ) {}

  snapshot = (): ReadonlyMap<number, Book> => {
    const now = new Map<number, Book>();
    for (const id of this.ids) {
      const line = this.source.get(id);
      if (line) now.set(id, line);
    }
    if (now.size === this.last.size && [...now].every(([id, line]) => this.last.get(id) === line)) return this.last;
    this.last = now;
    return now;
  };
}
