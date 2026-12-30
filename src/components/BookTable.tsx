import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Book } from "../types";
import { cycleOf, fmtIndex } from "../library";
import { fmtPubdate, languageName } from "../sorting";
import { columnOfField, fieldIdOf, fieldText, isFieldColumn, useFields, type Field, type FieldKind, type FieldWords } from "../ownFields";
import { columnTemplate, fitting, floorIn, libraryTable, moveEdge, sameWidths, type BuiltInColumn, type ColumnSet, type TableColumn, type TableSort, type TableWidths } from "../table";
import { keepSettings, useWindowSetting } from "../windowSettings";
import { itemProps, useBookList, type BookListProps, type ListHandlers, type Numbered } from "../bookList";
import { pressBook } from "../dragging";
import { useLines, type LineSource } from "../lines";

const ROW_HEIGHT = 38;

/** Column → its label, and its share of the width (fixed for short values). */
const LABELS: Record<BuiltInColumn, string> = {
  title: "sort.fields.title",
  authors: "sort.fields.authors",
  series: "sort.fields.series",
  seriesIndex: "table.seriesNumber",
  cycle: "sort.fields.cycle",
  cycleIndex: "table.cycleNumber",
  published: "sort.fields.pubdate",
  added: "table.added",
  languages: "sort.fields.languages",
  tags: "sort.fields.tags",
  formats: "table.formats",
  rating: "book.rating",
};
const WIDTHS: Record<BuiltInColumn, string> = {
  // (the title and the author never narrower than their floor, `FLOORS`)
  title: "minmax(200px, 3.6fr)",
  authors: "minmax(120px, 1.5fr)",
  series: "minmax(0, 1.6fr)",
  seriesIndex: "5.5rem",
  cycle: "minmax(0, 1.4fr)",
  cycleIndex: "5.5rem",
  published: "7.5rem",
  added: "7rem",
  languages: "6rem",
  tags: "minmax(0, 1.4fr)",
  formats: "6rem",
  rating: "5rem",
};
/** About the width of each column in pixels on a usual window: the share a column takes when it
 *  is shown again after others were resized. */
const SHARES: Record<BuiltInColumn, number> = {
  title: 330,
  authors: 190,
  series: 200,
  seriesIndex: 88,
  cycle: 180,
  cycleIndex: 88,
  published: 120,
  added: 112,
  languages: 96,
  tags: 180,
  formats: 96,
  rating: 80,
};
const NUMERIC: BuiltInColumn[] = ["seriesIndex", "cycleIndex"];
/** The same for a field of the library's, by its kind. */
const FIELD_WIDTHS: Record<FieldKind, [width: string, share: number]> = {
  text: ["minmax(0, 1.4fr)", 180],
  list: ["minmax(0, 1.4fr)", 180],
  choice: ["minmax(0, 1.2fr)", 150],
  number: ["6rem", 96],
  date: ["7.5rem", 120],
  yesNo: ["5.5rem", 88],
};
/** How far an arrow key moves a column's edge, in pixels. */
const KEY_STEP = 16;

/** What a cell may need to say what it shows: the words, dates and numbers of the language chosen. */
export interface CellWords {
  t: TFunction;
  dateAdded: Intl.DateTimeFormat;
  numbers: Intl.NumberFormat;
  /** What a field of the library's says. */
  own: FieldWords;
}

export function cellWords(t: TFunction, language: string): CellWords {
  return {
    t,
    dateAdded: new Intl.DateTimeFormat(language, { dateStyle: "medium" }),
    numbers: new Intl.NumberFormat(language),
    own: { yes: t("readerBooks.yes"), no: t("readerBooks.no"), language },
  };
}

/**
 * What a table drawn by `BookTable` shows: its columns (`ColumnSet`), the label and the width of
 * each, those whose values are numbers (set to the end of their cell), what a cell shows of a row,
 * and what pressing a row begins (dragging a book of the library). The library's table is
 * `libraryLook`; an e-reader's books are another (`ReaderPage.tsx`).
 */
export interface TableLook<R extends Numbered, C extends string> {
  set: ColumnSet<C>;
  /** What each column is called: a key of the translations… */
  labels: Record<C, string>;
  /** …or its name as it is (a field the user named). */
  names?: Partial<Record<C, string>>;
  widths: Record<C, string>;
  /** About the width of each column in pixels on a usual window: the share a column takes when it is shown again after others were resized. */
  shares: Record<C, number>;
  numeric: readonly C[];
  cell: (row: R, column: C, words: CellWords) => ReactNode;
  press?: (e: PointerEvent<HTMLElement>, id: number) => void;
}

