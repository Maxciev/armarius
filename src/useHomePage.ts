// The home page (session 37 of the audit): four rows of covers, each one a question the index
// already answers (the books added last, those never organized), or what Armarius keeps beside
// it: the new volumes the release watch found (`releases.json`), and the books being read, which
// are kept on this computer (`reading.rs`). Two computers sharing one library do not agree on
// what is being read until the place reached is kept with the library (1.x).
// Which page Armarius opens on is chosen here too: the home page when a book is being read, the
// Library otherwise, unless Settings chose one of them for good (kept on this computer).

import { useEffect, useMemo, useRef, type Dispatch, type SetStateAction } from "react";
import type { Book, LibraryView, ReleaseStore, UnitResult, Volume } from "./types";
import type { Filters } from "./finding";
import { useBooksAsked } from "./asking";
import { useLinesOf, type Lines } from "./lines";
import type { LibraryEvents } from "./libraryEvents";
import { readingKey, type ReadingMemory, type ReadingPlace } from "./reading";
import { isNew, releasesBySeries } from "./releases";
import { remember, remembered } from "./keys";
import type { View } from "./view";

/** The page Armarius opens on: the home page while a book is being read ("reading"), or one of the two for good. */
export const OPENINGS = ["reading", "home", "library"] as const;
export type Opening = (typeof OPENINGS)[number];
const OPENING_KEY = "armarius.opening";

export const readOpening = (): Opening => remembered(OPENING_KEY, OPENINGS, "reading");
export const keepOpening = (opening: Opening) => remember(OPENING_KEY, opening === "reading" ? null : opening);

/** The page to open on, with books being read or not. */
export function openingPage(opening: Opening, reading: boolean): "home" | "library" {
  return opening === "library" || (opening === "reading" && !reading) ? "library" : "home";
}

/**
 * Turns the opening page to the home page once what is being read is known (a file read on this
 * computer, there long before the library), when the setting says so and nothing else was asked
 * meanwhile; `load` reads the page's file at once.
 */
export function useOpening(reading: ReadingMemory | null, setViewOnly: Dispatch<SetStateAction<View>>, load: () => void) {
  const decided = useRef(false);
  useEffect(() => {
    if (decided.current || !reading) return;
    decided.current = true;
    if (openingPage(readOpening(), reading.tabs.length > 0) !== "home") return;
    load();
    setViewOnly((view) => (view.kind === "library" ? { kind: "home" } : view));
  }, [reading, setViewOnly, load]);
}

/**
 * How many covers a row of books from the index shows; "to organize" a dozen, with its page a
 * click away. Nothing lets a book be set aside today: "to organize" is the books never organized,
 * the latest first, after those "recently added" shows.
 */
export const ADDED_SHOWN = 20;
export const TO_ORGANIZE_SHOWN = 12;
export const NEW_SHOWN = 20;

const EVERY_BOOK: Filters = {};
const NOT_ORGANIZED: Filters = { organized: false };
const NOTHING: readonly number[] = [];

/** A book being read, and how far. */
export interface BeingRead {
  book: Book;
  fraction: number | null;
}

/** The books open in the reader, the last read first (a book never turned a page in after the others, in the tabs' order). */
export function lastReadFirst(books: readonly Book[], places: Record<string, ReadingPlace>): BeingRead[] {
  const at = (book: Book) => places[readingKey(book)]?.at ?? "";
  return books
    .map((book, tab) => ({ book, tab, at: at(book), fraction: places[readingKey(book)]?.fraction ?? null }))
    .sort((a, b) => (a.at === b.at ? a.tab - b.tab : a.at < b.at ? 1 : -1))
    .map(({ book, fraction }) => ({ book, fraction }));
}

/** A volume of one of the library's series the release watch saw lately, not in the library. */
export interface NewVolume {
  series: string;
  unit: UnitResult;
  volume: Volume;
}

/** What the release watch found: the volumes not owned it saw for the first time in the last 30 days, in series checked before, the latest first. */
export function newInSeries(store: ReleaseStore | null, now = Date.now() / 1000): NewVolume[] {
  const found: NewVolume[] = [];
  for (const series of releasesBySeries(store).values()) {
    for (const { unit, volume } of series.volumes) {
      if (volume.status !== "owned" && !volume.extra && isNew(unit, volume, now)) found.push({ series: series.series, unit, volume });
    }
  }
  return found.sort((a, b) => b.volume.firstSeen - a.volume.firstSeen || a.volume.position - b.volume.position).slice(0, NEW_SHOWN);
}

interface Options {
  lib: LibraryView | null;
  lines: Lines;
  events: LibraryEvents;
  language: string;
  reading: ReadingMemory | null;
  /** The books open in the reader, in the tabs' order. */
  readingBooks: readonly Book[];
  releases: ReleaseStore | null;
}

/** A row of books from the index: their numbers (null until answered), and the lines come. */
export interface AskedRow {
  ids: readonly number[] | null;
  lines: ReadonlyMap<number, Book>;
}

/** The four rows of the home page. */
export function useHomePage({ lib, lines, events, language, reading, readingBooks, releases }: Options) {
  const added = useBooksAsked(true, lib, EVERY_BOOK, "added", true, language, events);
  const unorganized = useBooksAsked(true, lib, NOT_ORGANIZED, "added", true, language, events);
  const addedIds = useMemo(() => added?.slice(0, ADDED_SHOWN) ?? null, [added]);
  // (the books "recently added" shows already are not shown twice: where nothing was organized yet,
  // the two rows would be the same covers)
  const organizeIds = useMemo(() => {
    if (!unorganized || !addedIds) return null;
    const above = new Set(addedIds);
    return unorganized.filter((id) => !above.has(id)).slice(0, TO_ORGANIZE_SHOWN);
  }, [unorganized, addedIds]);
  const wanted = useMemo(() => [...new Set([...(addedIds ?? NOTHING), ...(organizeIds ?? NOTHING)])], [addedIds, organizeIds]);
  useEffect(() => {
    if (wanted.length) lines.need(wanted, "home");
  });
  const shown = useLinesOf(lines, wanted);
  const places = reading?.places;
  const beingRead = useMemo(() => lastReadFirst(readingBooks, places ?? {}), [readingBooks, places]);
  const found = useMemo(() => newInSeries(releases), [releases]);
  return {
    beingRead,
    added: { ids: addedIds, lines: shown } satisfies AskedRow,
    toOrganize: { ids: organizeIds, lines: shown } satisfies AskedRow,
    found,
  };
}
