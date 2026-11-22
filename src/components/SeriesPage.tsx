import { useMemo, useState } from "react";
import type { Book, LibraryView } from "../types";
import { CYCLE_COLORS, cycleOf, fmtIndex, fmtInt, thumbUrl, year, type SeriesInfo } from "../library";
import { BookCard } from "./BookCard";

interface Props {
  lib: LibraryView;
  info: SeriesInfo;
  onBack: () => void;
}

const NO_CYCLE = "Hors cycle";

export function SeriesPage({ lib, info, onBack }: Props) {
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
  const cycleColumn = info.books.map(cycleOf).find(Boolean)?.name;

  return (
    <>
      <nav className="crumbs" aria-label="Fil d’Ariane">
        <button type="button" className="link" onClick={onBack}>
          Séries
        </button>{" "}
        › {info.name}
      </nav>
      <header className="page-head">
        <div>
          <h1>{info.name}</h1>
          <p className="lead">
            {info.authors.slice(0, 3).join(", ")}
            {info.firstYear ? ` · ${info.firstYear}${info.lastYear !== info.firstYear ? `–${info.lastYear}` : ""}` : ""}
          </p>
        </div>
        <span className="pill pill-ok">
          {fmtInt(info.books.length)} livre{info.books.length > 1 ? "s" : ""} possédé{info.books.length > 1 ? "s" : ""}
        </span>
      </header>

      {hasCycles ? (
        <div className="chips" role="group" aria-label={`Filtrer par ${cycleColumn ?? "cycle"}`}>
          <button type="button" className="chip" aria-pressed={filter === null} onClick={() => setFilter(null)}>
            Tous · {info.books.length}
          </button>
          {[...cycles.named, ...(cycles.hasOther ? [NO_CYCLE] : [])].map((name) => (
            <button key={name} type="button" className="chip" aria-pressed={filter === name} onClick={() => setFilter(filter === name ? null : name)}>
              <span className="dot" style={{ background: cycles.color.get(name) ?? "var(--muted)" }} aria-hidden="true" />
              {name} · {cycles.books.get(name)!.length}
            </button>
          ))}
        </div>
      ) : null}

      <section className="book-grid" aria-label="Les livres dans l’ordre">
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
          <h2 id="t-cycles">Lire par cycle</h2>
          <p className="muted">Chaque cycle dans son ordre. Le numéro est celui de la série.</p>
          <div className="lanes">
            {cycles.named.map((name) => (
              <div key={name} className="lane">
                <div className="lane-name">
                  <span className="dot" style={{ background: cycles.color.get(name) }} aria-hidden="true" />
                  {name}
                </div>
                <div className="lane-books">
                  {cycles.books.get(name)!.map((book) => {
                    const src = thumbUrl(lib, book);
                    return src ? (
                      <img key={book.id} src={src} alt={`${book.title}, n° ${fmtIndex(book.seriesIndex)}`} title={book.title} loading="lazy" draggable={false} />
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
