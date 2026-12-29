// Reading: the books open in tabs, the place reached in each, the look of the page. Kept by
// Armarius from one opening to the next (see `reading.rs`). A tab's book is a line, as on the wall
// (`lines.ts`): a book changed while it is read is shown changed in its tab, and nothing else.

import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, LibraryView } from "./types";
import { placesAgain, readMemory, readableFormat, readingKey, type BookLook, type ReadingLook, type ReadingMemory, type ReadingPlace, type ReadingStart } from "./reading";
import { inOrder } from "./inOrder";
import { useLatest } from "./latest";
import i18n from "i18next";
import { putAway, sayAgain, sayFailed } from "./messages";
import { useLinesOf, type Lines } from "./lines";
import { newBooks, useLibraryEvents, type LibraryEvents } from "./libraryEvents";

/**
 * Books kept open, at their page, when another tab or the library is shown: the one shown and the
 * last two shown before it. Coming back to one shows its page at once; one more is closed (opened
 * again from its file when it is next shown), so that ten tabs do not hold ten books.
 */
export const KEPT_OPEN = 3;

/** The reading's notes (the tabs, the places, the look) are written in the order they change. */
const readingNotes = inOrder();

/**
 * Writes one of the reading's notes. A note that cannot be written is said once (they are written
 * at each page turned), and may be said again once one was written.
 */
function note(once: string, failed: string, write: () => Promise<unknown>) {
  readingNotes(write).then(
    () => sayAgain(once),
    (e) => sayFailed(i18n.t(failed), e, { once }),
  );
}

/** What is asked for each book, but for that one; the same object when it had nothing. */
function without<T>(asked: Record<string, T>, key: string): Record<string, T> {
  return key in asked ? Object.fromEntries(Object.entries(asked).filter(([book]) => book !== key)) : asked;
}

