// The Library page, and the pages that show books as it does: its head (how many books; on one
// line, wall or table, the order, "Group by" (in a "⋯" when the line is too narrow for it),
// "Filters", "Add books…"), the wall of covers (grouped or not) or the table, a shelf's page (an
// author's or a cycle's books, a shelf the user made), and
// the bar of the books chosen. What they show is held by `useLibraryPage.ts`; which page is drawn is `App.tsx`'s routing.

import { Fragment, Suspense, lazy, useContext, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import { asking, asksIndexOnly, filterCount, type Facets, type Shelf, type Shelves } from "../finding";
import type { TFunction } from "i18next";
import { columnOfField, fieldOfColumn, useFields } from "../ownFields";
import { GROUPINGS, type BuiltInOrder, type Grouped, type Grouping, type Order } from "../questions";
import { OVER, useDismiss } from "../popover";
import type { Lines } from "../lines";
import type { BookListProps, Point } from "../bookList";
import { TypedContext } from "../typed";
import { say } from "../messages";
import { NOTHING } from "../selection";
import type { useBookActions } from "../bookActions";
import { dotStyle, readerColor, readerLabel, readerLetters, type KnownReader } from "../readers";
import type { LibraryPageState } from "../useLibraryPage";
import type { View } from "../view";
import { ActiveFilters, Corrections, FilterPanel } from "./FindControls";
import { BookShelves, KeepSearch, ShelfPage } from "./Shelves";
import { SelectionBar } from "./SelectionBar";
import { BareCase, CoverGrid, EmptyWall } from "./CoverGrid";

import { BookTable } from "./BookTable";
import { OpeningLine } from "./UnderWay";
import { AlsoInText, GroupedWall, WithWords } from "./Pages";
import { Beginning } from "./Beginning";
import { editBooks } from "../editBooks";
import { headLayout, type HeadLayout } from "../headLine";
import { asksField, useTextState, worthAsking } from "../textSearch";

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

/** The orders the menu offers, the same for the wall and the table: the wall's four, then a series' and a rating's; the library's own fields come after them. */
const ORDER_CHOICES: Order[] = ["added", "title", "author", "published", "series", "rating", "finished"];

const ORDER_LABELS: Record<Exclude<BuiltInOrder, "reading">, string> = {
  added: "library.sort.added",
  title: "library.sort.title",
  author: "library.sort.author",
  published: "library.sort.pubdate",
  series: "sort.fields.series",
  rating: "book.rating",
  cycle: "sort.fields.cycle",
  seriesIndex: "table.seriesNumber",
  cycleIndex: "table.cycleNumber",
  languages: "sort.fields.languages",
  tags: "sort.fields.tags",
  formats: "table.formats",
  finished: "readingLife.sortFinished",
};
/** An order's name, as the menu and the table say it: a field's, as the user named it. */
export function orderName(t: TFunction, order: Order): string {
  return fieldOfColumn(order)?.name ?? t(ORDER_LABELS[order as Exclude<BuiltInOrder, "reading">] ?? ORDER_LABELS.added);
}

/**
 * How each order's two ways are said (the newest first for a date, the highest for a number, A to
 * Z for a name), and which is its usual one, offered first: the newest added, the oldest
 * published, the best rated, A to Z. A field of the library's goes by its kind.
 */
export function waysOf(order: Order): { down: string; up: string; usualDown: boolean } {
  const kind = fieldOfColumn(order)?.kind;
  if (kind === "date") return { down: "library.way.newest", up: "library.way.oldest", usualDown: true };
  if (kind === "yesNo") return { down: "fields.yesFirst", up: "fields.noFirst", usualDown: true };
  if (kind === "number") return { down: "fields.highest", up: "fields.lowest", usualDown: true };
  if (order === "added" || order === "published" || order === "finished") return { down: "library.way.newest", up: "library.way.oldest", usualDown: order !== "published" };
  if (order === "rating") return { down: "library.way.highest", up: "library.way.lowest", usualDown: true };
  return { down: "library.way.za", up: "library.way.az", usualDown: false };
}

/**
 * A button of the head that opens a short menu of choices, each ticked when it is the one in
 * use; a choice made closes it. Arrows go from one choice to the next.
 */
function HeadMenu({ name, shown, pressed, fold, children }: { name: string; shown: ReactNode; pressed?: boolean; fold?: "away" | "more"; children: (close: () => void) => ReactNode }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), box);
  // the keyboard goes into the menu opened, on the choice in use; back on its button once closed
  // (unless a click elsewhere took it there)
  useEffect(() => {
    if (!open) return;
    const menu = box.current?.querySelector<HTMLElement>('[role="menu"]');
    (menu?.querySelector<HTMLElement>('[aria-checked="true"]') ?? menu?.querySelector<HTMLElement>('[role^="menuitem"]'))?.focus({ preventScroll: true });
    const button = box.current?.querySelector<HTMLElement>("button[aria-haspopup]");
    return () => {
      const now = document.activeElement;
      if (!now || now === document.body || !now.isConnected) button?.focus({ preventScroll: true });
    };
  }, [open]);
  const arrows = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const items = [...e.currentTarget.querySelectorAll<HTMLElement>('[role^="menuitem"]')];
    const at = items.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    items[(at + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
  };
  return (
    <div className="chips head-menu-box" ref={box} data-fold={fold}>
      <button type="button" className="chip" aria-label={name} aria-pressed={pressed} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        {shown}
        {fold === "more" ? null : <span aria-hidden="true">▾</span>}
      </button>
      {open ? (
        // eslint-disable-next-line jsx-a11y/interactive-supports-focus -- its items take the keyboard, the menu itself does not
        <div className="shelf-menu head-menu" {...OVER} role="menu" aria-label={name} onKeyDown={arrows}>
          {children(() => setOpen(false))}
        </div>
      ) : null}
    </div>
  );
}

