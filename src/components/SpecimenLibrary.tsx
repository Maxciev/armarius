// The library's page as a layout tried would have it (`Specimen.tsx`), on the made-up books: the
// wall or the table, at the size, in the order, the groups and the columns tried, measured as the
// library's own are (`CoverGrid.tsx`, `BookTable.tsx`). When the trial changes something of the one
// not shown (the table's columns while the library is a wall), that one is drawn too, under it.
//
// Nothing in it can be pressed. One alone is cut at the page's foot, as the library's is until it is
// scrolled; with both, the page scrolls.

import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { COVER_WIDTH, shownDesign } from "../design";
import { shelveGroups } from "../groupedRows";
import { MADE_UP, madeUpGroups, madeUpIn, type MadeUp } from "../madeUpBooks";
import type { Order } from "../questions";
import { columnTemplate, fitting } from "../table";
import { storedTheme, themeFile } from "../theme";
import { columnOf } from "../useLibraryPage";
import { windowSettings, type SettingName, type WindowSettings } from "../windowSettings";
import { LIBRARY_LOOK, type CellWords } from "./BookTable";
import { besideStyle, measure, rowStyle, wallWidth } from "./CoverGrid";
import { GROUP_LABELS, ORDER_LABELS, waysOf } from "./LibraryPage";

/** As the library's own (`GroupedWall.tsx`, `BookTable.tsx`), in pixels. */
const HEAD_HEIGHT = 52;
const ROW_HEIGHT = 38;
/** What the page's gap is between the wall and the table, and how many rows the table has when it is not alone. */
const BETWEEN = 24;
const FEW = 5;

/** What each of the two shows alone. */
const OF_THE_WALL: readonly SettingName[] = ["density", "shelves", "group"];
const OF_THE_TABLE: readonly SettingName[] = ["columns", "widths"];

/** The room an element has: its width, and from its top to the foot of the page it stands on. */
function useRoom(ref: RefObject<HTMLElement | null>) {
  const [room, setRoom] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const box = ref.current;
    const page = box?.closest<HTMLElement>(".content");
    if (!box || !page) return;
    const update = () => {
      const next = { width: wallWidth(box), height: Math.max(0, page.getBoundingClientRect().bottom - box.getBoundingClientRect().top) };
      setRoom((was) => (was.width === next.width && was.height === next.height ? was : next));
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(box);
    observer.observe(page);
    return () => observer.disconnect();
  }, [ref]);
  return room;
}

function Card({ book }: { book: MadeUp }) {
  return (
    <button type="button" className="book-card" data-chosen={book.chosen || undefined}>
      <span className="cover">
        <img src={book.cover} alt="" draggable={false} />
        {book.read ? <span className="read-mark">✓</span> : null}
      </span>
      <span className="book-title" dir="auto">
        {book.title}
      </span>
      <span className="book-sub">
        <span className="ellipsis" dir="auto">
          {book.series ? `${book.series} ${book.seriesIndex}` : `${book.authors[0]} · ${book.pubdate!.slice(0, 4)}`}
        </span>
      </span>
    </button>
  );
}

/** The wall: its rows, grouped or not, down to the foot of the page; with the table under it, only the whole rows it leaves room for. */
function Wall({ all, shelves, withTable }: { all: WindowSettings; shelves: boolean; withTable: boolean }) {
  const { t, i18n } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const { width, height } = useRoom(box);
  const { cols, cardWidth, rowHeight } = measure(width, COVER_WIDTH[all.density], shelves);
  const { group, order, descending } = all;
  const groups = useMemo(() => {
    const books = madeUpIn(order, descending);
    return group === "none" ? [{ name: undefined, books }] : madeUpGroups(books, group);
  }, [group, order, descending]);
  // (the table's own height: its head, its rows)
  const room = withTable ? height - (FEW + 1) * ROW_HEIGHT - 2 * BETWEEN : height;
  const laid = shelveGroups(
    groups.map(({ books }) => books.length),
    cols,
    () => false,
  ).rows;
  const books = groups.flatMap((one) => one.books);
  const drawn = [];
  let top = 0;
  let rows = 0;
  for (const row of laid) {
    if (row.head && group === "none") continue;
    const height = row.head ? HEAD_HEIGHT : rowHeight;
    if (rows && top + (row.head ? height : 0) + (withTable ? rowHeight : 0) > room) break;
    if (row.head)
      drawn.push(
        <div key={`h${rows}`} className="wall-group-row" style={{ transform: `translateY(${top}px)`, height, ...(row.small ? besideStyle(cols) : undefined) }}>
          {row.runs.map((run) => (
            <h2 key={run.group} className="wall-group-head" style={row.small ? { gridColumn: `${run.col + 1} / span ${run.span}` } : undefined}>
              <span className={row.small ? "group-label" : "group-fold"}>
                {row.small ? null : <span className="group-chevron">▾</span>}
                <bdi className="group-name">{groups[run.group].name ?? t(`library.group.without.${group}`)}</bdi>
                {row.small && run.count === 1 ? null : <span className="group-count">{new Intl.NumberFormat(i18n.language).format(groups[run.group].books.length)}</span>}
              </span>
            </h2>
          ))}
        </div>,
      );
    else {
      drawn.push(
        <div key={rows} className="cover-row" style={rowStyle(rows, top, cols, cardWidth)}>
          {row.runs.flatMap((run) => books.slice(run.from, run.from + run.count).map((book) => <Card key={`${run.group}:${book.id}`} book={book} />))}
        </div>,
      );
      rows++;
    }
    top += height;
  }
  return (
    <div ref={box} className={`cover-grid${group === "none" ? "" : " grouped"}${shelves ? " shelves" : ""}`} inert>
      {drawn}
      {withTable ? (
        // (inside the wall: on a bookcase its uprights go down to the page's foot)
        <div className="specimen-other" style={{ marginTop: top + BETWEEN }}>
          <Table all={all} few />
        </div>
      ) : null}
    </div>
  );
}

