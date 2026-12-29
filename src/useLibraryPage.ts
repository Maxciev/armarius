// What the Library page holds: its order (one for the wall and the table, each order both ways),
// its grouping (the wall's), its filters, the wall or the table, the question to the index and its
// answer, the books of a shelf's page, and the books chosen. Held by `App.tsx`, because more than the page changes it (back and forward bring part of
// it again, the palette chooses an order, books added show themselves, a shelf's search opens in
// it); drawn by `components/LibraryPage.tsx`.

import { useCallback, useEffect, useMemo, useState } from "react";
import type { Book, LibraryView } from "./types";
import { NO_LANGUAGE, authorNames, personOf, type LanguageCount, type SortKey } from "./library";
import { staysWithShelf, tidy, type Facets, type Filters, type Shelves } from "./finding";
import { GROUP_COLUMNS, WALL_ORDERS, orderColumns, useAsked, useBooksAsked } from "./asking";
import type { Grouping, Order } from "./questions";
import { isFieldColumn, useFields, useFieldsKnown, useOrderKnown } from "./ownFields";
import { TABLE_COLUMNS, TABLE_ORDERS, orderOfColumn, type TableColumn, type TableSort } from "./table";
import { useLinesOf, type Lines } from "./lines";
import type { LibraryEvents } from "./libraryEvents";
import type { Typed } from "./typed";
import { keepSettings, useWindowSetting } from "./windowSettings";
import { useChoosing } from "./gestures";
import type { Page, View } from "./view";

// two of the library's filters (read or not, the language), kept on this device; its order, its
// grouping, the wall or the table are among the window's settings (`windowSettings.ts`)
const FILTERS_KEPT = "armarius.library.filters";

/** The order of the library's books: one of the index's, either way. The wall and the table share it. */
export interface LibraryOrder {
  order: Order;
  descending: boolean;
}

/** The table's column of an order (the table shows every order the menu offers). */
export function columnOf(order: Order): TableColumn {
  if (isFieldColumn(order)) return order;
  return TABLE_COLUMNS.find((column) => TABLE_ORDERS[column] === order) ?? "added";
}

/** The filters kept from one opening to the next: "read" and the language, nothing else. */
function keptFilters(filters: Filters): Filters {
  return tidy({ read: filters.read, languages: filters.languages });
}

