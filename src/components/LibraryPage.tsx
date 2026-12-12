// The Library page, and the pages that show books as it does: its head (how many books, the order,
// the filters, the shelf a search makes, "Add books…"), the wall of covers or the table, a
// shelf's page (an author's or a cycle's books, a shelf the user made), and the bar of the books
// chosen. What they show is held by `useLibraryPage.ts`; which page is drawn is `App.tsx`'s routing.

import { useContext, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import { SORT_KEYS } from "../library";
import { asking, asksIndexOnly, filterCount, tidy, type Facets, type Shelf, type Shelves } from "../finding";
import type { Lines } from "../lines";
import type { BookListProps, Point } from "../bookList";
import { TypedContext } from "../typed";
import { say } from "../messages";
import { NOTHING } from "../selection";
import type { useBookActions } from "../bookActions";
import { readerColor, readerInitial, readerLabel, type KnownReader } from "../readers";
import type { LibraryPageState } from "../useLibraryPage";
import type { View } from "../view";
import { LanguageFilter } from "./LanguageFilter";
import { ActiveFilters, Corrections, FilterPanel } from "./FindControls";
import { BookShelves, ShelfMenu, ShelfPage } from "./Shelves";
import { SelectionBar } from "./SelectionBar";
import { CoverGrid, EmptyWall } from "./CoverGrid";
import { BookTable } from "./BookTable";
import { OpeningLine } from "./UnderWay";
import { WithWords } from "./Pages";
import { editBooks } from "../editBooks";

/** What the lists of books take to let books be chosen and their menu opened. */
export type ListProps = Omit<BookListProps, "awaited">;

/** What every page of books is given. */
interface Books {
  library: LibraryPageState;
  lib: LibraryView;
  lines: Lines;
  listProps: ListProps;
  scrollRef: RefObject<HTMLElement | null>;
}

/** Wall of covers or table: the same choice on every list of books. */
function ViewChips({ library: { asTable, showAs } }: { library: LibraryPageState }) {
  const { t } = useTranslation();
  return (
    <div className="chips" role="radiogroup" aria-label={t("library.viewLabel")}>
      <button type="button" role="radio" className="chip" aria-checked={!asTable} onClick={() => showAs(false)}>
        {t("library.viewWall")}
      </button>
      <button type="button" role="radio" className="chip" aria-checked={asTable} onClick={() => showAs(true)}>
        {t("library.viewTable")}
      </button>
    </div>
  );
}

/** The order of a list of books; in the library, "relevance" too while words are typed. */
function SortChips({ library: { relevance, sort, setSort, setByRelevance }, withRelevance }: { library: LibraryPageState; withRelevance: boolean }) {
  const { t } = useTranslation();
  const typed = useContext(TypedContext);
  return (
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
}

/** The wall or the table, for books there are. */
function WallOrTable({ ids, awaited, library, lib, lines, listProps, scrollRef }: Books & { ids: readonly number[]; awaited?: boolean }) {
  return library.asTable ? (
    <BookTable ids={ids} lines={lines} sort={library.tableSort} onSort={library.setTableSort} scrollRef={scrollRef} {...listProps} awaited={awaited} />
  ) : (
    <CoverGrid lib={lib} ids={ids} lines={lines} scrollRef={scrollRef} {...listProps} awaited={awaited} />
  );
}

interface LibraryProps extends Omit<Books, "lib"> {
  /** Null while the library opens (`loading`). */
  lib: LibraryView | null;
  /** The library awaited: the page's head and its wall, empty, where the books will come. */
  loading?: boolean;
  facets: Facets | null;
  readers: KnownReader[];
  shelves: Shelves;
  /** How many books the library has. */
  bookCount: number;
  groupCounts: { series: number | null; authors: number | null };
  addBooks: () => void;
  canAdd: boolean;
}

/** The Library page: its head, then the wall or the table of the books the question answers. */
export function LibraryPage({ library, lib, loading, facets, readers, shelves, bookCount, groupCounts, addBooks, canAdd, ...books }: LibraryProps) {
  const { t } = useTranslation();
  const { asTable, answer, query, filters, setFilters, shownIds, languageGroups, fromShelf } = library;
  if (loading || !lib)
    return (
      <>
        <header className="page-head" aria-busy="true">
          <div>
            <h1>{t("library.title")}</h1>
            <OpeningLine />
          </div>
          <div className="head-actions">
            <ViewChips library={library} />
            {asTable ? null : <SortChips library={library} withRelevance={false} />}
            <button type="button" className="primary" disabled>
              {t("add.button")}
            </button>
          </div>
        </header>
        {asTable ? null : <EmptyWall />}
      </>
    );
  return (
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
                  : [t("count.books", { count: bookCount }), t("count.authors", { count: groupCounts.authors ?? 0 }), t("count.series", { count: groupCounts.series ?? 0 })].join(" · ")}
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
          <ViewChips library={library} />
          {asTable ? null : <SortChips library={library} withRelevance={answer.ranked} />}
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
            <LanguageFilter counts={languageGroups} value={filters.languages?.[0] ?? null} onChange={(code) => setFilters((current) => tidy({ ...current, languages: code ? [code] : undefined }))} />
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
      ) : shownIds.length ? (
        <WallOrTable ids={shownIds} awaited={answer.pending} library={library} lib={lib} {...books} />
      ) : (
        <p className="muted">{bookCount === 0 ? t("add.emptyLibrary") : t("library.noMatch")}</p>
      )}
    </>
  );
}

