import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import { CYCLE_COLORS, cycleOf, fmtIndex, thumbUrl, year, yearRange, type SeriesInfo } from "../library";
import { BookCard } from "./BookCard";

interface Props {
  lib: LibraryView;
  info: SeriesInfo;
  onBack: () => void;
}

/** Internal key for books outside any cycle; never shown as is. */
const NO_CYCLE = "\u0000no-cycle";

export function SeriesPage({ lib, info, onBack }: Props) {
  const { t, i18n } = useTranslation();
  const [filter, setFilter] = useState<string | null>(null);

  const cycles = useMemo(() => {
    const order: string[] = [];
    const books = new Map<string, Book[]>();
    for (const book of info.books) {
      const name = cycleOf(book)?.value ?? NO_CYCLE;
      if (!books.has(name)) {
        books.set(name, []);
        order.push(name);
      }
      books.get(name)!.push(book);
    }
    const named = order.filter((n) => n !== NO_CYCLE);
    const color = new Map(named.map((n, i) => [n, CYCLE_COLORS[i % CYCLE_COLORS.length]]));
    for (const list of books.values()) list.sort((a, b) => (cycleOf(a)?.index ?? 0) - (cycleOf(b)?.index ?? 0));
    return { named, books, color, hasOther: books.has(NO_CYCLE) };
  }, [info]);

  const hasCycles = cycles.named.length > 0;
  const shown = filter ? info.books.filter((b) => (cycleOf(b)?.value ?? NO_CYCLE) === filter) : info.books;
  const cycleColumn = info.books.map(cycleOf).find(Boolean)?.name ?? "cycle";
  const label = (name: string) => (name === NO_CYCLE ? t("series.noCycle") : name);
  const years = yearRange(info.firstYear, info.lastYear);

  return (
    <>
      <nav className="crumbs" aria-label={t("series.breadcrumb")}>
        <button type="button" className="link" onClick={onBack}>
          {t("series.title")}
        </button>{" "}
        {i18n.dir() === "rtl" ? "‹" : "›"} <bdi>{info.name}</bdi>
      </nav>
      <header className="page-head">
        <div>
          <h1 dir="auto">{info.name}</h1>
          <p className="lead">
            <bdi>{info.authors.slice(0, 3).join(", ")}</bdi>
            {years ? ` · ${years}` : ""}
          </p>
        </div>
        <span className="pill pill-ok">{t("series.owned", { count: info.books.length })}</span>
      </header>

      {hasCycles ? (
        <div className="chips" role="group" aria-label={t("series.filterBy", { column: cycleColumn })}>
          <button type="button" className="chip" aria-pressed={filter === null} onClick={() => setFilter(null)}>
            {t("series.all", { count: info.books.length })}
          </button>
          {[...cycles.named, ...(cycles.hasOther ? [NO_CYCLE] : [])].map((name) => (
            <button key={name} type="button" className="chip" aria-pressed={filter === name} onClick={() => setFilter(filter === name ? null : name)}>
              <span className="dot" style={{ background: cycles.color.get(name) ?? "var(--muted)" }} aria-hidden="true" />
              <bdi>{label(name)}</bdi> · {cycles.books.get(name)!.length}
            </button>
          ))}
        </div>
      ) : null}

      <section className="book-grid" aria-label={t("series.inOrder")}>
        {shown.map((book) => {
          const cycle = cycleOf(book);
          return (
            <BookCard
              key={book.id}
              lib={lib}
              book={book}
              badge={fmtIndex(book.seriesIndex)}
              dotColor={cycle ? cycles.color.get(cycle.value) : undefined}
              subtitle={[year(book), cycle ? `${cycle.value} ${fmtIndex(cycle.index)}` : book.authors[0]].filter(Boolean).join(" · ")}
            />
          );
        })}
      </section>

      {hasCycles ? (
        <section className="panel" aria-labelledby="t-cycles">
          <h2 id="t-cycles">{t("series.byCycle")}</h2>
          <p className="muted">{t("series.byCycleHint")}</p>
          <div className="lanes">
            {cycles.named.map((name) => (
              <div key={name} className="lane">
                <div className="lane-name">
                  <span className="dot" style={{ background: cycles.color.get(name) }} aria-hidden="true" />
                  <bdi>{name}</bdi>
                </div>
                <div className="lane-books">
                  {cycles.books.get(name)!.map((book) => {
                    const src = thumbUrl(lib, book);
                    const alt = t("series.laneAlt", { title: book.title, index: fmtIndex(book.seriesIndex) });
                    return src ? (
                      <img key={book.id} src={src} alt={alt} title={book.title} loading="lazy" draggable={false} />
                    ) : (
                      <span key={book.id} className="lane-empty" title={book.title}>
                        {fmtIndex(book.seriesIndex)}
                      </span>
                    );
                  })}
                </div>
              </div>
            ))}
          </div>
        </section>
      ) : null}
    </>
  );
}
