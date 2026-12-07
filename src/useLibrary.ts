// The library as the window holds it: asked at opening, asked again (a rescan, many books
// written at once), changed one book at a time, and the covers made in the background shown as
// they come. The answers are put in order by `libraryLine.ts`.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, BookDetails, LibraryChanged, LibraryView, ReadingProgress, ScanReport, ThumbsMade } from "./types";
import { bumpThumb, bumpThumbs } from "./library";
import { LibraryLine } from "./libraryLine";
import { enhancing, useEnhanceLine } from "./enhancing";
import { putAway, sayFailed } from "./messages";
import i18n from "i18next";

const STARTED = performance.now();

export function useLibrary(fail: (error: unknown) => void) {
  const [lib, setLib] = useState<LibraryView | null>(null);
  // the order in which the library's answers and its books' changes come (see `libraryLine.ts`)
  const libLine = useRef(new LibraryLine());
  // (offered when the library could not be asked again after a change from outside)
  const again = useRef<() => Promise<unknown>>(async () => null);
  /** Shows the answer to a question for the whole library, unless a newer one is shown already. */
  const showLibrary = useCallback((asked: number, view: LibraryView, fresh = false): boolean => {
    const shown = libLine.current.answer(asked, view, fresh);
    if (shown) setLib(shown);
    return !!shown;
  }, []);
  /** A question for the whole library is asked: its number, to give `showLibrary` with the answer. */
  const askLibrary = useCallback(() => libLine.current.ask(), []);
  /** Books changed one by one (their cards as the commands give them back): those books alone change. */
  const changeBooks = useCallback((books: Book[], covers = false) => {
    if (!books.length) return;
    if (covers) for (const book of books) bumpThumb(book.id);
    setLib((current) => libLine.current.change(current, books));
  }, []);
  /** Books that left the library. */
  const dropBooks = useCallback((ids: number[]) => {
    if (ids.length) setLib((current) => libLine.current.drop(current, ids));
  }, []);
  const [status, setStatus] = useState<"loading" | "ready" | "empty">("loading");
  const [openMs, setOpenMs] = useState<number | null>(null);

  // The first opening after an update reads the whole folder again: how far it has gone is shown
  // (sent by `get_library` while it reads, see `library.rs`), until the library is there.
  const [readingFolder, setReadingFolder] = useState<ReadingProgress | null>(null);
  useEffect(() => {
    const unlisten = listen<ReadingProgress>("library-reading", (e) => setReadingFolder(e.payload));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);
  // The thumbnails of a library read from scratch are made after it opens (see `index.rs`): the
  // wall asks again for those it could not show, each time a part of them is made.
  useEffect(() => {
    const unlisten = listen<ThumbsMade>("thumbnails-made", () => {
      bumpThumbs();
      setLib((current) => (current ? { ...current } : current));
    });
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- another library, or the same read again: the folder being read is no longer shown
  useEffect(() => setReadingFolder(null), [lib, status]);
  useEffect(() => {
    const asked = libLine.current.ask();
    invoke<LibraryView | null>("get_library")
      .then((found) => {
        if (found) showLibrary(asked, found);
        setStatus(found ? "ready" : "empty");
        requestAnimationFrame(() => setOpenMs(Math.round(performance.now() - STARTED)));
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
  const rescan = useCallback(async (): Promise<ScanReport | null> => {
    putAway();
    const asked = libLine.current.ask();
    try {
      const { view, report } = await invoke<{ view: LibraryView; report: ScanReport }>("rescan_library");
      if (showLibrary(asked, view)) bumpThumbs();
      return report;
    } catch (e) {
      fail(e);
      return null;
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

  return { lib, askLibrary, showLibrary, changeBooks, dropBooks, status, setStatus, openMs, readingFolder, rescan, reloadLibrary };
}
