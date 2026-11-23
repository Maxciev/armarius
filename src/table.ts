// The table view of the library: its columns and how each one sorts.
import type { Book } from "./types";
import { cycleOf } from "./library";

export type TableColumn = "title" | "authors" | "series" | "seriesIndex" | "cycle" | "cycleIndex" | "published" | "added" | "languages" | "tags" | "formats" | "rating";

/** Every column, in the order they are shown. */
export const TABLE_COLUMNS: TableColumn[] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "added", "languages", "tags", "formats", "rating"];

export const DEFAULT_COLUMNS: TableColumn[] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "formats"];

export interface TableSort {
  column: TableColumn;
  descending: boolean;
}

export const DEFAULT_SORT: TableSort = { column: "added", descending: true };

/** What a column sorts on: text (compared in the user's language) or a number; null is "nothing". */
type Key = string | number | null;

function key(book: Book, column: TableColumn): Key {
  const cycle = cycleOf(book);
  switch (column) {
    case "title":
      return book.sort || book.title;
    case "authors":
      return book.authorSort || book.authors.join(" & ") || null;
    case "series":
      return book.series || null;
    case "seriesIndex":
      return book.series ? book.seriesIndex : null;
    case "cycle":
      return cycle?.value || null;
    case "cycleIndex":
      return cycle?.index ?? null;
    case "published":
      return book.pubdate || null;
    case "added":
      return book.added || null;
    case "languages":
      return book.languages.join(" ") || null;
    case "tags":
      return book.tags.join(", ") || null;
    case "formats":
      return book.formats.join(" ") || null;
    case "rating":
      return book.rating || null;
  }
}

/**
 * What breaks a tie, always in reading order: sorting on the series or the cycle orders by name,
 * then by number inside each one; every other tie falls back on the series, then the title.
 */
const THEN: Record<TableColumn, TableColumn[]> = {
  title: ["authors"],
  authors: ["series", "seriesIndex", "title"],
  series: ["seriesIndex", "title"],
  seriesIndex: ["series", "title"],
  cycle: ["cycleIndex", "seriesIndex", "title"],
  cycleIndex: ["cycle", "seriesIndex", "title"],
  published: ["title"],
  added: ["title"],
  languages: ["authors", "series", "seriesIndex", "title"],
  tags: ["authors", "series", "seriesIndex", "title"],
  formats: ["authors", "series", "seriesIndex", "title"],
  rating: ["authors", "series", "seriesIndex", "title"],
};

/**
 * The books in the order of a column. Books with nothing in that column come last, whichever
 * way the column is sorted.
 */
export function sortForTable(books: Book[], sort: TableSort, language: string): Book[] {
  const collator = new Intl.Collator(language, { sensitivity: "base", numeric: true });
  const compare = (a: Key, b: Key): number => {
    if (typeof a === "number" && typeof b === "number") return a - b;
    return collator.compare(String(a), String(b));
  };
  const columns = [sort.column, ...THEN[sort.column]];
  const rows = books.map((book) => ({ book, keys: columns.map((column) => key(book, column)) }));
  rows.sort((x, y) => {
    for (let i = 0; i < columns.length; i++) {
      const [a, b] = [x.keys[i], y.keys[i]];
      if (a === null && b === null) continue;
      if (a === null) return 1;
      if (b === null) return -1;
      const order = compare(a, b);
      if (order !== 0) return i === 0 && sort.descending ? -order : order;
    }
    return x.book.id - y.book.id;
  });
  return rows.map((row) => row.book);
}

const COLUMNS_KEY = "librarian.table.columns";
const SORT_KEY = "librarian.table.sort";

/** The columns the user chose to show, on this device. */
export function storedColumns(): TableColumn[] {
  try {
    const stored = JSON.parse(localStorage.getItem(COLUMNS_KEY) ?? "null") as unknown;
    if (Array.isArray(stored)) {
      const known = TABLE_COLUMNS.filter((column) => stored.includes(column));
      if (known.length) return known;
    }
  } catch {
    // the default columns will do
  }
  return DEFAULT_COLUMNS;
}

export function storeColumns(columns: TableColumn[]) {
  try {
    localStorage.setItem(COLUMNS_KEY, JSON.stringify(columns));
  } catch {
    // kept until the window closes
  }
}

export function storedSort(): TableSort {
  try {
    const stored = JSON.parse(localStorage.getItem(SORT_KEY) ?? "null") as Partial<TableSort> | null;
    if (stored && TABLE_COLUMNS.includes(stored.column as TableColumn)) return { column: stored.column as TableColumn, descending: !!stored.descending };
  } catch {
    // the default order will do
  }
  return DEFAULT_SORT;
}

export function storeSort(sort: TableSort) {
  try {
    localStorage.setItem(SORT_KEY, JSON.stringify(sort));
  } catch {
    // kept until the window closes
  }
}
