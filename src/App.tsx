import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import "./App.css";
import type { Book, LibraryChanged, Settings } from "./types";
import { SORT_KEYS, buildAuthors, buildSeries, errorMessage, isKeyError, languageCounts, sortBooks, type SortKey, shelfBooks, type ShelfBy } from "./library";
import { LanguageFilter } from "./components/LanguageFilter";
import { asking, asksIndexOnly, filterCount, findLocally, staysWithShelf, tidy, useFacets, useFound, useShelves, type Filters, type Found, type Shelf } from "./finding";
import { ActiveFilters, Corrections, FilterPanel, SearchTips } from "./components/FindControls";
import { BookShelves, ShelfMenu, ShelfPage, ShelvesNav, ShelvesPage } from "./components/Shelves";
import { stopOf, type Shown, type Stop as TrailStop } from "./stop";
import { detectBookLanguage } from "./metadata/languages";
import { BuyContext, type BuyContextValue, type SeriesBuyInfo } from "./buyContext";
import { LANGUAGES } from "./i18n";
import { CoverGrid, EmptyWall } from "./components/CoverGrid";
import { SeriesList } from "./components/SeriesList";
import { AuthorsList } from "./components/AuthorsList";
import { SeriesPage } from "./components/SeriesPage";
import { LibraryChooser } from "./components/LibraryChooser";
import { AdoptResult } from "./components/AdoptResult";
import { UpdateBanner } from "./components/UpdateNotice";
import { useUpdates } from "./updates";
import { ReaderDots, dotsByBook, readerColor, readerInitial, readerLabel, type KnownReader } from "./readers";
import { AddResult } from "./components/AddResult";
import { BookPage } from "./components/BookPage";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { BookTable } from "./components/BookTable";
import { applyTheme, storedTheme, themeFile, type Theme } from "./theme";
import { DesignContext, applyDesign, saveDesign, storedDesign, type Design } from "./design";
import { ReadingTabs } from "./components/ReadingTabs";
import { OpeningLine, OpeningNote, UnderWay } from "./components/UnderWay";
import { readingKey } from "./reading";
import { Logo } from "./components/Logo";
import { CommandPalette, type Command } from "./components/CommandPalette";
import { ContextMenu } from "./components/ContextMenu";
import { SelectionBar } from "./components/SelectionBar";
import { NOTHING } from "./selection";
import { useTrail } from "./useTrail";
import { useBookActions } from "./bookActions";
import { keyName, remember, remembered } from "./keys";
import { useLibrary } from "./useLibrary";
import { useAdding } from "./useAdding";
import { useReadingTabs } from "./useReadingTabs";
import { useWatch } from "./useWatch";
import { useBookMenus, useChoosing, useWindowKeys } from "./gestures";
import { say, sayAgain, sayFailed } from "./messages";
import { whereSettingsAre } from "./folderFound";
import { SaidList, SaidNow } from "./components/Messages";
import { faultActions } from "./faults";

// (the reader and its engine are only loaded when a book is opened)
const BookReader = lazy(() => import("./components/BookReader"));

// The pages one goes to now and then are loaded when they are asked for, each a file of its own:
// the window's first file is smaller, and opens sooner. Once the library is shown they are read
// ahead, when the window has nothing else to do (see `readAhead`), so that going there is not
// slower; a page asked before shows its head meanwhile (`PageFrame`).
const loadSettingsPage = () => import("./components/SettingsPage");
const loadSortPage = () => import("./components/SortPage");
const loadReaderPage = () => import("./components/ReaderPage");
const loadMissingPage = () => import("./components/MissingPage");
const SettingsPage = lazy(() => loadSettingsPage().then((m) => ({ default: m.SettingsPage })));
const SortPage = lazy(() => loadSortPage().then((m) => ({ default: m.SortPage })));
const ReaderPage = lazy(() => loadReaderPage().then((m) => ({ default: m.ReaderPage })));
const MissingPage = lazy(() => loadMissingPage().then((m) => ({ default: m.MissingPage })));

/** Reads the pages loaded when asked, once the window is idle; returns what stops it. */
function readAhead(): () => void {
  const read = () => {
    for (const load of [loadSettingsPage, loadSortPage, loadReaderPage, loadMissingPage])
      load().catch(() => {
        // (asked again when the page is)
      });
  };
  if (typeof window.requestIdleCallback === "function") {
    const idle = window.requestIdleCallback(read, { timeout: 4000 });
    return () => window.cancelIdleCallback(idle);
  }
  const timer = window.setTimeout(read, 1500);
  return () => window.clearTimeout(timer);
}

/** A page while it is loaded, or while the library opens: its head, and nothing under it yet. */
function PageFrame({ title }: { title: string }) {
  return (
    <header className="page-head" aria-busy="true">
      <div>
        <h1>{title}</h1>
      </div>
    </header>
  );
}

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
  | { kind: "missing" }
  | { kind: "sort" }
  | { kind: "reader" }
  | { kind: "settings" }
  | { kind: "book"; id: number; back: View };

/** A page as it was left: what "back" and "forward" bring again (see `stop.ts`). */
type Stop = TrailStop<View>;

/** Two views of the same page have the same key. */
function viewKey(view: View): string {
  return [view.kind, "id" in view ? view.id : "", "by" in view ? view.by : "", "name" in view ? view.name : "", "cycle" in view ? (view.cycle ?? "") : ""].join("|");
}

