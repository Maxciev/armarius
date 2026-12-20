// The table view of the library: its columns and how each one sorts.
import type { Order } from "./questions";

export type TableColumn = "title" | "authors" | "series" | "seriesIndex" | "cycle" | "cycleIndex" | "published" | "added" | "languages" | "tags" | "formats" | "rating";

/** Every column, in the order they are shown. */
export const TABLE_COLUMNS: TableColumn[] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "added", "languages", "tags", "formats", "rating"];

export const DEFAULT_COLUMNS: TableColumn[] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "formats"];

export interface TableSort<C extends string = TableColumn> {
  column: C;
  descending: boolean;
}

/**
 * A table's columns, for the library's table and any other drawn by `BookTable` (an e-reader's
 * books, session 65): every column in the order shown, those shown at first, the room each needs,
 * the order they leave a narrow table in, the narrowest each is drawn, and where the columns
 * chosen and their widths are kept on this device.
 */
export interface ColumnSet<C extends string> {
  all: readonly C[];
  defaults: readonly C[];
  room: Record<C, number>;
  leaving: readonly C[];
  floors: Partial<Record<C, number>>;
  keys: { columns: string; widths: string };
}

export const DEFAULT_SORT: TableSort = { column: "added", descending: true };

/** The index's order for each column (sessions 25 and 26 of the audit: the table orders nothing). */
export const TABLE_ORDERS: Record<TableColumn, Order> = {
  title: "title",
  authors: "author",
  series: "series",
  seriesIndex: "seriesIndex",
  cycle: "cycle",
  cycleIndex: "cycleIndex",
  published: "published",
  added: "added",
  languages: "languages",
  tags: "tags",
  formats: "formats",
  rating: "rating",
};

const COLUMNS_KEY = "armarius.table.columns";
const SORT_KEY = "armarius.table.sort";
const WIDTHS_KEY = "armarius.table.widths";

/** The columns the user chose to show, on this device (of the library's table, or of `set`'s). */
export function storedColumns<C extends string = TableColumn>(set: ColumnSet<C> = library<C>()): C[] {
  try {
    const stored = JSON.parse(localStorage.getItem(set.keys.columns) ?? "null") as unknown;
    if (Array.isArray(stored)) {
      const known = set.all.filter((column) => stored.includes(column));
      if (known.length) return known;
    }
  } catch {
    // the default columns will do
  }
  return [...set.defaults];
}

