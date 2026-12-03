import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView } from "../types";
import { normalize, sortAuthors, thumbUrl, type AuthorInfo } from "../library";
import { gridArrows, menuPoint, type Point } from "../bookList";
import { remember, remembered } from "../keys";

interface Props {
  lib: LibraryView;
  authors: AuthorInfo[];
  query: string;
  onOpen: (name: string) => void;
  /** A right click, or the menu key. */
  onMenu?: (name: string, at: Point) => void;
}

type Order = "size" | "name";
const ORDERS: Order[] = ["size", "name"];
// the order chosen, kept on this device
const KEPT = "armarius.authors.order";

/** The library by author: each one with a few of their covers. */
export function AuthorsList({ lib, authors, query, onOpen, onMenu }: Props) {
  const { t, i18n } = useTranslation();
  const [order, setOrder] = useState<Order>(() => remembered(KEPT, ORDERS, "name"));
  useEffect(() => remember(KEPT, order), [order]);
  const shown = useMemo(() => {
    const words = normalize(query).split(" ").filter(Boolean);
    const list = authors.filter((a) => {
      if (words.length === 0) return true;
      const hay = normalize(a.name);
      return words.every((w) => hay.includes(w));
    });
    return sortAuthors(list, order);
    // The language changes the sort order (collation), so it is a dependency too.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [authors, query, order, i18n.language]);

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("nav.authors")}</h1>
          <p className="muted">{t("count.authors", { count: shown.length })}</p>
        </div>
        <div className="chips" role="group" aria-label={t("library.sortBy")}>
          <button type="button" className="chip" aria-pressed={order === "name"} onClick={() => setOrder("name")}>
            {t("series.name")}
          </button>
          <button type="button" className="chip" aria-pressed={order === "size"} onClick={() => setOrder("size")}>
            {t("series.largest")}
          </button>
        </div>
      </header>
      {shown.length ? null : <p className="muted">{t("library.noMatch")}</p>}
      <div className="series-grid" onKeyDown={gridArrows}>
        {shown.map((a) => {
          const covers = a.books.slice(0, 3).map((b) => thumbUrl(lib, b));
          return (
            <button
              key={a.name}
              type="button"
              className="series-card"
              onClick={() => onOpen(a.name)}
              onContextMenu={
                onMenu
                  ? (e) => {
                      e.preventDefault();
                      onMenu(a.name, menuPoint(e));
                    }
                  : undefined
              }
            >
              <span className="stack" aria-hidden="true">
                {covers
                  .map((src, i) =>
                    src ? (
                      <img key={i} src={src} alt="" loading="lazy" className={`stack-${i}`} draggable={false} />
                    ) : (
                      <span key={i} className={`stack-${i} stack-empty`} />
                    ),
                  )
                  .reverse()}
              </span>
              <span className="series-name" dir="auto">
                {a.name}
              </span>
              <span className="pill">
                {t("count.books", { count: a.books.length })}
                {a.series ? ` · ${t("count.series", { count: a.series })}` : ""}
              </span>
            </button>
          );
        })}
      </div>
    </>
  );
}
