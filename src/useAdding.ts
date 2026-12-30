// Books coming into the library: a folder taken as the library where it is, book files added
// (picked in a dialog, dropped onto the window, or opened with Armarius from the system).

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { putAway, say, sayFailed } from "./messages";
import { doing, over } from "./underWay";
import { useTranslation } from "react-i18next";
import { dropLeft, dropOver, dropTaken } from "./dropOnto";
import { BOOK_EXTENSIONS, type AddReport, type AdoptProgress, type AdoptReport, type Book, type LibraryView } from "./types";
import { bumpThumbs, fmtDuration, type SortKey } from "./library";
import type { Filters } from "./finding";
import type { Adoption } from "./components/LibraryChooser";
import { confirmFirst } from "./dialogs";

const NO_ADOPTION: Adoption = { running: false, progress: null, report: null };

interface Options {
  lib: LibraryView | null;
  askLibrary: () => number;
  showLibrary: (asked: number, view: LibraryView) => boolean;
  /** Books that came or changed, joining the library shown. */
  changeBooks: (books: Book[], covers?: boolean) => void;
  setStatus: (status: "loading" | "ready" | "empty") => void;
  fail: (error: unknown) => void;
  // the library shown from its top, once books came
  setQuery: (query: string) => void;
  setFilters: (filters: Filters) => void;
  setSort: (sort: SortKey) => void;
  setView: (view: { kind: "library" }) => void;
  /** "Organize these books", offered with the message of books added: them in "To organize". */
  organize: (books: number[]) => void;
}

