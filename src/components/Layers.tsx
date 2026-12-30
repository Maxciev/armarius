// What lies over the page shown: a book's page (the page under it stays as it was), and the book
// being read, in its tab.

import { Suspense, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import type { Shelves } from "../finding";
import { lookKept, lookUnder, readableFormat, readingKey, type Paper, type ReadingMemory, type ReadingStart } from "../reading";
import { sayDone } from "../undo";
import type { useLibrary } from "../useLibrary";
import type { useReadingTabs } from "../useReadingTabs";
import type { View } from "../view";
import type { KnownReader } from "../readers";
import type { SendTarget } from "../sending";
import type { LineSource } from "../lines";
import type { LibraryEvents } from "../libraryEvents";
import { useTagOpening, type TagOpening } from "../useTagsPage";
import { BookPage } from "./BookPage";
import { ErrorBoundary } from "./ErrorBoundary";
import { BookReader } from "./Pages";

type Held = ReturnType<typeof useLibrary>;

interface BookLayerProps {
  lib: LibraryView;
  view: Extract<View, { kind: "book" }>;
  /** A book being read is over it: out of the keyboard's reach meanwhile. */
  covered: boolean;
  /** Leaves for the page this one was opened from. */
  leaveTo: (target: View) => void;
  setView: (view: View) => void;
  setQuery: (words: string) => void;
  changeBooks: Held["changeBooks"];
  dropBooks: Held["dropBooks"];
  /** "Organize": the book in "To organize". */
  startSort: (ids: number[], name: string) => void;
  readBook: (book: Book, at?: ReadingStart) => void;
  shelves: Shelves;
  /** Where the book was left in its reading. */
  readAt: number | undefined;
  /** The format it was left in, or the one chosen since. */
  readIn: string | undefined;
  /** What a tag opened sets on the Library page. */
  library: TagOpening;
  /** The e-readers the library knows: those that have an address are sent to by mail. */
  readers: readonly KnownReader[];
  /** Sends books to an e-reader plugged in, or by mail (`format`: the one file chosen by hand). */
  send: (ids: number[], to: SendTarget, format?: string) => void;
  lines: LineSource;
  events: LibraryEvents;
}

/** A book's page, over the page it was opened from. */
export function BookLayer({
  lib,
  view,
  covered,
  leaveTo,
  setView,
  setQuery,
  changeBooks,
  dropBooks,
  startSort,
  readBook,
  shelves,
  readAt,
  readIn,
  library,
  readers,
  send,
  lines,
  events,
}: BookLayerProps) {
  const { t } = useTranslation();
  const openTag = useTagOpening(library, setView);
  // the page grows from the cover pressed (see "The movement" in 02-base.css)
  const layer = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = layer.current;
    const pressed = document.activeElement?.closest(".book-card");
    const cover = (pressed?.closest("main.content") ? pressed : document.querySelector(`main.content [data-book="${view.id}"]`))?.querySelector(".cover");
    if (!element || !cover) return;
    const [from, to] = [cover.getBoundingClientRect(), element.getBoundingClientRect()];
    element.style.setProperty("--from-x", `${from.left + from.width / 2 - to.left}px`);
    element.style.setProperty("--from-y", `${from.top + from.height / 2 - to.top}px`);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once: the page opened from it, another volume of the series grows from the middle
  }, []);
  return (
    <div className="content book-layer" ref={layer} inert={covered}>
      <ErrorBoundary key={view.id} onBack={() => leaveTo(view.back)}>
        <BookPage
          lib={lib}
          id={view.id}
          covered={covered}
          onBack={() => leaveTo(view.back)}
          onOpenSeries={(name, cycle) => setView({ kind: "serie", name, cycle })}
          onOpenShelf={(by, name) => {
            // the shelf is not a search result: the search box is emptied
            setQuery("");
            setView({ kind: "shelf", by, name });
          }}
          onChanged={(book) => changeBooks([book], true)}
          onSaved={(title) => {
            void sayDone(t("book.savedClosed", { title }));
            leaveTo(view.back);
          }}
          onSort={(book) => startSort([book.id], book.title)}
          onRead={readBook}
          shelves={shelves}
          readAt={readAt}
          readIn={readIn}
          onOpenTag={openTag}
          // (another volume of the series: "back" still leads where this page was opened from)
          onOpenBook={(id) => setView({ kind: "book", id, back: view.back })}
          readers={readers}
          onSend={(to, format) => send([view.id], to, format)}
          lines={lines}
          events={events}
          onRemoved={(title) => {
            void sayDone(t("book.removed", { title }));
            dropBooks([view.id]);
            if (view.back.kind === "serie") setView({ kind: "library" });
            else leaveTo(view.back);
          }}
        />
      </ErrorBoundary>
    </div>
  );
}