/** One choice of a `HeadMenu`. */
function MenuChoice({ checked, label, onChoose }: { checked: boolean; label: string; onChoose: () => void }) {
  return (
    <button type="button" role="menuitemradio" aria-checked={checked} className="shelf-menu-item" onClick={onChoose}>
      <span>{label}</span>
      {checked ? <span aria-hidden="true">✓</span> : null}
    </button>
  );
}

/**
 * The order of a list of books, one menu for the wall and the table: each order, then its two
 * ways; in the library, "relevance" too while words are typed.
 */
function OrderMenu({ library: { relevance, sort, setOrder, setByRelevance }, withRelevance }: { library: LibraryPageState; withRelevance: boolean }) {
  const { t } = useTranslation();
  const typed = useContext(TypedContext);
  const byRelevance = withRelevance && relevance;
  const current = sort.order === "reading" ? "added" : sort.order;
  const ways = waysOf(current);
  const way = sort.descending ? ways.down : ways.up;
  const own: Order[] = useFields().map(columnOfField);
  const choices = ORDER_CHOICES.includes(current) || own.includes(current) ? ORDER_CHOICES : [...ORDER_CHOICES, current];
  const shown = byRelevance ? t("library.sort.relevance") : orderName(t, current);
  // an order chosen over words: asked in that order, not by relevance (whether or not the last
  // answer was ranked: a plain search's was not, the next may be)
  const ordered = (next: { order: Order; descending: boolean }) => {
    setOrder(next);
    if (withRelevance || typed.get().trim()) setByRelevance(false);
  };
  return (
    <HeadMenu
      name={byRelevance ? t("library.sortByShown", { shown }) : t("library.sortByShownWay", { shown, way: t(way) })}
      shown={
        byRelevance ? (
          shown
        ) : (
          <>
            {shown} <span aria-hidden="true">{sort.descending ? "↓" : "↑"}</span>
          </>
        )
      }
    >
      {(close) => (
        <>
          {withRelevance ? (
            <MenuChoice
              checked={byRelevance}
              label={t("library.sort.relevance")}
              onChoose={() => {
                setByRelevance(true);
                close();
              }}
            />
          ) : null}
          {[choices, own].map((some, at) =>
            some.length ? (
              <Fragment key={at}>
                {at ? <hr /> : null}
                {some.map((order) => (
                  <MenuChoice
                    key={order}
                    checked={!byRelevance && current === order}
                    label={orderName(t, order)}
                    onChoose={() => {
                      // (another order, in its usual way: the newest first, A to Z)
                      ordered({ order, descending: current === order ? sort.descending : waysOf(order).usualDown });
                      close();
                    }}
                  />
                ))}
              </Fragment>
            ) : null,
          )}
          {byRelevance ? null : (
            <>
              <hr />
              {(ways.usualDown ? [true, false] : [false, true]).map((descending) => (
                <MenuChoice
                  key={String(descending)}
                  checked={sort.descending === descending}
                  label={t(descending ? ways.down : ways.up)}
                  onChoose={() => {
                    ordered({ order: current, descending });
                    close();
                  }}
                />
              ))}
            </>
          )}
        </>
      )}
    </HeadMenu>
  );
}