export function useAdding({ lib, askLibrary, showLibrary, changeBooks, setStatus, fail, setQuery, setFilters, setSort, setView, organize }: Options) {
  const { t, i18n } = useTranslation();
  const [adoption, setAdoption] = useState<Adoption>(NO_ADOPTION);
  // what taking a folder as the library did, shown until closed
  const [adopted, setAdopted] = useState<AdoptReport | null>(null);
  const [adding, setAdding] = useState<{ done: number; total: number } | null>(null);
  const [added, setAdded] = useState<AddReport | null>(null);
  const [dropping, setDropping] = useState(false);

  // (another library: every page asks again for what it shows, from the top of the Library)
  const toLibrary = useCallback(
    (view: LibraryView) => {
      if (!showLibrary(askLibrary(), view)) return false;
      bumpThumbs();
      setStatus("ready");
      setQuery("");
      setFilters({});
      setView({ kind: "library" });
      return true;
    },
    [showLibrary, askLibrary, setStatus, setQuery, setFilters, setView],
  );
  /** The library books are taken into from a computer (`taking.ts`): shown from its top the first time, where the page is after. */
  const intoLibrary = useCallback((view: LibraryView) => void (lib ? showLibrary(askLibrary(), view) : toLibrary(view)), [lib, showLibrary, askLibrary, toLibrary]);

  // Taking a folder as the library, where it is: at the first opening, or another folder later.
  const startAdopt = useCallback(
    async (target: string, columns: string[]) => {
      // (what was said before is in the list: the top of the page is left to what comes)
      putAway();
      setAdopted(null);
      setAdoption({ running: true, progress: null, report: null });
      const unlisten = await listen<AdoptProgress>("library-adopt", (e) => setAdoption((a) => (a.running ? { ...a, progress: e.payload } : a)));
      // A folder of books or a calibre library: the library is sent before its first card is
      // written, and its books come as they are taken in ("library-changed", as from the
      // watcher), after those shown (session N3 of the audit).
      let shown = false;
      const unlistenView = await listen<LibraryView>("library-adopt-view", (e) => {
        shown = toLibrary(e.payload) || shown;
      });
      try {
        const report = await invoke<AdoptReport>("library_adopt", { target, columns });
        setAdoption({ ...NO_ADOPTION, report });
        // (what was done is shown at length by `AdoptResult`; the list keeps the sentence, which is not shown a second time)
        if (report.cancelled) say(t("welcome.stopped"));
        else say(t("welcome.done", { count: report.books, n: new Intl.NumberFormat(i18n.language).format(report.books), duration: fmtDuration(report.seconds) }));
        // the library as it is now: the order chosen applied once, the page where it is
        if (report.view) {
          // (the covers drawn meanwhile came with their books: none is drawn again)
          if (shown ? showLibrary(askLibrary(), report.view) : toLibrary(report.view)) {
            // (stopped: what was taken in is on the wall, and the sentence says how to go on)
            if (!report.cancelled) {
              // (a library that begins, with nothing to tell: its empty page says what comes next)
              if (report.books || report.failed.length || report.missingFiles.length || report.duplicates.length) setAdopted(report);
              putAway();
            }
          }
        }
      } catch (e) {
        setAdoption(NO_ADOPTION);
        fail(e);
        // (the library shown meanwhile is asked again: what was taken in stays in it)
        if (shown) {
          const asked = askLibrary();
          void invoke<LibraryView | null>("get_library").then(
            (found) => found && showLibrary(asked, found),
            () => {},
          );
        }
      } finally {
        unlisten();
        unlistenView();
      }
    },
    [showLibrary, toLibrary, askLibrary, fail, t, i18n],
  );

  // How far each is, in the one place for what is being done (`underWay.ts`); a folder being
  // taken in can be stopped there.
  useEffect(() => {
    if (adoption.running) doing({ kind: "adopting", progress: adoption.progress }, { run: () => invoke("cancel_library_adopt"), failed: "said.adoptNotStopped" });
    else over("adopting");
  }, [adoption.running, adoption.progress]);
  useEffect(() => {
    if (adding) doing({ kind: "adding", done: adding.done, total: adding.total });
    else over("adding");
  }, [adding]);
  useEffect(
    () => () => {
      over("adopting");
      over("adding");
    },
    [],
  );

  /** Adds book files (picked in a dialog when none are given) to Armarius's library. */
  const addBooks = useCallback(
    async (paths?: string[], ask = false) => {
      let files = paths;
      if (!files) {
        const picked = await open({ multiple: true, title: t("add.dialogTitle"), filters: [{ name: t("add.fileType"), extensions: BOOK_EXTENSIONS }] });
        if (!picked) return;
        files = Array.isArray(picked) ? picked : [picked];
      }
      if (!files.length) return;
      // a whole folder: say how many books it holds and what becomes of them there, and ask first
      try {
        const found = await invoke<{ books: number; folders: number; staying: number }>("library_add_look", { paths: files });
        // (files opened with Armarius from the system are asked about too: adding moves them)
        if (ask && found.books === 0) return;
        if ((ask || found.folders > 0) && found.books > 0) {
          // (an e-reader keeps its books, and so does a disk with no recycle bin)
          const question = !found.staying ? "add.confirm" : found.staying < found.books ? "add.confirmSome" : "add.confirmCopy";
          const nf = new Intl.NumberFormat(i18n.language);
          const counts = { count: found.books, n: nf.format(found.books), gone: nf.format(found.books - found.staying), stay: nf.format(found.staying) };
          if (!(await confirmFirst(t(question, counts)))) return;
        }
      } catch {
        // the adding itself says what is wrong
      }
      // (what was said before is in the list: the top of the page is left to what comes)
      putAway();
      setAdded(null);
      setAdding({ done: 0, total: 0 });
      const unlisten = await listen<[number, number]>("library-add", (e) => setAdding({ done: e.payload[0], total: e.payload[1] }));
      try {
        const report = await invoke<AddReport>("library_add", { paths: files });
        const n = report.added.length;
        const done = n ? t("add.done", { count: n, n: new Intl.NumberFormat(i18n.language).format(n) }) : t("add.none");
        if (report.failed.length || report.duplicates.length || report.left.length || report.ignored) {
          // files to name (refused, already there, left where they were): said at length at the
          // top of the page by `AddResult`; the list keeps the sentence, not shown a second time
          setAdded(report);
          say(done);
          putAway();
        } else {
          // all went well: one message, with what to do next (a banner said it too, until closed)
          say(report.moved ? `${done} ${t("add.moved")}` : done, n ? { next: { label: t("add.organize"), run: () => organize(report.added) } } : {});
        }
        // the books added join the library shown, their covers with them
        changeBooks(report.books, true);
        if (report.added.length) {
          // the new books come first under "recently added"
          setQuery("");
          setFilters({});
          setSort("added");
          setView({ kind: "library" });
        }
      } catch (e) {
        fail(e);
      } finally {
        unlisten();
        setAdding(null);
      }
    },
    [t, i18n, changeBooks, setView, fail, setQuery, setFilters, setSort, organize],
  );

  // Files or folders dropped onto the window are added to the library.
  const canAdd = !!lib && lib.folderReachable && !adding && !adoption.running;
  useEffect(() => {
    if (!canAdd) return;
    let stop: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload;
          // (on a book's page, files dropped on the book are attached to it: `dropOnto.ts`)
          if (payload.type === "enter" || payload.type === "over") setDropping(!dropOver(payload.position));
          else if (payload.type === "leave") {
            dropLeft();
            setDropping(false);
          } else if (payload.type === "drop") {
            setDropping(false);
            if (!dropTaken(payload.paths, payload.position)) addBooks(payload.paths);
          }
        });
        if (cancelled) unlisten();
        else stop = unlisten;
      } catch {
        // outside the app window (browser test mode) there is nothing to listen to
      }
    })();
    return () => {
      cancelled = true;
      setDropping(false);
      stop?.();
    };
  }, [canAdd, addBooks]);

  // Books opened with Armarius from the system (a double click, "Open with"): once a library
  // is there to take them, the user is asked, and they are added.
  const [openedTick, setOpenedTick] = useState(0);
  useEffect(() => {
    const unlisten = listen("open-files", () => setOpenedTick((n) => n + 1));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);
  useEffect(() => {
    if (!canAdd) return;
    invoke<string[]>("opened_files")
      .then((files) => {
        if (files.length) addBooks(files, true);
      })
      .catch((e) => sayFailed(t("said.openedNotAdded"), e));
  }, [canAdd, openedTick, addBooks, t]);

  return { adoption, adopted, setAdopted, adding, added, setAdded, dropping, startAdopt, intoLibrary, addBooks, canAdd };
}
