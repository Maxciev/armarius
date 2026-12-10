import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState, type ReactNode, type RefObject, type SetStateAction } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import "./App.css";
import type { Book, LibraryChanged, Settings } from "./types";
import { NO_LANGUAGE, SORT_KEYS, authorNames, errorMessage, isKeyError, personOf, seriesInfo, type LanguageCount, type SortKey, type ShelfBy } from "./library";
import { LanguageFilter } from "./components/LanguageFilter";
import { asking, asksIndexOnly, filterCount, staysWithShelf, tidy, useFacets, useShelves, type Facets, type Filters, type Shelf } from "./finding";
import { ORDER_COLUMNS, WALL_ORDERS, askIndex, useAsked, useBooksAsked, useGroupCounts } from "./asking";
import type { AuthorLine, Listed, Order, SeriesLine } from "./questions";
import { TABLE_ORDERS, storeSort, storedSort, type TableSort } from "./table";
import { useLinesOf } from "./lines";
import { useLibraryEvents } from "./libraryEvents";
import { Typed, TypedContext, useTyped } from "./typed";
import { KeptPlace } from "./bookList";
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

/** How many books the palette offers for what is typed. */
const PALETTE_BOOKS = 12;

/** `scrollTo` for a list brought back: its place is its book's (see `KeptPlace`). */
const BY_BOOK = -1;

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

/** The languages the filter offers, as the index counts them: the most books first, "unknown" last. */
function languageGroupsOf(facets: Facets | null): LanguageCount[] {
  return (facets?.languages ?? [])
    .map((c) => ({ code: c.value, count: c.books }))
    .sort((a, b) => Number(a.code === NO_LANGUAGE) - Number(b.code === NO_LANGUAGE) || b.count - a.count || a.code.localeCompare(b.code));
}

/** No book: what a list that is not shown asks the lines of. */
const NO_IDS: readonly number[] = [];

/** Draws with the words typed: the pages that list series, authors or volumes, drawn again at each key (the library's page is not). */
function WithWords({ children }: { children: (words: string) => ReactNode }) {
  return <>{children(useTyped())}</>;
}

