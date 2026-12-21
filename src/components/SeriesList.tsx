import { useCallback, useEffect, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import type { LibraryView } from "../types";
import { thumbUrl, yearRange } from "../library";
import type { Point } from "../bookList";
import { GroupGrid } from "./GroupGrid";
import { remember, remembered } from "../keys";
import { useGroupPages, type GroupPages } from "../groupPages";
import { useLines, type LineSource } from "../lines";
import type { LibraryEvents } from "../libraryEvents";
import type { SeriesLine } from "../questions";

interface Props {
  lib: LibraryView;
  /** The lines of the books, for the covers of each card. */
  lines: LineSource;
  events: LibraryEvents;
  query: string;
  onOpen: (name: string) => void;
  /** A right click, or the menu key. */
  onMenu?: (name: string, at: Point) => void;
  scrollRef: RefObject<HTMLElement | null>;
  /** What the page says while it has nothing and nothing is typed (`Beginning`). */
  empty?: ReactNode;
}

type Order = "size" | "name";
const ORDERS: Order[] = ["size", "name"];
// the order chosen, kept on this device
const KEPT = "armarius.series.order";

/**
 * The covers of the cards drawn: the lines of their first books, wanted while they are drawn.
 * `firsts`: a row's first books.
 */
export function useCardCovers<T>(pages: GroupPages<T>, lines: LineSource, firsts: (row: T) => number[], who: string) {
  const [drawn, setDrawn] = useState<[number, number] | null>(null);
  const onDrawn = useCallback(
    (from: number, to: number) => {
      pages.need(from, to);
      setDrawn((now) => (now && now[0] === from && now[1] === to ? now : [from, to]));
    },
    [pages],
  );
  const version = pages.version();
  // (the same rule at each drawing; the rows that came change `version`)
  const books = useLatest(firsts);
  useEffect(() => {
    if (!drawn) return;
    const ids: number[] = [];
    for (let index = drawn[0]; index <= drawn[1]; index++) {
      const row = pages.get(index);
      if (row) ids.push(...books.current(row));
    }
    if (ids.length) lines.need(ids, who);
  }, [drawn, pages, version, lines, who, books]);
  // (drawn again as the covers' lines come)
  useLines(lines);
  return onDrawn;
}

/** The three covers of a card, fanned out: those of its first books, as their lines come. */
export function CardStack({ lib, lines, ids }: { lib: LibraryView; lines: LineSource; ids: number[] }) {
  return (
    <span className="stack" aria-hidden="true">
      {ids
        .slice(0, 3)
        .map((id, i) => {
          const book = lines.get(id);
          const src = book ? thumbUrl(lib, book) : null;
          return src ? <img key={i} src={src} alt="" loading="lazy" className={`stack-${i}`} draggable={false} /> : <span key={i} className={`stack-${i} stack-empty`} />;
        })
        .reverse()}
    </span>
  );
}

const yearText = (year: number | null) => (year === null ? "" : String(year));

export function SeriesList({ lib, lines, events, query, onOpen, onMenu, scrollRef, empty }: Props) {
  const { t, i18n } = useTranslation();
  const [order, setOrder] = useState<Order>(() => remembered(KEPT, ORDERS, "size"));
  useEffect(() => remember(KEPT, order), [order]);
  // the series for what is typed (their names, any field of their books), a page at a time
  const pages = useGroupPages("series", query, order, i18n.language, events);
  const onDrawn = useCardCovers(pages, lines, (s: SeriesLine) => s.firsts, "series");
  const total = pages.total ?? 0;

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("series.title")}</h1>
          <p className="muted">{pages.total === null ? " " : query ? t("series.results", { count: total, query }) : t("count.series", { count: total })}</p>
        </div>
        <div className="chips" role="radiogroup" aria-label={t("series.sortAria")}>
          <button type="button" role="radio" className="chip" aria-checked={order === "size"} onClick={() => setOrder("size")}>
            {t("series.largest")}
          </button>
          <button type="button" role="radio" className="chip" aria-checked={order === "name"} onClick={() => setOrder("name")}>
            {t("series.name")}
          </button>
        </div>
      </header>
      {pages.total === 0 ? query.trim() ? <p className="muted">{t("library.noMatch")}</p> : empty : null}
      <GroupGrid
        count={total}
        item={(index) => pages.get(index)}
        list={pages}
        onDrawn={onDrawn}
        name={(s) => s.name}
        onOpen={onOpen}
        onMenu={onMenu}
        scrollRef={scrollRef}
        card={(s) => {
          const years = yearRange(yearText(s.firstYear), yearText(s.lastYear));
          return (
            <>
              <CardStack lib={lib} lines={lines} ids={s.firsts} />
              <span className="series-name" dir="auto">
                {s.name}
              </span>
              <span className="muted" dir="auto">
                {s.authors.slice(0, 2).join(", ") + (s.authors.length > 2 ? "…" : "")}
              </span>
              <span className="pill">
                {t("count.books", { count: s.books })}
                {years ? ` · ${years}` : ""}
              </span>
            </>
          );
        }}
      />
    </>
  );
}
