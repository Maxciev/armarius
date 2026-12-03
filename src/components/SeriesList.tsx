import { useEffect, useMemo, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView } from "../types";
import { normalize, sortSeries, thumbUrl, yearRange, type SeriesInfo } from "../library";
import type { Point } from "../bookList";
import { GroupGrid } from "./GroupGrid";
import { remember, remembered } from "../keys";

interface Props {
  lib: LibraryView;
  series: SeriesInfo[];
  query: string;
  onOpen: (name: string) => void;
  /** A right click, or the menu key. */
  onMenu?: (name: string, at: Point) => void;
  scrollRef: RefObject<HTMLElement | null>;
}

type Order = "size" | "name";
const ORDERS: Order[] = ["size", "name"];
// the order chosen, kept on this device
const KEPT = "armarius.series.order";

export function SeriesList({ lib, series, query, onOpen, onMenu, scrollRef }: Props) {
  const { t, i18n } = useTranslation();
  const [order, setOrder] = useState<Order>(() => remembered(KEPT, ORDERS, "size"));
  useEffect(() => remember(KEPT, order), [order]);
  const shown = useMemo(() => {
    const words = normalize(query).split(" ").filter(Boolean);
    const list = series.filter((s) => {
      if (words.length === 0) return true;
      const hay = normalize([s.name, ...s.authors].join(" "));
      return words.every((w) => hay.includes(w));
    });
    return sortSeries(list, order);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the language changes the order (collation): a dependency the rule cannot see
  }, [series, query, order, i18n.language]);

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("series.title")}</h1>
          <p className="muted">{query ? t("series.results", { count: shown.length, query }) : t("count.series", { count: shown.length })}</p>
        </div>
        <div className="chips" role="group" aria-label={t("series.sortAria")}>
          <button type="button" className="chip" aria-pressed={order === "size"} onClick={() => setOrder("size")}>
            {t("series.largest")}
          </button>
          <button type="button" className="chip" aria-pressed={order === "name"} onClick={() => setOrder("name")}>
            {t("series.name")}
          </button>
        </div>
      </header>
      <GroupGrid
        items={shown}
        name={(s) => s.name}
        onOpen={onOpen}
        onMenu={onMenu}
        scrollRef={scrollRef}
        card={(s) => {
          const years = yearRange(s.firstYear, s.lastYear);
          return (
            <>
              <span className="stack" aria-hidden="true">
                {s.books
                  .slice(0, 3)
                  .map((b, i) => {
                    const src = thumbUrl(lib, b);
                    return src ? <img key={i} src={src} alt="" loading="lazy" className={`stack-${i}`} draggable={false} /> : <span key={i} className={`stack-${i} stack-empty`} />;
                  })
                  .reverse()}
              </span>
              <span className="series-name" dir="auto">
                {s.name}
              </span>
              <span className="muted" dir="auto">
                {s.authors.slice(0, 2).join(", ") + (s.authors.length > 2 ? "…" : "")}
              </span>
              <span className="pill">
                {t("count.books", { count: s.books.length })}
                {years ? ` · ${years}` : ""}
              </span>
            </>
          );
        }}
      />
    </>
  );
}
