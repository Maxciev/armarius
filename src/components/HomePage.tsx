// The home page (session 37 of the audit): four rows, each one line of covers that scrolls
// sideways, none drawn when it is empty. What each row holds is `useHomePage.ts`'s. The covers are
// those of the Series page: one size (the density chosen), one line of facts; on a bookcase each
// row stands on its shelf.

import { useContext, type CSSProperties, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView, ReleaseStore } from "../types";
import type { Point } from "../bookList";
import type { Lines } from "../lines";
import type { LibraryEvents } from "../libraryEvents";
import type { ReadingMemory } from "../reading";
import type { View } from "../view";
import { fmtIndex, thumbUrl } from "../library";
import { COVER_WIDTH, DesignContext } from "../design";
import { BookCard } from "./BookCard";
import { useHomePage, type AskedRow } from "../useHomePage";

interface Props {
  lib: LibraryView;
  lines: Lines;
  events: LibraryEvents;
  reading: ReadingMemory | null;
  /** The books open in the reader, in the tabs' order. */
  readingBooks: readonly Book[];
  releases: ReleaseStore | null;
  setView: (view: View) => void;
  /** Opens a book in the reader, where it was left. */
  readBook: (book: Book) => void;
  /** Opens a book's page. */
  openBook: (book: Book) => void;
  onMenu: (book: Book, at: Point) => void;
}

/** One row: its name, a link to its page when it has one, and its covers on one line. */
function Row({ id, title, more, children }: { id: string; title: string; more?: ReactNode; children: ReactNode }) {
  return (
    <section className="home-row" aria-labelledby={`home-${id}`}>
      <div className="home-row-head">
        <h2 id={`home-${id}`}>{title}</h2>
        {more}
      </div>
      <div className="cover-row">
        <div className="home-covers">{children}</div>
      </div>
    </section>
  );
}

export function HomePage({ lib, lines, events, reading, readingBooks, releases, setView, readBook, openBook, onMenu }: Props) {
  const { t, i18n } = useTranslation();
  const { design } = useContext(DesignContext);
  const home = useHomePage({ lib, lines, events, language: i18n.language, reading, readingBooks, releases });
  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" });
  const style = { ["--home-card" as string]: `${COVER_WIDTH[design.density]}px` } as CSSProperties;

  /** The covers of a row of books from the index; a book whose line has not come shows its place. */
  const books = (row: AskedRow) =>
    row.ids!.map((id) => {
      const book = row.lines.get(id);
      return book ? (
        <BookCard key={id} src={thumbUrl(lib, book)} book={book} onOpen={openBook} onMenu={onMenu} />
      ) : (
        <span key={id} className="book-place" aria-hidden="true">
          <span className="cover" />
          <span className="book-place-line" />
        </span>
      );
    });
  const all = (to: View) => (
    <button type="button" className="link" onClick={() => setView(to)}>
      {t("home.all")}
    </button>
  );

  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("nav.home")}</h1>
        </div>
      </header>
      <div className={design.shelves ? "cover-grid shelves home-shelves" : "cover-grid home-shelves"} style={style}>
        {home.beingRead.length ? (
          <Row id="reading" title={t("home.reading")}>
            {home.beingRead.map(({ book, fraction }) => (
              <BookCard
                key={book.id}
                src={thumbUrl(lib, book)}
                book={book}
                onOpen={readBook}
                onMenu={onMenu}
                subtitle={[fraction === null ? null : percent.format(fraction), book.authors[0]].filter(Boolean).join(" · ")}
              />
            ))}
          </Row>
        ) : null}
        {home.added.ids?.length ? (
          <Row id="added" title={t("library.sort.added")}>
            {books(home.added)}
          </Row>
        ) : null}
        {home.found.length ? (
          <Row id="new" title={t("home.newInSeries")} more={all({ kind: "missing" })}>
            {home.found.map(({ series, unit, volume }) => (
              <button
                key={`${unit.key}\n${volume.title}`}
                type="button"
                className={`book-card gap-card ${volume.status}`}
                title={[volume.title, series].join("\n")}
                onClick={() => setView({ kind: "serie", name: series })}
              >
                <span className="gap-cover">
                  <span className="gap-number">{fmtIndex(volume.position)}</span>
                  <span className="gap-label">{volume.status === "upcoming" ? t("missing.upcomingTag") : t("missing.missingTag")}</span>
                </span>
                <span className="book-title" dir="auto">
                  {volume.title}
                </span>
                <span className="book-sub">
                  <span className="ellipsis" dir="auto">
                    {series}
                  </span>
                </span>
              </button>
            ))}
          </Row>
        ) : null}
        {home.toOrganize.ids?.length ? (
          <Row id="organize" title={t("nav.toSort")} more={all({ kind: "sort" })}>
            {books(home.toOrganize)}
          </Row>
        ) : null}
      </div>
    </>
  );
}
