import type { Filters } from "./finding";

/**
 * A page as it was left: what "back" and "forward" bring again. Its search (the words, the
 * filters, the order of relevance, the smart shelf it came from) and its place, but never the
 * order chosen for the books: that is a preference, the last one chosen holds wherever one goes.
 * (The order of relevance belongs to the words typed, not to that preference: it comes back with
 * them.)
 */
export interface Stop<V> {
  view: V;
  query: string;
  filters: Filters;
  byRelevance: boolean;
  fromShelf: string | null;
  /** How far down the page was. */
  scroll: number;
  /**
   * The first book seen at the top of a list of books, if any: the place is found again by this
   * book, wherever the list now puts it (books may have come or gone since), and only by `scroll`
   * on a page that is not a list of books.
   */
  book: number | null;
}

/** What is kept of the page shown when it is left. */
export interface Shown<V> {
  view: V;
  query: string;
  filters: Filters;
  byRelevance: boolean;
  fromShelf: string | null;
}

/** The page shown as a stop: its search and its place; whatever else is shown is left out. */
export function stopOf<V>(shown: Shown<V>, scroll: number, book: number | null = null): Stop<V> {
  return { view: shown.view, query: shown.query, filters: shown.filters, byRelevance: shown.byRelevance, fromShelf: shown.fromShelf, scroll, book };
}
