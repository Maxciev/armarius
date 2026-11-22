import { useMemo, useState } from "react";
import type { LibraryView } from "../types";
import { fmtInt, normalize, thumbUrl, type SeriesInfo } from "../library";

interface Props {
  lib: LibraryView;
  series: SeriesInfo[];
  query: string;
  onOpen: (name: string) => void;
}

type Order = "size" | "name";

export function SeriesList({ lib, series, query, onOpen }: Props) {
  const [order, setOrder] = useState<Order>("size");
  const shown = useMemo(() => {
    const words = normalize(query).split(" ").filter(Boolean);
    const list = series.filter((s) => {
      if (words.length === 0) return true;
      const hay = normalize([s.name, ...s.authors].join(" "));
      return words.every((w) => hay.includes(w));
    });
    const collator = new Intl.Collator("fr", { sensitivity: "base", numeric: true });
    return order === "size"
      ? list.sort((a, b) => b.books.length - a.books.length || collator.compare(a.name, b.name))
      : list.sort((a, b) => collator.compare(a.name, b.name));
  }, [series, query, order]);

  return (
    <>
      <header className="page-head">
        <div>
          <h1>Séries</h1>
          <p className="muted">
            {fmtInt(shown.length)} série{shown.length > 1 ? "s" : ""}
            {query ? ` pour « ${query} »` : ""}
          </p>
        </div>
        <div className="chips" role="group" aria-label="Trier les séries">
          <button type="button" className="chip" aria-pressed={order === "size"} onClick={() => setOrder("size")}>
            Les plus grandes
          </button>
          <button type="button" className="chip" aria-pressed={order === "name"} onClick={() => setOrder("name")}>
            Nom
          </button>
        </div>
      </header>
      <div className="series-grid">
        {shown.map((s) => {
          const covers = s.books.slice(0, 3).map((b) => thumbUrl(lib, b));
          return (
            <button key={s.name} type="button" className="series-card" onClick={() => onOpen(s.name)}>
              <span className="stack" aria-hidden="true">
                {covers
                  .map((src, i) =>
                    src ? <img key={i} src={src} alt="" loading="lazy" className={`stack-${i}`} draggable={false} /> : <span key={i} className={`stack-${i} stack-empty`} />,
                  )
                  .reverse()}
              </span>
              <span className="series-name">{s.name}</span>
              <span className="muted">{s.authors.slice(0, 2).join(", ") + (s.authors.length > 2 ? "…" : "")}</span>
              <span className="pill">
                {fmtInt(s.books.length)} livre{s.books.length > 1 ? "s" : ""}
                {s.firstYear ? ` · ${s.firstYear}${s.lastYear !== s.firstYear ? `–${s.lastYear}` : ""}` : ""}
              </span>
            </button>
          );
        })}
      </div>
    </>
  );
}