export function useReadingTabs(lib: LibraryView | null, libRef: RefObject<LibraryView | null>, lines: Lines, events: LibraryEvents, changeBooks: (books: Book[]) => void) {
  const [reading, setReading] = useState<ReadingMemory | null>(null);
  // the menu and the tabs hidden while reading
  const [readingWide, setReadingWide] = useState(false);
  /** Shows a tab: a book being read, or the library (null). */
  const showTab = useCallback((key: string | null) => {
    setReading((memory) => (memory && memory.active !== key ? { ...memory, active: key } : memory));
    if (key === null) setReadingWide(false);
  }, []);

  // What was being read when Armarius was closed.
  useEffect(() => {
    invoke<unknown>("reading_memory")
      .then((raw) => setReading(readMemory(raw)))
      .catch((e) => {
        setReading(readMemory(null));
        sayFailed(i18n.t("said.memoryNotRead"), e);
      });
  }, []);
  // Each tab's book by its number: asked of the index by its card's id (`library_numbers`), when
  // the tabs change and when books come or go (not at each change of a book); then its line. A
  // book with no card's id is kept by its number ("id:12"): the index says whether it is still there.
  const tabKeys = reading?.tabs.join("\n") ?? null;
  const [numbers, setNumbers] = useState<{ tabs: string; ids: Map<string, number> } | null>(null);
  const lookingUp = useRef(0);
  const lookUp = useCallback(() => {
    if (!libRef.current || tabKeys === null) return;
    const mine = ++lookingUp.current;
    const keys = tabKeys ? tabKeys.split("\n") : [];
    const byNumber = keys.flatMap((key) => (key.startsWith("id:") ? [Number(key.slice(3))] : []));
    const uuids = keys.filter((key) => !key.startsWith("id:"));
    Promise.all([
      uuids.length ? invoke<[string, number][]>("library_numbers", { uuids }) : Promise.resolve([]),
      byNumber.length ? invoke<Book[]>("library_lines", { ids: byNumber }) : Promise.resolve([]),
    ]).then(
      ([found, held]) => {
        if (mine !== lookingUp.current) return;
        const ids = new Map<string, number>(found);
        for (const book of held) ids.set(`id:${book.id}`, book.id);
        setNumbers({ tabs: tabKeys, ids });
      },
      // (the tabs stay as they are: asked again when books next come or go)
      () => {},
    );
  }, [libRef, tabKeys]);
  const hasLib = !!lib;
  useEffect(() => {
    // (the tabs' books are looked up once the library and the tabs are there)
    lookUp();
  }, [hasLib, lookUp]);
  useLibraryEvents(events, (event) => {
    if (newBooks(event)) lookUp();
  });
  const tabIds = useMemo(() => [...(numbers?.ids.values() ?? [])], [numbers]);
  // (only the tabs' lines: the window is not drawn again at each line the wall asks)
  const tabLines = useLinesOf(lines, tabIds);
  useEffect(() => {
    if (tabIds.length) lines.need(tabIds, "tabs");
  });
  // a book that left the library leaves its tab
  useEffect(() => {
    if (!lib || !reading || !numbers || numbers.tabs !== tabKeys) return;
    const tabs = reading.tabs.filter((key) => numbers.ids.has(key));
    // eslint-disable-next-line react-hooks/set-state-in-effect -- a book that left the library leaves its tab
    if (tabs.length !== reading.tabs.length) setReading({ ...reading, tabs, active: reading.active && tabs.includes(reading.active) ? reading.active : null });
  }, [lib, reading, numbers, tabKeys]);
  const bookOfKey = (key: string): Book | undefined => {
    const id = numbers?.ids.get(key);
    return id === undefined ? undefined : tabLines.get(id);
  };
  const tabsKey = reading ? JSON.stringify([reading.tabs, reading.active]) : null;
  const tabsSaved = useRef<string | null>(null);
  useEffect(() => {
    if (!reading || !lib || tabsKey === null) return;
    // (what was just read from the notes is not written back)
    if (tabsSaved.current === null) tabsSaved.current = tabsKey;
    if (tabsSaved.current === tabsKey) return;
    tabsSaved.current = tabsKey;
    note("reading.tabs", "said.tabsNotSaved", () => invoke("reading_save_tabs", { tabs: reading.tabs, active: reading.active }));
  }, [tabsKey, lib, reading]);
  const readingBooks = reading ? reading.tabs.map(bookOfKey).filter((b): b is Book => !!b) : [];
  const readingBook = reading?.active ? bookOfKey(reading.active) : undefined;
  // the tabs shown, the last first (the one shown now is always kept)
  const [lastShown, setLastShown] = useState<string[]>([]);
  const active = reading?.active ?? null;
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the tab shown goes to the front of the books kept open
    if (active) setLastShown((keys) => (keys[0] === active ? keys : [active, ...keys.filter((key) => key !== active)].slice(0, KEPT_OPEN)));
    // a book shown is read: what was said on another page ("The KEPUB file was added to the book")
    // leaves the bottom of its page for the list, where it stays (what the reader says comes after)
    if (active) putAway();
  }, [active]);
  const keptKeys = [...(active ? [active] : []), ...lastShown.filter((key) => key !== active)].filter((key) => reading?.tabs.includes(key)).slice(0, KEPT_OPEN);
  // (in the order of the tabs, so that a book shown again is not moved, and so not laid out again)
  const keptBooks = reading
    ? reading.tabs
        .filter((key) => keptKeys.includes(key))
        .map(bookOfKey)
        .filter((b): b is Book => !!b)
    : [];
  // Another computer wrote the places it reached: they are asked again, after what is being written
  // here. (A book open keeps its page: it opens at the other's the next time.)
  const openNow = useLatest(keptKeys);
  useEffect(() => {
    const heard = listen("places-changed", () => {
      readingNotes(() => invoke<unknown>("reading_memory")).then(
        (raw) => setReading((memory) => (memory ? { ...memory, places: placesAgain(memory.places, readMemory(raw).places, openNow.current) } : memory)),
        // (the places stay as they were read)
        () => {},
      );
    });
    return () => {
      heard.then(
        (off) => off(),
        () => {},
      );
    };
  }, [openNow]);
  const readingProgress = useMemo(() => Object.fromEntries(Object.entries(reading?.places ?? {}).map(([key, place]) => [key, place.fraction])), [reading]);

  // The format chosen on a book's page, by the book's key, for as long as its tab is open: the
  // place written at the first page shown keeps it from then on (`ReadingPlace.format`).
  const [askedFormats, setAskedFormats] = useState<Record<string, string>>({});
  // The place a book was asked to be opened at, until the reader has gone there (`arrived`).
  const [askedStarts, setAskedStarts] = useState<Record<string, ReadingStart>>({});
  /**
   * Opens a book in a tab, at the page where it was left, or at the place given, which does not
   * take the place of that page until it is read on from (`useEngine.ts`, `Visit`). `at.format`: the
   * one chosen on its page, when it has several the reader shows; a book open in another is opened
   * again in this one, at the same part of the book.
   */
  const readBook = useCallback((book: Book, at?: ReadingStart) => {
    if (!readableFormat(book)) return;
    const key = readingKey(book);
    closed.current.delete(key);
    // (only a format the book has, and the reader shows: this is also given to what calls it with a book alone)
    const format = typeof at?.format === "string" ? at.format.toUpperCase() : null;
    const chosen = format && readableFormat(book, format) === format ? format : null;
    if (chosen) setAskedFormats((asked) => (asked[key] === chosen ? asked : { ...asked, [key]: chosen }));
    if (at && (typeof at.fraction === "number" || typeof at.href === "string" || typeof at.find === "string" || at.notes)) setAskedStarts((asked) => ({ ...asked, [key]: { ...at } }));
    setReading((memory) => (memory ? { ...memory, tabs: memory.tabs.includes(key) ? memory.tabs : [...memory.tabs, key], active: key } : memory));
  }, []);
  /** The reader took the place asked for: a book opened again later is where it was left. */
  const arrived = useCallback((key: string) => setAskedStarts((asked) => without(asked, key)), []);
  /** Tabs closed by the user: what their reader says on its way out is not for later. */
  const closed = useRef(new Set<string>());
  /**
   * A book closed because others were shown since (`KEPT_OPEN`), at a place that was only looked
   * at and so is not kept: its tab, shown again, goes back there.
   */
  const lookedAt = useCallback((key: string, { format, cfi, fraction }: ReadingPlace) => {
    if (!closed.current.has(key)) setAskedStarts((asked) => (key in asked ? asked : { ...asked, [key]: { format, href: cfi ?? undefined, fraction } }));
  }, []);
  const closeTab = useCallback((key: string) => {
    closed.current.add(key);
    setAskedFormats((asked) => without(asked, key));
    setAskedStarts((asked) => without(asked, key));
    setReading((memory) => {
      if (!memory) return memory;
      const at = memory.tabs.indexOf(key);
      const tabs = memory.tabs.filter((tab) => tab !== key);
      // the tab next to the one closed is shown, as in a browser
      const active = memory.active === key ? (tabs[Math.min(at, tabs.length - 1)] ?? null) : memory.active;
      return { ...memory, tabs, active };
    });
  }, []);
  const savePlace = useCallback((key: string, place: ReadingPlace) => {
    setReading((memory) => (memory ? { ...memory, places: { ...memory.places, [key]: place } } : memory));
    note("reading.place", "said.placeNotSaved", () => invoke("reading_save_place", { book: key, place }));
  }, []);
  const saveLook = useCallback((look: ReadingLook) => {
    setReading((memory) => (memory ? { ...memory, look } : memory));
    note("reading.look", "said.lookNotSaved", () => invoke("reading_save_look", { look }));
  }, []);
  /** What "Display" chose for this book alone. */
  const saveOwn = useCallback((key: string, own: BookLook) => {
    setReading((memory) => (memory ? { ...memory, books: { ...memory.books, [key]: own } } : memory));
    note("reading.look", "said.lookNotSaved", () => invoke("reading_save_book", { key, book: own }));
  }, []);
  /** A book's card changed while it was read ("reading", "read"): the library shows it. */
  const bookChanged = useCallback((book: Book) => changeBooks([book]), [changeBooks]);
  // (no book read, no page taken wide)
  if (!readingBook && readingWide) setReadingWide(false);

  return {
    reading,
    readingWide,
    setReadingWide,
    showTab,
    readingBooks,
    readingBook,
    keptBooks,
    readingProgress,
    askedFormats,
    askedStarts,
    arrived,
    lookedAt,
    readBook,
    closeTab,
    savePlace,
    saveLook,
    saveOwn,
    bookChanged,
  };
}