// the order of the library and two of its filters (read or not, the language), kept on this device
const SORT_KEPT = "armarius.library.sort";
const FILTERS_KEPT = "armarius.library.filters";

/** The filters kept from one opening to the next: "read" and the language, nothing else. */
function keptFilters(filters: Filters): Filters {
  return tidy({ read: filters.read, languages: filters.languages });
}

function rememberedFilters(): Filters {
  try {
    const raw = JSON.parse(localStorage.getItem(FILTERS_KEPT) ?? "{}") as Filters;
    const read = raw.read === "read" || raw.read === "unread" || raw.read === "reading" ? raw.read : undefined;
    const languages = Array.isArray(raw.languages) ? raw.languages.filter((code): code is string => typeof code === "string") : undefined;
    return keptFilters({ read, languages });
  } catch {
    return {};
  }
}

/** True while a book's card is being typed in, or its covers chosen: nothing may close its page. */
function cardBusy(): boolean {
  return !!document.querySelector(".book-layer form, .book-layer .book-covers");
}

function App() {
  const { t, i18n } = useTranslation();
  // What failed with no more to say than the error itself (see `messages.ts`); a key refused
  // offers Settings, and is said once until a key is changed there.
  const toSettings = useRef(() => {});
  const fail = useCallback(
    (e: unknown) => {
      sayFailed(errorMessage(e), undefined, isKeyError(e) ? { once: "key", next: { label: i18n.t("nav.settings"), run: () => toSettings.current() } } : {});
    },
    [i18n],
  );
  // the library as the window holds it (see `useLibrary.ts`)
  const { lib, askLibrary, showLibrary, changeBooks, dropBooks, status, setStatus, openMs, watch, rescanning, rescan, reloadLibrary } = useLibrary(fail);
  const opened = status !== "loading";
  useEffect(() => (opened ? readAhead() : undefined), [opened]);
  /** What "My library" changed in the library: those books, or the whole library asked again. */
  const libraryChanged = useCallback(
    (changed: LibraryChanged) => {
      if (changed.whole) void reloadLibrary();
      else {
        if (changed.books.length) changeBooks(changed.books, true);
        if (changed.gone.length) dropBooks(changed.gone);
      }
    },
    [reloadLibrary, changeBooks, dropBooks],
  );
  const [view, setViewOnly] = useState<View>({ kind: "library" });
  // The page under a book's page: it stays as it was (its place, what was typed, what was found)
  // while the book is looked at, and is there again, at the same place, on the way back.
  const page: Exclude<View, { kind: "book" }> = view.kind === "book" ? (view.back as Exclude<View, { kind: "book" }>) : view;
  // Reading: the books open in tabs, the place reached in each, the look of the page (see `useReadingTabs.ts`).
  const { reading, readingWide, setReadingWide, showTab, readingBooks, readingBook, readingProgress, readBook, closeTab, savePlace, saveLook, bookChanged } = useReadingTabs(lib, changeBooks);
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>(() => remembered(SORT_KEPT, SORT_KEYS, "added"));
  // what narrows the library beside the words typed: read, language, tags, format, rating…
  const [filters, setFilters] = useState<Filters>(rememberedFilters);
  // words typed: the best answers first, until another order is chosen
  const [byRelevance, setByRelevance] = useState(true);
  // the smart shelf whose search was opened in the library, to change it
  const [fromShelf, setFromShelf] = useState<string | null>(null);
  // the shelf whose name is being typed again, on the page it was asked from (gone once another page is shown)
  const [renameShelf, setRenameShelf] = useState<{ id: string; view: View } | null>(null);
  useEffect(() => remember(SORT_KEPT, sort), [sort]);
  // ("Update the shelf with this search" is offered only while the search is still that shelf's)
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the offer goes as soon as the search is no longer the shelf's, whatever changed it
    if (fromShelf && !staysWithShelf(page.kind, query, filters)) setFromShelf(null);
  }, [fromShelf, page.kind, query, filters]);
  const filtersKept = JSON.stringify(keptFilters(filters));
  useEffect(() => {
    try {
      localStorage.setItem(FILTERS_KEPT, filtersKept);
    } catch {
      // kept until the window closes
    }
  }, [filtersKept]);
  const scrollRef = useRef<HTMLElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  // Back and forward: the pages gone through, each as it was left (its place, its search). The
  // order chosen is not brought back: the last one chosen holds.
  // (what the handlers below need of the latest drawing; filled just before it is returned)
  const live = useRef<Shown<View> & { reading: boolean; stillThere: (stop: Stop) => boolean }>({
    view,
    query,
    filters,
    byRelevance,
    fromShelf,
    reading: false,
    stillThere: () => true,
  });
  const here = useCallback((): Stop => stopOf(live.current, scrollRef.current?.scrollTop ?? 0), []);
  const trail = useTrail(here);
  // where the page comes back to, once it is drawn
  const scrollTo = useRef<number | null>(null);
  const [moves, setMoves] = useState(0);
  /** Goes to a page of the library; a book being read stays in its tab. */
  const setView = useCallback(
    (next: SetStateAction<View>) => {
      const from = live.current.view;
      const to = typeof next === "function" ? next(from) : next;
      // (the page already shown is shown from its top, and is no new stop)
      if (viewKey(to) !== viewKey(from)) trail.visit({ ...here(), view: to, scroll: 0 });
      setViewOnly(to);
      showTab(null);
    },
    [showTab, trail, here],
  );
  /** Back (-1) or forward (1) among the pages gone through. */
  const move = useCallback(
    (by: -1 | 1) => {
      const stop = trail.step(by, live.current.stillThere);
      if (!stop) return;
      scrollTo.current = stop.scroll;
      setViewOnly(stop.view);
      setQuery(stop.query);
      setFilters(stop.filters);
      setByRelevance(stop.byRelevance);
      setFromShelf(stop.fromShelf);
      showTab(null);
      setMoves((n) => n + 1);
    },
    [trail, showTab],
  );
  const travel = useCallback(
    (by: -1 | 1) => {
      // from a book being read, "back" is the page under it
      if (live.current.reading) {
        if (by === -1) showTab(null);
      } else if (live.current.view.kind === "book" && cardBusy()) {
        // a card being typed in is never closed by going back or forward, as by Escape
        return;
      } else move(by);
    },
    [move, showTab],
  );
  /** Leaves a page for the one it was opened from: going back, when one did come from there. */
  const leaveTo = useCallback(
    (target: View) => {
      const before = trail.previous();
      if (before && viewKey(before.view) === viewKey(target) && live.current.stillThere(before)) move(-1);
      else setView(target);
    },
    [trail, move, setView],
  );
  useEffect(() => {
    toSettings.current = () => setView({ kind: "settings" });
    whereSettingsAre(() => setView({ kind: "settings" }));
  }, [setView]);
  const [settings, setSettings] = useState<Settings | null>(null);
  const updates = useUpdates();
  // the e-readers this library knows, and what each held when last seen
  const [readers, setReaders] = useState<KnownReader[]>([]);
  const loadReaders = useCallback(() => {
    invoke<KnownReader[]>("readers_known")
      .then((known) => {
        setReaders(known);
        sayAgain("readers");
      })
      .catch((e) => sayFailed(t("said.readersNotRead"), e, { once: "readers" }));
  }, [t]);
  const readerDots = useMemo(() => dotsByBook(readers), [readers]);
  // "Later": the new version is not offered again until Armarius starts again
  const [updateLater, setUpdateLater] = useState(false);
  // books coming into the library (see `useAdding.ts`)
  const { adoption, adopted, setAdopted, added, setAdded, dropping, startAdopt, addBooks, canAdd } = useAdding({
    lib,
    askLibrary,
    showLibrary,
    changeBooks,
    setStatus,
    fail,
    setQuery,
    setFilters,
    setSort,
    setView,
  });
  // books to sort chosen from a book's page or a series
  const [sortPreset, setSortPreset] = useState<{ ids: number[]; name: string } | null>(null);
  const startSort = (ids: number[], name: string) => {
    setSortPreset({ ids, name });
    setView({ kind: "sort" });
  };
  // the palette (the books chosen and the menu of a right click are in `gestures.ts`)
  const [palette, setPalette] = useState(false);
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
  const designContext = useMemo(
    () => ({ design: furniture ? { ...design, shelves: furniture !== "screen" } : design, choose: (next: Design) => chooseDesign({ ...next, shelves: design.shelves }) }),
    [design, furniture],
  );
  // the evening colours come and go with the clock
  useEffect(() => {
    if (design.evening.mode !== "scheduled") return;
    const timer = window.setInterval(() => applyDesign(design), 30_000);
    return () => window.clearInterval(timer);
  }, [design]);

  // the release watch (see `useWatch.ts`)
  const { releases, watchRunning, startWatch, releasesMap, missingCount } = useWatch(lib, fail);
  useEffect(() => {
    invoke<Settings>("get_settings")
      .then(setSettings)
      .catch((e) => sayFailed(t("said.settingsNotRead"), e));
  }, [t]);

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
  // eslint-disable-next-line react-hooks/exhaustive-deps -- the language changes the order of each author's books (collation)
  const authors = useMemo(() => (lib ? buildAuthors(lib.books) : []), [lib, i18n.language]);
  const authorCount = authors.length;
  const libraryFolder = lib?.folder ?? null;
  useEffect(() => {
    if (libraryFolder) loadReaders();
    // eslint-disable-next-line react-hooks/set-state-in-effect -- no folder of one's own, no reader of its own to list
    else setReaders([]);
  }, [libraryFolder, loadReaders]);
  // Finding: what is typed and the filters go to the index, which answers with the books (see
  // `finding.ts`); the shelves are kept with the library.
  const found = useFound(lib, query, filters, readers);
  const facets = useFacets(lib);
  const shelves = useShelves(lib, fail);
  const languageGroups = useMemo(() => (lib ? languageCounts(lib.books) : []), [lib]);
  // the best answers first, while words are typed and no other order was asked for
  const relevance = byRelevance && found.ranked;
  const booksById = useMemo(() => new Map((lib?.books ?? []).map((b) => [b.id, b])), [lib]);
  // a language no book is in any more (another library, books removed) is forgotten
  // (known to the window's count or to the index's: either may name it)
  useEffect(() => {
    if (!lib || !facets || !filters.languages?.length) return;
    const known = filters.languages.filter((code) => languageGroups.some((g) => g.code === code) || facets.languages.some((c) => c.value === code));
    // eslint-disable-next-line react-hooks/set-state-in-effect -- a language no book has is forgotten when the books change
    if (known.length !== filters.languages.length) setFilters((current) => tidy({ ...current, languages: known }));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- looked at when the books change, not at each language chosen
  }, [lib, facets, languageGroups]);
  // (made again when the answer changes, not at each key: the answer before stays while one is awaited)
  const foundIds = found.ids;
  const shownBooks = useMemo(
    () => {
      if (!lib) return [];
      if (!foundIds) return sortBooks(lib.books, sort);
      const books = foundIds.map((id) => booksById.get(id)).filter((b): b is Book => !!b);
      return relevance ? books : sortBooks(books, sort);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the language changes the order (collation): a dependency the rule cannot see
    [lib, booksById, foundIds, sort, relevance, i18n.language],
  );
  // the shelf whose page is shown, and its books
  const userShelf = page.kind === "userShelf" ? shelves.list.find((s) => s.id === page.id) : undefined;
  const userShelfBooks = useMemo(
    () =>
      userShelf
        ? sortBooks(
            userShelf.books.map((id) => booksById.get(id)).filter((b): b is Book => !!b),
            sort,
          )
        : [],
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the language changes the order (collation): a dependency the rule cannot see
    [userShelf, booksById, sort, i18n.language],
  );
  // books whose details were never validated in "To organize"
  const todoCount = useMemo(() => (lib ? lib.books.filter((b) => !b.organized).length : 0), [lib]);

  const shelf = useMemo(
    () => (lib && page.kind === "shelf" ? shelfBooks(lib.books, page.by, page.name) : []),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the language changes the order (collation): a dependency the rule cannot see
    [lib, page, i18n.language],
  );

  // another page, another order, another library: from the top. (Not when the books change: a
  // book removed or a cover made must not send the reader back to the top of a long page.)
  // Coming back to a page ("back", "forward") finds it where it was left.
  const libraryKey = lib?.folder ?? "";
  // (read by the frames below: the answer to the search may come while they run)
  const awaited = useRef(false);
  // eslint-disable-next-line react-hooks/refs -- read by the frames below, which may run after the answer came
  awaited.current = found.pending;
  useEffect(() => {
    const top = scrollTo.current ?? 0;
    scrollTo.current = null;
    let frame = 0;
    let frames = 0;
    const started = performance.now();
    // Held there for a few frames: a long wall is not as tall as it will be before it has measured
    // itself, and it puts the page back at its top when it is first drawn. A search brought back
    // is answered later: the place is held until its books are there, then for a few frames more
    // (ten seconds at most, for an answer that never comes).
    const place = () => {
      const element = scrollRef.current;
      if (!element) return;
      if (Math.abs(element.scrollTop - top) > 1) element.scrollTo({ top });
      if (awaited.current) frames = 0;
      // (the top of a page needs no holding, and what the page does next is not undone)
      if (top > 0 && frames++ < 12 && performance.now() - started < 10_000) frame = requestAnimationFrame(place);
    };
    place();
    // (never against the user, who may already be scrolling)
    const stop = () => cancelAnimationFrame(frame);
    const signs = ["wheel", "pointerdown", "keydown"] as const;
    for (const sign of signs) window.addEventListener(sign, stop, { passive: true });
    return () => {
      stop();
      for (const sign of signs) window.removeEventListener(sign, stop);
    };
  }, [page, sort, libraryKey, moves]);
  // another library: the pages of the one before lead nowhere
  useEffect(() => trail.restart(), [libraryKey, trail]);

  const openBook = useCallback(
    (book: Book) => {
      setView((from) => ({ kind: "book", id: book.id, back: from.kind === "book" ? from.back : from }));
    },
    [setView],
  );

  // ---- Everyday gestures: several books chosen, the right click, the keyboard.
  const current = page.kind === "serie" ? series.find((s) => s.name === page.name) : undefined;
  const editable = !!lib;
  // the books of the page shown, when it is a wall or a table of books
  const listed: Book[] | null = !lib
    ? null
    : page.kind === "shelf"
      ? shelf
      : page.kind === "userShelf"
        ? userShelf
          ? userShelfBooks
          : null
        : page.kind === "library" || (page.kind === "serie" && !current)
          ? shownBooks
          : null;
  // the books of the library's page answer an older search while the new answer is awaited
  const listAwaited = page.kind === "library" && found.pending;
  const { selection, setSelection, chosenBooks, chooseAll } = useChoosing(listed, page, editable, listAwaited);

  const actions = useBookActions({ changed: changeBooks, dropped: dropBooks, say, fail });
  const organize = (books: Book[], name?: string) =>
    startSort(
      books.map((b) => b.id),
      name ?? (books.length === 1 ? books[0].title : ""),
    );
  /** Opens the search of a smart shelf in the library, to change it. */
  const openShelfSearch = (shelf: Shelf) => {
    if (!shelf.search) return;
    setQuery(shelf.search.query);
    setFilters(tidy(shelf.search.filters));
    setByRelevance(true);
    setFromShelf(shelf.id);
    setView({ kind: "library" });
  };
  const openAuthor = (name: string) => {
    // the shelf is not a search result: the search box is emptied
    setQuery("");
    setView({ kind: "shelf", by: "author", name });
  };
  const { menu, setMenu, openBookMenu, openSeriesMenu, openAuthorMenu, openShelfMenu } = useBookMenus({
    editable,
    shelves,
    userShelf,
    series,
    authors,
    selection,
    setSelection,
    chosenBooks,
    chooseAll,
    actions,
    openBook,
    readBook,
    organize,
    openAuthor,
    setView,
    startWatch,
    openShelf: (id, rename) => {
      const next: View = { kind: "userShelf", id };
      setView(next);
      setRenameShelf(rename ? { id, view: next } : null);
    },
    openShelfSearch: (shelf) => openShelfSearch(shelf),
    shelfRemoved: (shelf) => {
      say(t("shelves.removed", { name: shelf.name }));
      if (page.kind === "userShelf" && page.id === shelf.id) setView({ kind: "shelves" });
    },
  });
  /** What the lists of books take to let books be chosen and their menu opened. */
  const listProps = { onOpen: openBook, selection: editable ? selection : undefined, onSelection: setSelection, onMenu: openBookMenu };
  const shownIds = useMemo(() => shownBooks.map((b) => b.id), [shownBooks]);

  // Coming back from a book's page, the keyboard is on that book again.
  const bookLeft = useRef<number | null>(null);
  useEffect(() => {
    if (view.kind === "book") {
      bookLeft.current = view.id;
      return;
    }
    const id = bookLeft.current;
    bookLeft.current = null;
    if (id !== null) scrollRef.current?.querySelector<HTMLElement>(`[data-book="${id}"]`)?.focus({ preventScroll: true });
  }, [view]);

  // The keys that work wherever one is, and the mouse's back and forward buttons (see `gestures.ts`).
  useWindowKeys(
    {
      travel,
      ready: !!lib,
      chooseAll: () => view.kind !== "book" && chooseAll(),
      /** Delete: the books chosen, or the one the keyboard is on. */
      remove: (target) => {
        if (!editable || !listed || view.kind === "book") return;
        const id = Number((target as HTMLElement | null)?.closest?.<HTMLElement>("[data-book]")?.dataset.book);
        const books = chosenBooks.length ? chosenBooks : listed.filter((b) => b.id === id);
        if (books.length) actions.remove(books);
      },
      /** Escape: the book's page is closed (unless something is being typed in it), or no book is chosen any more. */
      escape: () => {
        if (view.kind === "book") {
          if (!cardBusy()) leaveTo(view.back);
        } else if (selection.ids.size) setSelection(NOTHING);
      },
    },
    live,
    searchRef,
    setPalette,
  );

  const onSearch = (value: string) => {
    setQuery(value);
    // (the next words typed are answered by relevance again)
    if (!value.trim()) setByRelevance(true);
    if (view.kind === "serie" || view.kind === "book" || view.kind === "shelf" || view.kind === "shelves" || view.kind === "userShelf")
      setView({ kind: view.kind === "shelf" && view.by === "author" ? "authors" : "library" });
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

  /** Wall of covers or table: the same choice on every list of books. */
  const viewChips = (
    <div className="chips" role="radiogroup" aria-label={t("library.viewLabel")}>
      <button type="button" role="radio" className="chip" aria-checked={!asTable} onClick={() => showAs(false)}>
        {t("library.viewWall")}
      </button>
      <button type="button" role="radio" className="chip" aria-checked={asTable} onClick={() => showAs(true)}>
        {t("library.viewTable")}
      </button>
    </div>
  );

  /** The palette: every page and every action, by its name. */
  const commands = (): Command[] => {
    if (!lib) return [];
    const go = (kind: "library" | "series" | "authors" | "shelves" | "missing" | "sort" | "reader" | "settings", label: string): Command => ({ key: kind, label, run: () => setView({ kind }) });
    const ctrl = keyName(t, "ctrl");
    return [
      go("library", t("nav.library")),
      go("series", t("nav.series")),
      go("authors", t("nav.authors")),
      go("shelves", t("shelves.title")),
      go("missing", t("nav.missing")),
      go("sort", t("nav.toSort")),
      go("reader", t("nav.reader")),
      go("settings", t("nav.settings")),
      ...(canAdd ? [{ key: "add", label: t("add.button"), run: () => void addBooks() }] : []),
      { key: "search", label: t("search.label"), keys: `${ctrl}+F`, run: () => searchRef.current?.focus() },
      { key: "back", label: t("shortcuts.back"), keys: "Alt+←", run: () => travel(-1) },
      { key: "forward", label: t("shortcuts.forward"), keys: "Alt+→", run: () => travel(1) },
      ...(editable && listed?.length && !listAwaited && view.kind !== "book" ? [{ key: "all", label: t("selection.all"), keys: `${ctrl}+A`, run: () => void chooseAll() }] : []),
      { key: "wall", label: `${t("library.viewLabel")} › ${t("library.viewWall")}`, run: () => showAs(false) },
      { key: "table", label: `${t("library.viewLabel")} › ${t("library.viewTable")}`, run: () => showAs(true) },
      ...SORT_KEYS.map((key) => ({
        key: `sort-${key}`,
        label: `${t("library.sortBy")} › ${t(`library.sort.${key}`)}`,
        run: () => {
          setSort(key);
          // (an order chosen by name is that order, not the best answers first)
          setByRelevance(false);
          showAs(false);
          setView({ kind: "library" });
        },
      })),
      { key: "rescan", label: t("foot.rescan"), run: () => void rescan() },
      { key: "watch", label: `${t("watch.title")} › ${t("watch.checkNow")}`, run: () => void startWatch(true) },
      {
        key: "shortcuts",
        label: t("shortcuts.title"),
        run: () => {
          setView({ kind: "settings" });
          // (once the page is drawn)
          window.setTimeout(() => document.getElementById("shortcuts")?.scrollIntoView({ block: "start" }), 80);
        },
      },
    ];
  };

  /** The palette's books: found as the library's search finds them (the index, where there is one). */
  const findBooks = async (words: string): Promise<Book[]> => {
    if (!lib) return [];
    let ids: number[];
    try {
      ids = (await invoke<Found>("library_find", { query: words, filters: {} })).ids;
    } catch {
      // (an index that cannot be searched yet: the plain search answers meanwhile)
      ids = findLocally(lib.books, words, {});
    }
    return ids.map((id) => booksById.get(id)).filter((b): b is Book => !!b);
  };

  // eslint-disable-next-line react-hooks/refs -- what the page is now, read by back and forward and by the keys
  live.current = {
    view,
    query,
    filters,
    byRelevance,
    fromShelf,
    reading: !!readingBook,
    // a book removed since, a series that is no more: passed over on the way back
    stillThere: (stop) => {
      const at = stop.view.kind === "book" ? stop.view : null;
      if (at) return !!lib?.books.some((b) => b.id === at.id);
      if (stop.view.kind === "userShelf") return shelves.list.some((s) => s.id === (stop.view as { id: string }).id);
      return stop.view.kind !== "serie" || series.some((s) => s.name === (stop.view as { name: string }).name);
    },
  };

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
                    <input
                      ref={searchRef}
                      type="search"
                      dir="auto"
                      placeholder={t("search.placeholder")}
                      aria-keyshortcuts="Control+F /"
                      value={query}
                      onChange={(e) => onSearch(e.currentTarget.value)}
                    />
                  </label>
                ) : null}
                {lib ? <SearchTips onTry={onSearch} /> : null}

                <ul className="nav">
                  <li>
                    <button
                      type="button"
                      className={page.kind === "library" || (page.kind === "shelf" && page.by === "cycle") ? "nav-item active" : "nav-item"}
                      onClick={() => setView({ kind: "library" })}
                      disabled={!lib}
                    >
                      {t("nav.library")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(lib.books.length) : ""}</span>
                    </button>
                  </li>
                  <li>
                    <button type="button" className={page.kind === "series" || page.kind === "serie" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "series" })} disabled={!lib}>
                      {t("nav.series")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(series.length) : ""}</span>
                    </button>
                  </li>
                  <li>
                    <button
                      type="button"
                      className={page.kind === "authors" || (page.kind === "shelf" && page.by === "author") ? "nav-item active" : "nav-item"}
                      onClick={() => setView({ kind: "authors" })}
                      disabled={!lib}
                    >
                      {t("nav.authors")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(authorCount) : ""}</span>
                    </button>
                  </li>
                  <ShelvesNav
                    shelves={shelves.list}
                    active={page.kind === "shelves" ? "all" : page.kind === "userShelf" ? page.id : null}
                    onAll={() => setView({ kind: "shelves" })}
                    onOpen={(id) => setView({ kind: "userShelf", id })}
                    onMenu={openShelfMenu}
                  />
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
              </div>
              <UnderWay lib={lib} watch={watch} onReadAgain={() => void rescan()} readBusy={rescanning || adoption.running || status === "loading"} />
              <div className="sidebar-bottom">
                <SaidList actions={faultActions(t)} />
                {/* settings sit at the bottom left, where people look for them */}
                <button type="button" className={page.kind === "settings" ? "nav-item settings-entry active" : "nav-item settings-entry"} onClick={() => setView({ kind: "settings" })}>
                  <span className="settings-label">
                    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                      <circle cx="12" cy="12" r="3" />
                      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
                    </svg>
                    {t("nav.settings")}
                  </span>
                </button>
              </div>
            </nav>

            <div className="workspace">
              {lib && readingBooks.length ? (
                <ReadingTabs lib={lib} books={readingBooks} active={readingBook ? readingKey(readingBook) : null} progress={readingProgress} onSelect={showTab} onClose={closeTab} />
              ) : null}
              <div className="workspace-body">
                <main className="content" ref={scrollRef} inert={!!readingBook || view.kind === "book"}>
                  {dropping ? (
                    <div className="drop-overlay" role="status">
                      <span>{t("add.dropHere")}</span>
                    </div>
                  ) : null}
                  {/* (what is being done, and the folder's state, are at the bottom of the menu: `UnderWay`) */}
                  {updateLater && updates.state.phase === "available" ? null : <UpdateBanner updates={updates} onLater={() => setUpdateLater(true)} />}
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

                  <ErrorBoundary key={`${page.kind}-${"name" in page ? page.name : "id" in page ? page.id : ""}`} onBack={page.kind === "library" ? undefined : () => setView({ kind: "library" })}>
                    {status === "loading" && page.kind === "library" ? (
                      // the library awaited: the page's head and its wall, empty, where the books will come
                      <>
                        <header className="page-head" aria-busy="true">
                          <div>
                            <h1>{t("library.title")}</h1>
                            <OpeningLine />
                          </div>
                          <div className="head-actions">
                            {viewChips}
                            {asTable ? null : sortChips(false)}
                            <button type="button" className="primary" disabled>
                              {t("add.button")}
                            </button>
                          </div>
                        </header>
                        {asTable ? null : <EmptyWall />}
                      </>
                    ) : status === "loading" ? (
                      <>
                        <PageFrame title={page.kind === "settings" ? t("settings.title") : page.kind === "sort" ? t("sort.title") : t("library.title")} />
                        <OpeningNote />
                      </>
                    ) : page.kind === "settings" ? (
                      <Suspense fallback={<PageFrame title={t("settings.title")} />}>
                        <SettingsPage
                          settings={settings}
                          onChange={(next) => {
                            setSettings(next);
                            // a key was just changed: what was said about the old one no longer holds
                            sayAgain("key");
                          }}
                          updates={updates}
                          lib={lib}
                          adoption={adoption}
                          onAdopt={startAdopt}
                          rescan={rescan}
                          onLibraryChanged={libraryChanged}
                          theme={theme}
                          onTheme={chooseTheme}
                          design={design}
                          onDesign={chooseDesign}
                          openMs={openMs}
                          readers={readers}
                          onReadersChanged={loadReaders}
                        />
                      </Suspense>
                    ) : page.kind === "reader" ? (
                      <Suspense fallback={<PageFrame title={t("reader.title")} />}>
                        <ReaderPage lib={lib} readers={readers} onOpenSettings={() => setView({ kind: "settings" })} onBooksChanged={changeBooks} onReadersChanged={loadReaders} />
                      </Suspense>
                    ) : page.kind === "sort" ? (
                      <Suspense fallback={<PageFrame title={t("sort.title")} />}>
                        <SortPage
                          lib={lib}
                          onLibraryChanged={reloadLibrary}
                          onOpenSettings={() => setView({ kind: "settings" })}
                          preset={sortPreset}
                          onPresetUsed={() => setSortPreset(null)}
                          onRead={readBook}
                          onOpenBook={openBook}
                          onBookRemoved={(title) => {
                            say(t("book.removed", { title }));
                            reloadLibrary();
                          }}
                        />
                      </Suspense>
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
                        <LibraryChooser adoption={adoption} onAdopt={startAdopt} first />
                        <p className="welcome-tip">{t("welcome.backup")}</p>
                        <p className="muted">{t("welcome.none")}</p>
                      </section>
                    ) : page.kind === "series" ? (
                      <SeriesList lib={lib} series={series} query={query} onOpen={(name) => setView({ kind: "serie", name })} onMenu={openSeriesMenu} scrollRef={scrollRef} />
                    ) : page.kind === "authors" ? (
                      <AuthorsList lib={lib} authors={authors} query={query} onOpen={openAuthor} onMenu={openAuthorMenu} scrollRef={scrollRef} />
                    ) : page.kind === "serie" && current ? (
                      <SeriesPage
                        lib={lib}
                        info={current}
                        releases={releasesMap.get(current.name)}
                        watchRunning={watchRunning}
                        onCheck={(name) => startWatch(true, [name])}
                        cycle={page.cycle}
                        onBack={() => leaveTo({ kind: "series" })}
                        onOpenBook={openBook}
                        onBookMenu={(book, at) => openBookMenu(book, at, false)}
                        scrollRef={scrollRef}
                        onSort={() =>
                          startSort(
                            current.books.map((b) => b.id),
                            current.name,
                          )
                        }
                      />
                    ) : page.kind === "shelf" ? (
                      <>
                        <nav className="crumbs" aria-label={t("series.breadcrumb")}>
                          <button type="button" className="link" onClick={() => leaveTo({ kind: page.by === "author" ? "authors" : "library" })}>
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
                            {shelf.length ? (
                              <button
                                type="button"
                                className="secondary"
                                onClick={() =>
                                  startSort(
                                    shelf.map((b) => b.id),
                                    page.name,
                                  )
                                }
                              >
                                {t("collect.theseBooks")}
                              </button>
                            ) : null}
                          </div>
                        </header>
                        {shelf.length && asTable ? (
                          <BookTable books={shelf} scrollRef={scrollRef} {...listProps} />
                        ) : shelf.length ? (
                          <CoverGrid lib={lib} books={shelf} scrollRef={scrollRef} {...listProps} />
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
                        onOpenSearch={() => openShelfSearch(userShelf)}
                        renaming={renameShelf?.id === userShelf.id && renameShelf.view === view}
                        onRenaming={(on) => setRenameShelf(on ? { id: userShelf.id, view } : null)}
                        onMenu={openShelfMenu}
                        onRemoved={(name) => {
                          say(t("shelves.removed", { name }));
                          setView({ kind: "shelves" });
                        }}
                      >
                        {asTable ? <BookTable books={userShelfBooks} scrollRef={scrollRef} {...listProps} /> : <CoverGrid lib={lib} books={userShelfBooks} scrollRef={scrollRef} {...listProps} />}
                      </ShelfPage>
                    ) : page.kind === "shelves" || page.kind === "userShelf" ? (
                      <ShelvesPage shelves={shelves} onOpen={(id) => setView({ kind: "userShelf", id })} onMenu={openShelfMenu} />
                    ) : page.kind === "missing" ? (
                      <Suspense fallback={<PageFrame title={t("missing.title")} />}>
                        <MissingPage
                          store={releases}
                          query={query}
                          settings={settings}
                          running={watchRunning}
                          onCheck={() => startWatch(true)}
                          onOpenSettings={() => setView({ kind: "settings" })}
                          onOpenSeries={(name) => setView({ kind: "serie", name })}
                        />
                      </Suspense>
                    ) : (
                      <>
                        <header className="page-head">
                          <div>
                            <h1>{t("library.title")}</h1>
                            <p className="muted" aria-live="polite">
                              {found.pending
                                ? // (the books shown answer an older search: their number would be wrong)
                                  t("library.searching")
                                : query.trim()
                                  ? t("library.results", { count: shownBooks.length, query: query.trim() })
                                  : filterCount(filters) > 0
                                    ? // a filter is on (read, language, tags…): how many of the library are shown
                                      t("library.shown", { count: shownBooks.length, total: lib.books.length })
                                    : [t("count.books", { count: lib.books.length }), t("count.authors", { count: authorCount }), t("count.series", { count: series.length })].join(" · ")}
                            </p>
                            <Corrections corrected={found.corrected} />
                            {found.plain && asksIndexOnly(query, filters) ? <p className="muted small">{t("search.indexOnly")}</p> : null}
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
                            <div className="chips" role="group" aria-label={t("book.readingLabel")}>
                              {(["read", "unread"] as const).map((key) => (
                                <button
                                  key={key}
                                  type="button"
                                  className="chip"
                                  aria-pressed={filters.read === key}
                                  onClick={() => setFilters((current) => tidy({ ...current, read: current.read === key ? undefined : key }))}
                                >
                                  {t(`library.${key}`)}
                                </button>
                              ))}
                            </div>
                            {languageGroups.length > 1 || filters.languages?.length ? (
                              <LanguageFilter
                                counts={languageGroups}
                                value={filters.languages?.[0] ?? null}
                                onChange={(code) => setFilters((current) => tidy({ ...current, languages: code ? [code] : undefined }))}
                              />
                            ) : null}
                            <FilterPanel facets={facets} filters={filters} onChange={setFilters} readers={readers} organizable />
                            <ShelfMenu
                              shelves={shelves}
                              search={asking(query, filters) ? { query, filters } : null}
                              books={found.pending ? null : shownIds}
                              from={shelves.list.find((s) => s.id === fromShelf) ?? null}
                            />
                            <button type="button" className="primary" onClick={() => addBooks()} disabled={!canAdd}>
                              {t("add.button")}
                            </button>
                          </div>
                        </header>
                        {shownBooks.length && asTable ? (
                          <BookTable books={shownBooks} scrollRef={scrollRef} {...listProps} awaited={found.pending} />
                        ) : shownBooks.length ? (
                          <CoverGrid lib={lib} books={shownBooks} scrollRef={scrollRef} {...listProps} awaited={found.pending} />
                        ) : (
                          <p className="muted">{lib.books.length === 0 ? t("add.emptyLibrary") : t("library.noMatch")}</p>
                        )}
                      </>
                    )}
                  </ErrorBoundary>
                </main>
                {lib && view.kind === "book" ? (
                  <div className="content book-layer" key={view.id}>
                    <ErrorBoundary key={view.id} onBack={() => leaveTo(view.back)}>
                      <BookPage
                        lib={lib}
                        id={view.id}
                        onBack={() => leaveTo(view.back)}
                        onOpenSeries={(name, cycle) => setView({ kind: "serie", name, cycle })}
                        onOpenShelf={(by, name) => {
                          // the shelf is not a search result: the search box is emptied
                          setQuery("");
                          setView({ kind: "shelf", by, name });
                        }}
                        onChanged={(book) => changeBooks([book], true)}
                        onSaved={(title) => {
                          say(t("book.savedClosed", { title }));
                          leaveTo(view.back);
                        }}
                        onSort={(book) => startSort([book.id], book.title)}
                        onRead={readBook}
                        shelves={shelves}
                        readAt={(() => {
                          const shown = lib.books.find((b) => b.id === view.id);
                          return shown ? reading?.places[readingKey(shown)]?.fraction : undefined;
                        })()}
                        onRemoved={(title) => {
                          say(t("book.removed", { title }));
                          dropBooks([view.id]);
                          if (view.back.kind === "serie") setView({ kind: "library" });
                          else leaveTo(view.back);
                        }}
                      />
                    </ErrorBoundary>
                  </div>
                ) : null}
                {listed && chosenBooks.length && view.kind !== "book" && !readingBook ? (
                  <SelectionBar
                    count={chosenBooks.length}
                    busy={actions.busy}
                    onRead={(read) => actions.setRead(chosenBooks, read)}
                    onOrganize={() => organize(chosenBooks)}
                    onRemove={() => actions.remove(chosenBooks)}
                    onStop={actions.stop}
                    shelves={editable ? <BookShelves shelves={shelves} books={chosenBooks.map((b) => b.id)} up /> : undefined}
                    onMore={(at) => openBookMenu(chosenBooks[0], at)}
                    onClear={() => setSelection(NOTHING)}
                  />
                ) : null}
                <SaidNow />
                {lib && reading && readingBook ? (
                  <div className="reading-layer">
                    <ErrorBoundary key={readingKey(readingBook)} onBack={() => closeTab(readingKey(readingBook))}>
                      <Suspense
                        fallback={
                          <p className="reading-note" role="status">
                            {t("reading.opening")}
                          </p>
                        }
                      >
                        <BookReader
                          key={readingKey(readingBook)}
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
            {menu ? <ContextMenu menu={menu} onClose={() => setMenu(null)} /> : null}
            {palette && lib ? (
              <CommandPalette
                // eslint-disable-next-line react-hooks/refs -- the search field's ref is read when the command runs, not while drawing
                commands={commands()}
                findBooks={findBooks}
                series={series}
                authors={authors}
                shelves={shelves.list}
                onBook={openBook}
                onSeries={(name) => setView({ kind: "serie", name })}
                onAuthor={openAuthor}
                onShelf={(id) => setView({ kind: "userShelf", id })}
                onClose={() => setPalette(false)}
              />
            ) : null}
          </div>
        </BuyContext.Provider>
      </ReaderDots.Provider>
    </DesignContext.Provider>
  );
}

export default App;
