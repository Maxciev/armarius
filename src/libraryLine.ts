// The order in which the answers about the whole library come.
//
// The whole library is asked in several places (the opening, "To organize" written, the folder
// read again, books added, another folder taken), and each answer can take long: an answer that
// comes after a newer one must not replace it. The answer holds no book (session 26 of the
// audit): what changes one book is told to what shows it (`libraryEvents.ts`), and each page asks
// the index again for what it shows.

import type { LibraryView } from "./types";

export class LibraryLine {
  /** Counts every question, in the order they are asked. */
  private clock = 0;
  /** The question whose answer is shown. */
  private shown = 0;

  /** A question for the whole library begins: what it answers is told with this number. */
  ask(): number {
    return ++this.clock;
  }

  /** The answer to a question: the library to show, or null when a newer answer is shown already. */
  answer(asked: number, view: LibraryView): LibraryView | null {
    if (asked < this.shown) return null;
    this.shown = asked;
    return view;
  }
}
