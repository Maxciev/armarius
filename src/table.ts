// The table view of the library: its columns and how each one sorts.
import { columnOfField, isFieldColumn, type Field, type FieldColumn, type FieldKind } from "./ownFields";
import type { BuiltInOrder, Order } from "./questions";
import { SETTINGS, TABLE_COLUMNS as COLUMNS, type BuiltInColumn, type TableColumn } from "./windowSettings";

export type { BuiltInColumn, TableColumn } from "./windowSettings";

/** Every column of Armarius's own, in the order they are shown. */
export const TABLE_COLUMNS: BuiltInColumn[] = [...COLUMNS];

export const DEFAULT_COLUMNS: TableColumn[] = SETTINGS.columns.usual;

export interface TableSort<C extends string = TableColumn> {
  column: C;
  descending: boolean;
}

/**
 * A table's columns, for the library's table and any other drawn by `BookTable` (an e-reader's
 * books, session 65): every column in the order shown, the room each needs, the order they leave
 * a narrow table in, the narrowest each is drawn, and the names of the settings that keep the
 * columns chosen and their widths (`windowSettings.ts`).
 */
export interface ColumnSet<C extends string> {
  all: readonly C[];
  room: Record<C, number>;
  leaving: readonly C[];
  floors: Partial<Record<C, number>>;
  kept: { columns: "columns"; widths: "widths" } | { columns: "readerColumns"; widths: "readerWidths" };
}

/** The index's order for each column (sessions 25 and 26 of the audit: the table orders nothing). */
export const TABLE_ORDERS: Record<BuiltInColumn, BuiltInOrder> = {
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
/** The order a column's head asks: a field's is its own. */
export const orderOfColumn = (column: TableColumn): Order => (isFieldColumn(column) ? column : TABLE_ORDERS[column]);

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
export const ROOM: Record<BuiltInColumn, number> = {
  title: 206,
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
/** The room a field's column needs, by its kind: as wide as the column of Armarius's own that shows as much. */
const FIELD_ROOM: Record<FieldKind, number> = { text: 100, list: 100, choice: 100, number: 88, date: 120, yesNo: 80 };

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

/** Whether an edge moved nothing: the same widths, column by column. */
export function sameWidths(a: number[], b: number[]): boolean {
  return a.length === b.length && a.every((width, i) => width === b[i]);
}

/**
 * The grid's columns: the widths given by the user where there are some, else `fallback`.
 *
 * When the only columns left are those that never leave (each has a floor: the title and the
 * author), a table narrower than their floors together is shared between them as their floors
 * are, 200 to 120: the floors are theirs in a table of 324 pixels and more, and under it the
 * table is no wider than its page, which had to be scrolled sideways in a window under 444.
 */
export function columnTemplate<C extends string = TableColumn>(
  columns: C[],
  widths: TableWidths<C>,
  fallback: Record<C, string>,
  fallbackShare: Record<C, number>,
  set: Pick<ColumnSet<C>, "floors"> = library<C>(),
): string {
  const resized = columns.some((c) => widths[c]);
  // a column shown since the others were resized takes its usual share, on the same scale
  const tracks = resized ? columns.map((c) => `minmax(${floorIn(c, set)}px, ${Math.round(widths[c] ?? fallbackShare[c])}fr)`) : columns.map((c) => fallback[c]);
  if (!columns.length || columns.some((c) => set.floors[c] === undefined)) return tracks.join(" ");
  const together = columns.reduce((sum, c) => sum + floorIn(c, set), 0);
  return tracks
    .map((track, i) => {
      const floor = floorIn(columns[i], set);
      return track.replace(`minmax(${floor}px,`, `minmax(min(${floor}px, ${Math.floor((floor / together) * 100)}%),`);
    })
    .join(" ");
}

/**
 * The library's table: Armarius's columns, then the library's own fields in the user's order;
 * their room and floors, where its choices are kept. A field was asked for by name: its column
 * leaves a narrow table after those every library has, but the series and its number, the last
 * field first.
 */
export function libraryTable(fields: readonly Field[]): ColumnSet<TableColumn> {
  const own: FieldColumn[] = fields.map(columnOfField);
  const late = LEAVING.indexOf("seriesIndex");
  return {
    all: [...TABLE_COLUMNS, ...own],
    room: { ...ROOM, ...Object.fromEntries(fields.map((field) => [columnOfField(field), FIELD_ROOM[field.kind]])) },
    leaving: [...LEAVING.slice(0, late), ...[...own].reverse(), ...LEAVING.slice(late)],
    floors: FLOORS,
    kept: { columns: "columns", widths: "widths" },
  };
}

/** The library's table with no field. */
export const LIBRARY_TABLE: ColumnSet<TableColumn> = libraryTable([]);

/** The library's table, where a function is called without a set (the library's own calls). */
function library<C extends string>(): ColumnSet<C> {
  return LIBRARY_TABLE as unknown as ColumnSet<C>;
}