interface Props<R extends Numbered, C extends string> extends BookListProps<R> {
  /** The books' numbers, in the order of the column chosen (the question's: the table orders nothing). */
  ids: readonly number[];
  /** Their lines: asked for as the table scrolls, a place drawn for each until it comes. */
  lines: LineSource<R>;
  scrollRef: RefObject<HTMLElement | null>;
  /** The column the books are in the order of, and which way. */
  sort: TableSort<C>;
  /** A column's head clicked: its order is asked (a second click turns it round). */
  onSort: (sort: TableSort<C>) => void;
  /** What the table shows: the library's columns when none is given. */
  look?: TableLook<R, C>;
}

/** What a column is called. */
export const labelIn = <C extends string>(look: { labels: Record<C, string>; names?: Partial<Record<C, string>> }, column: C, t: TFunction): string =>
  look.names?.[column] ?? t(look.labels[column] as string);

/** What one cell shows of a book, in one of Armarius's own columns. */
function cell(book: Book, column: BuiltInColumn, { dateAdded }: CellWords): ReactNode {
  const cycle = cycleOf(book);
  switch (column) {
    case "title":
      return book.title;
    case "authors":
      return book.authors.join(", ");
    case "series":
      return book.series ?? "";
    case "seriesIndex":
      return book.series ? fmtIndex(book.seriesIndex) : "";
    case "cycle":
      return cycle?.value ?? "";
    case "cycleIndex":
      return fmtIndex(cycle?.index);
    case "published":
      return fmtPubdate(book.pubdate);
    case "added": {
      const added = book.added ? new Date(book.added.replace(" ", "T")) : null;
      return added && !Number.isNaN(added.getTime()) ? dateAdded.format(added) : "";
    }
    case "languages":
      return book.languages.map(languageName).join(", ");
    case "tags":
      return book.tags.join(", ");
    case "formats":
      return book.formats.join(", ");
    case "rating":
      return book.rating ? "★".repeat(Math.round(book.rating / 2)) : "";
  }
}

const looks = new WeakMap<readonly Field[], TableLook<Book, TableColumn>>();

/** The library's table, with its own fields: the same object while they are the same. */
export function libraryLook(fields: readonly Field[]): TableLook<Book, TableColumn> {
  const made = looks.get(fields);
  if (made) return made;
  const byId = new Map(fields.map((field) => [field.id, field]));
  const each = <T,>(of: (field: Field) => T) => Object.fromEntries(fields.map((field) => [columnOfField(field), of(field)]));
  const look: TableLook<Book, TableColumn> = {
    set: libraryTable(fields),
    labels: LABELS,
    names: each((field) => field.name),
    widths: { ...WIDTHS, ...each((field) => FIELD_WIDTHS[field.kind][0]) },
    shares: { ...SHARES, ...each((field) => FIELD_WIDTHS[field.kind][1]) },
    numeric: [...NUMERIC, ...fields.filter((field) => field.kind === "number" && !field.stars).map(columnOfField)],
    cell(book, column, words) {
      if (!isFieldColumn(column)) return cell(book, column, words);
      const field = byId.get(fieldIdOf(column));
      return field ? fieldText(field, book.fields?.[field.id], words.own) : "";
    },
    press: pressBook,
  };
  looks.set(fields, look);
  return look;
}

/** A cell cut by its column's edge says the whole of what it holds under the pointer; one read whole says nothing more. */
function sayWhole(e: MouseEvent<HTMLElement>) {
  const cell = (e.target as HTMLElement).closest<HTMLElement>(".table-cell");
  if (!cell) return;
  if (cell.scrollWidth > cell.clientWidth) cell.title = cell.textContent ?? "";
  else cell.removeAttribute("title");
}

interface RowProps<R extends Numbered, C extends string> {
  /** The book's line; absent while it has not come (its place is drawn). */
  book: R | undefined;
  index: number;
  top: number;
  stop: boolean;
  chosen: boolean;
  canChoose: boolean;
  columns: C[];
  template: string;
  words: CellWords;
  look: TableLook<R, C>;
  handlers: ListHandlers<R>;
}