/** The table: its columns, those that fit, and its rows down to the foot of the page, or a few. */
function Table({ all, few }: { all: WindowSettings; few?: boolean }) {
  const { t, i18n } = useTranslation();
  const box = useRef<HTMLDivElement>(null);
  const { width, height } = useRoom(box);
  const { labels, widths, shares, numeric, set, cell } = LIBRARY_LOOK;
  const columns = fitting(all.columns, width, set);
  const template = { gridTemplateColumns: columnTemplate(columns, all.widths, widths, shares, set) };
  const words = useMemo<CellWords>(() => ({ t, dateAdded: new Intl.DateTimeFormat(i18n.language, { dateStyle: "medium" }), numbers: new Intl.NumberFormat(i18n.language) }), [t, i18n.language]);
  const { order, descending } = all;
  const books = useMemo(() => madeUpIn(order, descending), [order, descending]);
  const sorted = columnOf(order);
  return (
    <div ref={box} className="book-table" inert>
      <div className="book-table-head" style={template}>
        {columns.map((column) => (
          <div key={column} className="table-head-cell" aria-sort={column === sorted ? (descending ? "descending" : "ascending") : "none"}>
            <button type="button" className={numeric.includes(column) ? "table-cell table-number" : "table-cell"}>
              <span className="ellipsis">{t(labels[column])}</span>
              <span className="table-arrow">{column === sorted ? (descending ? "▼" : "▲") : ""}</span>
            </button>
          </div>
        ))}
      </div>
      <div className="book-table-body">
        {books.slice(0, few ? FEW : Math.max(FEW, Math.ceil(height / ROW_HEIGHT))).map((book) => (
          <button key={book.id} type="button" className="book-table-row" data-chosen={book.chosen || undefined} style={{ ...template, height: ROW_HEIGHT } as CSSProperties}>
            {columns.map((column) => (
              <span key={column} className={numeric.includes(column) ? "table-cell table-number ellipsis" : "table-cell ellipsis"} dir="auto">
                {cell(book, column, words)}
              </span>
            ))}
          </button>
        ))}
      </div>
    </div>
  );
}

/** The library's page under the settings tried, the others being the user's. */
export function SpecimenLibrary({ tried }: { tried: Partial<WindowSettings> }) {
  const { t } = useTranslation();
  const all = { ...windowSettings(), ...tried };
  const changes = (names: readonly SettingName[]) => names.some((name) => name in tried);
  const asTable = all.view === "table";
  // (as `useLook.ts` says it: a furniture has its shelves, but for the screen's)
  const furniture = themeFile(storedTheme())?.furniture;
  const shelves = furniture ? furniture !== "screen" : shownDesign().shelves;
  const ways = waysOf(all.order);
  const totals = [t("count.books", { count: MADE_UP.length }), t("count.authors", { count: new Set(MADE_UP.map((book) => book.authors[0])).size })];
  return (
    <>
      <header className="page-head" inert>
        <div>
          <h1>{t("library.title")}</h1>
          <p className="muted">{totals.join(" · ")}</p>
        </div>
        <div className="head-actions">
          <div className="chips" role="radiogroup">
            <button type="button" role="radio" className="chip" aria-checked={!asTable}>
              {t("library.viewWall")}
            </button>
            <button type="button" role="radio" className="chip" aria-checked={asTable}>
              {t("library.viewTable")}
            </button>
          </div>
          <button type="button" className="chip">
            {t(ORDER_LABELS[all.order as Exclude<Order, "reading">])} <span aria-label={t(all.descending ? ways.down : ways.up)}>{all.descending ? "↓" : "↑"}</span>
          </button>
          {asTable ? null : (
            <button type="button" className="chip">
              {all.group === "none" ? t("library.groupBy") : t("library.groupByShown", { shown: t(GROUP_LABELS[all.group]) })}
            </button>
          )}
          <button type="button" className="primary">
            {t("add.button")}
          </button>
        </div>
      </header>
      {asTable ? <Table all={all} few={changes(OF_THE_WALL)} /> : null}
      {asTable && !changes(OF_THE_WALL) ? null : <Wall all={all} shelves={shelves} withTable={!asTable && changes(OF_THE_TABLE)} />}
    </>
  );
}
