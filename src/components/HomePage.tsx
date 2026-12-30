// The home page (session 37 of the audit): four rows, each one line of covers that scrolls
// sideways, none drawn when it is empty. What each row holds is `useHomePage.ts`'s. The covers are
// those of the Series page: one size (the density chosen), one line of facts; on a bookcase each
// row stands on its shelf.

import { useContext, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView, ReleaseStore } from "../types";
import type { Point } from "../bookList";
import type { Lines } from "../lines";
import type { LibraryEvents } from "../libraryEvents";
import type { ReadingMemory } from "../reading";
import type { View } from "../view";
import { fmtIndex, thumbUrl } from "../library";
import { COVER_WIDTH, DesignContext } from "../design";
import { useGoals } from "../readingLife";
import { useLibraryEvents } from "../libraryEvents";
import { BookCard } from "./BookCard";
import { GoalLines } from "./GoalLines";
import { shelfStyle } from "./CoverGrid";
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
  /** What the page says of a library with no book, in place of its rows. */
  empty?: ReactNode;
}

/** Which ends of a row of covers have more beyond them: a row scrolls sideways without a bar. */
function useEnds(ref: RefObject<HTMLDivElement | null>) {
  const [ends, setEnds] = useState({ before: false, after: false });
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
    const update = () => {
      // (scrollLeft runs below zero from right to left: what counts is how far from the start)
      const from = Math.abs(box.scrollLeft);
      const before = from > 1;
      const after = from + box.clientWidth < box.scrollWidth - 1;
      setEnds((was) => (was.before === before && was.after === after ? was : { before, after }));
    };
    update();
    box.addEventListener("scroll", update, { passive: true });
    const resized = new ResizeObserver(update);
    resized.observe(box);
    // (the covers come after the row: its width changes, not its box)
    const changed = new MutationObserver(update);
    changed.observe(box, { childList: true });
    return () => {
      box.removeEventListener("scroll", update);
      resized.disconnect();
      changed.disconnect();
    };
  }, [ref]);
  return ends;
}

/** The rows of the page, in their order: each keeps its own shelf, whichever of the others are there. */
const ROWS = ["reading", "added", "new", "organize"] as const;

/** One row: its name, a link to its page when it has one, and its covers on one line. */
function Row({ id, title, more, children }: { id: (typeof ROWS)[number]; title: string; more?: ReactNode; children: ReactNode }) {
  const coversRef = useRef<HTMLDivElement>(null);
  const ends = useEnds(coversRef);
  // the arrows, for the mouse: the keyboard goes from cover to cover, and each comes into sight
  const turn = (way: 1 | -1) => {
    const box = coversRef.current;
    if (!box) return;
    const rtl = getComputedStyle(box).direction === "rtl";
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    box.scrollBy({ left: way * (rtl ? -1 : 1) * box.clientWidth * 0.8, behavior: still ? "auto" : "smooth" });
  };
  return (
    <section className="home-row" aria-labelledby={`home-${id}`} style={shelfStyle(ROWS.indexOf(id))}>
      <div className="home-row-head">
        <h2 id={`home-${id}`}>{title}</h2>
        {more}
      </div>
      <div className="cover-row">
        <div ref={coversRef} className="home-covers">
          {children}
        </div>
        {ends.before ? (
          <button type="button" className="home-more home-more-before" tabIndex={-1} aria-hidden="true" onClick={() => turn(-1)}>
            ‹
          </button>
        ) : null}
        {ends.after ? (
          <button type="button" className="home-more home-more-after" tabIndex={-1} aria-hidden="true" onClick={() => turn(1)}>
            ›
          </button>
        ) : null}
      </div>
    </section>
  );
}

export function HomePage({ lib, lines, events, reading, readingBooks, releases, setView, readBook, openBook, onMenu, empty }: Props) {
  const { t, i18n } = useTranslation();
  const { design } = useContext(DesignContext);
  const home = useHomePage({ lib, lines, events, language: i18n.language, reading, readingBooks, releases });
  // (asked again when the library changes: a book finished counts at once)
  const [stamp, setStamp] = useState(0);
  useLibraryEvents(events, () => setStamp((n) => n + 1));
  const goals = useGoals(stamp);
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
      {goals ? <GoalLines goals={goals.goals} now={goals.now} /> : null}
      {empty}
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
