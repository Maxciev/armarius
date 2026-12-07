// Reading: the books open in tabs, the place reached in each, the look of the page. Kept by
// Armarius from one opening to the next (see `reading.rs`).

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "./types";
import { readMemory, readableFormat, readingKey, type ReadingLook, type ReadingMemory, type ReadingPlace } from "./reading";
import { inOrder } from "./inOrder";
import i18n from "i18next";
import { sayAgain, sayFailed } from "./messages";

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

export function useReadingTabs(lib: LibraryView | null, changeBooks: (books: Book[]) => void) {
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
  const booksByKey = useMemo(() => new Map((lib?.books ?? []).map((b) => [readingKey(b), b])), [lib]);
  // a book that left the library leaves its tab
  useEffect(() => {
    if (!lib || !reading) return;
    const tabs = reading.tabs.filter((key) => booksByKey.has(key));
    // eslint-disable-next-line react-hooks/set-state-in-effect -- a book that left the library leaves its tab
    if (tabs.length !== reading.tabs.length) setReading({ ...reading, tabs, active: reading.active && tabs.includes(reading.active) ? reading.active : null });
  }, [lib, reading, booksByKey]);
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
  const readingBooks = useMemo(() => (reading ? reading.tabs.map((key) => booksByKey.get(key)).filter((b): b is Book => !!b) : []), [reading, booksByKey]);
  const readingBook = reading?.active ? booksByKey.get(reading.active) : undefined;
  const readingProgress = useMemo(() => Object.fromEntries(Object.entries(reading?.places ?? {}).map(([key, place]) => [key, place.fraction])), [reading]);

  /** Opens a book in a tab, at the page where it was left. */
  const readBook = useCallback((book: Book) => {
    if (!readableFormat(book)) return;
    const key = readingKey(book);
    setReading((memory) => (memory ? { ...memory, tabs: memory.tabs.includes(key) ? memory.tabs : [...memory.tabs, key], active: key } : memory));
  }, []);
  const closeTab = useCallback((key: string) => {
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
  /** A book's card changed while it was read ("reading", "read"): the library shows it. */
  const bookChanged = useCallback((book: Book) => changeBooks([book]), [changeBooks]);
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- no book read, no page taken wide
    if (!readingBook) setReadingWide(false);
  }, [readingBook]);

  return { reading, readingWide, setReadingWide, showTab, readingBooks, readingBook, readingProgress, readBook, closeTab, savePlace, saveLook, bookChanged };
}