/** How a grouping is named in the menu. */
export const GROUP_LABELS: Record<Grouping, string> = {
  series: "sort.fields.series",
  author: "library.sort.author",
  tag: "library.group.tag",
  year: "library.group.year",
};

/**
 * "Group by": the wall grouped by series, author, tag or year, or not grouped. When the head is
 * too narrow for it (`useFolded`), the same choices in a "⋯", pressed while the wall is grouped.
 */
function GroupMenu({ library: { groupBy, setGroupBy }, folded = false }: { library: LibraryPageState; folded?: boolean }) {
  const { t } = useTranslation();
  const shown = groupBy ? t("library.groupByShown", { shown: t(GROUP_LABELS[groupBy]) }) : t("library.groupBy");
  return (
    <HeadMenu name={folded ? `${t("selection.more")}: ${shown}` : shown} shown={folded ? "⋯" : shown} pressed={folded ? !!groupBy : undefined} fold={folded ? "more" : "away"}>
      {(close) => (
        <div role="group" aria-label={t("library.groupBy")}>
          {folded ? <h3 aria-hidden="true">{t("library.groupBy")}</h3> : null}
          {[null, ...GROUPINGS].map((by) => (
            <MenuChoice
              key={by ?? "none"}
              checked={groupBy === by}
              label={by ? t(GROUP_LABELS[by]) : t("library.group.off")}
              onChoose={() => {
                setGroupBy(by);
                close();
              }}
            />
          ))}
        </div>
      )}
    </HeadMenu>
  );
}

/**
 * How the head's controls are drawn (`headLine.ts`): on one line (`one-line`, as wide as the head
 * at most); "Group by" folds into a "⋯" when the line overflows, and comes back when the line with
 * it, as wide as it was last seen, fits in the head again; when even the line folded is too long,
 * on two rows (`data-wrap`). Measured again when the window, the language, the text's size or what
 * a control says changes size.
 */
function useHeadLayout(head: RefObject<HTMLElement | null>, actions: RefObject<HTMLElement | null>, shown: boolean): HeadLayout {
  const [layout, setLayout] = useState<HeadLayout>({ folded: false, wrapped: false });
  // how wide "Group by" was when last seen whole
  const wide = useRef(0);
  useLayoutEffect(() => {
    const box = actions.current;
    const room = head.current;
    if (!box || !room) return;
    const measure = () => {
      const items = [...box.children].filter((item): item is HTMLElement => item instanceof HTMLElement);
      const at = items.findIndex((item) => item.dataset.fold !== undefined);
      const fold = at < 0 ? null : (items[at].dataset.fold as "away" | "more");
      if (fold === "away") wide.current = items[at].offsetWidth;
      const style = getComputedStyle(room);
      const next = headLayout({
        overflows: box.scrollWidth > box.clientWidth + 1,
        wrapped: box.dataset.wrap !== undefined,
        widths: items.map((item) => item.offsetWidth),
        gap: parseFloat(getComputedStyle(box).columnGap) || 0,
        room: room.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0),
        group: fold ? { at, fold } : null,
        wide: wide.current,
      });
      setLayout((was) => (was.folded === next.folded && was.wrapped === next.wrapped ? was : next));
    };
    measure();
    const sizes = new ResizeObserver(measure);
    sizes.observe(room);
    for (const item of box.children) sizes.observe(item);
    return () => sizes.disconnect();
  }, [head, actions, shown, layout.folded, layout.wrapped]);
  return layout;
}

