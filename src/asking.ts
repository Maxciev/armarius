// The one question of the wall and the table (session 25 of the audit): what is typed, the
// filters and the order go to the index (`library_ask`), which answers the books' numbers in
// order; the lines of the books drawn are asked apart (`lines.ts`). The window orders nothing.
// While words are typed the best answers come first (`relevance`), until an order is chosen.
// The other lists of books (a series' page, an author's or a cycle's shelf, a shelf of one's
// own) ask the same question with a filter of their own (session 26). The wall grouped asks it
// with its grouping (`library_groups`, session 35): the groups in order, each with its count, then
// the books of each in turn.

import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "./types";
import { SearchLine, asking, tidy, type Correction, type Filters } from "./finding";
import { readAsked, readGrouped, type Asked, type GroupQuestion, type Grouped, type Grouping, type BuiltInOrder, type Listed, type Order, type Question } from "./questions";
import type { Typed } from "./typed";
import { GROUPED, newBooks, touches, useLibraryEvents, type LibraryEvent, type LibraryEvents } from "./libraryEvents";
import { cycleOf, type SortKey } from "./library";
import { fieldIdOf, isFieldColumn } from "./ownFields";

/** The wall's orders, as the index answers them (`sortBooks` gave the same). */
export const WALL_ORDERS: Record<SortKey, { order: Order; descending: boolean }> = {
  added: { order: "added", descending: true },
  title: { order: "title", descending: false },
  author: { order: "author", descending: false },
  pubdate: { order: "published", descending: false },
};

/** Asks the index. */
export async function askIndex(question: Question): Promise<Asked> {
  return readAsked(await invoke<ArrayBuffer>("library_ask", { question }));
}

/** Asks the index for the wall grouped. */
export async function askGroups(question: Question, by: Grouping): Promise<Grouped> {
  return readGrouped(await invoke<ArrayBuffer>("library_groups", { question, by }));
}

/**
 * The books of a new answer, while a folder is being taken in (session N3 of the audit): those
 * shown stay where they are, those that came are put after them, in the order they came; those
 * gone are taken out. The order asked is applied once, at the end.
 */
export function grownIds(shown: readonly number[], now: readonly number[]): number[] {
  const held = new Set(now);
  const was = new Set(shown);
  return [...shown.filter((id) => held.has(id)), ...now.filter((id) => !was.has(id))];
}

/** `grownIds` for the wall grouped: each group where it was, its new books after its own; new groups after them all. */
export function grownGroups(shown: Grouped, now: Grouped): Grouped {
  const booksOf = (answer: Grouped) => {
    const of = new Map<string | null, number[]>();
    let at = 0;
    for (const group of answer.groups) {
      of.set(group.name, answer.ids.slice(at, at + group.count));
      at += group.count;
    }
    return of;
  };
  const before = booksOf(shown);
  const after = booksOf(now);
  const names = [...shown.groups.map((g) => g.name).filter((name) => after.has(name)), ...now.groups.map((g) => g.name).filter((name) => !before.has(name))];
  const groups = names.map((name) => ({ name, ids: grownIds(before.get(name) ?? [], after.get(name)!) }));
  return { ...now, groups: groups.map(({ name, ids }) => ({ name, count: ids.length })), ids: groups.flatMap((g) => g.ids) };
}

/** Each book once, in the order it first comes (a book with three tags is in three groups). */
export function eachOnce(ids: readonly number[]): number[] {
  let most = 0;
  for (const id of ids) if (id > most) most = id;
  const seen = new Uint8Array(most + 1);
  const out: number[] = [];
  for (const id of ids) {
    if (seen[id]) continue;
    seen[id] = 1;
    out.push(id);
  }
  return out;
}

/** What a book is put in its groups by, in each grouping: when one of these changed, its groups may have. */
export const GROUP_COLUMNS: Record<Grouping, (book: Book) => unknown> = {
  series: (b) => b.series,
  author: (b) => b.authors,
  tag: (b) => b.tags,
  year: (b) => b.pubdate,
};

export interface Answered {
  /** The books' numbers, in order (each once); null before the first answer. */
  ids: number[] | null;
  /** The wall grouped: its groups and the books of each in turn (a book in two groups twice); null when not grouped. */
  grouped: Grouped | null;
  /** In order of relevance. */
  ranked: boolean;
  corrected: Correction[];
  /** The question these numbers answer (its words, its filters). */
  question: Question | null;
  /** True while the answer to what is asked now has not come: the numbers are an older answer's. */
  pending: boolean;
  /** The index could not be asked (it is being made again): no book is answered, and it is asked again once the library is read. */
  plain: boolean;
}

export interface AskingOptions {
  lib: LibraryView | null;
  typed: Typed;
  filters: Filters;
  order: Order;
  descending: boolean;
  /** The best answers first while words are typed (no order chosen since). */
  relevance: boolean;
  language: string;
  /** The wall grouped by this (null: not grouped). */
  by: Grouping | null;
  events: LibraryEvents;
  /** The columns of the order asked (and of the grouping), for a book changed: when they changed, the order may have. */
  orderOf: (book: Book) => unknown;
}

