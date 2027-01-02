// "In the text" (docs/TEXT.md, decisions 5 and 8 to 10): words looked for inside every book at
// once. The page says what the index costs before it is made; then its box, how far the making is,
// the books found, each with its best places and the words around them. A place opens the reader.

import { useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "../types";
import type { Facets } from "../finding";
import { errorMessage, thumbUrl } from "../library";
import type { LibraryEvents } from "../libraryEvents";
import { useLinesOf, type Lines } from "../lines";
import { sayFailed } from "../messages";
import type { KnownReader } from "../readers";
import { readableFormat, type ReadingStart } from "../reading";
import { textWords, toFind, useTextState, worthAsking, type TextFound, type TextPlace } from "../textSearch";
import type { LibraryPageState } from "../useLibraryPage";
import { useTextFind } from "../useTextFind";
import { ActiveFilters, Corrections, FilterPanel } from "./FindControls";
import { IndexHeld, IndexOffer, IndexProgress, IndexUnread } from "./TextIndex";

interface Props {
  lib: LibraryView;
  lines: Lines;
  events: LibraryEvents;
  /** The library's filters, which the search in the text follows. */
  library: Pick<LibraryPageState, "filters" | "setFilters" | "languageGroups">;
  facets: Facets | null;
  readers: KnownReader[];
  onOpenBook: (book: Book) => void;
  /** Opens the reader at a place found. */
  onRead: (book: Book, at: ReadingStart) => void;
}

/** The page's own box: a key draws it again, and nothing else of the page. */
function WordsBox() {
  const { t } = useTranslation();
  const words = useSyncExternalStore((draw) => textWords.listen(draw), textWords.get);
  return (
    <label className="search text-box">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="M20 20l-3.5-3.5" />
      </svg>
      <span className="sr-only">{t("text.label")}</span>
      <input
        id="text-box"
        type="search"
        dir="auto"
        autoComplete="off"
        spellCheck={false}
        placeholder={t("text.placeholder")}
        value={words}
        onChange={(e) => textWords.set(e.currentTarget.value, "typed")}
      />
    </label>
  );
}

/** One place: the part's name, how far in the book it starts, and the words around what was found. */
function Place({ place, onOpen }: { place: TextPlace; onOpen: (() => void) | null }) {
  const { t, i18n } = useTranslation();
  const far = new Intl.NumberFormat(i18n.language, { style: "percent" }).format(place.fraction);
  const inside = (
    <>
      <span className="text-place-where">
        {place.name ? <bdi>{place.name}</bdi> : null}
        <span className="muted">{far}</span>
      </span>
      <span className="text-place-words" dir="auto">
        {place.before ? `…${place.before}` : ""}
        <mark>{place.match}</mark>
        {place.after}
        {/* (words that end on a sentence are not followed by a second sign) */}
        {place.after && !/[.!?…。！？]["”’»」]?$/.test(place.after) ? "…" : ""}
      </span>
    </>
  );
  // (a book in no format the reader shows: its places are read here, not opened)
  if (!onOpen) return <div className="text-place">{inside}</div>;
  return (
    <button type="button" className="text-place" title={t("text.openHere")} onClick={onOpen}>
      {inside}
    </button>
  );
}

interface FoundProps extends Pick<Props, "lib" | "onOpenBook" | "onRead"> {
  found: TextFound;
  /** Its line, once there. */
  book: Book | undefined;
  /** The words it answers. */
  query: string;
}

function FoundBook({ lib, found, book, query, onOpenBook, onRead }: FoundProps) {
  const { t, i18n } = useTranslation();
  /** Every place of the book, once asked for. */
  const [every, setEvery] = useState<TextPlace[] | null>(null);
  const [asking, setAsking] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  // the button pressed is gone: the keyboard goes on from the first place that came
  useEffect(() => {
    if (every) list.current?.children[Math.min(found.places.length, every.length - 1)]?.querySelector("button")?.focus({ preventScroll: true });
  }, [every, found.places.length]);
  const askEvery = async () => {
    setAsking(true);
    try {
      setEvery(await invoke<TextPlace[]>("text_places", { id: found.id, query }));
    } catch (e) {
      sayFailed(t("text.placesNotRead"), e, { about: book?.title });
    } finally {
      setAsking(false);
    }
  };
  const places = every ?? found.places;
  const left = found.places.length + found.more - places.length;
  const thumb = book ? thumbUrl(lib, book) : null;
  const opens = !!book && !!readableFormat(book);
  return (
    <li className="text-book">
      {thumb ? <img className="text-cover" src={thumb} alt="" loading="lazy" /> : <span className="text-cover book-nocover" aria-hidden="true" />}
      <div className="text-book-body">
        <h2>
          {book ? (
            <button type="button" className="link" data-book={book.id} onClick={() => onOpenBook(book)}>
              <bdi>{book.title}</bdi>
            </button>
          ) : (
            "\u00a0"
          )}
        </h2>
        <p className="muted small">
          <bdi>{book?.authors.join(", ") || "\u00a0"}</bdi>
        </p>
        <ul className="text-places" ref={list}>
          {places.map((place) => (
            <li key={`${place.format}:${place.part}`}>
              <Place place={place} onOpen={opens ? () => onRead(book, { format: place.format, href: place.href ?? undefined, fraction: place.fraction, find: toFind(place, query) }) : null} />
            </li>
          ))}
        </ul>
        {found.more && !every ? (
          <button type="button" className="link small" disabled={asking} onClick={() => void askEvery()}>
            {t("text.more", { count: found.more })}
          </button>
        ) : every && left > 0 ? (
          <p className="muted small">{t("text.firstPlaces", { n: new Intl.NumberFormat(i18n.language).format(places.length) })}</p>
        ) : null}
      </div>
    </li>
  );
}

export function TextPage({ lib, lines, events, library, facets, readers, onOpenBook, onRead }: Props) {
  const { t } = useTranslation();
  const { index, error: unread } = useTextState();
  const { filters, setFilters, languageGroups } = library;
  const { shown, pending, error, more, adding } = useTextFind(lib.folder, filters, index, events);
  const ids = useMemo(() => shown?.books.map((b) => b.id) ?? [], [shown]);
  const held = useLinesOf(lines, ids);
  useEffect(() => {
    if (ids.length) lines.need(ids, "text");
  });

  if (!index)
    return (
      <>
        <header className="page-head" aria-busy={unread ? undefined : true}>
          <div>
            <h1>{t("text.title")}</h1>
          </div>
        </header>
        {unread ? <IndexUnread error={unread} /> : null}
      </>
    );
  if (!index.on)
    return (
      <>
        <header className="page-head">
          <div>
            <h1>{t("text.title")}</h1>
            <p className="muted">{t("text.intro")}</p>
          </div>
        </header>
        <section className="panel text-offer" aria-labelledby="t-text-offer">
          <h2 id="t-text-offer">{t("text.offer")}</h2>
          <IndexOffer index={index} />
          <p className="muted">{t("text.offerLater")}</p>
        </section>
      </>
    );
  const said = pending
    ? t("library.searching")
    : shown
      ? shown.total
        ? t("text.found", { count: shown.total, query: shown.query.trim() })
        : t(index.state === "ready" ? "text.none" : "text.noneYet", { query: shown.query.trim() })
      : t("text.intro");
  return (
    <>
      <header className="page-head">
        <div>
          <h1>{t("text.title")}</h1>
          <p className="muted" aria-live="polite">
            {said}
          </p>
          <Corrections corrected={shown?.corrected ?? []} />
          <ActiveFilters filters={filters} onChange={setFilters} readers={readers} />
        </div>
        <div className="head-actions">
          <FilterPanel facets={facets} filters={filters} onChange={setFilters} readers={readers} organizable languages={languageGroups} />
        </div>
      </header>
      <WordsBox />
      {index.state === "ready" ? null : <IndexProgress index={index} />}
      {error ? (
        <p className="banner banner-error" role="alert">
          {t("text.notFound")} {errorMessage(error)}
        </p>
      ) : null}
      {shown ? (
        <>
          <ul className="text-books" data-awaited={pending || undefined}>
            {shown.books.map((found) => (
              <FoundBook key={`${shown.key}:${found.id}`} {...{ lib, found, onOpenBook, onRead }} book={held.get(found.id)} query={shown.query} />
            ))}
          </ul>
          {shown.next ? (
            <div>
              <button type="button" className="secondary" disabled={adding || pending} onClick={() => void more()}>
                {adding ? t("library.searching") : t("text.moreBooks")}
              </button>
            </div>
          ) : null}
        </>
      ) : pending ? null : (
        <Tips index={index.state === "ready" ? <IndexHeld index={index} /> : null} />
      )}
    </>
  );
}

/** Before anything is asked: how words are asked, and what the index holds. */
function Tips({ index }: { index: ReactNode }) {
  const { t } = useTranslation();
  const words = useSyncExternalStore((draw) => textWords.listen(draw), textWords.get);
  return (
    <div className="text-tips">
      {words.trim() && !worthAsking(words) ? <p>{t("text.short")}</p> : null}
      <p className="muted">{t("text.tips")}</p>
      {index}
    </div>
  );
}
