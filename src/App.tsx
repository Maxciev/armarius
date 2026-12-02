import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import "./App.css";
import type { AddReport, AdoptProgress, AdoptReport, Book, LibraryView, ReleaseStore, ScanReport, Settings, WatchEvent } from "./types";
import { SORT_KEYS, buildAuthors, buildSeries, bumpThumbs, errorMessage, isKeyError, languageCounts, sortBooks, type SortKey, shelfBooks, type ShelfBy } from "./library";
import { LanguageFilter } from "./components/LanguageFilter";
import { asking, filterCount, tidy, useFacets, useFound, useShelves, type Filters } from "./finding";
import { ActiveFilters, Corrections, FilterPanel, SearchTips } from "./components/FindControls";
import { ShelfMenu, ShelfPage, ShelvesNav, ShelvesPage } from "./components/Shelves";
import { releasesBySeries } from "./releases";
import { detectBookLanguage } from "./metadata/languages";
import { BuyContext, type BuyContextValue, type SeriesBuyInfo } from "./buyContext";
import { LANGUAGES } from "./i18n";
import { CoverGrid } from "./components/CoverGrid";
import { SeriesList } from "./components/SeriesList";
import { AuthorsList } from "./components/AuthorsList";
import { SeriesPage } from "./components/SeriesPage";
import { MissingPage } from "./components/MissingPage";
import { SettingsPage } from "./components/SettingsPage";
import { SortPage } from "./components/SortPage";
import { LibraryChooser, adoptionLabel, type Adoption } from "./components/LibraryChooser";
import { AdoptResult } from "./components/AdoptResult";
import { UpdateBanner } from "./components/UpdateNotice";
import { useUpdates } from "./updates";
import { ReaderDots, dotsByBook, readerColor, readerInitial, readerLabel, type KnownReader } from "./readers";
import type { WatchProgress } from "./components/WatchBar";
import { BOOK_EXTENSIONS } from "./types";
import { AddResult } from "./components/AddResult";
import { ReaderPage } from "./components/ReaderPage";
import { BookPage } from "./components/BookPage";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { BookTable } from "./components/BookTable";
import { applyTheme, storedTheme, themeFile, type Theme } from "./theme";
import { DesignContext, applyDesign, saveDesign, storedDesign, type Design } from "./design";
import { ReadingTabs } from "./components/ReadingTabs";
import { EnhanceBar } from "./components/EnhanceBar";
import { enhancing, useEnhanceLine } from "./enhancing";
import { confirmFirst } from "./dialogs";
import { readMemory, readableFormat, readingKey, type ReadingLook, type ReadingMemory, type ReadingPlace } from "./reading";
import { Logo } from "./components/Logo";

// (the reader and its engine are only loaded when a book is opened)
const BookReader = lazy(() => import("./components/BookReader"));

const STARTED = performance.now();

type View =
  | { kind: "library" }
  | { kind: "series" }
  | { kind: "authors" }
  | { kind: "serie"; name: string; cycle?: string }
  /** The books of one author, or of one cycle that belongs to no series. */
  | { kind: "shelf"; by: ShelfBy; name: string }
  /** The shelves the user made (by hand, or a search kept), and the page of one of them. */
  | { kind: "shelves" }
  | { kind: "userShelf"; id: string }
  | { kind: "missing" } | { kind: "sort" } | { kind: "reader" } | { kind: "settings" } | { kind: "book"; id: number; back: View };


const NO_ADOPTION: Adoption = { running: false, stopping: false, progress: null, report: null };

