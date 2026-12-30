import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import "./styles/index.css";
import type { Book, LibraryChanged } from "./types";
import { errorMessage, isKeyError } from "./library";
import { tidy, useFacets, useShelves, type Shelf } from "./finding";
import { useAskFields } from "./ownFields";
import { useGroupCounts } from "./asking";
import { useLinesOf } from "./lines";
import { Typed, TypedContext } from "./typed";
import { ShelvesPage } from "./components/Shelves";
import { BuyContext } from "./buyContext";
import { SeriesList } from "./components/SeriesList";
import { AuthorsList } from "./components/AuthorsList";
import { SeriesPage } from "./components/SeriesPage";
import { useUpdates } from "./updates";
import { useWhatIsNew } from "./whatIsNew";
import { useFootRoom } from "./footRoom";
import { WhatIsNewCard } from "./components/WhatIsNew";
import { ReaderDots } from "./readers";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { DesignContext } from "./design";
import { ReadingTabs } from "./components/ReadingTabs";
import { OpeningNote } from "./components/UnderWay";
import { readingKey } from "./reading";
import { ContextMenu } from "./components/ContextMenu";
import { NOTHING } from "./selection";
import { useBookActions } from "./bookActions";
import { useLibrary } from "./useLibrary";
import { useAdding } from "./useAdding";
import { useReadingTabs } from "./useReadingTabs";
import { useWatch } from "./useWatch";
import { useBookMenus, useWindowKeys } from "./gestures";
import { turnGesture, useTakingBack } from "./undo";
import { say, sayAgain, sayFailed } from "./messages";
import { useFingerSaid } from "./narrow";
import { onPhone } from "./phone";
import { whereSettingsAre } from "./folderFound";
import { whereTheDictionaryIsSet } from "./reader/wordAsked";
import { SaidNow } from "./components/Messages";
import { cardBusy, pageName, type Page, type View } from "./view";
import { useLibraryPage } from "./useLibraryPage";
import { useSeriesPage } from "./useSeriesPage";
import { useNavigation } from "./useNavigation";
import { useLatest } from "./latest";
import { onMac } from "./mac";
import { focusHead, usePageFocus } from "./pageFocus";
import { useLook } from "./useLook";
import { themeFile } from "./theme";
import { barOf } from "./themes";
import { ConsoleStrip } from "./components/ConsoleStrip";
import { ToPage } from "./components/ToPage";
import { TileBar } from "./components/TileBar";
import { ChoiceBar, LibraryPage, ShelfBooksPage, UserShelfPage, type ListProps } from "./components/LibraryPage";
import { Sidebar } from "./components/Sidebar";
import { Confirming } from "./components/Confirming";
import { Trial } from "./components/Trial";
import { BookLayer, ReadingLayer } from "./components/Layers";
import { EditBooks } from "./components/EditBooks";
import { MergeBooks } from "./components/MergeBooks";
import { editBooks } from "./editBooks";
import { useGroupBooks, useReaders, useSettings } from "./useShared";
import { useAskPeople } from "./people";
import { useConnectorBridge } from "./connector";
import {
  HomePage,
  MissingPage,
  MyReading,
  Palette,
  Notices,
  PageFrame,
  ReaderPage,
  SettingsPage,
  ShortcutsDialog,
  SortPage,
  TagsPage,
  TextPage,
  Welcome,
  WithWords,
  loadHomePage,
  readAhead,
} from "./components/Pages";
import { FirstLook } from "./components/FirstLook";
import { Beginning } from "./components/Beginning";
import { useOpening } from "./useHomePage";
import { textWords, useTextBridge } from "./textSearch";

// The window: which page is shown (the routing), the keys, and what every page shares (the library
// held, the books being read, the look, the palette, the right-click menu). The Library page is
// `components/LibraryPage.tsx`, its state `useLibraryPage.ts`; the menu's column is
// `components/Sidebar.tsx`; back and forward are `useNavigation.ts`.

