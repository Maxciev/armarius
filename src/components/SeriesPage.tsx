import { useMemo, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView, Volume } from "../types";
import { CYCLE_COLORS, cycleOf, fmtIndex, seriesPlace, thumbUrl, year, yearRange, type SeriesInfo } from "../library";
import { byReleaseDate, fmtDateTime, fmtReleaseDate, sourceLabel, type SeriesReleases } from "../releases";
import { BookCard } from "./BookCard";
import { gridArrows, type Point } from "../bookList";
import { VolumeRow } from "./VolumeRow";
import { useWheelZoom } from "../design";

interface Props {
  lib: LibraryView;
  info: SeriesInfo;
  releases: SeriesReleases | undefined;
  watchRunning: boolean;
  onCheck: (series: string) => void;
  onBack: () => void;
  onOpenBook: (book: Book) => void;
  /** A right click on one of its books. */
  onBookMenu?: (book: Book, at: Point) => void;
  /** The cycle to show first (the page was opened from a book of that cycle). */
  cycle?: string;
  /** Asks the sources about the books of this series ("To sort"); absent when that cannot be done. */
  onSort?: () => void;
  /** The page's scrolling box: Ctrl and the wheel there make the covers larger or smaller. */
  scrollRef: RefObject<HTMLElement | null>;
}

/** Internal key for books outside any cycle; never shown as is. */
const NO_CYCLE = "\u0000no-cycle";

type GridItem = { kind: "book"; position: number; book: Book } | { kind: "gap"; position: number; volume: Volume };

export function SeriesPage({ lib, info, releases, watchRunning, onCheck, onBack, onOpenBook, onBookMenu, cycle, onSort, scrollRef }: Props) {
  const { t, i18n } = useTranslation();
  useWheelZoom(scrollRef);
  const [filter, setFilter] = useState<string | null>(() => (cycle && info.books.some((b) => cycleOf(b)?.value === cycle) ? cycle : null));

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

  const gaps = useMemo(() => {
    const entries = releases?.volumes ?? [];
    return {
      main: entries.filter((e) => e.volume.status !== "owned" && !e.volume.extra),
      extras: entries.filter((e) => e.volume.status === "missing" && e.volume.extra),
    };
  }, [releases]);

  const hasCycles = cycles.named.length > 0;
  const shown = filter ? info.books.filter((b) => (cycleOf(b)?.value ?? NO_CYCLE) === filter) : info.books;
  // Missing volumes take their place in the grid when the numbering is the series' own.
  const grid: GridItem[] = useMemo(() => {
    // (a book without a number has its place after those that have one, the oldest first)
    const items: GridItem[] = shown.map((book) => ({ kind: "book", position: seriesPlace(book.seriesIndex, book.pubdate), book }));
    if (!filter && releases && !releases.byCycle) {
      for (const { volume } of gaps.main) items.push({ kind: "gap", position: volume.position, volume });
      items.sort((a, b) => a.position - b.position);
    }
    return items;
  }, [shown, filter, releases, gaps]);

  const cycleColumn = info.books.map(cycleOf).find(Boolean)?.name ?? "cycle";
  const label = (name: string) => (name === NO_CYCLE ? t("series.noCycle") : name);
  const years = yearRange(info.firstYear, info.lastYear);
  const checkedAt = releases?.units.reduce((max, u) => Math.max(max, u.checkedAt), 0) ?? 0;
  const sources = [...new Set(releases?.units.map((u) => sourceLabel(u.source)).filter(Boolean) ?? [])].join(", ");
  const found = releases?.units.some((u) => u.status === "ok") ?? false;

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
        <div className="head-actions">
          <span className="pill pill-ok">{t("series.owned", { count: info.books.length })}</span>
          {onSort ? (
            <button type="button" className="secondary" onClick={onSort}>
              {t("collect.thisSeries")}
            </button>
          ) : null}
        </div>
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

      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the arrow keys of the grid, caught once for all of its books */}
      <section className="book-grid" aria-label={t("series.inOrder")} onKeyDown={gridArrows}>
        {grid.map((item) => {
          if (item.kind === "gap") {
            const date = fmtReleaseDate(item.volume);
            return (
              <div key={`gap-${item.volume.position}-${item.volume.title}`} className={`gap-card ${item.volume.status}`}>
                <span className="gap-cover">
                  <span className="gap-number">{fmtIndex(item.volume.position)}</span>
                  <span className="gap-label">{item.volume.status === "upcoming" ? t("missing.upcomingTag") : t("missing.missingTag")}</span>
                </span>
                <span className="book-title" dir="auto">
                  {item.volume.title}
                </span>
                <span className="book-sub">
                  <span className="ellipsis">{date ?? t("missing.dateUnknown")}</span>
                </span>
              </div>
            );
          }
          const book = item.book;
          const cycle = cycleOf(book);
          return (
            <BookCard
              key={book.id}
              lib={lib}
              book={book}
              onOpen={onOpenBook}
              onMenu={onBookMenu}
              badge={fmtIndex(book.seriesIndex)}
              dotColor={cycle ? cycles.color.get(cycle.value) : undefined}
              subtitle={[year(book), cycle ? `${cycle.value} ${fmtIndex(cycle.index)}` : book.authors[0]].filter(Boolean).join(" · ")}
            />
          );
        })}
      </section>

      <section className="panel working" aria-labelledby="t-missing-here">
        <div className="panel-head">
          <h2 id="t-missing-here">{t("missing.missingHere")}</h2>
          <button type="button" className="secondary" onClick={() => onCheck(info.name)} disabled={watchRunning}>
            {t("missing.checkSeries")}
          </button>
        </div>
        {!releases || releases.units.length === 0 ? (
          <p className="muted">{t("missing.notChecked")}</p>
        ) : !found ? (
          <p className="muted">{t("missing.notFound")}</p>
        ) : (
          <>
            <p className="muted">
              {t("missing.bySource", { source: sources, date: fmtDateTime(checkedAt) })}
              {releases.byCycle ? ` · ${t("missing.byCycle")}` : ""}
            </p>
            {gaps.main.length === 0 && gaps.extras.length === 0 ? <p>{t("missing.none")}</p> : null}
            {gaps.main.length ? (
              <ul className="volumes">
                {[...gaps.main]
                  .sort((a, b) => a.volume.position - b.volume.position || byReleaseDate(a.volume, b.volume))
                  .map(({ unit, volume }) => (
                    <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} />
                  ))}
              </ul>
            ) : null}
            {gaps.extras.length ? (
              <details className="extras">
                <summary>
                  {t("missing.extras")} · {gaps.extras.length}
                </summary>
                <ul className="volumes">
                  {gaps.extras.map(({ unit, volume }) => (
                    <VolumeRow key={unit.key + volume.title} unit={unit} volume={volume} />
                  ))}
                </ul>
              </details>
            ) : null}
          </>
        )}
      </section>

      {hasCycles ? (
        <section className="panel working" aria-labelledby="t-cycles">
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
                    const alt = book.seriesIndex === null ? book.title : t("series.laneAlt", { title: book.title, index: fmtIndex(book.seriesIndex) });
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
