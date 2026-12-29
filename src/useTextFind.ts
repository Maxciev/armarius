// The search of the page "In the text" (docs/TEXT.md): the words typed in its box and the
// library's filters asked of the text's index (`text_find`), a page of books at a time. Nothing is
// asked while the index is off, nor before there is a word worth looking for.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { SearchLine, tidy, type Filters } from "./finding";
import { useLibraryEvents, type LibraryEvents } from "./libraryEvents";
import { readTextIndex, textWords, worthAsking, type TextAnswer, type TextIndex, type TextQuestion } from "./textSearch";

export interface TextShown extends TextAnswer {
  /** The library, the words and the filters it answers. */
  key: string;
  query: string;
  /** Asked while the index was not whole: asked again once it is. */
  partial: boolean;
}

// what was found last: coming back to the page shows it again at once
let last: TextShown | null = null;

const find = (question: TextQuestion) => invoke<TextAnswer>("text_find", { question });
/**
 * The words as they are typed, their last space with them: a word followed by one is that word,
 * the last with none is a word being typed, looked for by its beginning (docs/TEXT.md).
 */
const asIs = (words: string) => words.trimStart().replace(/\s+$/, " ");
const isOff = (error: unknown) => !!error && typeof error === "object" && (error as { code?: string }).code === "textOff";

export function useTextFind(folder: string, filters: Filters, index: TextIndex | null, events: LibraryEvents) {
  const on = !!index?.on;
  const ready = index?.state === "ready";
  const filtersKey = JSON.stringify(tidy(filters));
  const keyOf = (query: string) => JSON.stringify([folder, query, filtersKey]);
  const [shown, setShown] = useState<TextShown | null>(() => (last?.key === keyOf(asIs(textWords.get())) ? last : null));
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<unknown>(null);
  /** The books after those shown are awaited. */
  const [adding, setAdding] = useState(false);
  // (what is wanted now: an answer to anything else is dropped)
  const wanted = useRef<string | null>(shown?.key ?? null);
  useEffect(() => {
    last = shown;
  }, [shown]);

  const failed = useRef((why: unknown) => {
    // (turned off meanwhile: the page then says what the index is and offers it)
    if (isOff(why)) void readTextIndex();
    else setError(why);
  });
  const line = useRef<SearchLine<{ question: TextQuestion; partial: boolean }, TextShown> | null>(null);
  line.current ??= new SearchLine(
    async ({ question, partial }) => ({ ...(await find(question)), key: "", query: question.query, partial }),
    (key, answer) => {
      if (key !== wanted.current) return;
      setShown({ ...answer, key });
      setError(null);
      setPending(false);
    },
    (key, why) => {
      if (key !== wanted.current) return;
      setPending(false);
      failed.current(why);
    },
  );
  /** Asks what is wanted now; `again`: though it was asked already (the index is whole, the library was read again). */
  const ask = (typing: boolean, again = false) => {
    const query = asIs(textWords.get());
    if (!on || !worthAsking(query)) {
      line.current!.clear();
      wanted.current = null;
      setShown(null);
      setPending(false);
      setError(null);
      return;
    }
    const key = keyOf(query);
    if (key === wanted.current && !again) return;
    wanted.current = key;
    setPending(true);
    line.current!.want(key, { question: { query, filters: tidy(filters), cursor: null }, partial: !ready }, typing);
  };
  const latest = useRef(ask);
  useEffect(() => {
    latest.current = ask;
  });
  useEffect(() => () => line.current?.clear(), []);
  useEffect(() => latest.current(false), [folder, filtersKey, on]);
  useEffect(() => textWords.listen((_, how) => latest.current(how === "typed")), []);
  const partial = !!shown?.partial;
  useEffect(() => {
    if (ready && partial) latest.current(false, true);
  }, [ready, partial]);
  useLibraryEvents(events, (event) => {
    if (event.kind === "whole") latest.current(false, true);
    else if (event.kind === "gone") {
      const gone = new Set(event.ids);
      setShown((now) => {
        const books = now?.books.filter((b) => !gone.has(b.id));
        return now && books && books.length < now.books.length ? { ...now, books, total: now.total - (now.books.length - books.length) } : now;
      });
    }
  });

  /** The books after those shown. */
  const more = async () => {
    if (!shown?.next || adding) return;
    const { key, query, next } = shown;
    setAdding(true);
    try {
      const answer = await find({ query, filters: tidy(filters), cursor: next });
      // (other words asked meanwhile: these are no longer wanted; a book that moved up in the index is not shown twice)
      setShown((now) => {
        if (now?.key !== key || now.next !== next) return now;
        const held = new Set(now.books.map((b) => b.id));
        return { ...now, books: [...now.books, ...answer.books.filter((b) => !held.has(b.id))], total: answer.total, next: answer.next };
      });
      setError(null);
    } catch (why) {
      failed.current(why);
    } finally {
      setAdding(false);
    }
  };

  return { shown, pending, error, more, adding };
}