/**
 * A row of the table. Drawn again only when what it shows changes: scrolling, choosing a book or
 * a key typed elsewhere does not draw every row again (its props are plain values, and the
 * table's handlers, columns and formats stay the same objects).
 */
const TableRow = memo(function TableRow<R extends Numbered, C extends string>({ book, index, top, stop, chosen, canChoose, columns, template, words, look, handlers }: RowProps<R, C>) {
  const style = { transform: `translateY(${top}px)`, gridTemplateColumns: template, height: ROW_HEIGHT };
  if (!book)
    return (
      <div role="row" aria-rowindex={index + 2} aria-busy="true" className="book-table-place" data-index={index} tabIndex={stop ? 0 : -1} style={style}>
        {columns.map((column) => (
          <span key={column} role="cell" className="table-cell" />
        ))}
      </div>
    );
  const item = itemProps(book, { index, stop, chosen }, handlers);
  return (
    <button
      type="button"
      role="row"
      aria-rowindex={index + 2}
      aria-selected={canChoose ? chosen : undefined}
      className="book-table-row"
      style={style}
      {...item}
      // (a book of the library is dragged onto a shelf or the e-reader, in the menu's column, see `dragging.ts`)
      onPointerDown={look.press ? (e) => look.press!(e, book.id) : undefined}
    >
      {columns.map((column) =>
        look.numeric.includes(column) ? (
          <span key={column} role="cell" className="table-cell table-number ellipsis">
            <bdi>{look.cell(book, column, words)}</bdi>
          </span>
        ) : (
          // (read its own way: a title too long loses its end, never its beginning)
          <span key={column} role="cell" className="table-cell ellipsis" dir="auto">
            {look.cell(book, column, words)}
          </span>
        ),
      )}
    </button>
  );
}) as <R extends Numbered, C extends string>(props: RowProps<R, C>) => ReactNode;

/**
 * The library as a table: columns to choose, any column to put the books in order by (the
 * question's order: the table orders nothing); only visible rows are drawn, and the lines of a
 * screen ahead and behind are asked for.
 */