/** The search box: a key draws it again, and nothing else (the question listens to the words, see `asking.ts`). */
function SearchBox({ typed, searchRef, label, placeholder }: { typed: Typed; searchRef: RefObject<HTMLInputElement | null>; label: string; placeholder: string }) {
  const words = useTyped();
  return (
    <label className="search">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="M20 20l-3.5-3.5" />
      </svg>
      <span className="sr-only">{label}</span>
      <input ref={searchRef} type="search" dir="auto" placeholder={placeholder} aria-keyshortcuts="Control+F /" value={words} onChange={(e) => typed.set(e.currentTarget.value, "typed")} />
    </label>
  );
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
  const { lib, libRef, lines, events, askLibrary, showLibrary, changeBooks, dropBooks, status, setStatus, openMs, watch, rescanning, rescan, reloadLibrary } = useLibrary(fail);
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
  const { reading, readingWide, setReadingWide, showTab, readingBooks, readingBook, readingProgress, readBook, closeTab, savePlace, saveLook, bookChanged } = useReadingTabs(
    lib,
    libRef,
    lines,
    events,
    changeBooks,
  );
  // the words typed: outside the window's state, so that a key draws the box alone (see `typed.ts`)
  const [typed] = useState(() => new Typed());
  const setQuery = typed.set;
  const [sort, setSort] = useState<SortKey>(() => remembered(SORT_KEPT, SORT_KEYS, "added"));
  // the table's column and its way (kept on this device); the table orders nothing, the question does
  const [tableSort, setTableSortOnly] = useState<TableSort>(storedSort);
  const setTableSort = (next: TableSort) => {
    setTableSortOnly(next);
    storeSort(next);
  };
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
    const check = () => {
      if (fromShelf && !staysWithShelf(page.kind, typed.get(), filters)) setFromShelf(null);
    };
    check();
    return typed.listen(check);
  }, [fromShelf, page.kind, filters, typed]);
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
    query: "",
    filters,
    byRelevance,
    fromShelf,
    reading: false,
    stillThere: () => true,
  });
  // where a list of books is, as the number of the book at its top (see `KeptPlace`)
  const [kept] = useState(() => new KeptPlace());
  const here = useCallback((): Stop => stopOf({ ...live.current, query: typed.get() }, scrollRef.current?.scrollTop ?? 0, kept.top()), [typed, kept]);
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
      if (viewKey(to) !== viewKey(from)) trail.visit({ ...here(), view: to, scroll: 0, book: null });
      kept.bringBack(null);
      setViewOnly(to);
      showTab(null);
    },
    [showTab, trail, here, kept],
  );
  /** Back (-1) or forward (1) among the pages gone through. */
  const move = useCallback(
    (by: -1 | 1) => {
      const stop = trail.step(by, live.current.stillThere);
      if (!stop) return;
      // a list comes back to its book, wherever the question puts it now; another page to its height
      scrollTo.current = stop.book !== null ? BY_BOOK : stop.scroll;
      kept.bringBack(stop.book);
      setViewOnly(stop.view);
      setQuery(stop.query);
      setFilters(stop.filters);
      setByRelevance(stop.byRelevance);
      setFromShelf(stop.fromShelf);
      showTab(null);
      setMoves((n) => n + 1);
    },
    [trail, showTab, setQuery, kept],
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
  const { releases, watchRunning, startWatch, releasesMap, missingCount } = useWatch(lib, events, fail);
  useEffect(() => {
    invoke<Settings>("get_settings")
      .then(setSettings)
      .catch((e) => sayFailed(t("said.settingsNotRead"), e));
  }, [t]);

  /** The books of these numbers, for an action on them: their lines, those not kept asked of the index. */
  const booksOf = useCallback((ids: readonly number[]) => lines.all(ids), [lines]);
  /** The books of a series or of an author, in reading order, asked of the index (a menu, "Where to buy"). */
  const booksOfGroup = useCallback(
    async (filters: Filters): Promise<Book[]> => {
      const order: Order = filters.author ? "reading" : "series";
      const asked = await askIndex({ query: "", filters, order, descending: false, relevance: false, language: i18n.language });
      return lines.all(asked.ids);
    },
    [lines, i18n.language],
  );
  // For "Where to buy" (Missing books, a series' page): the main authors and the language of a
  // series, asked of the index when its panel opens.
  const seriesBuyInfo = useCallback(
    async (name: string): Promise<SeriesBuyInfo> => {
      const books = await booksOfGroup({ series: name });
      const counts = new Map<string, number>();
      for (const book of books) {
        const language = detectBookLanguage(book).language;
        if (language) counts.set(language, (counts.get(language) ?? 0) + 1);
      }
      const language = [...counts.entries()].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
      return { authors: seriesInfo(name, books).authors.slice(0, 2), language };
    },
    [booksOfGroup],
  );
  const preferredStore = settings?.preferredStore ?? null;
  const buyContext: BuyContextValue = useMemo(() => ({ series: seriesBuyInfo, preferredStore }), [seriesBuyInfo, preferredStore]);
  // how many of each the sidebar and the library's head show: asked of the index
  const groupCounts = useGroupCounts(lib, events, i18n.language);
  const libraryFolder = lib?.folder ?? null;
  useEffect(() => {
    if (libraryFolder) loadReaders();
    // eslint-disable-next-line react-hooks/set-state-in-effect -- no folder of one's own, no reader of its own to list
    else setReaders([]);
  }, [libraryFolder, loadReaders]);
  // Finding: what is typed, the filters and the order go to the index in one question, which
  // answers the books' numbers in order (see `asking.ts`); the wall and the table ask for the
  // lines they draw (`lines.ts`). The shelves are kept with the library.
  const facets = useFacets(lib, events);
  // how many books the library has: as the index counts them now, else as it was opened
  const bookCount = facets?.books ?? lib?.books ?? 0;
  const shelves = useShelves(lib, events, fail);
  const languageGroups = useMemo(() => languageGroupsOf(facets), [facets]);
  // the order asked: the wall's, or the table's column
  const asked = asTable ? { order: TABLE_ORDERS[tableSort.column], descending: tableSort.descending } : WALL_ORDERS[sort];
  const answer = useAsked({
    lib,
    typed,
    filters,
    order: asked.order,
    descending: asked.descending,
    // the best answers first, while words are typed and no other order was asked for (the table always has its column)
    relevance: byRelevance && !asTable,
    language: i18n.language,
    events,
    orderOf: ORDER_COLUMNS[asked.order],
  });
  const relevance = byRelevance && answer.ranked;
  // the words the books shown answer (not those being typed: they are asked once the keys stop)
  const query = answer.question?.query ?? "";
  // the books that left the library since it was last read whole: "back" passes them over
  const goneBooks = useRef(new Set<number>());
  useLibraryEvents(events, (event) => {
    if (event.kind === "whole") goneBooks.current.clear();
    else if (event.kind === "gone") for (const id of event.ids) goneBooks.current.add(id);
  });
  // a language no book is in any more (another library, books removed) is forgotten
  // (known to the window's count or to the index's: either may name it)
  useEffect(() => {
    if (!lib || !facets || !filters.languages?.length) return;
    const known = filters.languages.filter((code) => languageGroups.some((g) => g.code === code) || facets.languages.some((c) => c.value === code));
    // eslint-disable-next-line react-hooks/set-state-in-effect -- a language no book has is forgotten when the books change
    if (known.length !== filters.languages.length) setFilters((current) => tidy({ ...current, languages: known }));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- looked at when the books change, not at each language chosen
  }, [lib, facets, languageGroups]);
  // the books of the library's page, in order: the question's numbers
  const shownIds = answer.ids;
  // the shelf whose page is shown, and its books: every book in the order asked, those on the shelf kept
  const userShelf = page.kind === "userShelf" ? shelves.list.find((s) => s.id === page.id) : undefined;
  const ordered = useBooksAsked(!!userShelf, lib, {}, asked.order, asked.descending, i18n.language, events);
  const userShelfIds = useMemo(() => {
    if (!userShelf || !ordered) return null;
    const on = new Set(userShelf.books);
    return ordered.filter((id) => on.has(id));
  }, [userShelf, ordered]);
  // books whose details were never validated in "To organize" (counted by the index)
  const todoCount = facets ? facets.books - facets.organized : 0;

  // The books of an author (in reading order) or of a cycle (by its numbers), asked of the index;
  // in the table, in the column's order.
  const shelfPage = page.kind === "shelf" ? page : null;
  const shelfOrder: { order: Order; descending: boolean } = asTable
    ? { order: TABLE_ORDERS[tableSort.column], descending: tableSort.descending }
    : { order: shelfPage?.by === "cycle" ? "cycleIndex" : "reading", descending: false };
  const shelfFilters: Filters = shelfPage ? (shelfPage.by === "author" ? { author: shelfPage.name } : { cycle: shelfPage.name }) : {};
  const shelfIds = useBooksAsked(!!shelfPage, lib, shelfFilters, shelfOrder.order, shelfOrder.descending, i18n.language, events);
  // (an author under the name the most of their books held give them, whichever way it was written where the page was asked)
  const shelfHeld = useLinesOf(lines, shelfPage?.by === "author" ? (shelfIds ?? NO_IDS) : NO_IDS);
  const shelfName = useMemo(
    () => (!shelfPage ? "" : shelfPage.by === "author" ? (authorNames([...shelfHeld.values()]).get(personOf(shelfPage.name)) ?? shelfPage.name) : shelfPage.name),
    [shelfPage, shelfHeld],
  );

  // A series' page: its books asked of the index, by their numbers, then their lines, all of them
  // (the page shows the whole series: its cycles, its gaps).
  const serieName = page.kind === "serie" ? page.name : null;
  const serieIds = useBooksAsked(serieName !== null, lib, serieName === null ? {} : { series: serieName }, "series", false, i18n.language, events);
  const serieLines = useLinesOf(lines, serieIds ?? NO_IDS);
  useEffect(() => {
    if (serieIds?.length) lines.need(serieIds, "serie");
  });
  const current = useMemo(() => {
    if (serieName === null || !serieIds?.length || serieIds.some((id) => !serieLines.has(id))) return undefined;
    return seriesInfo(
      serieName,
      serieIds.map((id) => serieLines.get(id)!),
    );
  }, [serieName, serieIds, serieLines]);
  // a series that has no book (any more): the library's page is shown in its place, as before
  const serieGone = serieIds !== null && serieIds.length === 0;
  // the book whose page is open, for where it was left in its reading
  const bookLine = useLinesOf(lines, view.kind === "book" ? [view.id] : NO_IDS);
  useEffect(() => {
    if (view.kind === "book") lines.need([view.id], "book");
  });

  // another page, another order, another library: from the top. (Not when the books change: a
  // book removed or a cover made must not send the reader back to the top of a long page.)
  // Coming back to a page ("back", "forward") finds it where it was left.
  const libraryKey = lib?.folder ?? "";
  // (read by the frames below: the answer to the search may come while they run)
  const awaited = useRef(false);
  // eslint-disable-next-line react-hooks/refs -- read by the frames below, which may run after the answer came
  awaited.current = answer.pending;
  useEffect(() => {
    const top = scrollTo.current ?? 0;
    scrollTo.current = null;
    // A list of books brought back finds its place by its book's number, once the answer is
    // there (see `KeptPlace`): from the top until then, unless it is already there.
    if (top === BY_BOOK) {
      if (kept.awaited() !== null) scrollRef.current?.scrollTo({ top: 0 });
      return;
    }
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
  }, [page, sort, tableSort, libraryKey, moves, kept]);
  // another library: the pages of the one before lead nowhere
  useEffect(() => trail.restart(), [libraryKey, trail]);

  const openBook = useCallback(
    (book: Book) => {
      setView((from) => ({ kind: "book", id: book.id, back: from.kind === "book" ? from.back : from }));
    },
    [setView],
  );

  // ---- Everyday gestures: several books chosen, the right click, the keyboard.
  const editable = !!lib;
  // the numbers of the books of the page shown, in order, when it is a wall or a table of books
  const listed: readonly number[] | null = !lib
    ? null
    : page.kind === "shelf"
      ? shelfIds
      : page.kind === "userShelf"
        ? userShelf
          ? userShelfIds
          : null
        : page.kind === "library" || (page.kind === "serie" && serieGone)
          ? shownIds
          : null;
  // the books of the library's page answer an older search while the new answer is awaited
  const listAwaited = (page.kind === "library" || (page.kind === "serie" && serieGone)) && answer.pending;
  const { selection, setSelection, chosenBooks, chosenCount, chooseAll } = useChoosing(listed, page, editable, listAwaited, booksOf);

  const actions = useBookActions({ changed: changeBooks, dropped: dropBooks, say, fail });
  const organize = (books: Book[], name?: string) =>
    startSort(
      books.map((b) => b.id),
      name ?? (books.length === 1 ? books[0].title : ""),
    );
  /** Opens the search of a smart shelf in the library, to change it. */
  const openShelfSearch = (shelf: Shelf) => {
    if (!shelf.search) return;
    setFilters(tidy(shelf.search.filters));
    setQuery(shelf.search.query);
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
    booksOfGroup,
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
  const listProps = { onOpen: openBook, selection: editable ? selection : undefined, onSelection: setSelection, onMenu: openBookMenu, kept };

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
        const one = id && listed.includes(id) ? lines.get(id) : undefined;
        const books = chosenCount ? chosenBooks() : Promise.resolve(one ? [one] : []);
        void books.then((all) => all.length && actions.remove(all));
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

  // Words typed, or put in the box by a tip: the next words are answered by relevance again once
  // the box is emptied, and words typed on a page that lists no books of the search lead to one that does.
  const typedNow = useRef((value: string) => {
    if (!value.trim()) setByRelevance(true);
    const shown = live.current.view;
    if (shown.kind === "serie" || shown.kind === "book" || shown.kind === "shelf" || shown.kind === "shelves" || shown.kind === "userShelf")
      setView({ kind: shown.kind === "shelf" && shown.by === "author" ? "authors" : "library" });
  });
  useEffect(() => {
    typedNow.current = (value: string) => {
      if (!value.trim()) setByRelevance(true);
      const shown = live.current.view;
      if (shown.kind === "serie" || shown.kind === "book" || shown.kind === "shelf" || shown.kind === "shelves" || shown.kind === "userShelf")
        setView({ kind: shown.kind === "shelf" && shown.by === "author" ? "authors" : "library" });
    };
  }, [setView]);
  useEffect(() => typed.listen((value, how) => how === "typed" && typedNow.current(value)), [typed]);
  const onSearch = (value: string) => {
    typedNow.current(value);
    setQuery(value);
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
            // an order chosen over words: asked in that order, not by relevance (whether or not the
            // last answer was ranked: a plain search's was not, the next may be)
            if (withRelevance || typed.get().trim()) setByRelevance(false);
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

  /** The palette's books: the library's question for the words (the best first), then the lines of the first of them. */
  const findBooks = async (words: string): Promise<Book[]> => {
    if (!lib) return [];
    const question = { query: words, filters: {}, order: "title" as const, descending: false, relevance: true, language: i18n.language };
    const ids = (await askIndex(question)).ids.slice(0, PALETTE_BOOKS);
    return ids.length ? await invoke<Book[]>("library_lines", { ids }) : [];
  };
  /** The palette's series and authors: the index's lists for the words (their names, then those of their books). */
  const findGroups = async (words: string): Promise<{ series: string[]; authors: string[] }> => {
    const question = { query: words, order: "name", language: i18n.language, from: 0, count: 50 };
    const [series, authors] = await Promise.all([invoke<Listed<SeriesLine>>("library_series", { question }), invoke<Listed<AuthorLine>>("library_authors", { question })]);
    return { series: series.rows.map((s) => s.name), authors: authors.rows.map((a) => a.name) };
  };

  // eslint-disable-next-line react-hooks/refs -- what the page is now, read by back and forward and by the keys
  live.current = {
    view,
    // (the words typed are read from the box when a stop is kept)
    query: "",
    filters,
    byRelevance,
    fromShelf,
    reading: !!readingBook,
    // a book removed since, a series that is no more: passed over on the way back
    stillThere: (stop) => {
      const at = stop.view.kind === "book" ? stop.view : null;
      if (at) return !goneBooks.current.has(at.id);
      if (stop.view.kind === "userShelf") return shelves.list.some((s) => s.id === (stop.view as { id: string }).id);
      // (a series that is no more shows the library's page in its place)
      return true;
    },
  };

  return (
    <TypedContext.Provider value={typed}>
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

                  {lib ? <SearchBox typed={typed} searchRef={searchRef} label={t("search.label")} placeholder={t("search.placeholder")} /> : null}
                  {lib ? <SearchTips onTry={onSearch} /> : null}

                  <ul className="nav">
                    <li>
                      <button
                        type="button"
                        className={page.kind === "library" || (page.kind === "shelf" && page.by === "cycle") ? "nav-item active" : "nav-item"}
                        onClick={() => setView({ kind: "library" })}
                        disabled={!lib}
                      >
                        {t("nav.library")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(bookCount) : ""}</span>
                      </button>
                    </li>
                    <li>
                      <button type="button" className={page.kind === "series" || page.kind === "serie" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "series" })} disabled={!lib}>
                        {t("nav.series")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(groupCounts.series ?? 0) : ""}</span>
                      </button>
                    </li>
                    <li>
                      <button
                        type="button"
                        className={page.kind === "authors" || (page.kind === "shelf" && page.by === "author") ? "nav-item active" : "nav-item"}
                        onClick={() => setView({ kind: "authors" })}
                        disabled={!lib}
                      >
                        {t("nav.authors")} <span className="count">{lib ? new Intl.NumberFormat(i18n.language).format(groupCounts.authors ?? 0) : ""}</span>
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
                            toOrganize={facets ? facets.books - facets.organized : null}
                            events={events}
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
                        <WithWords>
                          {(words) => (
                            <SeriesList
                              lib={lib}
                              lines={lines}
                              events={events}
                              query={words}
                              onOpen={(name) => setView({ kind: "serie", name })}
                              onMenu={(name, at) => void openSeriesMenu(name, at)}
                              scrollRef={scrollRef}
                            />
                          )}
                        </WithWords>
                      ) : page.kind === "authors" ? (
                        <WithWords>
                          {(words) => (
                            <AuthorsList lib={lib} lines={lines} events={events} query={words} onOpen={openAuthor} onMenu={(name, at) => void openAuthorMenu(name, at)} scrollRef={scrollRef} />
                          )}
                        </WithWords>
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
                          onBookMenu={(book, at) => void openBookMenu(book, at, false)}
                          scrollRef={scrollRef}
                          onSort={() =>
                            startSort(
                              current.books.map((b) => b.id),
                              current.name,
                            )
                          }
                        />
                      ) : page.kind === "serie" && !serieGone ? (
                        // (the series' books, a few milliseconds away)
                        <PageFrame title={page.name} />
                      ) : page.kind === "shelf" ? (
                        <>
                          <nav className="crumbs" aria-label={t("series.breadcrumb")}>
                            <button type="button" className="link" onClick={() => leaveTo({ kind: page.by === "author" ? "authors" : "library" })}>
                              {page.by === "author" ? t("nav.authors") : t("library.title")}
                            </button>{" "}
                            {i18n.dir() === "rtl" ? "‹" : "›"} <bdi>{shelfName}</bdi>
                          </nav>
                          <header className="page-head">
                            <div>
                              <h1 dir="auto">{shelfName}</h1>
                              <p className="muted">
                                {page.by === "cycle" ? `${t("sort.fields.cycle")} · ` : ""}
                                {t("count.books", { count: shelfIds?.length ?? 0 })}
                              </p>
                            </div>
                            <div className="head-actions">
                              {viewChips}
                              {shelfIds?.length ? (
                                <button type="button" className="secondary" onClick={() => startSort([...shelfIds], shelfName)}>
                                  {t("collect.theseBooks")}
                                </button>
                              ) : null}
                            </div>
                          </header>
                          {!shelfIds ? null : shelfIds.length && asTable ? (
                            <BookTable ids={shelfIds} lines={lines} sort={tableSort} onSort={setTableSort} scrollRef={scrollRef} {...listProps} />
                          ) : shelfIds.length ? (
                            <CoverGrid lib={lib} ids={shelfIds} lines={lines} scrollRef={scrollRef} {...listProps} />
                          ) : (
                            <p className="muted">{t("library.noMatch")}</p>
                          )}
                        </>
                      ) : page.kind === "userShelf" && userShelf ? (
                        <ShelfPage
                          shelf={userShelf}
                          shelves={shelves}
                          readers={readers}
                          count={userShelfIds?.length ?? userShelf.books.length}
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
                          {!userShelfIds ? null : asTable ? (
                            <BookTable ids={userShelfIds} lines={lines} sort={tableSort} onSort={setTableSort} scrollRef={scrollRef} {...listProps} />
                          ) : (
                            <CoverGrid lib={lib} ids={userShelfIds} lines={lines} scrollRef={scrollRef} {...listProps} />
                          )}
                        </ShelfPage>
                      ) : page.kind === "shelves" || page.kind === "userShelf" ? (
                        <ShelvesPage shelves={shelves} onOpen={(id) => setView({ kind: "userShelf", id })} onMenu={openShelfMenu} />
                      ) : page.kind === "missing" ? (
                        <Suspense fallback={<PageFrame title={t("missing.title")} />}>
                          <WithWords>
                            {(words) => (
                              <MissingPage
                                store={releases}
                                query={words}
                                settings={settings}
                                running={watchRunning}
                                onCheck={() => startWatch(true)}
                                onOpenSettings={() => setView({ kind: "settings" })}
                                onOpenSeries={(name) => setView({ kind: "serie", name })}
                              />
                            )}
                          </WithWords>
                        </Suspense>
                      ) : (
                        <>
                          <header className="page-head">
                            <div>
                              <h1>{t("library.title")}</h1>
                              <p className="muted" aria-live="polite">
                                {answer.pending
                                  ? // (the books shown answer an older search: their number would be wrong)
                                    t("library.searching")
                                  : query.trim()
                                    ? t("library.results", { count: shownIds?.length ?? 0, query: query.trim() })
                                    : filterCount(filters) > 0
                                      ? // a filter is on (read, language, tags…): how many of the library are shown
                                        t("library.shown", { count: shownIds?.length ?? 0, total: bookCount })
                                      : [t("count.books", { count: bookCount }), t("count.authors", { count: groupCounts.authors ?? 0 }), t("count.series", { count: groupCounts.series ?? 0 })].join(
                                          " · ",
                                        )}
                              </p>
                              <Corrections corrected={answer.corrected} />
                              {answer.plain && asksIndexOnly(query, filters) ? <p className="muted small">{t("search.indexOnly")}</p> : null}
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
                              {asTable ? null : sortChips(answer.ranked)}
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
                              {/* (the words typed now, not those of the last answer: what a shelf would keep) */}
                              <WithWords>
                                {(words) => (
                                  <ShelfMenu
                                    shelves={shelves}
                                    search={asking(words, filters) ? { query: words, filters } : null}
                                    books={answer.pending ? null : shownIds}
                                    from={shelves.list.find((s) => s.id === fromShelf) ?? null}
                                  />
                                )}
                              </WithWords>
                              <button type="button" className="primary" onClick={() => addBooks()} disabled={!canAdd}>
                                {t("add.button")}
                              </button>
                            </div>
                          </header>
                          {!shownIds ? (
                            // (the library's first answer, a few milliseconds away)
                            asTable ? null : (
                              <EmptyWall />
                            )
                          ) : shownIds.length && asTable ? (
                            <BookTable ids={shownIds} lines={lines} sort={tableSort} onSort={setTableSort} scrollRef={scrollRef} {...listProps} awaited={answer.pending} />
                          ) : shownIds.length ? (
                            <CoverGrid lib={lib} ids={shownIds} lines={lines} scrollRef={scrollRef} {...listProps} awaited={answer.pending} />
                          ) : (
                            <p className="muted">{bookCount === 0 ? t("add.emptyLibrary") : t("library.noMatch")}</p>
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
                            const shown = bookLine.get(view.id);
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
                  {listed && chosenCount && view.kind !== "book" && !readingBook ? (
                    <SelectionBar
                      count={chosenCount}
                      busy={actions.busy}
                      onRead={(read) => void chosenBooks().then((books) => actions.setRead(books, read))}
                      onOrganize={() => void chosenBooks().then((books) => organize(books))}
                      onRemove={() => void chosenBooks().then((books) => actions.remove(books))}
                      onStop={actions.stop}
                      shelves={editable ? <BookShelves shelves={shelves} books={[...selection.ids]} up /> : undefined}
                      onMore={(at) => {
                        void chosenBooks().then((books) => books[0] && openBookMenu(books[0], at));
                      }}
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
                  findGroups={findGroups}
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
    </TypedContext.Provider>
  );
}

export default App;