/** What is asked: the question, and the grouping of the wall. */
interface Asking {
  question: Question;
  by: Grouping | null;
}

interface Answer {
  asked: Asked;
  grouped: Grouped | null;
  plain: boolean;
}

interface Kept extends Answer {
  key: string;
  question: Question;
}

/**
 * The library's numbers in order, for what is typed, the filters and the order. Asked again
 * when one of them changes (the words once the keys stop, see `SearchLine`), when books come or
 * go, and when a book changed in a way the question may answer otherwise (something is asked, or
 * its order's columns changed); not at each change of a book. A key typed draws nothing here but
 * the mark that an answer is awaited, once.
 */
export function useAsked(options: AskingOptions): Answered {
  const { lib, typed, filters, order, descending, relevance, language, by, events, orderOf } = options;
  const [kept, setKept] = useState<Kept | null>(null);
  // (a ref, not a state: a key typed changes it without drawing the window again)
  const wanted = useRef<string | null>(null);
  const [pending, setPending] = useState(false);
  // what the questions need when they are asked, and their answers when they come
  const now = useRef({ lib, filters, order, descending, relevance, language, by, orderOf });
  useEffect(() => {
    Object.assign(now.current, { lib, filters, order, descending, relevance, language, by, orderOf });
  });
  const line = useRef<SearchLine<Asking, Answer> | null>(null);
  line.current ??= new SearchLine(
    async ({ question, by: grouping }): Promise<Answer> => {
      try {
        if (!grouping) return { asked: await askIndex(question), grouped: null, plain: false };
        const grouped = await askGroups(question, grouping);
        return { asked: { ids: eachOnce(grouped.ids), ranked: grouped.ranked, corrected: grouped.corrected }, grouped, plain: false };
      } catch {
        // (an index that cannot be searched yet, its reading having failed: nothing is answered
        // until the library is read again, which asks again)
        return { asked: { ids: [], ranked: false, corrected: [] }, grouped: null, plain: true };
      }
    },
    (key, answer) => {
      // a folder being taken in: the books that came go after those shown (see `grownIds`)
      const growing = !!now.current.lib?.takingIn;
      setKept((shown) => {
        if (!growing || !shown || shown.key !== key || shown.plain || answer.plain) return { key, ...answer, question: (JSON.parse(key) as Asking).question };
        if (answer.grouped && shown.grouped) {
          const grouped = grownGroups(shown.grouped, answer.grouped);
          return { ...shown, grouped, asked: { ...answer.asked, ids: eachOnce(grouped.ids) } };
        }
        return { ...shown, asked: { ...answer.asked, ids: grownIds(shown.asked.ids, answer.asked.ids) } };
      });
      setPending(wanted.current !== key);
    },
    () => {},
  );
  /**
   * Asks what is wanted now; `typing`: words being typed, asked once the keys stop. The same
   * question as the last is not asked again (the box emptied when it was empty), unless `again`:
   * the books changed, and its answer with them.
   */
  const ask = useRef((typing: boolean, again = false) => {
    const { lib: current, filters: f, order: o, descending: d, relevance: r, language: l, by: g } = now.current;
    if (!current) {
      line.current!.clear();
      wanted.current = null;
      return;
    }
    const query = typed.get().trim();
    const question: Question = { query, filters: tidy(f), order: o, descending: d, relevance: r && query !== "", language: l };
    const asking: Asking = { question, by: g };
    const key = JSON.stringify(asking);
    if (key === wanted.current && !again) return;
    wanted.current = key;
    setPending(true);
    line.current!.want(key, asking, typing, query !== "");
  });
  useEffect(() => () => line.current?.clear(), []);
  const filtersKey = JSON.stringify(tidy(filters));
  const hasLib = !!lib;
  // the order, the filters, the language, the library: asked at once
  useEffect(() => {
    ask.current(false);
  }, [hasLib, filtersKey, order, descending, relevance, language, by]);
  // the words: once the keys stop, unless put there at once
  useEffect(() => typed.listen((_, how) => ask.current(how === "typed")), [typed]);
  useLibraryEvents(events, (event) => {
    const words = typed.get();
    if (newBooks(event) || asking(words, now.current.filters) || touches(event, now.current.orderOf)) ask.current(false, true);
  });
  return useMemo(() => {
    if (!lib || !kept) return { ids: null, grouped: null, ranked: false, corrected: [], question: null, pending: !!lib, plain: false };
    return { ids: kept.asked.ids, grouped: kept.grouped, ranked: kept.asked.ranked, corrected: kept.asked.corrected, question: kept.question, pending, plain: kept.plain };
  }, [lib, kept, pending]);
}