export function BookTable<R extends Numbered = Book, C extends string = TableColumn>({
  ids,
  lines,
  scrollRef,
  sort,
  onSort,
  onOpen,
  selection,
  onSelection,
  onMenu,
  awaited,
  kept,
  look: given,
}: Props<R, C>) {
  const { t, i18n } = useTranslation();
  const fields = useFields();
  const look = given ?? (libraryLook(fields) as unknown as TableLook<R, C>);
  const { set, shares } = look;
  // the columns chosen, and those of them the table's width has room for (the others come back as it widens)
  const keptColumns = useWindowSetting(set.kept.columns) as C[];
  // (a field another library has, or one not asked yet, stays chosen and is not shown)
  const chosen = useMemo(() => {
    const known = set.all.filter((column) => keptColumns.includes(column));
    return known.length ? known : set.all.slice(0, 1);
  }, [keptColumns, set]);
  const tableRef = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState(0);
  useLayoutEffect(() => {
    const table = tableRef.current;
    if (!table) return;
    const update = () => setRoom(table.clientWidth);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(table);
    return () => observer.disconnect();
  }, []);
  const columns = useMemo(() => fitting(chosen, room, set), [chosen, room, set]);
  // (an edge being dragged: the widths as it goes, kept once it is let go)
  const [dragged, setDragged] = useState<TableWidths<C> | null>(null);
  const keptWidths = useWindowSetting(set.kept.widths) as TableWidths<C>;
  const widths = dragged ?? keptWidths;
  useLines(lines);
  const boxRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLDivElement>(null);
  const [offset, setOffset] = useState(0);
  // the edge being dragged: where the pointer started, and the widths of the columns then
  const drag = useRef<{ at: number; x: number; start: number[]; rtl: boolean; last?: TableWidths<C> } | null>(null);

  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const update = () => setOffset(box.offsetTop);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(box);
    return () => observer.disconnect();
  }, [columns]);

  // eslint-disable-next-line react-hooks/incompatible-library -- the React Compiler is not used: the virtualizer is read again at each drawing
  const virtualizer = useVirtualizer({
    count: ids.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 12,
    scrollMargin: offset,
  });

  const list = useBookList<R>({
    ids,
    box: boxRef,
    cols: 1,
    page: () => Math.floor((scrollRef.current?.clientHeight ?? 0) / ROW_HEIGHT) - 1,
    reveal: (index) => (index === 0 ? scrollRef.current?.scrollTo({ top: 0 }) : virtualizer.scrollToIndex(index, { align: "auto" })),
    onOpen,
    selection,
    onSelection,
    onMenu,
  });
  const drawn = virtualizer.getVirtualItems();
  const range: [number, number] = [drawn[0]?.index ?? 0, drawn[drawn.length - 1]?.index ?? 0];

  // The lines of the rows drawn, and of a screen ahead and behind: asked once the table is drawn.
  useEffect(() => {
    if (!ids.length) return;
    const screen = Math.ceil((scrollRef.current?.clientHeight ?? 0) / ROW_HEIGHT) + 1;
    lines.need(ids.slice(Math.max(0, range[0] - screen), Math.min(ids.length, range[1] + 1 + screen)));
  });

  // Where the table is, as the book at its top; and a place to bring back, once the answer is there.
  const top = () => {
    const scroller = scrollRef.current;
    if (!scroller || !ids.length) return null;
    return ids[Math.min(ids.length - 1, Math.max(0, Math.floor((scroller.scrollTop - offset) / ROW_HEIGHT)))] ?? null;
  };
  useEffect(() => kept?.showing(top));
  useLayoutEffect(() => {
    if (!kept || kept.awaited() === null || awaited) return;
    const at = ids.indexOf(kept.take()!);
    if (at > 0) scrollRef.current?.scrollTo({ top: offset + at * ROW_HEIGHT });
  });

  // a second click on the same column turns it round
  const sortOn = (column: C) => onSort({ column, descending: sort.column === column ? !sort.descending : false });

  const toggle = (column: C) => {
    const next = set.all.filter((c) => (c === column ? !chosen.includes(c) : chosen.includes(c)));
    if (!next.length) return;
    keepSettings({ [set.kept.columns]: [...next, ...keptColumns.filter((c) => !set.all.includes(c))] });
  };

  /** The columns as wide as they are on screen now, in pixels. */
  const measured = (): number[] => [...(headRef.current?.children ?? [])].map((cell) => cell.getBoundingClientRect().width);
  const rtl = () => !!headRef.current && getComputedStyle(headRef.current).direction === "rtl";
  const withWidths = (px: number[]): TableWidths<C> => ({ ...widths, ...Object.fromEntries(columns.map((c, i) => [c, px[i]])) });
  const floors = () => columns.map((c) => floorIn(c, set));

  const startDrag = (at: number, e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { at, x: e.clientX, start: measured(), rtl: rtl() };
    document.body.classList.add("resizing-columns");
  };
  const moveDrag = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    if (!d) return;
    // the edge follows the pointer; in a right-to-left table the next column is on the left
    const delta = (e.clientX - d.x) * (d.rtl ? -1 : 1);
    // the hand trembling during a click is not a drag
    if (!d.last && Math.abs(delta) < 3) return;
    const moved = moveEdge(d.start, d.at, delta, floors());
    // an edge that cannot move (its columns at their floors, or under them in a narrow window) is not a drag either
    if (!d.last && sameWidths(moved, d.start)) return;
    d.last = withWidths(moved);
    setDragged(d.last);
  };
  const endDrag = () => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    document.body.classList.remove("resizing-columns");
    // a click that moved nothing (half of a double click, say) keeps nothing
    if (d.last) keepSettings({ [set.kept.widths]: d.last });
    setDragged(null);
  };
  /** The arrow keys move a focused edge too. */
  const keyEdge = (at: number, e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" ? KEY_STEP : e.key === "ArrowLeft" ? -KEY_STEP : 0;
    if (!step) return;
    e.preventDefault();
    const now = measured();
    const moved = moveEdge(now, at, rtl() ? -step : step, floors());
    // nothing moved, nothing kept: the widths measured would be kept as the user's, at the size of this window
    if (sameWidths(moved, now)) return;
    keepSettings({ [set.kept.widths]: withWidths(moved) });
  };
  /** A double click on an edge gives every column its usual width again. */
  const resetWidths = () => keepSettings({ [set.kept.widths]: {} });
  // (the same object while the language stays: the rows are not drawn again for it)
  const words = useMemo(() => cellWords(t, i18n.language), [t, i18n.language]);
  const template = columnTemplate(columns, widths, look.widths, shares, set);
  // The part of the table's width each column takes, in percent: what its edge says to a screen
  // reader, moved before or not. As drawn; about as much until it is.
  const [parts, setParts] = useState<number[]>([]);
  useLayoutEffect(() => {
    const px = [...(headRef.current?.children ?? [])].map((cell) => cell.getBoundingClientRect().width);
    const all = px.reduce((sum, one) => sum + one, 0);
    const next = all > 0 ? px.map((one) => Math.round((one / all) * 100)) : [];
    setParts((was) => (sameWidths(was, next) ? was : next));
  }, [template, room]);
  const part = (at: number): number => {
    if (parts.length === columns.length) return parts[at];
    const about = columns.map((c) => widths[c] ?? shares[c]);
    return Math.round((about[at] / about.reduce((sum, one) => sum + one, 0)) * 100);
  };
  return (
    <>
      <details className="table-columns">
        <summary>{t("table.columns")}</summary>
        <div className="table-columns-list">
          {set.all.map((column) => {
            // (chosen, but the table is too narrow for it now: it comes back as the window widens)
            const away = chosen.includes(column) && !columns.includes(column);
            return (
              <label key={column} className={away ? "table-column-away" : undefined} title={away ? t("table.away") : undefined}>
                <input type="checkbox" checked={chosen.includes(column)} disabled={chosen.length === 1 && chosen.includes(column)} onChange={() => toggle(column)} />{" "}
                <bdi>{labelIn(look, column, t)}</bdi>
              </label>
            );
          })}
        </div>
      </details>
      <div ref={tableRef} className="book-table" role="table" aria-rowcount={ids.length + 1} data-awaited={awaited || undefined} aria-busy={awaited || undefined}>
        <div ref={headRef} className="book-table-head" role="row" style={{ gridTemplateColumns: template }}>
          {columns.map((column, i) => {
            const label = labelIn(look, column, t);
            return (
              <div key={column} role="columnheader" className="table-head-cell" aria-sort={sort.column === column ? (sort.descending ? "descending" : "ascending") : "none"}>
                <button type="button" className={look.numeric.includes(column) ? "table-cell table-number" : "table-cell"} title={label} onClick={() => sortOn(column)}>
                  <span className="ellipsis">{label}</span>
                  <span aria-hidden="true" className="table-arrow">
                    {sort.column === column ? (sort.descending ? "▼" : "▲") : ""}
                  </span>
                </button>
                {i < columns.length - 1 ? (
                  // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- a separator that takes the focus is ARIA's splitter: the arrow keys move it too
                  <div
                    role="separator"
                    aria-orientation="vertical"
                    aria-label={t("table.resize", { column: label })}
                    aria-valuenow={part(i)}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    title={t("table.resize", { column: label })}
                    // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- a separator that takes the focus is ARIA's splitter: the arrow keys move it too
                    tabIndex={0}
                    className="col-resize"
                    onPointerDown={(e) => startDrag(i, e)}
                    onPointerMove={moveDrag}
                    onPointerUp={endDrag}
                    onPointerCancel={endDrag}
                    onLostPointerCapture={endDrag}
                    onDoubleClick={resetWidths}
                    onKeyDown={(e) => keyEdge(i, e)}
                  />
                ) : null}
              </div>
            );
          })}
        </div>
        {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the rows' keys, caught once for all of them */}
        <div
          ref={boxRef}
          className="book-table-body"
          role="rowgroup"
          style={{ height: virtualizer.getTotalSize() }}
          onKeyDown={(e) => {
            // (in a table the left and right arrows lead nowhere)
            if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") list.onKeyDown(e);
          }}
          onKeyUp={list.onKeyUp}
          onFocus={list.onFocus}
          onMouseOver={sayWhole}
        >
          {drawn.map((row) => {
            const id = ids[row.index];
            const place = list.place(id, row.index, range);
            return (
              <TableRow
                key={id}
                book={lines.get(id)}
                index={row.index}
                top={row.start - offset}
                stop={place.stop}
                chosen={place.chosen}
                canChoose={list.canChoose}
                columns={columns}
                template={template}
                words={words}
                look={look}
                handlers={list.handlers}
              />
            );
          })}
        </div>
      </div>
    </>
  );
}