type Tabs = ReturnType<typeof useReadingTabs>;

interface ReadingLayerProps extends Pick<Tabs, "showTab" | "closeTab" | "saveLook" | "saveOwn" | "savePlace" | "arrived" | "lookedAt" | "bookChanged" | "readingWide" | "setReadingWide"> {
  book: Book;
  reading: ReadingMemory;
  /** The paper the theme worn brings (`ThemeFile.paper`), if it brings one. */
  paper?: Paper;
  /** Its tab is the one shown; a book kept open behind is hidden, at its page (see `keptBooks`). */
  shown: boolean;
  /** The format chosen on the book's page, if one was (`askedFormats`). */
  asked?: string;
  /** The place it was asked to be opened at, until the reader has gone there (`askedStarts`). */
  start?: ReadingStart;
}

/**
 * The book being read, over everything but the menu (and over the menu too, wide). A book left
 * for the library stays laid out where it was, unseen and out of reach of the pointer and the
 * keyboard (`inert`): shown again, it is there at once.
 */
export function ReadingLayer({
  book,
  reading,
  paper,
  showTab,
  closeTab,
  saveLook,
  saveOwn,
  savePlace,
  arrived,
  lookedAt,
  bookChanged,
  readingWide,
  setReadingWide,
  shown,
  asked,
  start,
}: ReadingLayerProps) {
  const { t } = useTranslation();
  // (the format chosen on its page, else the one it was left in, if it still has it; the same as
  // long as its tab is open, unless another is chosen)
  const [format, setFormat] = useState(() => readableFormat(book, asked ?? reading.places[readingKey(book)]?.format));
  // another format chosen while the book is open: it is opened again in that one, where it was
  // (the part read: a place in one file is none in another)
  const [askedBefore, setAskedBefore] = useState(asked);
  if (asked !== askedBefore) {
    setAskedBefore(asked);
    if (asked) setFormat(readableFormat(book, asked));
  }
  // (the same object from one drawing to the next: the page is laid out again when it changes)
  const look = useMemo(() => lookUnder(reading.look, paper, format), [reading.look, paper, format]);
  return (
    // (the window's main part by its role, not by the element: what the themes draw on a page's
    // `main` and on its title is not for the reader)
    <div className="reading-layer" role="main" data-away={shown ? undefined : ""} inert={!shown} aria-hidden={shown ? undefined : true}>
      <ErrorBoundary key={`${readingKey(book)}:${format}`} onBack={() => closeTab(readingKey(book))}>
        <Suspense
          fallback={
            <p className="reading-note" role="status">
              {t("reading.opening")}
            </p>
          }
        >
          <BookReader
            // (a reader a format: the book's file is read once, when it is opened)
            key={`${readingKey(book)}:${format}`}
            book={book}
            format={format}
            place={reading.places[readingKey(book)] ?? null}
            start={start ?? null}
            onArrived={() => arrived(readingKey(book))}
            look={look}
            onLook={(chosen) => saveLook(lookKept(reading.look, chosen, paper, format))}
            own={reading.books[readingKey(book)]}
            onOwn={(own) => saveOwn(readingKey(book), own)}
            onPlace={(place) => savePlace(readingKey(book), place)}
            onAway={(place) => lookedAt(readingKey(book), place)}
            onBookChanged={bookChanged}
            wide={readingWide}
            onWide={setReadingWide}
            onClose={() => closeTab(readingKey(book))}
            onLeave={() => showTab(null)}
            shown={shown}
          />
        </Suspense>
      </ErrorBoundary>
    </div>
  );
}
