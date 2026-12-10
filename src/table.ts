// The table view of the library: its columns and how each one sorts.
import type { Order } from "./questions";

export type TableColumn = "title" | "authors" | "series" | "seriesIndex" | "cycle" | "cycleIndex" | "published" | "added" | "languages" | "tags" | "formats" | "rating";

/** Every column, in the order they are shown. */
export const TABLE_COLUMNS: TableColumn[] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "added", "languages", "tags", "formats", "rating"];

export const DEFAULT_COLUMNS: TableColumn[] = ["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "formats"];

export interface TableSort {
  column: TableColumn;
  descending: boolean;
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

/**
 * The widths the user gave the columns by dragging their edges, as shares of the table's width
 * (the width each one had in pixels then): the table keeps its proportions when the window
 * changes size. Empty until a column is resized.
 */
export type TableWidths = Partial<Record<TableColumn, number>>;

/** The narrowest a column can be made, in pixels. */
export const MIN_COLUMN = 48;

/**
 * Moves the edge after column `at` by `delta` pixels, the table keeping its width. Widening takes
 * the room from the columns after the edge, the nearest first; narrowing gives it to the next
 * column, the columns before the edge narrowing in turn, the nearest first. None goes below
 * `MIN_COLUMN`.
 */
export function moveEdge(widths: number[], at: number, delta: number): number[] {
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
    const spare = Math.max(next[i] - MIN_COLUMN, 0);
    const taken = Math.min(spare, left);
    next[i] -= taken;
    next[taker] += taken;
    left -= taken;
    if (left <= 0) break;
  }
  return next;
}

/** The grid's columns: the widths given by the user where there are some, else `fallback`. */
export function columnTemplate(columns: TableColumn[], widths: TableWidths, fallback: Record<TableColumn, string>, fallbackShare: Record<TableColumn, number>): string {
  const resized = columns.some((c) => widths[c]);
  if (!resized) return columns.map((c) => fallback[c]).join(" ");
  // a column shown since the others were resized takes its usual share, on the same scale
  return columns.map((c) => `minmax(${MIN_COLUMN}px, ${Math.round(widths[c] ?? fallbackShare[c])}fr)`).join(" ");
}

export function storedWidths(): TableWidths {
  try {
    const stored = JSON.parse(localStorage.getItem(WIDTHS_KEY) ?? "null") as Record<string, unknown> | null;
    if (stored && typeof stored === "object") {
      const out: TableWidths = {};
      for (const column of TABLE_COLUMNS) {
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

export function storeWidths(widths: TableWidths) {
  try {
    if (Object.keys(widths).length) localStorage.setItem(WIDTHS_KEY, JSON.stringify(widths));
    else localStorage.removeItem(WIDTHS_KEY);
  } catch {
    // kept until the window closes
  }
}