/** What a book is put in order on, in each order: when one of these changed, its place may have. */
export function orderColumns(order: Order): (book: Book) => unknown {
  if (!isFieldColumn(order)) return ORDER_COLUMNS[order];
  const id = fieldIdOf(order);
  return (b) => [b.fields?.[id] ?? null, b.authorSort, b.authors, b.series, b.seriesIndex, b.pubdate, b.sort, b.title];
}
const ORDER_COLUMNS: Record<BuiltInOrder, (book: Book) => unknown> = {
  added: (b) => b.added,
  title: (b) => [b.sort, b.title, b.authorSort, b.authors],
  author: (b) => [b.authorSort, b.authors, b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  published: (b) => [b.pubdate, b.sort, b.title],
  series: (b) => [b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  cycle: (b) => [cycleOf(b), b.seriesIndex, b.pubdate, b.sort, b.title],
  rating: (b) => [b.rating, b.authorSort, b.authors, b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  seriesIndex: (b) => [b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  cycleIndex: (b) => [cycleOf(b), b.seriesIndex, b.pubdate, b.sort, b.title],
  languages: (b) => [b.languages, b.authorSort, b.authors, b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  tags: (b) => [b.tags, b.authorSort, b.authors, b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  formats: (b) => [b.formats, b.authorSort, b.authors, b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
  finished: (b) => [b.finished ?? null, b.sort, b.title, b.authorSort, b.authors],
  reading: (b) => [b.series, b.seriesIndex, b.pubdate, b.sort, b.title],
};

/**
 * The numbers of the books a filter keeps (a series', an author's, a cycle's; none: every book),
 * in an order, while `active`: the pages of one series, one author, one cycle, one shelf. Asked
 * again when the order, the filter or the language changes, when books come or go, and when a
 * book changed in what the filter or the order goes by. Null until the answer comes; no book when
 * the index cannot be asked.
 */
export function useBooksAsked(active: boolean, lib: LibraryView | null, filters: Filters, order: Order, descending: boolean, language: string, events: LibraryEvents): number[] | null {
  const [ids, setIds] = useState<{ key: string; ids: number[] } | null>(null);
  const turn = useRef(0);
  const filtersKey = JSON.stringify(tidy(filters));
  const question = useMemo<Question>(() => ({ query: "", filters: JSON.parse(filtersKey) as Filters, order, descending, relevance: false, language }), [filtersKey, order, descending, language]);
  const key = JSON.stringify(question);
  const now = useRef({ active, question });
  useEffect(() => {
    now.current = { active, question };
  });
  const ask = useRef((q: Question) => {
    const mine = ++turn.current;
    const k = JSON.stringify(q);
    askIndex(q)
      .catch((): Asked => ({ ids: [], ranked: false, corrected: [] }))
      .then((asked) => {
        if (mine === turn.current) setIds({ key: k, ids: asked.ids });
      });
  });
  const hasLib = !!lib;
  useEffect(() => {
    if (active && hasLib) ask.current(question);
  }, [active, hasLib, question]);
  useLibraryEvents(events, (event) => {
    const { active: on, question: q } = now.current;
    if (on && changesList(event, q)) ask.current(q);
  });
  return active && ids?.key === key ? ids.ids : null;
}

/** True when an event may change the books a question with no words answers, or their order. */
function changesList(event: LibraryEvent, question: Question): boolean {
  const filtered = Object.keys(question.filters).length > 0;
  return touches(event, (b) => [
    orderColumns(question.order)(b),
    filtered ? [GROUPED(b), b.read ?? null, b.finished ?? null, b.tags, b.languages, b.formats, b.rating, b.organized ?? false, b.pubdate, b.fields ?? null] : null,
  ]);
}

/** How many series, authors and tags the library has (the menu's column says them). */
export interface GroupCounts {
  series: number | null;
  authors: number | null;
  tags: number | null;
}

const NO_COUNTS: GroupCounts = { series: null, authors: null, tags: null };

/** How many series, authors and tags the library has: asked of the index, again when an event says they may have changed. */
export function useGroupCounts(lib: LibraryView | null, events: LibraryEvents, language: string): GroupCounts {
  const [counts, setCounts] = useState<GroupCounts>(NO_COUNTS);
  const turn = useRef(0);
  const hasLib = !!lib;
  if (!hasLib && counts !== NO_COUNTS) setCounts(NO_COUNTS);
  // (what is out when the library goes is dropped; not when it comes: its first event has asked already)
  useEffect(() => {
    if (!hasLib) turn.current += 1;
  }, [hasLib]);
  useLibraryEvents(events, (event) => {
    if (!touches(event, (b) => [GROUPED(b), b.tags])) return;
    const mine = ++turn.current;
    const question: GroupQuestion = { query: "", order: "name", language, from: 0, count: 0 };
    // (a list that cannot be asked counts nothing)
    const total = (command: string) =>
      invoke<Listed<unknown>>(command, { question }).then(
        (listed) => listed.total,
        () => null,
      );
    Promise.all([total("library_series"), total("library_authors"), total("library_tags")]).then(([series, authors, tags]) => {
      if (mine === turn.current) setCounts({ series, authors, tags });
    });
  });
  return counts;
}
