// The Library page, and the pages that show books as it does: its head (its title and "Add
// books…"; wall or table, the order, "Group by" and "Filters", beside them or under them, folded in
// a "⋯" where they have no room; how many books), the wall of covers (grouped or not) or the table, a shelf's page (an
// author's or a cycle's books, a shelf the user made), and
// the bar of the books chosen. What they show is held by `useLibraryPage.ts`; which page is drawn is `App.tsx`'s routing.

import { Fragment, Suspense, lazy, useContext, useEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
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
import { useHeadLayout } from "../useHeadLayout";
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

/**
 * Words that keep the room of the widest thing said in their place, `or` (the bold of the one
 * chosen, the other thing a button may say): what stands beside them does not move as they change.
 */
function SameWidth({ or, children }: { or: string; children: ReactNode }) {
  return (
    <span className="same-width" data-or={or}>
      <span>{children}</span>
    </span>
  );
}

/** Wall of covers or table: the same choice on every list of books. */
function ViewChips({ library: { asTable, showAs } }: { library: LibraryPageState }) {
  const { t } = useTranslation();
  return (
    <div className="chips" role="radiogroup" aria-label={t("library.viewLabel")} data-part="view">
      <button type="button" role="radio" className="chip" aria-checked={!asTable} onClick={() => showAs(false)}>
        <SameWidth or={t("library.viewWall")}>{t("library.viewWall")}</SameWidth>
      </button>
      <button type="button" role="radio" className="chip" aria-checked={asTable} onClick={() => showAs(true)}>
        <SameWidth or={t("library.viewTable")}>{t("library.viewTable")}</SameWidth>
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
interface HeadMenuProps {
  name: string;
  shown: ReactNode;
  pressed?: boolean;
  /** Which part of the head it is (`useHeadLayout.ts`): "more" is the "⋯". */
  part: "order" | "group" | "more";
  /** Nothing to choose there now: why, under the pointer. */
  off?: string;
  children: (close: () => void) => ReactNode;
}
function HeadMenu({ name, shown, pressed, part, off, children }: HeadMenuProps) {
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
    <div className="chips head-menu-box" ref={box} data-part={part}>
      <button type="button" className="chip" aria-label={name} aria-pressed={pressed} aria-haspopup="menu" aria-expanded={open} disabled={!!off} title={off} onClick={() => setOpen((o) => !o)}>
        {shown}
        {part === "more" ? null : <span aria-hidden="true">▾</span>}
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
function MenuChoice({ checked, label, disabled, onChoose }: { checked: boolean; label: string; disabled?: boolean; onChoose: () => void }) {
  return (
    <button type="button" role="menuitemradio" aria-checked={checked} disabled={disabled} className="shelf-menu-item" onClick={onChoose}>
      <span>{label}</span>
      {checked ? <span aria-hidden="true">✓</span> : null}
    </button>
  );
}

interface OrderProps {
  library: LibraryPageState;
  /** In the library, "relevance" too while words are typed. */
  withRelevance: boolean;
}

/** The order in use, and how it is said. */
function useOrderSaid({ library: { relevance, sort }, withRelevance }: OrderProps) {
  const { t } = useTranslation();
  const byRelevance = withRelevance && relevance;
  const current = sort.order === "reading" ? "added" : sort.order;
  const ways = waysOf(current);
  const shown = byRelevance ? t("library.sort.relevance") : orderName(t, current);
  const name = byRelevance ? t("library.sortByShown", { shown }) : t("library.sortByShownWay", { shown, way: t(sort.descending ? ways.down : ways.up) });
  return { byRelevance, current, ways, shown, name, arrow: sort.descending ? "↓" : "↑" };
}

/** The orders to choose from: each order, then its two ways. */
function OrderChoices({ library, withRelevance, close }: OrderProps & { close: () => void }) {
  const { sort, setOrder, setByRelevance } = library;
  const { t } = useTranslation();
  const typed = useContext(TypedContext);
  const { byRelevance, current, ways } = useOrderSaid({ library, withRelevance });
  const own: Order[] = useFields().map(columnOfField);
  const choices = ORDER_CHOICES.includes(current) || own.includes(current) ? ORDER_CHOICES : [...ORDER_CHOICES, current];
  // an order chosen over words: asked in that order, not by relevance (whether or not the last
  // answer was ranked: a plain search's was not, the next may be)
  const ordered = (next: { order: Order; descending: boolean }) => {
    setOrder(next);
    if (withRelevance || typed.get().trim()) setByRelevance(false);
  };
  return (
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
  );
}

/** The order of a list of books, one menu for the wall and the table. */
function OrderMenu(props: OrderProps) {
  const { t } = useTranslation();
  const { byRelevance, current, shown, name, arrow } = useOrderSaid(props);
  return (
    <HeadMenu
      name={name}
      part="order"
      shown={
        // (as wide by relevance as by the order it takes the place of: a search moves nothing)
        <SameWidth or={byRelevance ? `${orderName(t, current)} ${arrow}` : t("library.sort.relevance")}>
          {shown}
          {byRelevance ? null : <span aria-hidden="true"> {arrow}</span>}
        </SameWidth>
      }
    >
      {(close) => <OrderChoices {...props} close={close} />}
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

/** The ways of grouping to choose from; none can be chosen for the table, which is never grouped. */
function GroupChoices({ library: { asTable, groupBy, setGroupBy }, close }: { library: LibraryPageState; close: () => void }) {
  const { t } = useTranslation();
  return (
    <div role="group" aria-label={t("library.groupBy")} title={asTable ? t("library.groupOff") : undefined}>
      {[null, ...GROUPINGS].map((by) => (
        <MenuChoice
          key={by ?? "none"}
          checked={groupBy === by}
          disabled={asTable}
          label={by ? t(GROUP_LABELS[by]) : t("library.group.off")}
          onChoose={() => {
            setGroupBy(by);
            close();
          }}
        />
      ))}
    </div>
  );
}

/** What "Group by" says. */
function useGroupSaid(groupBy: Grouping | null) {
  const { t } = useTranslation();
  return groupBy ? t("library.groupByShown", { shown: t(GROUP_LABELS[groupBy]) }) : t("library.groupBy");
}

/** "Group by": the wall grouped by series, author, tag or year, or not grouped. There with the table too, off: what stands beside it does not move from one view to the other. */
function GroupMenu({ library }: { library: LibraryPageState }) {
  const { t } = useTranslation();
  const shown = useGroupSaid(library.groupBy);
  return (
    <HeadMenu name={shown} shown={shown} part="group" off={library.asTable ? t("library.groupOff") : undefined}>
      {(close) => <GroupChoices library={library} close={close} />}
    </HeadMenu>
  );
}

/** The covers or the table, as the "⋯" has it where the head has no room for the two buttons. */
function ViewChoices({ library: { asTable, showAs }, close }: { library: LibraryPageState; close: () => void }) {
  const { t } = useTranslation();
  return (
    <div role="group" aria-label={t("library.viewLabel")}>
      {[false, true].map((table) => (
        <MenuChoice
          key={String(table)}
          checked={asTable === table}
          label={t(table ? "library.viewTable" : "library.viewWall")}
          onChoose={() => {
            showAs(table);
            close();
          }}
        />
      ))}
    </div>
  );
}

/** The "⋯" of a head without the room for all its controls: "Group by", the order when `withOrder`, the view when `withView`. Pressed while the wall is grouped. */
function MoreMenu({ library, withView, withOrder, withRelevance }: OrderProps & { withView: boolean; withOrder: boolean }) {
  const { t } = useTranslation();
  const { asTable, groupBy } = library;
  const group = useGroupSaid(groupBy);
  const order = useOrderSaid({ library, withRelevance });
  return (
    <HeadMenu
      name={`${t("selection.more")}: ${withView ? `${t("library.viewLabel")}, ` : ""}${withOrder ? `${order.name}, ` : ""}${group}`}
      shown="⋯"
      pressed={!!groupBy && !asTable}
      part="more"
      off={asTable && !withOrder ? t("library.groupOff") : undefined}
    >
      {(close) => (
        <>
          {withView ? (
            <>
              <h3 aria-hidden="true">{t("library.viewLabel")}</h3>
              <ViewChoices library={library} close={close} />
              <hr />
            </>
          ) : null}
          {withOrder ? (
            <>
              <OrderChoices library={library} withRelevance={withRelevance} close={close} />
              <hr />
            </>
          ) : null}
          <h3 aria-hidden="true">{t("library.groupBy")}</h3>
          <GroupChoices library={library} close={close} />
        </>
      )}
    </HeadMenu>
  );
}

interface HeadProps {
  library: LibraryPageState;
  withRelevance: boolean;
  /** The line under the title: how many books, what a search says. */
  notes: ReactNode;
  /** Under that line: the filters set. */
  set?: ReactNode;
  /** "Filters"; none while the library opens. */
  filters: ReactNode;
  /** "Add books…"; none on an empty library, whose page has it. */
  onAdd: (() => void) | null;
  canAdd: boolean;
  busy?: boolean;
  /** A library with no book: nothing to show otherwise, to order, to group nor to filter. */
  bare?: boolean;
}

/**
 * The Library's head, laid out by what it has room for (`headLine.ts`), as high for the wall as for
 * the table and while words are looked for: its notes hold on one line.
 */
function LibraryHead({ library, withRelevance, notes, set, filters, onAdd, canAdd, busy, bare }: HeadProps) {
  const { t, i18n } = useTranslation();
  const head = useRef<HTMLElement>(null);
  const actions = useRef<HTMLDivElement>(null);
  const order = useOrderSaid({ library, withRelevance });
  const { rows, fold, plus, wrapped } = useHeadLayout(head, actions, {
    title: i18n.language,
    view: i18n.language,
    order: orderName(t, order.current) + i18n.language,
    group: useGroupSaid(library.groupBy),
    filters: `${i18n.language} ${filterCount(library.filters)} ${!!filters}`,
    add: i18n.language + !!onAdd,
  });
  return (
    <header className="page-head library-head" ref={head} data-rows={rows} aria-busy={busy}>
      <h1 data-part="title">{t("library.title")}</h1>
      <div className="head-notes">{notes}</div>
      {set}
      {bare ? null : (
        <div className="head-actions" ref={actions} data-wrap={wrapped || undefined}>
          {fold < 3 ? <ViewChips library={library} /> : null}
          {fold < 2 ? <OrderMenu library={library} withRelevance={withRelevance} /> : null}
          {fold ? <MoreMenu library={library} withView={fold === 3} withOrder={fold >= 2} withRelevance={withRelevance} /> : <GroupMenu library={library} />}
          <div data-part="filters">{filters}</div>
        </div>
      )}
      <div className="head-add" data-part={plus ? "plus" : "add"}>
        {onAdd ? (
          <button type="button" className="primary" onClick={onAdd} disabled={!canAdd} aria-label={plus ? t("add.button") : undefined} title={plus ? t("add.button") : undefined}>
            {plus ? <span aria-hidden="true">+</span> : t("add.button")}
          </button>
        ) : null}
      </div>
    </header>
  );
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
  // the words typed looked for in the books' text too, while its index is ready
  const inText = useTextState().index?.state === "ready" && worthAsking(query) && !asksField(query);
  // an empty library says what comes there, with its button "Add books…" (not twice on the page)
  const bare = bookCount === 0 && !!lib && !lib.takingIn;
  if (loading || !lib)
    return (
      <>
        <LibraryHead
          library={library}
          withRelevance={false}
          notes={<OpeningLine />}
          filters={<FilterPanel facets={null} filters={filters} onChange={setFilters} readers={readers} organizable />}
          onAdd={() => {}}
          canAdd={false}
          busy
        />
        {asTable ? null : <EmptyWall />}
      </>
    );
  return (
    <>
      <LibraryHead
        library={library}
        withRelevance={answer.ranked && !asTable}
        notes={
          <>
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
            {inText && !answer.pending ? (
              <p className="also-in-text small">
                <Suspense fallback={null}>
                  <AlsoInText query={query.trim()} filters={filters} onOpen={openText} />
                </Suspense>
              </p>
            ) : null}
            <Corrections corrected={answer.corrected} />
            {answer.plain && asksIndexOnly(query, filters) ? <p className="muted small">{t("search.indexOnly")}</p> : null}
            {readers.length && !bare ? (
              // (the last on the line, and the first to go where it is short: its names are in "Filters" too)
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
          </>
        }
        set={<ActiveFilters filters={filters} onChange={setFilters} readers={readers} />}
        filters={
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
        }
        onAdd={bare ? null : () => addBooks()}
        canAdd={canAdd}
        bare={bare}
      />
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