function rememberedFilters(): Filters {
  try {
    const raw = JSON.parse(localStorage.getItem(FILTERS_KEPT) ?? "{}") as Filters;
    const read = raw.read === "read" || raw.read === "unread" || raw.read === "reading" || raw.read === "aside" ? raw.read : undefined;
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

interface Options {
  lib: LibraryView | null;
  lines: Lines;
  events: LibraryEvents;
  /** The words typed (see `typed.ts`). */
  typed: Typed;
  /** The page shown, or the one under a book's page. */
  page: Page;
  shelves: Shelves;
  facets: Facets | null;
  /** A series with no book (any more): the library's page is shown in its place. */
  serieGone: boolean;
  /** The books of these numbers, for an action on those chosen. */
  booksOf: (ids: readonly number[]) => Promise<Book[]>;
  language: string;
}

export function useLibraryPage({ lib, lines, events, typed, page, shelves, facets, serieGone, booksOf, language }: Options) {
  // the order, the same for the wall and the table (kept on this device); the window orders nothing, the question does
  const [keptOrder, keptWay] = [useWindowSetting("order"), useWindowSetting("descending")];
  // (an order by a field this library does not have: the usual one, until another is chosen)
  const has = useOrderKnown(keptOrder);
  const [order, descending]: [Order, boolean] = has ? [keptOrder, keptWay] : ["added", true];
  const sort = useMemo<LibraryOrder>(() => ({ order, descending }), [order, descending]);
  const setOrder = useCallback((next: LibraryOrder) => keepSettings({ order: next.order, descending: next.descending }), []);
  /** One of the wall's four orders, as the palette and the adding of books ask for it. */
  // (the same function at every drawing: adding books holds it)
  const setSort = useCallback((key: SortKey) => setOrder(WALL_ORDERS[key]), [setOrder]);
  // the table's column: the order's
  const tableSort = useMemo<TableSort>(() => ({ column: columnOf(sort.order), descending: sort.descending }), [sort]);
  const setTableSort = useCallback((next: TableSort) => setOrder({ order: orderOfColumn(next.column), descending: next.descending }), [setOrder]);
  // the wall grouped by series, author, tag or year (kept on this device); the table is not grouped
  const group = useWindowSetting("group");
  const groupBy = group === "none" ? null : group;
  const setGroupBy = useCallback((next: Grouping | null) => keepSettings({ group: next ?? "none" }), []);
  // what narrows the library beside the words typed: read, language, tags, format, rating…
  const [filters, setFilters] = useState<Filters>(rememberedFilters);
  // words typed: the best answers first, until another order is chosen
  const [byRelevance, setByRelevance] = useState(true);
  // the smart shelf whose search was opened in the library, to change it
  const [fromShelf, setFromShelf] = useState<string | null>(null);
  // the shelf whose name is being typed again, on the page it was asked from (gone once another page is shown)
  const [renameShelf, setRenameShelf] = useState<{ id: string; view: View } | null>(null);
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
  // the library as a wall of covers or as a table: kept on this device
  const asTable = useWindowSetting("view") === "table";
  const showAs = (table: boolean) => keepSettings({ view: table ? "table" : "wall" });

  // Finding: what is typed, the filters and the order go to the index in one question, which
  // answers the books' numbers in order (see `asking.ts`); the wall and the table ask for the
  // lines they draw (`lines.ts`). The shelves are kept with the library.
  const languageGroups = useMemo(() => languageGroupsOf(facets), [facets]);
  // the order asked, the same for the wall and the table; the wall's grouping
  const asked = sort;
  const by = asTable ? null : groupBy;
  const orderOf = useMemo(() => {
    const ordered = orderColumns(asked.order);
    if (!by) return ordered;
    const grouped = GROUP_COLUMNS[by];
    return (book: Book) => [ordered(book), grouped(book)];
  }, [asked.order, by]);
  const answer = useAsked({
    lib,
    typed,
    filters,
    order: asked.order,
    descending: asked.descending,
    // the best answers first, while words are typed and no other order was asked for (the table always has its column)
    relevance: byRelevance && !asTable,
    language,
    by,
    events,
    orderOf,
  });
  const relevance = byRelevance && answer.ranked;
  // the words the books shown answer (not those being typed: they are asked once the keys stop)
  const query = answer.question?.query ?? "";
  // a language no book is in any more (another library, books removed) is forgotten
  // (known to the window's count or to the index's: either may name it)
  useEffect(() => {
    if (!lib || !facets || !filters.languages?.length) return;
    const known = filters.languages.filter((code) => languageGroups.some((g) => g.code === code) || facets.languages.some((c) => c.value === code));
    // eslint-disable-next-line react-hooks/set-state-in-effect -- a language no book has is forgotten when the books change
    if (known.length !== filters.languages.length) setFilters((current) => tidy({ ...current, languages: known }));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- looked at when the books change, not at each language chosen
  }, [lib, facets, languageGroups]);
  // a field the library has no more (removed, another library opened) no longer narrows it
  const ownFields = useFields();
  const fieldsKnown = useFieldsKnown();
  useEffect(() => {
    if (!fieldsKnown || !filters.fields) return;
    const known = Object.fromEntries(Object.entries(filters.fields).filter(([id]) => ownFields.some((field) => field.id === id)));
    // eslint-disable-next-line react-hooks/set-state-in-effect -- forgotten when the library's fields change
    if (Object.keys(known).length !== Object.keys(filters.fields).length) setFilters((current) => tidy({ ...current, fields: known }));
  }, [fieldsKnown, ownFields, filters.fields]);
  // the books of the library's page, in order: the question's numbers
  const shownIds = answer.ids;
  // the shelf whose page is shown, and its books: every book in the order asked, those on the shelf kept
  const userShelf = page.kind === "userShelf" ? shelves.list.find((s) => s.id === page.id) : undefined;
  const ordered = useBooksAsked(!!userShelf, lib, {}, asked.order, asked.descending, language, events);
  const userShelfIds = useMemo(() => {
    if (!userShelf || !ordered) return null;
    const on = new Set(userShelf.books);
    return ordered.filter((id) => on.has(id));
  }, [userShelf, ordered]);

  // The books of an author (in reading order) or of a cycle (by its numbers), asked of the index;
  // in the table, in the column's order.
  const shelfPage = page.kind === "shelf" ? page : null;
  const shelfOrder: LibraryOrder = asTable ? sort : { order: shelfPage?.by === "cycle" ? "cycleIndex" : "reading", descending: false };
  const shelfFilters: Filters = shelfPage ? (shelfPage.by === "author" ? { author: shelfPage.name } : { cycle: shelfPage.name }) : {};
  const shelfIds = useBooksAsked(!!shelfPage, lib, shelfFilters, shelfOrder.order, shelfOrder.descending, language, events);
  // (an author under the name the most of their books held give them, whichever way it was written where the page was asked)
  const shelfHeld = useLinesOf(lines, shelfPage?.by === "author" ? (shelfIds ?? NO_IDS) : NO_IDS);
  const shelfName = useMemo(
    () => (!shelfPage ? "" : shelfPage.by === "author" ? (authorNames([...shelfHeld.values()]).get(personOf(shelfPage.name)) ?? shelfPage.name) : shelfPage.name),
    [shelfPage, shelfHeld],
  );

  // ---- The books chosen (see `gestures.ts`).
  // (not while the folder is being taken in: what would write in it waits, session N3 of the audit)
  const editable = !!lib && !lib.takingIn;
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
  const choosing = useChoosing(listed, page, editable, listAwaited, booksOf);

  return {
    sort,
    setSort,
    setOrder,
    tableSort,
    setTableSort,
    groupBy,
    setGroupBy,
    filters,
    setFilters,
    byRelevance,
    setByRelevance,
    fromShelf,
    setFromShelf,
    renameShelf,
    setRenameShelf,
    asTable,
    showAs,
    languageGroups,
    answer,
    relevance,
    query,
    shownIds,
    userShelf,
    userShelfIds,
    shelfIds,
    shelfName,
    editable,
    listed,
    listAwaited,
    ...choosing,
  };
}

/** The Library page's state, as `useLibraryPage` gives it. */
export type LibraryPageState = ReturnType<typeof useLibraryPage>;