export function storeColumns<C extends string = TableColumn>(columns: C[], set: ColumnSet<C> = library<C>()) {
  try {
    localStorage.setItem(set.keys.columns, JSON.stringify(columns));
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

/**
 * The widths the user gave the columns by dragging their edges, as shares of the table's width
 * (the width each one had in pixels then): the table keeps its proportions when the window
 * changes size. Empty until a column is resized.
 */
export type TableWidths<C extends string = TableColumn> = Partial<Record<C, number>>;

/** The narrowest a column can be made, in pixels. */
export const MIN_COLUMN = 48;

/** The narrowest the title and the author are ever drawn, in pixels, whatever the window and the widths given. */
export const FLOORS: Partial<Record<TableColumn, number>> = { title: 200, authors: 120 };

/** The narrowest a column can be made, in pixels: its floor, or `MIN_COLUMN`. */
export function floorOf(column: TableColumn): number {
  return floorIn(column, LIBRARY_TABLE);
}

/** The narrowest a column of `set`'s table can be made, in pixels. */
export function floorIn<C extends string>(column: C, set: Pick<ColumnSet<C>, "floors">): number {
  return set.floors[column] ?? MIN_COLUMN;
}

/**
 * The room each column needs to be read, in pixels: a table narrower than what its columns need
 * shows fewer of them (`fitting`). The fixed columns as wide as they are drawn; a name, about a
 * dozen letters.
 */
export const ROOM: Record<TableColumn, number> = {
  title: 200,
  authors: 120,
  series: 100,
  seriesIndex: 88,
  cycle: 100,
  cycleIndex: 88,
  published: 120,
  added: 112,
  languages: 96,
  tags: 100,
  formats: 96,
  rating: 80,
};

/** The order in which the columns leave a table too narrow for them, the first first. The title and the author never leave. */
export const LEAVING: TableColumn[] = ["rating", "tags", "languages", "cycleIndex", "cycle", "added", "formats", "published", "seriesIndex", "series"];

/**
 * The columns chosen that a table `width` pixels wide shows: those that do not fit leave in the
 * order of `LEAVING`, and come back in the reverse order as it widens. The choice itself is
 * not changed: a column away is still chosen. A width not known yet (0) shows them all.
 */
export function fitting<C extends string = TableColumn>(columns: C[], width: number, set: Pick<ColumnSet<C>, "room" | "leaving"> = library<C>()): C[] {
  if (!(width > 0)) return columns;
  let shown = columns;
  const need = () => shown.reduce((sum, column) => sum + set.room[column], 0);
  for (const column of set.leaving) {
    if (need() <= width) break;
    shown = shown.filter((c) => c !== column);
  }
  return shown;
}

/**
 * Moves the edge after column `at` by `delta` pixels, the table keeping its width. Widening takes
 * the room from the columns after the edge, the nearest first; narrowing gives it to the next
 * column, the columns before the edge narrowing in turn, the nearest first. None goes below its
 * floor (`floors`, one for each column; else `MIN_COLUMN`).
 */
export function moveEdge(widths: number[], at: number, delta: number, floors?: number[]): number[] {
  if (at < 0 || at >= widths.length - 1 || delta === 0) return widths;
  const next = [...widths];
  // the columns that give room, nearest first, and the one that receives it
  const givers =
    delta > 0
      ? widths.map((_, i) => i).slice(at + 1)
      : widths
          .map((_, i) => i)
          .slice(0, at + 1)
          .reverse();
  const taker = delta > 0 ? at : at + 1;
  let left = Math.abs(delta);
  for (const i of givers) {
    const spare = Math.max(next[i] - (floors?.[i] ?? MIN_COLUMN), 0);
    const taken = Math.min(spare, left);
    next[i] -= taken;
    next[taker] += taken;
    left -= taken;
    if (left <= 0) break;
  }
  return next;
}

/** The grid's columns: the widths given by the user where there are some, else `fallback`. */
export function columnTemplate<C extends string = TableColumn>(
  columns: C[],
  widths: TableWidths<C>,
  fallback: Record<C, string>,
  fallbackShare: Record<C, number>,
  set: Pick<ColumnSet<C>, "floors"> = library<C>(),
): string {
  const resized = columns.some((c) => widths[c]);
  if (!resized) return columns.map((c) => fallback[c]).join(" ");
  // a column shown since the others were resized takes its usual share, on the same scale
  return columns.map((c) => `minmax(${floorIn(c, set)}px, ${Math.round(widths[c] ?? fallbackShare[c])}fr)`).join(" ");
}

export function storedWidths<C extends string = TableColumn>(set: ColumnSet<C> = library<C>()): TableWidths<C> {
  try {
    const stored = JSON.parse(localStorage.getItem(set.keys.widths) ?? "null") as Record<string, unknown> | null;
    if (stored && typeof stored === "object") {
      const out: TableWidths<C> = {};
      for (const column of set.all) {
        const value = stored[column];
        if (typeof value === "number" && Number.isFinite(value) && value > 0) out[column] = value;
      }
      return out;
    }
  } catch {
    // the usual widths will do
  }
  return {};
}

export function storeWidths<C extends string = TableColumn>(widths: TableWidths<C>, set: ColumnSet<C> = library<C>()) {
  try {
    if (Object.keys(widths).length) localStorage.setItem(set.keys.widths, JSON.stringify(widths));
    else localStorage.removeItem(set.keys.widths);
  } catch {
    // kept until the window closes
  }
}

/** The library's table: its columns, their room and floors, where its choices are kept. */
export const LIBRARY_TABLE: ColumnSet<TableColumn> = {
  all: TABLE_COLUMNS,
  defaults: DEFAULT_COLUMNS,
  room: ROOM,
  leaving: LEAVING,
  floors: FLOORS,
  keys: { columns: COLUMNS_KEY, widths: WIDTHS_KEY },
};

/** The library's table, where a function is called without a set (the library's own calls). */
function library<C extends string>(): ColumnSet<C> {
  return LIBRARY_TABLE as unknown as ColumnSet<C>;
}