interface ShelfBooksProps extends Books {
  page: Extract<View, { kind: "shelf" }>;
  /** Leaves for the page this one was opened from. */
  leaveTo: (target: View) => void;
  /** "Organize these books". */
  startSort: (ids: number[], name: string) => void;
}

/** The books of one author (in reading order), or of one cycle that belongs to no series. */
export function ShelfBooksPage({ page, leaveTo, startSort, ...books }: ShelfBooksProps) {
  const { t, i18n } = useTranslation();
  const { shelfIds, shelfName } = books.library;
  return (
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
          <ViewChips library={books.library} />
          {shelfIds?.length ? (
            <button type="button" className="secondary" onClick={() => startSort([...shelfIds], shelfName)}>
              {t("collect.theseBooks")}
            </button>
          ) : null}
        </div>
      </header>
      {!shelfIds ? null : shelfIds.length ? <WallOrTable ids={shelfIds} {...books} /> : <p className="muted">{t("library.noMatch")}</p>}
    </>
  );
}

interface UserShelfProps extends Books {
  shelf: Shelf;
  shelves: Shelves;
  readers: KnownReader[];
  /** The view shown: a shelf is renamed on the page it was asked from. */
  view: View;
  setView: (view: View) => void;
  openShelfSearch: (shelf: Shelf) => void;
  onMenu: (shelf: Shelf, at: Point) => void;
}

/** A shelf the user made, by hand or as a search kept. */
export function UserShelfPage({ shelf, shelves, readers, view, setView, openShelfSearch, onMenu, ...books }: UserShelfProps) {
  const { t } = useTranslation();
  const { library } = books;
  const { renameShelf, setRenameShelf, userShelfIds, asTable } = library;
  return (
    <ShelfPage
      shelf={shelf}
      shelves={shelves}
      readers={readers}
      count={userShelfIds?.length ?? shelf.books.length}
      controls={
        <>
          <ViewChips library={library} />
          {asTable ? null : <SortChips library={library} withRelevance={false} />}
        </>
      }
      onBack={() => setView({ kind: "shelves" })}
      onOpenSearch={() => openShelfSearch(shelf)}
      renaming={renameShelf?.id === shelf.id && renameShelf.view === view}
      onRenaming={(on) => setRenameShelf(on ? { id: shelf.id, view } : null)}
      onMenu={onMenu}
      onRemoved={(name) => {
        say(t("shelves.removed", { name }));
        setView({ kind: "shelves" });
      }}
    >
      {!userShelfIds ? null : <WallOrTable ids={userShelfIds} {...books} />}
    </ShelfPage>
  );
}

interface ChoiceProps {
  library: LibraryPageState;
  actions: ReturnType<typeof useBookActions>;
  openBookMenu: (book: Book, at: Point) => void;
  shelves: Shelves;
}

/** The books chosen on a wall or in a table: what is done to all of them at once. */
export function ChoiceBar({ library: { chosenCount, chosenBooks, editable, selection, setSelection }, actions, openBookMenu, shelves }: ChoiceProps) {
  return (
    <SelectionBar
      count={chosenCount}
      busy={actions.busy}
      onRead={(read) => void chosenBooks().then((books) => actions.setRead(books, read))}
      onEdit={() => void chosenBooks().then(editBooks)}
      onRemove={() => void chosenBooks().then((books) => actions.remove(books))}
      onSend={(reader) =>
        void chosenBooks().then((books) =>
          actions.send(
            books.map((b) => b.id),
            reader,
          ),
        )
      }
      onStop={actions.stop}
      shelves={editable ? <BookShelves shelves={shelves} books={[...selection.ids]} up /> : undefined}
      onMore={(at) => {
        void chosenBooks().then((books) => books[0] && openBookMenu(books[0], at));
      }}
      onClear={() => setSelection(NOTHING)}
    />
  );
}
