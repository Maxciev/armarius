// The one question of the wall and the table (session 25 of the audit): what is typed, the
// filters and the order go to the index (`library_ask`), which answers the books' numbers in
// order; the lines of the books drawn are asked apart (`lines.ts`). The window orders nothing.
// While words are typed the best answers come first (`relevance`), until an order is chosen.
// The other lists of books (a series' page, an author's or a cycle's shelf, a shelf of one's
// own) ask the same question with a filter of their own (session 26).

import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "./types";
import { SearchLine, asking, tidy, type Correction, type Filters } from "./finding";
import { readAsked, type Asked, type GroupQuestion, type Listed, type Order, type Question } from "./questions";
import type { Typed } from "./typed";
import { GROUPED, newBooks, touches, useLibraryEvents, type LibraryEvent, type LibraryEvents } from "./libraryEvents";
import { cycleOf, type SortKey } from "./library";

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

export interface Answered {
  /** The books' numbers, in order; null before the first answer. */
  ids: number[] | null;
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
  events: LibraryEvents;
  /** The columns of the order asked, for a book changed: when they changed, the order may have. */
  orderOf: (book: Book) => unknown;
}

interface Kept {
  key: string;
  asked: Asked;
  question: Question;
  plain: boolean;
}

/**
 * The library's numbers in order, for what is typed, the filters and the order. Asked again
 * when one of them changes (the words once the keys stop, see `SearchLine`), when books come or
 * go, and when a book changed in a way the question may answer otherwise (something is asked, or
 * its order's columns changed); not at each change of a book. A key typed draws nothing here but
 * the mark that an answer is awaited, once.
 */
export function useAsked(options: AskingOptions): Answered {
  const { lib, typed, filters, order, descending, relevance, language, events, orderOf } = options;
  const [kept, setKept] = useState<Kept | null>(null);
  // (a ref, not a state: a key typed changes it without drawing the window again)
  const wanted = useRef<string | null>(null);
  const [pending, setPending] = useState(false);
  // what the questions need when they are asked, and their answers when they come
  const now = useRef({ lib, filters, order, descending, relevance, language, orderOf });
  useEffect(() => {
    Object.assign(now.current, { lib, filters, order, descending, relevance, language, orderOf });
  });
  const line = useRef<SearchLine<Question, { asked: Asked; plain: boolean }> | null>(null);
  line.current ??= new SearchLine(
    async (question): Promise<{ asked: Asked; plain: boolean }> => {
      try {
        return { asked: await askIndex(question), plain: false };
      } catch {
        // (an index that cannot be searched yet, its reading having failed: nothing is answered
        // until the library is read again, which asks again)
        return { asked: { ids: [], ranked: false, corrected: [] }, plain: true };
      }
    },
    (key, answer) => {
      setKept({ key, asked: answer.asked, plain: answer.plain, question: JSON.parse(key) as Question });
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
    const { lib: current, filters: f, order: o, descending: d, relevance: r, language: l } = now.current;
    if (!current) {
      line.current!.clear();
      wanted.current = null;
      return;
    }
    const query = typed.get().trim();
    const question: Question = { query, filters: tidy(f), order: o, descending: d, relevance: r && query !== "", language: l };
    const key = JSON.stringify(question);
    if (key === wanted.current && !again) return;
    wanted.current = key;
    setPending(true);
    line.current!.want(key, question, typing, query !== "");
  });
  useEffect(() => () => line.current?.clear(), []);
  const filtersKey = JSON.stringify(tidy(filters));
  const hasLib = !!lib;
  // the order, the filters, the language, the library: asked at once
  useEffect(() => {
    ask.current(false);
  }, [hasLib, filtersKey, order, descending, relevance, language]);
  // the words: once the keys stop, unless put there at once
  useEffect(() => typed.listen((_, how) => ask.current(how === "typed")), [typed]);
  useLibraryEvents(events, (event) => {
    const words = typed.get();
    if (newBooks(event) || asking(words, now.current.filters) || touches(event, now.current.orderOf)) ask.current(false, true);
  });
  return useMemo(() => {
    if (!lib || !kept) return { ids: null, ranked: false, corrected: [], question: null, pending: !!lib, plain: false };
    return { ids: kept.asked.ids, ranked: kept.asked.ranked, corrected: kept.asked.corrected, question: kept.question, pending, plain: kept.plain };
  }, [lib, kept, pending]);
}

/** What a book is put in order on, in each order: when one of these changed, its place may have. */
export const ORDER_COLUMNS: Record<Order, (book: Book) => unknown> = {
  added: (b) => b.added,
  title: (b) => [b.sort, b.title, b.authorSort, b.authors],
  author: (b) => [b.authorSort, b.authors, b.series, b.seriesIndex, b.sort, b.title],
  published: (b) => [b.pubdate, b.sort, b.title],
  series: (b) => [b.series, b.seriesIndex, b.sort, b.title],
  cycle: (b) => [cycleOf(b), b.seriesIndex, b.sort, b.title],
  rating: (b) => [b.rating, b.authorSort, b.authors, b.series, b.seriesIndex, b.sort, b.title],
  seriesIndex: (b) => [b.series, b.seriesIndex, b.sort, b.title],
  cycleIndex: (b) => [cycleOf(b), b.seriesIndex, b.sort, b.title],
  languages: (b) => [b.languages, b.authorSort, b.authors, b.series, b.seriesIndex, b.sort, b.title],
  tags: (b) => [b.tags, b.authorSort, b.authors, b.series, b.seriesIndex, b.sort, b.title],
  formats: (b) => [b.formats, b.authorSort, b.authors, b.series, b.seriesIndex, b.sort, b.title],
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
  return touches(event, (b) => [ORDER_COLUMNS[question.order](b), filtered ? [GROUPED(b), b.read ?? null, b.tags, b.languages, b.formats, b.rating, b.organized ?? false, b.pubdate] : null]);
}

/** How many series and authors the library has: asked of the index, again when an event says they may have changed. */
export function useGroupCounts(lib: LibraryView | null, events: LibraryEvents, language: string): { series: number | null; authors: number | null } {
  const [counts, setCounts] = useState<{ series: number | null; authors: number | null }>({ series: null, authors: null });
  const turn = useRef(0);
  const hasLib = !!lib;
  useEffect(() => {
    if (hasLib) return;
    // (what is out when the library goes is dropped; not when it comes: its first event has asked already)
    turn.current += 1;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- no library, nothing counted
    setCounts({ series: null, authors: null });
  }, [hasLib]);
  useLibraryEvents(events, (event) => {
    if (!touches(event, GROUPED)) return;
    const mine = ++turn.current;
    const question: GroupQuestion = { query: "", order: "name", language, from: 0, count: 0 };
    // (a list that cannot be asked counts nothing)
    const total = (command: string) =>
      invoke<Listed<unknown>>(command, { question }).then(
        (listed) => listed.total,
        () => null,
      );
    Promise.all([total("library_series"), total("library_authors")]).then(([series, authors]) => {
      if (mine === turn.current) setCounts({ series, authors });
    });
  });
  return counts;
}
