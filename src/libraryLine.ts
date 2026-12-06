// The library as the window shows it, and the order in which what changes it comes.
//
// The whole library is asked in several places (the opening, "To organize" written, the folder
// read again, books added, another folder taken), and each answer can take long: an answer that
// comes after a newer one must not replace it. One book changed (marked read, its card saved,
// its cover changed) changes that book alone, without asking the whole library again; a whole
// library asked before that change and answering after it gets the change put back on top.

import type { Book, LibraryView } from "./types";

type Change = { at: number; book: Book } | { at: number; gone: number };

export class LibraryLine {
  /** Counts every question and every change, in the order they happen. */
  private clock = 0;
  /** The question whose answer is shown, or the latest change that started from nothing. */
  private shown = 0;
  /** The changes of single books since the oldest question still out could have seen them. */
  private changes: Change[] = [];

  /** A question for the whole library begins: what it answers is told with this number. */
  ask(): number {
    return ++this.clock;
  }

  /**
   * The answer to a question: the library to show, or null when a newer answer is shown already.
   * The books changed since the question was asked are put back on top. `fresh`: another
   * library, where the changes made to the one before mean nothing.
   */
  answer(asked: number, view: LibraryView, fresh = false): LibraryView | null {
    if (asked < this.shown) return null;
    this.shown = asked;
    if (fresh) this.changes = [];
    const later = this.changes.filter((change) => change.at > asked);
    // (an answer to a question asked later holds the changes made before it)
    this.changes = later;
    return later.length ? replay(view, later) : view;
  }

  /** Books changed one by one: they replace their old selves in `view`, or join it when they are new. */
  change(view: LibraryView | null, books: Book[]): LibraryView | null {
    if (!books.length) return view;
    const at = ++this.clock;
    const changes: Change[] = books.map((book) => ({ at, book }));
    this.changes.push(...changes);
    return view && replay(view, changes);
  }

  /** Books that left the library (removed): they leave `view`. */
  drop(view: LibraryView | null, ids: number[]): LibraryView | null {
    if (!ids.length) return view;
    const at = ++this.clock;
    const changes: Change[] = ids.map((gone) => ({ at, gone }));
    this.changes.push(...changes);
    return view && replay(view, changes);
  }
}

/**
 * The view with the changes made on it, in their order; the other books are the same objects. A
 * book changed that the view does not hold came to the library (from outside, the folder being
 * watched): it is put at the end, the window orders the books itself.
 */
function replay(view: LibraryView, changes: Change[]): LibraryView {
  const books = new Map<number, Book | null>();
  for (const change of changes) books.set("book" in change ? change.book.id : change.gone, "book" in change ? change.book : null);
  let touched = false;
  const out: Book[] = [];
  const held = new Set<number>();
  for (const book of view.books) {
    held.add(book.id);
    if (!books.has(book.id)) {
      out.push(book);
      continue;
    }
    touched = true;
    const now = books.get(book.id);
    if (now) out.push(now);
  }
  for (const [id, book] of books) {
    if (book && !held.has(id)) {
      out.push(book);
      touched = true;
    }
  }
  return touched ? { ...view, books: out } : view;
}