/** No book: what a list that is not shown asks the lines of. */
const NO_IDS: readonly number[] = [];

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
  const page: Page = view.kind === "book" ? (view.back as Page) : view;
  // Reading: the books open in tabs, the place reached in each, the look of the page (see `useReadingTabs.ts`).
  const {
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
  } = useReadingTabs(lib, libRef, lines, events, changeBooks);
  useOpening(reading, setViewOnly, loadHomePage);
  // the words typed: outside the window's state, so that a key draws the box alone (see `typed.ts`)
  const [typed] = useState(() => new Typed());
  const setQuery = typed.set;
  const scrollRef = useRef<HTMLElement>(null);
  // the page's frame: room is kept under the last row for what is laid over its foot
  const frameRef = useRef<HTMLDivElement>(null);
  useFootRoom(frameRef);
  const searchRef = useRef<HTMLInputElement>(null);
  // the library's counts (how many books: as the index counts them now, else as it was opened) and its shelves
  const facets = useFacets(lib, events);
  const bookCount = facets?.books ?? lib?.books ?? 0;
  const shelves = useShelves(lib, events, fail);
  // the library's own fields, for whatever draws with them (see `ownFields.ts`)
  useAskFields(!!lib, events);
  /** The books of these numbers, for an action on them: their lines, those not kept asked of the index. */
  const booksOf = useCallback((ids: readonly number[]) => lines.all(ids), [lines]);

  // a series' page: its books, and whether it has any left (see `useSeriesPage.ts`)
  const { current, serieGone } = useSeriesPage(page.kind === "serie" ? page.name : null, lib, lines, events, i18n.language);

  // The Library page: its order, its filters, its question and the books chosen (see `useLibraryPage.ts`).
  const library = useLibraryPage({ lib, lines, events, typed, page, shelves, facets, serieGone, booksOf, language: i18n.language });
  const { setSort, setFilters, setByRelevance, setFromShelf, setRenameShelf, userShelf, editable, listed, selection, setSelection, chosenBooks, chosenCount, chooseAll } = library;
  // Back and forward: the pages gone through, each as it was left (see `useNavigation.ts`).
  const { live, kept, setView, travel, leaveTo, onSearch } = useNavigation({ view, setViewOnly, page, typed, library, scrollRef, showTab, reading: !!readingBook, shelves: shelves.list, lib, events });
  // the keyboard at the head of the page come to, or on the book left (see `pageFocus.ts`)
  usePageFocus(view, readingBook ? { key: readingKey(readingBook), id: readingBook.id } : null, scrollRef);
  useEffect(() => {
    // (a key refused leads to Sources; what a reading found, to "My library")
    toSettings.current = () => setView({ kind: "settings", part: "sources" });
    whereSettingsAre(() => setView({ kind: "settings", part: "library" }));
    whereTheDictionaryIsSet(() => setView({ kind: "settings", part: "sources", at: "dictionary" }));
  }, [setView]);
  // a Mac's menu at the top of the screen, in the words of the language shown (see `macMenu.ts`)
  const language = i18n.language;
  const openSettings = useLatest(() => setView({ kind: "settings" }));
  useEffect(() => {
    if (!onMac()) return;
    // (should it fail, the menu Tauri puts by itself stays, with everything but Settings…)
    void import("./macMenu").then((menu) => menu.putMacMenu(i18n.getFixedT(language), () => openSettings.current())).catch((e: unknown) => console.error("the menu", e));
  }, [i18n, language, openSettings]);
  const updates = useUpdates();
  // what this version brings, once after an update (see `whatIsNew.ts`)
  const whatIsNew = useWhatIsNew(updates.info?.version ?? null, status);
  // the e-readers this library knows, and what each held when last seen (see `useShared.ts`)
  const { readers, loadReaders, readerDots } = useReaders(lib?.folder ?? null);
  // books to sort chosen from a book's page or a series
  const [sortPreset, setSortPreset] = useState<{ ids: number[]; name: string } | null>(null);
  const startSort = useCallback(
    (ids: number[], name: string) => {
      setSortPreset({ ids, name });
      setView({ kind: "sort" });
    },
    [setView],
  );
  const organizeAdded = useCallback((ids: number[]) => startSort(ids, ""), [startSort]);
  // books coming into the library (see `useAdding.ts`)
  const { adoption, adopted, setAdopted, added, setAdded, dropping, startAdopt, intoLibrary, addBooks, canAdd } = useAdding({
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
    organize: organizeAdded,
  });
  // the first minute's third question, which theme, asked while the books of the library chosen come
  const [firstLook, setFirstLook] = useState(false);
  // "Open a batch folder…", chosen in the palette: "To organize" asks for the folder as it opens
  const [askBatchFolder, setAskBatchFolder] = useState(false);
  // the palette, and the books its actions are for, known a moment later (those chosen and the menu of a right click are in `gestures.ts`)
  const [palette, setPalette] = useState<{ books: Book[] | null } | null>(null);
  // the list of the shortcuts, over the page
  const [shortcuts, setShortcuts] = useState(false);
  // the theme and Settings › Design (see `useLook.ts`)
  const { theme, chooseTheme, design, chooseDesign, designContext } = useLook();
  /** The file of the theme worn: what it asks of the window beside its colours. */
  const worn = useMemo(() => themeFile(theme), [theme]);

  // the state of the text's index, and what is being read for it (see `textSearch.ts`)
  useTextBridge(lib?.folder ?? null);
  /** "In the text", on these words when some are given, its box ready to be typed in. */
  const openText = useCallback(
    (words?: string) => {
      if (words !== undefined) textWords.set(words);
      // (from the library's box too: the keyboard goes to the page's)
      (document.activeElement as HTMLElement | null)?.blur();
      setView({ kind: "text" });
      const box = document.querySelector<HTMLInputElement>("main.content #text-box");
      box?.focus();
      box?.select();
    },
    [setView],
  );
  // the release watch (see `useWatch.ts`)
  const { releases, watchRunning, startWatch, releasesMap, missingCount } = useWatch(lib, events, fail);
  // the settings, and the books of a series or of an author with what "Where to buy" needs (see `useShared.ts`)
  const { settings, setSettings } = useSettings();
  useAskPeople(lib?.folder ?? null);
  // the connector for an assistant: who is there, what it asked, and what it asks of the window (see `connector.ts`)
  useFingerSaid();
  useConnectorBridge(!!settings?.connector?.on && !onPhone());
  const { booksOfGroup, buyContext } = useGroupBooks(lines, i18n.language, settings?.preferredStore ?? null);
  // how many of each the sidebar and the library's head show: asked of the index
  const groupCounts = useGroupCounts(lib, events, i18n.language);
  // the book whose page is open, for where it was left in its reading
  const bookLine = useLinesOf(lines, view.kind === "book" ? [view.id] : NO_IDS);
  useEffect(() => {
    if (view.kind === "book") lines.need([view.id], "book");
  });

  const openBook = useCallback(
    (book: Book) => {
      setView((from) => ({ kind: "book", id: book.id, back: from.kind === "book" ? from.back : from }));
    },
    [setView],
  );

  // ---- Everyday gestures: several books chosen (`useLibraryPage.ts`), the right click, the keyboard.
  const mailSignInLost = useCallback(() => setSettings((now) => now && { ...now, hasMailSession: false }), [setSettings]);
  const mailAccount = useMemo(() => ({ open: () => setView({ kind: "settings", part: "readers", at: "mail" }), lost: mailSignInLost }), [setView, mailSignInLost]);
  const actions = useBookActions({ changed: changeBooks, dropped: dropBooks, say, fail, settings, mailAccount, sent: loadReaders });
  // what a gesture taken back by Ctrl+Z changed (see `undo.ts`)
  const reloadShelves = shelves.reload;
  useTakingBack(useMemo(() => ({ changed: (books: Book[]) => changeBooks(books, true), dropped: dropBooks, shelves: reloadShelves }), [changeBooks, dropBooks, reloadShelves]));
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
  const { menu, setMenu, bookItems, openBookMenu, openSeriesMenu, openAuthorMenu, openShelfMenu } = useBookMenus({
    editable,
    readers,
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
  /** What begins the pages of series, authors and tags while they are empty: books, or their organizing. */
  const beginning = bookCount === 0 ? { label: t("add.button"), run: () => void addBooks(), disabled: !canAdd } : { label: t("welcome.organize"), run: () => startSort([], "") };
  /** What the lists of books take to let books be chosen and their menu opened. */
  const listProps: ListProps = { onOpen: openBook, selection: editable ? selection : undefined, onSelection: setSelection, onMenu: openBookMenu, kept };
  /** What every page of books is given (see `components/LibraryPage.tsx`). */
  const books = { library, lines, listProps, scrollRef };

  /** The books a key acts on: those chosen, or the one the keyboard is on. */
  const keyedBooks = (target: EventTarget | null): Promise<Book[]> => {
    if (!editable || !listed || view.kind === "book") return Promise.resolve([]);
    const id = Number((target as HTMLElement | null)?.closest?.<HTMLElement>("[data-book]")?.dataset.book);
    const one = id && listed.includes(id) ? lines.get(id) : undefined;
    return chosenCount ? chosenBooks() : Promise.resolve(one ? [one] : []);
  };
  /** The books the palette acts on: the one being read, those chosen, or the one the keyboard is on, on any page (a book's page says itself what is done to it). */
  const paletteBooks = async (target: EventTarget | null): Promise<Book[]> => {
    if (readingBook) return (await booksOf([readingBook.id])).concat(readingBook).slice(0, 1);
    if (view.kind === "book") return [];
    if (chosenCount) return chosenBooks();
    // (a book of "To organize" is a line of its batch, not of the library)
    const id = page.kind === "sort" ? 0 : Number((target as HTMLElement | null)?.closest?.<HTMLElement>("[data-book]")?.dataset.book);
    return id ? booksOf([id]) : [];
  };
  const openPalette = (target: EventTarget | null) => {
    const asked = { books: null };
    setPalette(asked);
    paletteBooks(target).then(
      (books) => setPalette((now) => (now === asked ? { books } : now)),
      // (an index that cannot be asked: the pages and the actions are there)
      () => {},
    );
  };
  // The keys that work wherever one is, and the mouse's back and forward buttons (see `gestures.ts`).
  useWindowKeys(
    {
      travel,
      ready: !!lib,
      palette: openPalette,
      shortcuts: () => setShortcuts(true),
      chooseAll: () => view.kind !== "book" && chooseAll(),
      // (a card being typed in is not left)
      text: () => !cardBusy() && openText(),
      undo: (back) => void turnGesture(back),
      remove: (target) => void keyedBooks(target).then((all) => all.length && actions.remove(all)),
      edit: (target) => void keyedBooks(target).then(editBooks),
      /** Escape: the book's page is closed (unless something is being typed in it), or no book is chosen any more. */
      escape: () => {
        if (view.kind === "book") {
          if (!cardBusy()) leaveTo(view.back);
        } else if (selection.ids.size) setSelection(NOTHING);
      },
    },
    live,
    searchRef,
  );

  return (
    <TypedContext.Provider value={typed}>
      <DesignContext.Provider value={designContext}>
        <ReaderDots.Provider value={readerDots}>
          <BuyContext.Provider value={buyContext}>
            <div className={readingBook && (readingWide || onPhone()) ? "app reading-wide" : "app"}>
              {/* (a book read in the whole window has no menu to go past) */}
              {readingBook && (readingWide || onPhone()) ? null : <ToPage onGo={() => focusHead(view, !!readingBook, scrollRef)} />}
              {barOf(worn) === "bar" ? <TileBar /> : null}
              <Sidebar
                lib={lib}
                typed={typed}
                searchRef={searchRef}
                onSearch={onSearch}
                page={readingBook ? null : page}
                setView={setView}
                bookCount={bookCount}
                groupCounts={groupCounts}
                shelves={shelves.list}
                onShelfMenu={openShelfMenu}
                missingCount={missingCount}
                under={{
                  lib,
                  watch,
                  onReadAgain: () => void rescan(),
                  readBusy: rescanning || adoption.running || status === "loading",
                  onAssistant: () => setView({ kind: "settings", part: "assistant" }),
                }}
                theme={theme}
                onTheme={chooseTheme}
                who={{ settings, onSettings: setSettings, setMenu, onPeople: () => setView({ kind: "settings", part: "people" }) }}
              />

              <div className="workspace">
                {barOf(worn) === "strip" ? <ConsoleStrip /> : null}
                {lib && readingBooks.length ? (
                  <ReadingTabs
                    lib={lib}
                    books={readingBooks}
                    active={readingBook ? readingKey(readingBook) : null}
                    page={pageName(t, page, shelves.list)}
                    progress={readingProgress}
                    onSelect={showTab}
                    onClose={closeTab}
                  />
                ) : null}
                <div className="workspace-body" id="page" ref={frameRef}>
                  <main className="content" ref={scrollRef} inert={!!readingBook || view.kind === "book"}>
                    <Notices dropping={dropping} added={added} setAdded={setAdded} adopted={adopted} setAdopted={setAdopted} updates={updates} startSort={startSort} />
                    {/* (one thing at a time: the library first, what was taken in read and closed, then the theme in its place) */}
                    {firstLook && lib && page.kind === "library" && !adoption.running && !adopted && !added ? (
                      <FirstLook theme={theme} onTheme={chooseTheme} onClose={() => setFirstLook(false)} />
                    ) : null}
                    <ErrorBoundary key={`${page.kind}-${"name" in page ? page.name : "id" in page ? page.id : ""}`} onBack={page.kind === "library" ? undefined : () => setView({ kind: "library" })}>
                      {status === "loading" && page.kind === "library" ? (
                        <LibraryPage
                          loading
                          lib={lib}
                          facets={facets}
                          readers={readers}
                          shelves={shelves}
                          bookCount={bookCount}
                          groupCounts={groupCounts}
                          addBooks={addBooks}
                          canAdd={canAdd}
                          openText={openText}
                          {...books}
                        />
                      ) : status === "loading" ? (
                        <>
                          <PageFrame title={page.kind === "settings" ? t("settings.title") : page.kind === "sort" ? t("sort.title") : page.kind === "home" ? t("nav.home") : t("library.title")} />
                          <OpeningNote />
                        </>
                      ) : page.kind === "settings" ? (
                        <Suspense fallback={<PageFrame title={t("settings.title")} />}>
                          <SettingsPage
                            part={page.part}
                            onPart={(part) => setView({ kind: "settings", part })}
                            settings={settings}
                            onChange={(next) => {
                              setSettings(next);
                              // a key was just changed: what was said about the old one no longer holds
                              sayAgain("key");
                            }}
                            onMailSignInLost={mailSignInLost}
                            updates={updates}
                            lib={lib}
                            adoption={adoption}
                            onAdopt={startAdopt}
                            onLibrary={intoLibrary}
                            rescan={rescan}
                            onLibraryChanged={libraryChanged}
                            onShelvesChanged={reloadShelves}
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
                          <ReaderPage
                            lib={lib}
                            readers={readers}
                            onOpenSettings={(part) => setView({ kind: "settings", part })}
                            onBooksChanged={changeBooks}
                            onReadersChanged={loadReaders}
                            onBooksAdded={(added) => changeBooks(added, true)}
                          />
                        </Suspense>
                      ) : page.kind === "sort" ? (
                        <Suspense fallback={<PageFrame title={t("sort.title")} />}>
                          <SortPage
                            lib={lib}
                            toOrganize={facets ? facets.books - facets.organized : null}
                            events={events}
                            onLibraryChanged={reloadLibrary}
                            onOpenSettings={() => setView({ kind: "settings", part: "library" })}
                            preset={sortPreset}
                            onPresetUsed={() => setSortPreset(null)}
                            askFolder={askBatchFolder}
                            onFolderAsked={() => setAskBatchFolder(false)}
                            onRead={readBook}
                            onOpenBook={openBook}
                            onBookRemoved={(title) => {
                              say(t("book.removed", { title }));
                              reloadLibrary();
                            }}
                          />
                        </Suspense>
                      ) : !lib ? (
                        <Welcome
                          adoption={adoption}
                          phone={!!updates.info?.phone}
                          onLibrary={(view) => {
                            setFirstLook(true);
                            intoLibrary(view);
                          }}
                          onAdopt={(target, columns) => {
                            setFirstLook(true);
                            void startAdopt(target, columns);
                          }}
                        />
                      ) : page.kind === "home" ? (
                        <Suspense fallback={<PageFrame title={t("nav.home")} />}>
                          <HomePage
                            {...{ lib, lines, events, reading, readingBooks, releases, setView, readBook, openBook }}
                            onMenu={(book, at) => void openBookMenu(book, at, false)}
                            empty={bookCount === 0 && !lib.takingIn ? <Beginning said={t("empty.home")} action={beginning} /> : null}
                          />
                        </Suspense>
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
                              empty={<Beginning said={t("empty.series")} action={beginning} />}
                            />
                          )}
                        </WithWords>
                      ) : page.kind === "authors" ? (
                        <WithWords>
                          {(words) => (
                            <AuthorsList
                              lib={lib}
                              lines={lines}
                              events={events}
                              query={words}
                              onOpen={openAuthor}
                              onMenu={(name, at) => void openAuthorMenu(name, at)}
                              scrollRef={scrollRef}
                              empty={<Beginning said={t("empty.authors")} action={beginning} />}
                            />
                          )}
                        </WithWords>
                      ) : page.kind === "tags" ? (
                        <Suspense fallback={<PageFrame title={t("nav.tags")} />}>
                          <WithWords>
                            {(words) => (
                              <TagsPage
                                {...{ lib, lines, events, library, actions, setView, setMenu, scrollRef }}
                                editable={!!editable}
                                query={words}
                                empty={<Beginning said={t("empty.tags")} action={beginning} />}
                              />
                            )}
                          </WithWords>
                        </Suspense>
                      ) : page.kind === "text" ? (
                        <Suspense fallback={<PageFrame title={t("text.title")} />}>
                          <TextPage {...{ lib, lines, events, library, facets, readers }} onOpenBook={openBook} onRead={readBook} />
                        </Suspense>
                      ) : page.kind === "myReading" ? (
                        <Suspense fallback={<PageFrame title={t("readingLife.title")} />}>
                          <MyReading {...{ lib, lines, events }} onOpen={openBook} onMenu={(book, at) => void openBookMenu(book, at, false)} />
                        </Suspense>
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
                        <ShelfBooksPage page={page} leaveTo={leaveTo} startSort={startSort} lib={lib} {...books} />
                      ) : page.kind === "userShelf" && userShelf ? (
                        <UserShelfPage
                          shelf={userShelf}
                          shelves={shelves}
                          readers={readers}
                          view={view}
                          setView={setView}
                          openShelfSearch={openShelfSearch}
                          onMenu={openShelfMenu}
                          onRead={readBook}
                          lib={lib}
                          {...books}
                        />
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
                                onOpenSettings={() => setView({ kind: "settings", part: "sources" })}
                                onOpenSeries={(name) => setView({ kind: "serie", name })}
                                onOpenAssistant={() => setView({ kind: "settings", part: "assistant" })}
                                onOpenBook={(id) => setView({ kind: "book", id, back: page })}
                              />
                            )}
                          </WithWords>
                        </Suspense>
                      ) : (
                        <LibraryPage
                          lib={lib}
                          facets={facets}
                          readers={readers}
                          shelves={shelves}
                          bookCount={bookCount}
                          groupCounts={groupCounts}
                          addBooks={addBooks}
                          canAdd={canAdd}
                          openText={openText}
                          {...books}
                        />
                      )}
                    </ErrorBoundary>
                  </main>
                  {lib && view.kind === "book" ? (
                    <BookLayer
                      // (another person at the window: their marks, not those shown before)
                      key={`${view.id} ${settings?.person ?? ""}`}
                      lib={lib}
                      view={view}
                      covered={!!readingBook}
                      leaveTo={leaveTo}
                      setView={setView}
                      setQuery={setQuery}
                      changeBooks={changeBooks}
                      dropBooks={dropBooks}
                      startSort={startSort}
                      readBook={readBook}
                      shelves={shelves}
                      library={library}
                      readers={readers}
                      send={(ids, to, format) => void actions.send(ids, to, format)}
                      lines={lines}
                      events={events}
                      readAt={(() => {
                        const shown = bookLine.get(view.id);
                        return shown ? reading?.places[readingKey(shown)]?.fraction : undefined;
                      })()}
                      readIn={(() => {
                        const shown = bookLine.get(view.id);
                        return shown ? (askedFormats[readingKey(shown)] ?? reading?.places[readingKey(shown)]?.format) : undefined;
                      })()}
                    />
                  ) : null}
                  {listed && chosenCount && view.kind !== "book" && !readingBook ? (
                    <ChoiceBar library={library} actions={actions} openBookMenu={openBookMenu} shelves={shelves} readers={readers} organize={organize} />
                  ) : null}
                  <SaidNow first={whatIsNew.shown && updates.info ? <WhatIsNewCard version={updates.info.version} onClose={whatIsNew.close} /> : null} />
                  {lib && reading
                    ? keptBooks.map((book) => (
                        <ReadingLayer
                          key={readingKey(book)}
                          book={book}
                          reading={reading}
                          paper={worn?.paper}
                          showTab={showTab}
                          closeTab={closeTab}
                          saveLook={saveLook}
                          saveOwn={saveOwn}
                          savePlace={savePlace}
                          arrived={arrived}
                          lookedAt={lookedAt}
                          bookChanged={bookChanged}
                          readingWide={readingWide}
                          setReadingWide={setReadingWide}
                          shown={!!readingBook && readingKey(readingBook) === readingKey(book)}
                          asked={askedFormats[readingKey(book)]}
                          start={askedStarts[readingKey(book)]}
                        />
                      ))
                    : null}
                </div>
              </div>
              {menu ? <ContextMenu menu={menu} onClose={() => setMenu(null)} /> : null}
              <EditBooks actions={actions} />
              <MergeBooks lib={lib} actions={actions} />
              {palette && lib ? (
                // (the palette's file, read ahead once the library is shown: see `readAhead`)
                <Suspense fallback={null}>
                  <Palette
                    library={library}
                    bookShown={view.kind === "book"}
                    setView={setView}
                    addBooks={canAdd ? () => void addBooks() : null}
                    searchRef={searchRef}
                    travel={travel}
                    rescan={() => void rescan()}
                    startWatch={(force) => void startWatch(force)}
                    openBatchFolder={() => {
                      setAskBatchFolder(true);
                      setView({ kind: "sort" });
                    }}
                    openText={() => openText()}
                    shelves={shelves.list}
                    onBook={openBook}
                    onAuthor={openAuthor}
                    onClose={() => setPalette(null)}
                    books={palette.books}
                    onPage={view.kind === "book" && (!readingBook || readingBook.id === view.id)}
                    reading={!!readingBook}
                    bookItems={bookItems}
                    readers={readers}
                    showShortcuts={() => setShortcuts(true)}
                    theme={theme}
                    onTheme={chooseTheme}
                  />
                </Suspense>
              ) : null}
              {shortcuts ? (
                <Suspense fallback={null}>
                  <ShortcutsDialog onClose={() => setShortcuts(false)} />
                </Suspense>
              ) : null}
            </div>
            <Confirming />
            <Trial settings={settings} onSettings={setSettings} />
          </BuyContext.Provider>
        </ReaderDots.Provider>
      </DesignContext.Provider>
    </TypedContext.Provider>
  );
}

export default App;