/** The wall (grouped, when its answer is) or the table, for books there are. */
function WallOrTable({ ids, grouped, awaited, library, lib, lines, listProps, scrollRef }: Books & { ids: readonly number[]; grouped?: Grouped | null; awaited?: boolean }) {
  if (library.asTable) return <BookTable ids={ids} lines={lines} sort={library.tableSort} onSort={library.setTableSort} scrollRef={scrollRef} {...listProps} awaited={awaited} />;
  if (grouped && library.groupBy)
    return (
      <Suspense fallback={<EmptyWall />}>
        <GroupedWall key={library.groupBy} lib={lib} grouped={grouped} by={library.groupBy} lines={lines} scrollRef={scrollRef} {...listProps} awaited={awaited} />
      </Suspense>
    );
  return <CoverGrid lib={lib} ids={ids} lines={lines} scrollRef={scrollRef} {...listProps} awaited={awaited} />;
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
  /** Opens "In the text" on these words. */
  openText: (words: string) => void;
}

/** The Library page: its head, then the wall or the table of the books the question answers. */
export function LibraryPage({ library, lib, loading, facets, readers, shelves, bookCount, groupCounts, addBooks, canAdd, openText, ...books }: LibraryProps) {
  const { t } = useTranslation();
  const { asTable, answer, query, filters, setFilters, shownIds, languageGroups, fromShelf } = library;
  const head = useRef<HTMLElement>(null);
  const actions = useRef<HTMLDivElement>(null);
  const { folded, wrapped } = useHeadLayout(head, actions, !loading && !!lib);
  // the words typed looked for in the books' text too, while its index is ready
  const inText = useTextState().index?.state === "ready" && worthAsking(query) && !asksField(query);
  // an empty library says what comes there, with its button "Add books…" (not twice on the page)
  const bare = bookCount === 0 && !!lib && !lib.takingIn;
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
            <OrderMenu library={library} withRelevance={false} />
            {asTable ? null : <GroupMenu library={library} />}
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
      <header className="page-head" ref={head}>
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
          {/* (its line is kept from the words typed on: the wall does not move when the answer comes) */}
          {inText ? (
            <p className="also-in-text small">
              {answer.pending ? null : (
                <Suspense fallback={null}>
                  <AlsoInText query={query.trim()} filters={filters} onOpen={openText} />
                </Suspense>
              )}
            </p>
          ) : null}
          <Corrections corrected={answer.corrected} />
          {answer.plain && asksIndexOnly(query, filters) ? <p className="muted small">{t("search.indexOnly")}</p> : null}
          <ActiveFilters filters={filters} onChange={setFilters} readers={readers} />
          {readers.length && !query ? (
            <p className="muted small reader-legend" title={t("reader.dotsHint")}>
              {readers.map((r) => (
                <span key={r.key}>
                  <span className="reader-dot reader-dot-initial" style={dotStyle(readerColor(readers, r.key))} aria-hidden="true">
                    {readerLetters(readers).get(r.key)}
                  </span>{" "}
                  <bdi>{readerLabel(r)}</bdi>
                </span>
              ))}
            </p>
          ) : null}
        </div>
        <div className="head-actions one-line" ref={actions} data-wrap={wrapped || undefined}>
          <ViewChips library={library} />
          <OrderMenu library={library} withRelevance={answer.ranked && !asTable} />
          {asTable ? null : <GroupMenu library={library} folded={folded} />}
          <FilterPanel
            facets={facets}
            filters={filters}
            onChange={setFilters}
            readers={readers}
            organizable
            languages={languageGroups}
            foot={
              // (the words typed now, not those of the last answer: what a shelf would keep)
              <WithWords>
                {(words) => <KeepSearch shelves={shelves} search={asking(words, filters) ? { query: words, filters } : null} from={shelves.list.find((s) => s.id === fromShelf) ?? null} />}
              </WithWords>
            }
          />
          {bare ? null : (
            <button type="button" className="primary" onClick={() => addBooks()} disabled={!canAdd}>
              {t("add.button")}
            </button>
          )}
        </div>
      </header>
      {!shownIds ? (
        // (the library's first answer, a few milliseconds away)
        asTable ? null : (
          <EmptyWall />
        )
      ) : shownIds.length ? (
        <WallOrTable ids={shownIds} grouped={answer.grouped} awaited={answer.pending} library={library} lib={lib} {...books} />
      ) : (
        <>
          {bare ? <Beginning said={t("empty.library")} action={{ label: t("add.button"), run: () => addBooks(), disabled: !canAdd }} /> : <p className="muted">{t("library.noMatch")}</p>}
          {asTable ? null : <BareCase />}
        </>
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
      {!shelfIds ? null : shelfIds.length ? (
        <WallOrTable ids={shelfIds} {...books} />
      ) : (
        <>
          <p className="muted">{t("library.noMatch")}</p>
          {books.library.asTable ? null : <BareCase />}
        </>
      )}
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
  /** Opens a book in the reader. */
  onRead: (book: Book) => void;
}

// ("To read", the one shelf whose order is made by hand: read ahead with the pages, see `readAhead`)
export const loadToReadList = () => import("./ToReadList");
const ToReadList = lazy(() => loadToReadList().then((m) => ({ default: m.ToReadList })));

/** A shelf the user made, by hand or as a search kept. */
export function UserShelfPage({ shelf, shelves, readers, view, setView, openShelfSearch, onMenu, onRead, ...books }: UserShelfProps) {
  const { t } = useTranslation();
  const { library } = books;
  const { renameShelf, setRenameShelf, userShelfIds } = library;
  const toRead = shelf.kind === "toRead";
  return (
    <ShelfPage
      shelf={shelf}
      shelves={shelves}
      readers={readers}
      count={toRead ? shelf.books.length : (userShelfIds?.length ?? shelf.books.length)}
      controls={
        toRead ? null : (
          <>
            <ViewChips library={library} />
            <OrderMenu library={library} withRelevance={false} />
          </>
        )
      }
      empty={toRead ? t("readingLife.toReadEmpty") : undefined}
      onBack={() => setView({ kind: "shelves" })}
      onOpenSearch={() => openShelfSearch(shelf)}
      renaming={renameShelf?.id === shelf.id && renameShelf.view === view}
      onRenaming={(on) => setRenameShelf(on ? { id: shelf.id, view } : null)}
      onMenu={onMenu}
      bare={library.asTable || toRead ? null : <BareCase />}
      onRemoved={(name) => {
        say(t("shelves.removed", { name }));
        setView({ kind: "shelves" });
      }}
    >
      {toRead ? (
        <Suspense fallback={null}>
          <ToReadList shelf={shelf} shelves={shelves} lib={books.lib} lines={books.lines} onOpen={books.listProps.onOpen} onRead={onRead} onMenu={books.listProps.onMenu} />
        </Suspense>
      ) : !userShelfIds ? null : (
        <WallOrTable ids={userShelfIds} {...books} />
      )}
    </ShelfPage>
  );
}

interface ChoiceProps {
  library: LibraryPageState;
  actions: ReturnType<typeof useBookActions>;
  openBookMenu: (book: Book, at: Point) => void;
  shelves: Shelves;
  readers: readonly KnownReader[];
  /** Asks the sources about the books chosen: "To organize" opens on their batch. */
  organize: (books: Book[]) => void;
}

/** The books chosen on a wall or in a table: what is done to all of them at once. */
export function ChoiceBar({ library: { chosenCount, chosenBooks, editable, selection, setSelection }, actions, openBookMenu, shelves, readers, organize }: ChoiceProps) {
  return (
    <SelectionBar
      count={chosenCount}
      busy={actions.busy}
      onRead={(read) => void chosenBooks().then((books) => actions.setRead(books, read))}
      onEdit={() => void chosenBooks().then(editBooks)}
      onOrganize={editable ? () => void chosenBooks().then((books) => books.length && organize(books)) : undefined}
      onRemove={() => void chosenBooks().then((books) => actions.remove(books))}
      readers={readers}
      onSend={(to) =>
        void chosenBooks().then((books) =>
          actions.send(
            books.map((b) => b.id),
            to,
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
