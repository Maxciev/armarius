import { useLayoutEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Book } from "../types";
import { cycleOf, fmtIndex } from "../library";
import { fmtPubdate, languageName } from "../sorting";
import { TABLE_COLUMNS, sortForTable, storeColumns, storeSort, storedColumns, storedSort, type TableColumn, type TableSort } from "../table";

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
  title: "minmax(0, 2fr)",
  authors: "minmax(0, 1.5fr)",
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
const NUMERIC: TableColumn[] = ["seriesIndex", "cycleIndex"];

interface Props {
  /** The books to show (already narrowed by the search). */
  books: Book[];
  scrollRef: RefObject<HTMLElement | null>;
  onOpen: (book: Book) => void;
}

/** The library as a table: columns to choose, any column to sort on; only visible rows are drawn. */
export function BookTable({ books, scrollRef, onOpen }: Props) {
  const { t, i18n } = useTranslation();
  const [columns, setColumns] = useState<TableColumn[]>(storedColumns);
  const [sort, setSort] = useState<TableSort>(storedSort);
  const boxRef = useRef<HTMLDivElement>(null);
  const [offset, setOffset] = useState(0);

  const sorted = useMemo(() => sortForTable(books, sort, i18n.language), [books, sort, i18n.language]);

  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const update = () => setOffset(box.offsetTop);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(box);
    return () => observer.disconnect();
  }, [columns]);

  const virtualizer = useVirtualizer({
    count: sorted.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 12,
    scrollMargin: offset,
  });

  const sortOn = (column: TableColumn) => {
    // a second click on the same column turns it round
    const next = { column, descending: sort.column === column ? !sort.descending : false };
    setSort(next);
    storeSort(next);
  };

  const toggle = (column: TableColumn) => {
    const next = TABLE_COLUMNS.filter((c) => (c === column ? !columns.includes(c) : columns.includes(c)));
    if (!next.length) return;
    setColumns(next);
    storeColumns(next);
  };

  const dateAdded = useMemo(() => new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium" }), [i18n.language]);
  const cell = (book: Book, column: TableColumn): ReactNode => {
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
  };

  const template = columns.map((c) => WIDTHS[c]).join(" ");
  return (
    <>
      <details className="table-columns">
        <summary>{t("table.columns")}</summary>
        <div className="table-columns-list">
          {TABLE_COLUMNS.map((column) => (
            <label key={column}>
              <input type="checkbox" checked={columns.includes(column)} disabled={columns.length === 1 && columns.includes(column)} onChange={() => toggle(column)} /> {t(LABELS[column])}
            </label>
          ))}
        </div>
      </details>
      <div className="book-table" role="table" aria-rowcount={sorted.length + 1}>
        <div className="book-table-head" role="row" style={{ gridTemplateColumns: template }}>
          {columns.map((column) => (
            <button
              key={column}
              type="button"
              role="columnheader"
              className={NUMERIC.includes(column) ? "table-cell table-number" : "table-cell"}
              title={t(LABELS[column])}
              aria-sort={sort.column === column ? (sort.descending ? "descending" : "ascending") : "none"}
              onClick={() => sortOn(column)}
            >
              <span className="ellipsis">{t(LABELS[column])}</span>
              <span aria-hidden="true" className="table-arrow">
                {sort.column === column ? (sort.descending ? "▼" : "▲") : ""}
              </span>
            </button>
          ))}
        </div>
        <div ref={boxRef} className="book-table-body" role="rowgroup" style={{ height: virtualizer.getTotalSize() }}>
          {virtualizer.getVirtualItems().map((row) => {
            const book = sorted[row.index];
            return (
              <button
                key={book.id}
                type="button"
                role="row"
                aria-rowindex={row.index + 2}
                className="book-table-row"
                style={{ transform: `translateY(${row.start - offset}px)`, gridTemplateColumns: template, height: ROW_HEIGHT }}
                onClick={() => onOpen(book)}
              >
                {columns.map((column) => (
                  <span key={column} role="cell" className={NUMERIC.includes(column) ? "table-cell table-number ellipsis" : "table-cell ellipsis"}>
                    <bdi>{cell(book, column)}</bdi>
                  </span>
                ))}
              </button>
            );
          })}
        </div>
      </div>
    </>
  );
}
