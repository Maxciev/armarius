import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Book } from "../types";
import { cycleOf, fmtIndex } from "../library";
import { fmtPubdate, languageName } from "../sorting";
import { TABLE_COLUMNS, columnTemplate, fitting, floorOf, moveEdge, storeColumns, storeWidths, storedColumns, storedWidths, type TableColumn, type TableSort, type TableWidths } from "../table";
import { itemProps, useBookList, type BookListProps, type ListHandlers } from "../bookList";
import { pressBook } from "../dragging";
import { useLines, type LineSource } from "../lines";

const ROW_HEIGHT = 38;

/** Column → its label, and its share of the width (fixed for short values). */
const LABELS: Record<TableColumn, string> = {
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
const WIDTHS: Record<TableColumn, string> = {
  // (the title and the author never narrower than their floor, `FLOORS`)
  title: "minmax(200px, 2fr)",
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
const SHARES: Record<TableColumn, number> = {
  title: 260,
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
const NUMERIC: TableColumn[] = ["seriesIndex", "cycleIndex"];
/** How far an arrow key moves a column's edge, in pixels. */
const KEY_STEP = 16;

interface Props extends BookListProps {
  /** The books' numbers, in the order of the column chosen (the question's: the table orders nothing). */
  ids: readonly number[];
  /** Their lines: asked for as the table scrolls, a place drawn for each until it comes. */
  lines: LineSource;
  scrollRef: RefObject<HTMLElement | null>;
  /** The column the books are in the order of, and which way. */
  sort: TableSort;
  /** A column's head clicked: its order is asked (a second click turns it round). */
  onSort: (sort: TableSort) => void;
}

/** What one cell shows of a book. */
function cell(book: Book, column: TableColumn, dateAdded: Intl.DateTimeFormat): ReactNode {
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

interface RowProps {
  /** The book's line; absent while it has not come (its place is drawn). */
  book: Book | undefined;
  index: number;
  top: number;
  stop: boolean;
  chosen: boolean;
  canChoose: boolean;
  columns: TableColumn[];
  template: string;
  dateAdded: Intl.DateTimeFormat;
  handlers: ListHandlers;
}

/**
 * A row of the table. Drawn again only when what it shows changes: scrolling, choosing a book or
 * a key typed elsewhere does not draw every row again (its props are plain values, and the
 * table's handlers, columns and formats stay the same objects).
 */
const TableRow = memo(function TableRow({ book, index, top, stop, chosen, canChoose, columns, template, dateAdded, handlers }: RowProps) {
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
      // (dragged onto a shelf or the e-reader, in the menu's column, see `dragging.ts`)
      onPointerDown={(e) => pressBook(e, book.id)}
    >
      {columns.map((column) => (
        <span key={column} role="cell" className={NUMERIC.includes(column) ? "table-cell table-number ellipsis" : "table-cell ellipsis"}>
          <bdi>{cell(book, column, dateAdded)}</bdi>
        </span>
      ))}
    </button>
  );
});

/**
 * The library as a table: columns to choose, any column to put the books in order by (the
 * question's order: the table orders nothing); only visible rows are drawn, and the lines of a
 * screen ahead and behind are asked for.
 */
export function BookTable({ ids, lines, scrollRef, sort, onSort, onOpen, selection, onSelection, onMenu, awaited, kept }: Props) {
  const { t, i18n } = useTranslation();
  // the columns chosen, and those of them the table's width has room for (the others come back as it widens)
  const [chosen, setColumns] = useState<TableColumn[]>(storedColumns);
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
  const columns = useMemo(() => fitting(chosen, room), [chosen, room]);
  const [widths, setWidths] = useState<TableWidths>(storedWidths);
  useLines(lines);
  const boxRef = useRef<HTMLDivElement>(null);
  const headRef = useRef<HTMLDivElement>(null);
  const [offset, setOffset] = useState(0);
  // the edge being dragged: where the pointer started, and the widths of the columns then
  const drag = useRef<{ at: number; x: number; start: number[]; rtl: boolean; last?: TableWidths } | null>(null);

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

  const list = useBookList({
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
  const sortOn = (column: TableColumn) => onSort({ column, descending: sort.column === column ? !sort.descending : false });

  const toggle = (column: TableColumn) => {
    const next = TABLE_COLUMNS.filter((c) => (c === column ? !chosen.includes(c) : chosen.includes(c)));
    if (!next.length) return;
    setColumns(next);
    storeColumns(next);
  };

  /** The columns as wide as they are on screen now, in pixels. */
  const measured = (): number[] => [...(headRef.current?.children ?? [])].map((cell) => cell.getBoundingClientRect().width);
  const rtl = () => !!headRef.current && getComputedStyle(headRef.current).direction === "rtl";
  const withWidths = (px: number[]): TableWidths => ({ ...widths, ...Object.fromEntries(columns.map((c, i) => [c, px[i]])) });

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
    d.last = withWidths(moveEdge(d.start, d.at, delta, columns.map(floorOf)));
    setWidths(d.last);
  };
  const endDrag = () => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    document.body.classList.remove("resizing-columns");
    // a click that moved nothing (half of a double click, say) keeps nothing
    if (d.last) storeWidths(d.last);
  };
  /** The arrow keys move a focused edge too. */
  const keyEdge = (at: number, e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" ? KEY_STEP : e.key === "ArrowLeft" ? -KEY_STEP : 0;
    if (!step) return;
    e.preventDefault();
    const next = withWidths(moveEdge(measured(), at, rtl() ? -step : step, columns.map(floorOf)));
    setWidths(next);
    storeWidths(next);
  };
  /** A double click on an edge gives every column its usual width again. */
  const resetWidths = () => {
    setWidths({});
    storeWidths({});
  };
  /** The part of the table's width a resized column takes, in percent (for screen readers). */
  const share = (column: TableColumn): number | undefined => {
    const own = widths[column];
    if (!own) return undefined;
    const total = columns.reduce((sum, c) => sum + (widths[c] ?? SHARES[c]), 0);
    return Math.round((own / total) * 100);
  };

  const dateAdded = useMemo(() => new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium" }), [i18n.language]);
  const template = columnTemplate(columns, widths, WIDTHS, SHARES);
  return (
    <>
      <details className="table-columns">
        <summary>{t("table.columns")}</summary>
        <div className="table-columns-list">
          {TABLE_COLUMNS.map((column) => {
            // (chosen, but the table is too narrow for it now: it comes back as the window widens)
            const away = chosen.includes(column) && !columns.includes(column);
            return (
              <label key={column} className={away ? "table-column-away" : undefined} title={away ? t("table.away") : undefined}>
                <input type="checkbox" checked={chosen.includes(column)} disabled={chosen.length === 1 && chosen.includes(column)} onChange={() => toggle(column)} /> {t(LABELS[column])}
              </label>
            );
          })}
        </div>
      </details>
      <div ref={tableRef} className="book-table" role="table" aria-rowcount={ids.length + 1} data-awaited={awaited || undefined} aria-busy={awaited || undefined}>
        <div ref={headRef} className="book-table-head" role="row" style={{ gridTemplateColumns: template }}>
          {columns.map((column, i) => {
            const label = t(LABELS[column]);
            const percent = share(column);
            return (
              <div key={column} role="columnheader" className="table-head-cell" aria-sort={sort.column === column ? (sort.descending ? "descending" : "ascending") : "none"}>
                <button type="button" className={NUMERIC.includes(column) ? "table-cell table-number" : "table-cell"} title={label} onClick={() => sortOn(column)}>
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
                    aria-valuenow={percent}
                    aria-valuemin={percent === undefined ? undefined : 0}
                    aria-valuemax={percent === undefined ? undefined : 100}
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
                dateAdded={dateAdded}
                handlers={list.handlers}
              />
            );
          })}
        </div>
      </div>
    </>
  );
}
