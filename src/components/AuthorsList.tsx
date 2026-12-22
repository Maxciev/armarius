import { useEffect, useState, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView } from "../types";
import type { Point } from "../bookList";
import { GroupGrid } from "./GroupGrid";
import { CardStack, useCardCovers } from "./SeriesList";
import { remember, remembered } from "../keys";
import { useGroupPages } from "../groupPages";
import type { LineSource } from "../lines";
import type { LibraryEvents } from "../libraryEvents";
import type { AuthorLine } from "../questions";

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
const KEPT = "armarius.authors.order";

/** The library by author: each one with a few of their covers. */
export function AuthorsList({ lib, lines, events, query, onOpen, onMenu, scrollRef, empty }: Props) {
  const { t, i18n } = useTranslation();
  const [order, setOrder] = useState<Order>(() => remembered(KEPT, ORDERS, "name"));
  useEffect(() => remember(KEPT, order), [order]);
  // the authors for what is typed (their names; a field, as \`tag:fantasy\`, of their books), a page at a time
  const pages = useGroupPages("authors", query, order, i18n.language, events);
  const onDrawn = useCardCovers(pages, lines, (a: AuthorLine) => a.firsts, "authors");
  const total = pages.total ?? 0;

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("nav.authors")}</h1>
          <p className="muted">{pages.total === null ? " " : t("count.authors", { count: total })}</p>
        </div>
        <div className="chips" role="radiogroup" aria-label={t("library.sortBy")}>
          <button type="button" role="radio" className="chip" aria-checked={order === "name"} onClick={() => setOrder("name")}>
            {t("series.name")}
          </button>
          <button type="button" role="radio" className="chip" aria-checked={order === "size"} onClick={() => setOrder("size")}>
            {t("series.mostBooks")}
          </button>
        </div>
      </header>
      {pages.total === 0 ? query.trim() ? <p className="muted">{t("library.noMatch")}</p> : empty : null}
      <GroupGrid
        count={total}
        item={(index) => pages.get(index)}
        list={pages}
        onDrawn={onDrawn}
        name={(a) => a.name}
        onOpen={onOpen}
        onMenu={onMenu}
        scrollRef={scrollRef}
        card={(a) => (
          <>
            <CardStack lib={lib} lines={lines} ids={a.firsts} />
            <span className="series-name" dir="auto">
              {a.name}
            </span>
            <span className="pill">
              {t("count.books", { count: a.books })}
              {a.series ? ` · ${t("count.series", { count: a.series })}` : ""}
            </span>
          </>
        )}
      />
    </>
  );
}