function App() {
  const { t, i18n } = useTranslation();
  const [lib, setLib] = useState<LibraryView | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "empty">("loading");
  const [openMs, setOpenMs] = useState<number | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [view, setViewOnly] = useState<View>({ kind: "library" });
  // The page under a book's page: it stays as it was (its place, what was typed, what was found)
  // while the book is looked at, and is there again, at the same place, on the way back.
  const page: Exclude<View, { kind: "book" }> = view.kind === "book" ? (view.back as Exclude<View, { kind: "book" }>) : view;
  // Reading: the books open in tabs, the place reached in each, the look of the page. Kept by
  // Armarius from one opening to the next (see `reading.rs`).
  const [reading, setReading] = useState<ReadingMemory | null>(null);
  // the menu and the tabs hidden while reading
  const [readingWide, setReadingWide] = useState(false);
  /** Shows a tab: a book being read, or the library (null). */
  const showTab = useCallback((key: string | null) => {
    setReading((memory) => (memory && memory.active !== key ? { ...memory, active: key } : memory));
    if (key === null) setReadingWide(false);
  }, []);
  /** Goes to a page of the library; a book being read stays in its tab. */
  const setView = useCallback(
    (next: SetStateAction<View>) => {
      setViewOnly(next);
      showTab(null);
    },
    [showTab],
  );
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>("added");
  // what narrows the library beside the words typed: read, language, tags, format, rating…
  const [filters, setFilters] = useState<Filters>({});
  // words typed: the best answers first, until another order is chosen
  const [byRelevance, setByRelevance] = useState(true);
  // the smart shelf whose search was opened in the library, to change it
  const [fromShelf, setFromShelf] = useState<string | null>(null);
  const scrollRef = useRef<HTMLElement>(null);
  const [releases, setReleases] = useState<ReleaseStore | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [watchRunning, setWatchRunning] = useState(false);
  const [watchProgress, setWatchProgress] = useState<WatchProgress | null>(null);
  const updates = useUpdates();
  // the e-readers this library knows, and what each held when last seen
  const [readers, setReaders] = useState<KnownReader[]>([]);
  const loadReaders = useCallback(() => {
    invoke<KnownReader[]>("readers_known")
      .then(setReaders)
      .catch(() => {});
  }, []);
  const readerDots = useMemo(() => dotsByBook(readers), [readers]);
  // "Later": the new version is not offered again until Armarius starts again
  const [updateLater, setUpdateLater] = useState(false);
  const [adoption, setAdoption] = useState<Adoption>(NO_ADOPTION);
  // what taking a folder as the library did, shown until closed
  const [adopted, setAdopted] = useState<AdoptReport | null>(null);
  const [adding, setAdding] = useState<{ done: number; total: number } | null>(null);
  const [added, setAdded] = useState<AddReport | null>(null);
  const [dropping, setDropping] = useState(false);
  // books to sort chosen from a book's page or a series
  const [sortPreset, setSortPreset] = useState<{ ids: number[]; name: string } | null>(null);
  const startSort = (ids: number[], name: string) => {
    setSortPreset({ ids, name });
    setView({ kind: "sort" });
  };
  const [theme, setTheme] = useState<Theme>(storedTheme);
  // the library as a wall of covers or as a table: kept on this device
  const [asTable, setAsTable] = useState(() => {
    try {
      return localStorage.getItem("armarius.library.view") === "table";
    } catch {
      return false;
    }
  });
  const showAs = (table: boolean) => {
    setAsTable(table);
    try {
      localStorage.setItem("armarius.library.view", table ? "table" : "wall");
    } catch {
      // kept until the window closes
    }
  };
  // the system changing its own theme (at nightfall, say) redraws the button's label
  const [, redraw] = useState(0);
  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const changed = () => redraw((n) => n + 1);
    query.addEventListener("change", changed);
    return () => query.removeEventListener("change", changed);
  }, []);
  const chooseTheme = (next: Theme) => {
    applyTheme(next);
    setTheme(next);
  };
  // Settings › Design: the choices kept on this device
  const [design, setDesign] = useState<Design>(storedDesign);
  const chooseDesign = (next: Design) => {
    saveDesign(next);
    setDesign(next);
  };
  // a bookcase theme always has its shelves; the terminal never (its rows stand free)
  const furniture = themeFile(theme)?.furniture;
  const designContext = useMemo(() => ({ design: furniture ? { ...design, shelves: furniture !== "screen" } : design, choose: (next: Design) => chooseDesign({ ...next, shelves: design.shelves }) }), [design, theme]); // eslint-disable-line react-hooks/exhaustive-deps
  // the evening colours come and go with the clock
  useEffect(() => {
    if (design.evening.mode !== "scheduled") return;
    const timer = window.setInterval(() => applyDesign(design), 30_000);
    return () => window.clearInterval(timer);
  }, [design]);

  // Release watch: results arrive one series at a time while a check runs.
  useEffect(() => {
    const unlisten = [
      listen<WatchEvent>("releases", (e) => {
        const event = e.payload;
        if (event.kind === "progress") {
          setWatchRunning(true);
          setWatchProgress({ done: event.done, total: event.total, current: event.current });
        } else if (event.kind === "unit") {
          setReleases((store) => ({ lastRun: store?.lastRun ?? null, units: { ...(store?.units ?? {}), [event.unit.key]: event.unit } }));
        } else {
          setWatchRunning(false);
          setWatchProgress(null);
          invoke<ReleaseStore>("get_releases").then(setReleases);
        }
      }),
      listen("releases-error", (e) => {
        setWatchRunning(false);
        setWatchProgress(null);
        setError(e.payload);
      }),
    ];
    invoke<ReleaseStore>("get_releases").then(setReleases).catch(() => {});
    invoke<Settings>("get_settings").then(setSettings).catch(() => {});
    return () => {
      unlisten.forEach((p) => p.then((f) => f()));
    };
  }, []);

  const startWatch = useCallback(async (force: boolean, series?: string[]) => {
    try {
      const started = await invoke<boolean>("check_releases", { force, series: series ?? null });
      if (started) setWatchRunning(true);
    } catch (e) {
      setError(e);
    }
  }, []);

  // Once the library is open, check the series that are due (in the background).
  useEffect(() => {
    if (lib) startWatch(false);
  }, [lib, startWatch]);

  const releasesMap = useMemo(() => releasesBySeries(releases), [releases]);
  const missingCount = useMemo(
    () => [...releasesMap.values()].reduce((n, s) => n + s.volumes.filter((v) => v.volume.status === "missing" && !v.volume.extra).length, 0),
    [releasesMap],
  );

  useEffect(() => {
    invoke<LibraryView | null>("get_library")
      .then((found) => {
        setLib(found);
        setStatus(found ? "ready" : "empty");
        requestAnimationFrame(() => setOpenMs(Math.round(performance.now() - STARTED)));
      })
      .catch((e) => {
        setError(e);
        setStatus("empty");
      });
  }, []);

  // Taking a folder as the library, where it is: at the first opening, or another folder later.
  const startAdopt = useCallback(async (target: string) => {
    setError(null);
    setMessage(null);
    setAdopted(null);
    setAdoption({ running: true, stopping: false, progress: null, report: null });
    const unlisten = await listen<AdoptProgress>("library-adopt", (e) => setAdoption((a) => (a.running ? { ...a, progress: e.payload } : a)));
    try {
      const report = await invoke<AdoptReport>("library_adopt", { target });
      setAdoption({ ...NO_ADOPTION, report });
      if (report.view) {
        bumpThumbs();
        setLib(report.view);
        setStatus("ready");
        setQuery("");
        setFilters({});
        setView({ kind: "library" });
        setAdopted(report);
      }
    } catch (e) {
      setAdoption(NO_ADOPTION);
      setError(e);
    } finally {
      unlisten();
    }
  }, []);

  const stopAdopt = useCallback(() => {
    setAdoption((a) => ({ ...a, stopping: true }));
    invoke("cancel_library_adopt").catch(() => {});
  }, []);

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
      // a whole folder: say how many books will be moved out of it, and ask first
      try {
        const found = await invoke<{ books: number; folders: number }>("library_add_look", { paths: files });
        // (files opened with Armarius from the system are asked about too: adding moves them)
        if (ask && found.books === 0) return;
        if ((ask || found.folders > 0) && found.books > 0 && !(await confirmFirst(t("add.confirm", { count: found.books, n: new Intl.NumberFormat(i18n.language).format(found.books) })))) return;
      } catch {
        // the adding itself says what is wrong
      }
      setError(null);
      setMessage(null);
      setAdded(null);
      setAdding({ done: 0, total: 0 });
      const unlisten = await listen<[number, number]>("library-add", (e) => setAdding({ done: e.payload[0], total: e.payload[1] }));
      try {
        const report = await invoke<AddReport>("library_add", { paths: files });
        setAdded(report);
        if (report.view) {
          bumpThumbs();
          setLib(report.view);
        }
        if (report.added.length) {
          // the new books come first under "recently added"
          setQuery("");
          setFilters({});
          setSort("added");
          setView({ kind: "library" });
        }
      } catch (e) {
        setError(e);
      } finally {
        unlisten();
        setAdding(null);
      }
    },
    [t, i18n],
  );

  // Files or folders dropped onto the window are added to the library.
  const canAdd = lib?.kind === "folder" && lib.folderReachable && !adding && !adoption.running;
  useEffect(() => {
    if (!canAdd) return;
    let stop: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type === "enter" || payload.type === "over") setDropping(true);
          else if (payload.type === "leave") setDropping(false);
          else if (payload.type === "drop") {
            setDropping(false);
            addBooks(payload.paths);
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
      .catch(() => {});
  }, [canAdd, openedTick, addBooks]);

  /** Reads the library folder again (changes made by another device or by hand). */
  const rescan = useCallback(async (): Promise<ScanReport | null> => {
    setError(null);
    try {
      const { view, report } = await invoke<{ view: LibraryView; report: ScanReport }>("rescan_library");
      bumpThumbs();
      setLib(view);
      return report;
    } catch (e) {
      setError(e);
      return null;
    }
  }, []);

  /** After books were written from "To sort": show their new titles and covers. */
  const reloadLibrary = useCallback(async () => {
    try {
      const found = await invoke<LibraryView | null>("get_library");
      bumpThumbs();
      if (found) setLib(found);
    } catch (e) {
      setError(e);
    }
  }, []);

  // Covers enhanced in the background: the library shows them as they are made, now and then
  // while the line is long (every cover drawn again each time would make the wall flicker).
  const enhanceLine = useEnhanceLine();
  const coversMade = enhanceLine.done.length;
  const coversBusy = enhancing(enhanceLine);
  const coversShown = useRef({ made: 0, at: 0, timer: 0 });
  useEffect(() => {
    const shown = coversShown.current;
    if (coversMade <= shown.made) {
      shown.made = coversMade;
      return;
    }
    const show = () => {
      window.clearTimeout(shown.timer);
      shown.timer = 0;
      shown.made = coversMade;
      shown.at = Date.now();
      reloadLibrary();
    };
    const wait = coversBusy ? 15000 - (Date.now() - shown.at) : 0;
    if (wait <= 0) show();
    else if (!shown.timer) shown.timer = window.setTimeout(show, wait);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [coversMade, coversBusy]);

  const series = useMemo(() => (lib ? buildSeries(lib.books) : []), [lib]);
  // For "Where to buy": the main authors and the language of each series.
  const buyContext: BuyContextValue = useMemo(() => {
    const map = new Map<string, SeriesBuyInfo>();
    for (const s of series) {
      const counts = new Map<string, number>();
      for (const book of s.books) {
        const language = detectBookLanguage(book).language;
        if (language) counts.set(language, (counts.get(language) ?? 0) + 1);
      }
      const language = [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
      map.set(s.name, { authors: s.authors.slice(0, 2), language });
    }
    return { series: map, preferredStore: settings?.preferredStore ?? null };
  }, [series, settings]);
  // The language changes the order of each author's books (collation), so it is a dependency too.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const authors = useMemo(() => (lib ? buildAuthors(lib.books) : []), [lib, i18n.language]);
  const authorCount = authors.length;
  const libraryFolder = lib?.kind === "folder" ? lib.folder : null;
  useEffect(() => {
    if (libraryFolder) loadReaders();
    else setReaders([]);
  }, [libraryFolder, loadReaders]);
  // Finding: what is typed and the filters go to the index, which answers with the books (see
  // `finding.ts`); the shelves are kept with the library.
  const found = useFound(lib, query, filters, readers);
  const facets = useFacets(lib);
  const shelves = useShelves(lib, setError);
  const languageGroups = useMemo(() => (lib ? languageCounts(lib.books) : []), [lib]);
  // the best answers first, while words are typed and no other order was asked for
  const relevance = byRelevance && found.ranked;
  const booksById = useMemo(() => new Map((lib?.books ?? []).map((b) => [b.id, b])), [lib]);
  const shownBooks = useMemo(
    () => {
      if (!lib) return [];
      if (!found.ids) return sortBooks(lib.books, sort);
      const books = found.ids.map((id) => booksById.get(id)).filter((b): b is Book => !!b);
      return relevance ? books : sortBooks(books, sort);
    },
    // The language changes the sort order (collation), so it is a dependency too.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [lib, booksById, found, sort, relevance, i18n.language],
  );
  // the shelf whose page is shown, and its books
  const userShelf = page.kind === "userShelf" ? shelves.list.find((s) => s.id === page.id) : undefined;
  const userShelfBooks = useMemo(
    () => (userShelf ? sortBooks(userShelf.books.map((id) => booksById.get(id)).filter((b): b is Book => !!b), sort) : []),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [userShelf, booksById, sort, i18n.language],
  );
  // books whose details were never validated in "To organize"
  const todoCount = useMemo(() => (lib?.kind === "folder" ? lib.books.filter((b) => !b.organized).length : 0), [lib]);

  const shelf = useMemo(
    () => (lib && page.kind === "shelf" ? shelfBooks(lib.books, page.by, page.name) : []),
    // The language changes the sort order (collation), so it is a dependency too.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [lib, page, i18n.language],
  );

  // another page, another order, another library: from the top. (Not when the books change: a
  // book removed or a cover made must not send the reader back to the top of a long page.)
  const libraryKey = lib ? `${lib.kind}:${lib.folder ?? lib.calibreLibrary}` : "";
  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [page, sort, libraryKey]);

  // what was just done is said for a while, then goes away by itself
  useEffect(() => {
    if (!message) return;
    const timer = window.setTimeout(() => setMessage(null), 15000);
    return () => window.clearTimeout(timer);
  }, [message]);

  // What was being read when Armarius was closed.
  useEffect(() => {
    invoke<unknown>("reading_memory")
      .then((raw) => setReading(readMemory(raw)))
      .catch(() => setReading(readMemory(null)));
  }, []);
  const booksByKey = useMemo(() => new Map((lib?.books ?? []).map((b) => [readingKey(b), b])), [lib]);
  // a book that left the library leaves its tab
  useEffect(() => {
    if (!lib || !reading) return;
    const tabs = reading.tabs.filter((key) => booksByKey.has(key));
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
    invoke("reading_save_tabs", { tabs: reading.tabs, active: reading.active }).catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tabsKey, lib]);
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
    invoke("reading_save_place", { book: key, place }).catch(() => {});
  }, []);
  const saveLook = useCallback((look: ReadingLook) => {
    setReading((memory) => (memory ? { ...memory, look } : memory));
    invoke("reading_save_look", { look }).catch(() => {});
  }, []);
  /** A book's card changed while it was read ("reading", "read"): the library shows it. */
  const bookChanged = useCallback((book: Book) => {
    setLib((current) => (current ? { ...current, books: current.books.map((b) => (b.id === book.id ? book : b)) } : current));
  }, []);
  useEffect(() => {
    if (!readingBook) setReadingWide(false);
  }, [readingBook]);

  const openBook = useCallback((book: Book) => {
    setView((from) => ({ kind: "book", id: book.id, back: from.kind === "book" ? from.back : from }));
  }, [setView]);

  const onSearch = (value: string) => {
    setQuery(value);
    // (the next words typed are answered by relevance again)
    if (!value.trim()) setByRelevance(true);
    if (view.kind === "serie" || view.kind === "book" || view.kind === "shelf" || view.kind === "shelves" || view.kind === "userShelf") setView({ kind: view.kind === "shelf" && view.by === "author" ? "authors" : "library" });
  };

  /** The order of a list of books; in the library, "relevance" too while words are typed. */
  const sortChips = (withRelevance: boolean) => (
    <div className="chips" role="group" aria-label={t("library.sortBy")}>
      {withRelevance ? (
        <button type="button" className="chip" aria-pressed={relevance} onClick={() => setByRelevance(true)}>
          {t("library.sort.relevance")}
        </button>
      ) : null}
      {SORT_KEYS.map((key) => (
        <button
          key={key}
          type="button"
          className="chip"
          aria-pressed={!(withRelevance && relevance) && sort === key}
          onClick={() => {
            setSort(key);
            if (withRelevance) setByRelevance(false);
          }}
        >
          {t(`library.sort.${key}`)}
        </button>
      ))}
    </div>
  );

  const current = page.kind === "serie" ? series.find((s) => s.name === page.name) : undefined;

  /** Wall of covers or table: the same choice on every list of books. */
  const viewChips = (
    <div className="chips" role="radiogroup" aria-label={t("library.viewLabel")}>
      <button type="button" role="radio" className="chip" aria-checked={!asTable} aria-pressed={!asTable} onClick={() => showAs(false)}>
        {t("library.viewWall")}
      </button>
      <button type="button" role="radio" className="chip" aria-checked={asTable} aria-pressed={asTable} onClick={() => showAs(true)}>
        {t("library.viewTable")}
      </button>
    </div>
  );

  return (
    <DesignContext.Provider value={designContext}>
    <ReaderDots.Provider value={readerDots}>
    <BuyContext.Provider value={buyContext}>
    <div className={readingBook && readingWide ? "app reading-wide" : "app"}>
      <nav className="sidebar" aria-label={t("nav.main")}>
        <div className="sidebar-scroll">
        <div className="brand">
          <Logo />
          <span>Armarius</span>
        </div>

        {lib ? (
          <label className="search">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
              <circle cx="11" cy="11" r="7" />
              <path d="M20 20l-3.5-3.5" />
            </svg>
            <span className="sr-only">{t("search.label")}</span>
            <input type="search" dir="auto" placeholder={t("search.placeholder")} value={query} onChange={(e) => onSearch(e.currentTarget.value)} />
          </label>
        ) : null}
        {lib ? <SearchTips onTry={onSearch} /> : null}

        <ul className="nav">
          <li>
            <button type="button" className={page.kind === "library" || (page.kind === "shelf" && page.by === "cycle") ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "library" })} disabled={!lib}>
              {t("nav.library")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(lib.books.length) : ""}</span>
            </button>
          </li>
          <li>
            <button type="button" className={page.kind === "series" || page.kind === "serie" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "series" })} disabled={!lib}>
              {t("nav.series")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(series.length) : ""}</span>
            </button>
          </li>
          <li>
            <button type="button" className={page.kind === "authors" || (page.kind === "shelf" && page.by === "author") ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "authors" })} disabled={!lib}>
              {t("nav.authors")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(authorCount) : ""}</span>
            </button>
          </li>
          {lib?.kind === "folder" ? (
            <ShelvesNav shelves={shelves.list} active={page.kind === "shelves" ? "all" : page.kind === "userShelf" ? page.id : null} onAll={() => setView({ kind: "shelves" })} onOpen={(id) => setView({ kind: "userShelf", id })} />
          ) : null}
          <li>
            <button type="button" className={page.kind === "missing" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "missing" })} disabled={!lib}>
              {t("nav.missing")} <span className="count">{lib && missingCount ? new Intl.NumberFormat(i18n.language).format(missingCount) : ""}</span>
            </button>
          </li>
          <li className="nav-separator" role="separator" />
          <li>
            <button type="button" className={page.kind === "sort" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "sort" })}>
              {t("nav.toSort")} <span className="count">{todoCount ? new Intl.NumberFormat(i18n.language).format(todoCount) : ""}</span>
            </button>
          </li>
          <li>
            <button type="button" className={page.kind === "reader" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "reader" })} disabled={!lib}>
              {t("nav.reader")}
            </button>
          </li>
        </ul>

        {lib && lib.kind !== "folder" ? (
          <div className="sidebar-foot">
            <span className="foot-label">{t("foot.calibreLibrary")}</span>
            <span className="foot-path" title={lib.calibreLibrary} dir="ltr">
              {lib.calibreLibrary}
            </span>
            <button type="button" className="secondary" onClick={() => setView({ kind: "settings" })}>
              {t("folder.bannerAction")}
            </button>
          </div>
        ) : null}
        </div>
        <div className="sidebar-bottom">
          {/* settings sit at the bottom left, where people look for them */}
          <button type="button" className={page.kind === "settings" ? "nav-item settings-entry active" : "nav-item settings-entry"} onClick={() => setView({ kind: "settings" })}>
            <span className="settings-label">
              <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" /></svg>
              {t("nav.settings")}
            </span>
          </button>
        </div>
      </nav>

      <div className="workspace">
      {lib && readingBooks.length ? <ReadingTabs lib={lib} books={readingBooks} active={readingBook ? readingKey(readingBook) : null} progress={readingProgress} onSelect={showTab} onClose={closeTab} /> : null}
      <div className="workspace-body">
      <main className="content" ref={scrollRef} inert={!!readingBook || view.kind === "book"}>
        {dropping ? (
          <div className="drop-overlay" role="status">
            <span>{t("add.dropHere")}</span>
          </div>
        ) : null}
        {adding ? (
          <div className="import-bar" role="status">
            <span>
              {adding.total
                ? t("add.running", { done: new Intl.NumberFormat(i18n.language).format(adding.done), total: new Intl.NumberFormat(i18n.language).format(adding.total) })
                : t("folder.rescanning")}
            </span>
            <progress max={1} value={adding.total ? adding.done / adding.total : undefined} />
          </div>
        ) : null}
        {updateLater && updates.state.phase === "available" ? null : <UpdateBanner updates={updates} onLater={() => setUpdateLater(true)} />}
        <EnhanceBar books={lib?.books ?? []} />
        {added ? (
          <AddResult
            report={added}
            onClose={() => setAdded(null)}
            onOrganize={(ids) => {
              setAdded(null);
              startSort(ids, "");
            }}
          />
        ) : null}
        {adopted ? (
          <AdoptResult
            report={adopted}
            onClose={() => setAdopted(null)}
            onOrganize={() => {
              setAdopted(null);
              startSort([], "");
            }}
          />
        ) : null}
        {adoption.running && lib && page.kind !== "settings" ? (
          <div className="import-bar" role="status">
            <span>{adoptionLabel(t, i18n.language, adoption.progress)}</span>
            <progress max={1} value={adoption.progress?.total ? Math.min(1, adoption.progress.done / adoption.progress.total) : undefined} />
          </div>
        ) : null}
        {lib && lib.kind === "folder" && !lib.folderReachable && page.kind !== "settings" ? (
          <p className="banner banner-error" role="alert">
            {t("folder.unreachable")}
          </p>
        ) : null}
        {error ? (
          <p className="banner banner-error" role="alert">
            {errorMessage(error)}{" "}
            {isKeyError(error) && page.kind !== "settings" ? (
              <button type="button" className="link" onClick={() => setView({ kind: "settings" })}>
                {t("nav.settings")}
              </button>
            ) : null}
          </p>
        ) : null}

        <ErrorBoundary key={`${page.kind}-${"name" in page ? page.name : "id" in page ? page.id : ""}`} onBack={page.kind === "library" ? undefined : () => setView({ kind: "library" })}>
        {status === "loading" ? null : page.kind === "settings" ? (
          <SettingsPage
            settings={settings}
            onChange={(next) => {
              setSettings(next);
              // a key was just changed: what was said about the old one no longer holds
              setError((current: unknown) => (isKeyError(current) ? null : current));
            }}
            updates={updates}
            lib={lib}
            adoption={adoption}
            onAdopt={startAdopt}
            onStop={stopAdopt}
            rescan={rescan}
            theme={theme}
            onTheme={chooseTheme}
            design={design}
            onDesign={chooseDesign}
            openMs={openMs}
            readers={readers}
            onReadersChanged={loadReaders}
          />
        ) : page.kind === "reader" ? (
          <ReaderPage lib={lib} readers={readers} onOpenSettings={() => setView({ kind: "settings" })} onLibraryChanged={setLib} onReadersChanged={loadReaders} />
        ) : page.kind === "sort" ? (
          <SortPage lib={lib} onLibraryChanged={reloadLibrary} onOpenSettings={() => setView({ kind: "settings" })} preset={sortPreset} onPresetUsed={() => setSortPreset(null)}
            onRead={readBook}
            onOpenBook={openBook}
            onBookRemoved={(title) => {
              setMessage(t("book.removed", { title }));
              reloadLibrary();
            }}
          />
        ) : !lib ? (
          <section className="empty welcome">
            <label className="language welcome-language">
              <span className="foot-label">{t("foot.language")}</span>
              <select value={i18n.language} onChange={(e) => i18n.changeLanguage(e.currentTarget.value)}>
                {LANGUAGES.map((l) => (
                  <option key={l.code} value={l.code} lang={l.code}>
                    {l.name}
                  </option>
                ))}
              </select>
            </label>
            <h1>{t("welcome.title")}</h1>
            <p className="lead">{t("welcome.intro")}</p>
            <LibraryChooser adoption={adoption} onAdopt={startAdopt} onStop={stopAdopt} first />
            <p className="welcome-tip">{t("welcome.backup")}</p>
            <p className="muted">{t("welcome.none")}</p>
          </section>
        ) : page.kind === "series" ? (
          <SeriesList lib={lib} series={series} query={query} onOpen={(name) => setView({ kind: "serie", name })} />
        ) : page.kind === "authors" ? (
          <AuthorsList
            lib={lib}
            authors={authors}
            query={query}
            onOpen={(name) => {
              setQuery("");
              setView({ kind: "shelf", by: "author", name });
            }}
          />
        ) : page.kind === "serie" && current ? (
          <SeriesPage
            lib={lib}
            info={current}
            releases={releasesMap.get(current.name)}
            watchRunning={watchRunning}
            onCheck={(name) => startWatch(true, [name])}
            cycle={page.cycle}
            onBack={() => setView({ kind: "series" })}
            onOpenBook={openBook}
            onSort={lib.kind === "folder" ? () => startSort(current.books.map((b) => b.id), current.name) : undefined}
          />
        ) : page.kind === "shelf" ? (
          <>
            <nav className="crumbs" aria-label={t("series.breadcrumb")}>
              <button type="button" className="link" onClick={() => setView({ kind: page.by === "author" ? "authors" : "library" })}>
                {page.by === "author" ? t("nav.authors") : t("library.title")}
              </button>{" "}
              {i18n.dir() === "rtl" ? "‹" : "›"} <bdi>{page.name}</bdi>
            </nav>
            <header className="page-head">
              <div>
                <h1 dir="auto">{page.name}</h1>
                <p className="muted">
                  {page.by === "cycle" ? `${t("sort.fields.cycle")} · ` : ""}
                  {t("count.books", { count: shelf.length })}
                </p>
              </div>
              <div className="head-actions">
                {viewChips}
                {lib.kind === "folder" && shelf.length ? (
                  <button type="button" className="secondary" onClick={() => startSort(shelf.map((b) => b.id), page.name)}>
                    {t("collect.theseBooks")}
                  </button>
                ) : null}
              </div>
            </header>
            {shelf.length && asTable ? (
              <BookTable books={shelf} scrollRef={scrollRef} onOpen={openBook} />
            ) : shelf.length ? (
              <CoverGrid lib={lib} books={shelf} scrollRef={scrollRef} onOpen={openBook} />
            ) : (
              <p className="muted">{t("library.noMatch")}</p>
            )}
          </>
        ) : page.kind === "userShelf" && userShelf ? (
          <ShelfPage
            shelf={userShelf}
            shelves={shelves}
            readers={readers}
            count={userShelfBooks.length}
            controls={
              <>
                {viewChips}
                {asTable ? null : sortChips(false)}
              </>
            }
            onBack={() => setView({ kind: "shelves" })}
            onOpenSearch={() => {
              if (!userShelf.search) return;
              setQuery(userShelf.search.query);
              setFilters(tidy(userShelf.search.filters));
              setByRelevance(true);
              setFromShelf(userShelf.id);
              setView({ kind: "library" });
            }}
            onRemoved={(name) => {
              setMessage(t("shelves.removed", { name }));
              setView({ kind: "shelves" });
            }}
          >
            {asTable ? <BookTable books={userShelfBooks} scrollRef={scrollRef} onOpen={openBook} /> : <CoverGrid lib={lib} books={userShelfBooks} scrollRef={scrollRef} onOpen={openBook} />}
          </ShelfPage>
        ) : page.kind === "shelves" || page.kind === "userShelf" ? (
          <ShelvesPage shelves={shelves} onOpen={(id) => setView({ kind: "userShelf", id })} onMessage={setMessage} />
        ) : page.kind === "missing" ? (
          <MissingPage
            store={releases}
            settings={settings}
            progress={watchProgress}
            running={watchRunning}
            onCheck={() => startWatch(true)}
            onStop={() => invoke("cancel_releases")}
            onOpenSettings={() => setView({ kind: "settings" })}
            onOpenSeries={(name) => setView({ kind: "serie", name })}
          />
        ) : (
          <>
            <header className="page-head">
              <div>
                <h1>{t("library.title")}</h1>
                <p className="muted">
                  {query.trim()
                    ? t("library.results", { count: shownBooks.length, query: query.trim() })
                    : filterCount(filters) > 0
                      ? // a filter is on (read, language, tags…): how many of the library are shown
                        t("library.shown", { count: shownBooks.length, total: lib.books.length })
                      : [
                        t("count.books", { count: lib.books.length }),
                        t("count.authors", { count: authorCount }),
                        t("count.series", { count: series.length }),
                      ].join(" · ")}
                </p>
                <Corrections corrected={found.corrected} />
                <ActiveFilters filters={filters} onChange={setFilters} readers={readers} skip={["read", "languages"]} />
                {readers.length && !query ? (
                  <p className="muted small reader-legend" title={t("reader.dotsHint")}>
                    {readers.map((r) => (
                      <span key={r.key}>
                        <span className={r.owner ? "reader-dot reader-dot-initial" : "reader-dot"} style={{ background: readerColor(readers, r.key) }} aria-hidden="true">
                          {readerInitial(r.owner)}
                        </span>{" "}
                        <bdi>{readerLabel(r)}</bdi>
                      </span>
                    ))}
                  </p>
                ) : null}
              </div>
              <div className="head-actions">
                {viewChips}
                {asTable ? null : sortChips(found.ranked)}
                {lib.kind === "folder" ? (
                  <div className="chips" role="group" aria-label={t("book.readingLabel")}>
                    {(["read", "unread"] as const).map((key) => (
                      <button key={key} type="button" className="chip" aria-pressed={filters.read === key} onClick={() => setFilters((current) => tidy({ ...current, read: current.read === key ? undefined : key }))}>
                        {t(`library.${key}`)}
                      </button>
                    ))}
                  </div>
                ) : null}
                {languageGroups.length > 1 || filters.languages?.length ? (
                  <LanguageFilter counts={languageGroups} value={filters.languages?.[0] ?? null} onChange={(code) => setFilters((current) => tidy({ ...current, languages: code ? [code] : undefined }))} />
                ) : null}
                <FilterPanel facets={facets} filters={filters} onChange={setFilters} readers={readers} organizable={lib.kind === "folder"} />
                {lib.kind === "folder" ? (
                  <ShelfMenu
                    shelves={shelves}
                    search={asking(query, filters) ? { query, filters } : null}
                    books={shownBooks.map((b) => b.id)}
                    from={shelves.list.find((s) => s.id === fromShelf) ?? null}
                    onMessage={setMessage}
                  />
                ) : null}
                {lib.kind === "folder" ? (
                  <button type="button" className="primary" onClick={() => addBooks()} disabled={!canAdd}>
                    {t("add.button")}
                  </button>
                ) : null}
              </div>
            </header>
            {lib.kind === "calibre" && !adoption.running && !query ? (
              <p className="banner folder-banner">
                <span>{t("folder.banner")}</span>
                <button type="button" className="secondary" onClick={() => setView({ kind: "settings" })}>
                  {t("folder.bannerAction")}
                </button>
              </p>
            ) : null}
            {shownBooks.length && asTable ? (
              <BookTable books={shownBooks} scrollRef={scrollRef} onOpen={openBook} />
            ) : shownBooks.length ? (
              <CoverGrid lib={lib} books={shownBooks} scrollRef={scrollRef} onOpen={openBook} />
            ) : (
              <p className="muted">{lib.kind === "folder" && lib.books.length === 0 ? t("add.emptyLibrary") : t("library.noMatch")}</p>
            )}
          </>
        )}
        </ErrorBoundary>
      </main>
      {lib && view.kind === "book" ? (
        <div className="content book-layer" key={view.id}>
          <ErrorBoundary key={view.id} onBack={() => setView(view.back)}>
            <BookPage
              lib={lib}
              id={view.id}
              onBack={() => setView(view.back)}
              onOpenSeries={(name, cycle) => setView({ kind: "serie", name, cycle })}
              onOpenShelf={(by, name) => {
                // the shelf is not a search result: the search box is emptied
                setQuery("");
                setView({ kind: "shelf", by, name });
              }}
              onOpenSettings={() => setView({ kind: "settings" })}
              onChanged={reloadLibrary}
              onSaved={(title) => {
                setMessage(t("book.savedClosed", { title }));
                setView(view.back);
              }}
              onSort={(book) => startSort([book.id], book.title)}
              onRead={readBook}
              shelves={lib.kind === "folder" ? shelves : undefined}
              readAt={(() => {
                const shown = lib.books.find((b) => b.id === view.id);
                return shown ? reading?.places[readingKey(shown)]?.fraction : undefined;
              })()}
              onRemoved={(title) => {
                setMessage(t("book.removed", { title }));
                setView(view.back.kind === "serie" ? { kind: "library" } : view.back);
              }}
            />
          </ErrorBoundary>
        </div>
      ) : null}
      {message ? (
        <div className="toast" role="status">
          <span>{message}</span>
          <button type="button" className="toast-close" onClick={() => setMessage(null)} aria-label={t("add.close")} title={t("add.close")}>
            <span aria-hidden="true">×</span>
          </button>
        </div>
      ) : null}
      {lib && reading && readingBook ? (
        <div className="reading-layer">
          <ErrorBoundary key={readingKey(readingBook)} onBack={() => closeTab(readingKey(readingBook))}>
            <Suspense fallback={<p className="reading-note" role="status">{t("reading.opening")}</p>}>
              <BookReader
                key={readingKey(readingBook)}
                lib={lib}
                book={readingBook}
                place={reading.places[readingKey(readingBook)] ?? null}
                look={reading.look}
                onLook={saveLook}
                onPlace={(place) => savePlace(readingKey(readingBook), place)}
                onBookChanged={bookChanged}
                wide={readingWide}
                onWide={setReadingWide}
                onClose={() => closeTab(readingKey(readingBook))}
              />
            </Suspense>
          </ErrorBoundary>
        </div>
      ) : null}
      </div>
      </div>
    </div>
    </BuyContext.Provider>
    </ReaderDots.Provider>
    </DesignContext.Provider>
  );
}

export default App;
