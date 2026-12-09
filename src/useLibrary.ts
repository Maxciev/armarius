// The library as the window holds it: asked at opening, asked again (a rescan, many books
// written at once), changed one book at a time, and the covers made in the background shown as
// they come. The answers are put in order by `libraryLine.ts`. What changed is told to what shows
// it (`libraryEvents.ts`), and the lines the wall and the table draw are kept here (`lines.ts`).
// (The whole library is still held for the pages session 26 of the audit moves to the index:
// Series, Authors, a series' and an author's page, Missing books, E-readers, "To organize".)

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, BookDetails, Found, LibraryChanged, LibraryView, ReadingProgress, ScanReport, ThumbsMade, WatchState } from "./types";
import { bumpThumb, bumpThumbs } from "./library";
import { LibraryLine } from "./libraryLine";
import { LibraryEvents } from "./libraryEvents";
import { Lines, askIndexLines } from "./lines";
import { enhancing, useEnhanceLine } from "./enhancing";
import { putAway, say, sayAgain, sayFailed } from "./messages";
import { sayFound } from "./folderFound";
import { doing, over } from "./underWay";
import i18n from "i18next";

const STARTED = performance.now();

export function useLibrary(fail: (error: unknown) => void) {
  const [lib, setLibState] = useState<LibraryView | null>(null);
  // (the library shown, for what changes it next: one change at a time, from the latest)
  const libRef = useRef<LibraryView | null>(null);
  const setLib = useCallback((next: LibraryView | null) => {
    libRef.current = next;
    setLibState(next);
  }, []);
  // what changed, told to what shows it
  const [events] = useState(() => new LibraryEvents());
  // the lines of the books drawn; from the books held when the index cannot be asked
  const [lines] = useState(() => new Lines(askIndexLines));
  useEffect(() => {
    lines.fallBackOn((ids) => {
      const wanted = new Set(ids);
      return (libRef.current?.books ?? []).filter((b) => wanted.has(b.id));
    });
  }, [lines]);
  // whether the folder is watched: given with the library when it is opened or read again, and
  // sent again ("library-watch") each time it changes (see `folder/watch.rs`)
  const [watch, setWatch] = useState<WatchState | null>(null);
  // the order in which the library's answers and its books' changes come (see `libraryLine.ts`)
  const libLine = useRef(new LibraryLine());
  // (offered when the library could not be asked again after a change from outside)
  const again = useRef<() => Promise<unknown>>(async () => null);
  /** Shows the answer to a question for the whole library, unless a newer one is shown already. */
  const showLibrary = useCallback(
    (asked: number, view: LibraryView, fresh = false): boolean => {
      const shown = libLine.current.answer(asked, view, fresh);
      if (shown) {
        setLib(shown);
        lines.clear();
        events.emit({ kind: "whole" });
      }
      // (the other commands that send a view back leave the watch out: it stays as last told)
      if (shown && view.watch) setWatch(view.watch);
      return !!shown;
    },
    [setLib, lines, events],
  );
  /** A question for the whole library is asked: its number, to give `showLibrary` with the answer. */
  const askLibrary = useCallback(() => libLine.current.ask(), []);
  /**
   * Books changed one by one (their cards as the commands give them back): their lines are those
   * cards, and nothing else is asked; what shows them is told (see `libraryEvents.ts`).
   */
  const changeBooks = useCallback(
    (books: Book[], covers = false) => {
      if (!books.length) return;
      if (covers) for (const book of books) bumpThumb(book.id);
      const current = libRef.current;
      const wanted = new Set(books.map((b) => b.id));
      const was = new Map<number, Book>();
      for (const book of current?.books ?? []) if (wanted.has(book.id)) was.set(book.id, book);
      setLib(libLine.current.change(current, books));
      lines.put(books);
      events.emit({ kind: "books", changes: books.map((now) => ({ was: was.get(now.id), now })) });
    },
    [setLib, lines, events],
  );
  /** Books that left the library. */
  const dropBooks = useCallback(
    (ids: number[]) => {
      if (!ids.length) return;
      setLib(libLine.current.drop(libRef.current, ids));
      lines.drop(ids);
      events.emit({ kind: "gone", ids });
    },
    [setLib, lines, events],
  );
  const [status, setStatus] = useState<"loading" | "ready" | "empty">("loading");
  const [openMs, setOpenMs] = useState<number | null>(null);

  // The first opening after an update reads the whole folder again, and so does "Read the folder
  // again": how far it has gone is shown (sent by `get_library` and by `rescan_library` while they
  // read, see `library.rs` and `lib.rs`), until the library is there.
  const [readingFolder, setReadingFolder] = useState<ReadingProgress | null>(null);
  useEffect(() => {
    const unlisten = listen<ReadingProgress>("library-reading", (e) => setReadingFolder(e.payload));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);
  // The thumbnails of a library read from scratch are made after it opens (see `index.rs`): the
  // wall asks again for those it could not show, each time a part of them is made, and how far
  // they are is shown with what is being done.
  const [thumbs, setThumbs] = useState<ThumbsMade | null>(null);
  useEffect(() => {
    const unlisten = listen<ThumbsMade>("thumbnails-made", (e) => {
      bumpThumbs();
      setThumbs(e.payload);
      if (libRef.current) setLib({ ...libRef.current });
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, [setLib]);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- another library, or the same read again: the folder being read is no longer shown
  useEffect(() => setReadingFolder(null), [lib, status]);
  useEffect(() => {
    const unlisten = listen<WatchState>("library-watch", (e) => setWatch(e.payload));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);

  // Read again by hand: how far it is comes as at the opening; there is no way to stop it.
  const [rescanning, setRescanning] = useState(false);
  // What is being done, in the one place (`underWay.ts`): the folder read, at the opening or by
  // hand, and the thumbnails made after.
  const folderRead = status === "loading" || rescanning ? readingFolder : null;
  useEffect(() => {
    if (folderRead || rescanning) doing({ kind: "reading", progress: folderRead });
    else over("reading");
  }, [folderRead, rescanning]);
  useEffect(() => {
    if (thumbs && thumbs.done < thumbs.total) doing({ kind: "thumbnails", done: thumbs.done, total: thumbs.total });
    else over("thumbnails");
  }, [thumbs]);
  useEffect(
    () => () => {
      over("reading");
      over("thumbnails");
    },
    [],
  );
  useEffect(() => {
    const asked = libLine.current.ask();
    // (the books read are kept on the Rust side for the release watch's results, asked once they
    // are shown: the library is read once at the opening, see `useWatch.ts`)
    invoke<LibraryView | null>("get_library", { forReleases: true })
      .then((found) => {
        if (found) showLibrary(asked, found);
        setStatus(found ? "ready" : "empty");
        requestAnimationFrame(() => setOpenMs(Math.round(performance.now() - STARTED)));
        // what the last reading found that is no book, still to settle: said once, with the way there
        if (found?.folderReachable)
          invoke<Found>("library_found").then(
            (left) => sayFound(left ? left.conflicts.length + left.unfinished.length : 0),
            () => {},
          );
      })
      .catch((e) => {
        fail(e);
        setStatus("empty");
      });
  }, [showLibrary, fail]);

  // What came, changed or went in the library folder from outside Armarius (the folder is
  // watched, see `folder/watch.rs`): those books alone change, or the whole library is asked
  // again when the whole folder had to be read.
  useEffect(() => {
    const unlisten = listen<LibraryChanged>("library-changed", ({ payload }) => {
      if (payload.whole) {
        const asked = libLine.current.ask();
        invoke<LibraryView | null>("get_library").then(
          (found) => {
            if (found && showLibrary(asked, found)) bumpThumbs();
          },
          (e) => sayFailed(i18n.t("said.libraryNotRead"), e, { next: { label: i18n.t("foot.rescan"), run: () => void again.current() } }),
        );
        return;
      }
      changeBooks(payload.books, true);
      dropBooks(payload.gone);
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, [showLibrary, changeBooks, dropBooks]);

  /** Reads the library folder again (changes made by another device or by hand). */
  const reading = useRef(false);
  const rescan = useCallback(async (): Promise<ScanReport | null> => {
    // (asked from the menu and from Settings: one reading at once)
    if (reading.current) return null;
    reading.current = true;
    putAway();
    const asked = libLine.current.ask();
    // (how far an earlier reading went is not this one's)
    setReadingFolder(null);
    setRescanning(true);
    try {
      const { view, report } = await invoke<{ view: LibraryView; report: ScanReport }>("rescan_library");
      if (showLibrary(asked, view)) bumpThumbs();
      const nf = new Intl.NumberFormat(i18n.language);
      say(
        i18n.t("folder.rescanDone", {
          count: report.books,
          n: nf.format(report.books),
          added: nf.format(report.added),
          updated: nf.format(report.updated),
          removed: nf.format(report.removed),
        }),
      );
      // (said on top of it, once for this reading)
      sayAgain("found");
      sayFound(report.conflicts.length + report.unfinished.length);
      return report;
    } catch (e) {
      fail(e);
      return null;
    } finally {
      reading.current = false;
      setRescanning(false);
    }
  }, [showLibrary, fail]);
  useEffect(() => {
    again.current = rescan;
  }, [rescan]);

  /**
   * After many books were written at once ("To organize", duplicates merged): the whole library
   * is asked again, their new titles and covers with it. One book changed goes through
   * `changeBooks` instead.
   */
  const reloadLibrary = useCallback(async () => {
    const asked = libLine.current.ask();
    try {
      const found = await invoke<LibraryView | null>("get_library");
      if (found && showLibrary(asked, found)) bumpThumbs();
    } catch (e) {
      fail(e);
    }
  }, [showLibrary, fail]);

  /** Some books' cards, as they are now (after a change the command did not give back), in one drawing. */
  const refreshBooks = useCallback(
    async (ids: number[], covers = false) => {
      const found = await Promise.all(
        ids.map((id) =>
          invoke<BookDetails>("book_details", { id }).then(
            (d) => d.book,
            () => null,
          ),
        ),
      );
      // (a book that is gone is left as it is: the next reading of the library says so)
      changeBooks(
        found.filter((book): book is Book => !!book),
        covers,
      );
    },
    [changeBooks],
  );

  // Covers enhanced in the background: the library shows them as they are made, now and then
  // while the line is long (every cover drawn again each time would make the wall flicker).
  // Only the books whose cover was made are asked again, each with its thumbnail.
  const enhanceLine = useEnhanceLine();
  const coversMade = enhanceLine.done.length;
  const coversBusy = enhancing(enhanceLine);
  const coversShown = useRef({ made: 0, at: 0, timer: 0 });
  const coversDone = useRef(enhanceLine.done);
  // eslint-disable-next-line react-hooks/refs -- the covers made, read by a timer set at an earlier drawing
  coversDone.current = enhanceLine.done;
  useEffect(() => {
    const shown = coversShown.current;
    if (coversMade <= shown.made) {
      shown.made = coversMade;
      return;
    }
    const show = () => {
      window.clearTimeout(shown.timer);
      shown.timer = 0;
      const made = coversDone.current.slice(shown.made).map((done) => done.book);
      shown.made = coversDone.current.length;
      shown.at = Date.now();
      void refreshBooks([...new Set(made)], true);
    };
    const wait = coversBusy ? 15000 - (Date.now() - shown.at) : 0;
    if (wait <= 0) show();
    else if (!shown.timer) shown.timer = window.setTimeout(show, wait);
  }, [coversMade, coversBusy, refreshBooks]);

  return { lib, libRef, lines, events, askLibrary, showLibrary, changeBooks, dropBooks, status, setStatus, openMs, watch, rescanning, rescan, reloadLibrary };
}
