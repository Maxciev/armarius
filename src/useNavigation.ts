// Going from page to page: back and forward through the pages gone through, each as it was left
// (its place, its search), and the place a page comes back to once it is drawn. The order chosen
// is not brought back: the last one chosen holds. Which page draws what is `App.tsx`'s routing.

import { useCallback, useEffect, useInsertionEffect, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import { useLatest } from "./latest";
import { mayLeaveForm } from "./leavingForm";
import type { LibraryView } from "./types";
import { KeptPlace } from "./bookList";
import { stopOf, type Shown } from "./stop";
import { useTrail } from "./useTrail";
import { useLibraryEvents, type LibraryEvents } from "./libraryEvents";
import type { Shelf } from "./finding";
import type { Typed } from "./typed";
import type { LibraryPageState } from "./useLibraryPage";
import { cardBusy, viewKey, type Page, type Stop, type View } from "./view";

/** `scrollTo` for a list brought back: its place is its book's (see `KeptPlace`). */
const BY_BOOK = -1;

interface Options {
  view: View;
  setViewOnly: Dispatch<SetStateAction<View>>;
  /** The page shown, or the one under a book's page. */
  page: Page;
  typed: Typed;
  library: LibraryPageState;
  /** The page that scrolls. */
  scrollRef: RefObject<HTMLElement | null>;
  /** Shows a book's tab, or (null) the page under the books being read. */
  showTab: (key: string | null) => void;
  /** A book is being read. */
  reading: boolean;
  shelves: Shelf[];
  /** The library open: another library, the pages of the one before lead nowhere. */
  lib: LibraryView | null;
  events: LibraryEvents;
}

export function useNavigation({ view, setViewOnly, page, typed, library, scrollRef, showTab, reading, shelves, lib, events }: Options) {
  const libraryKey = lib?.folder ?? "";
  const { filters, setFilters, byRelevance, setByRelevance, fromShelf, setFromShelf, sort, tableSort, answer } = library;
  const setQuery = typed.set;
  // (what the handlers below need of the latest drawing; filled at each drawing, at the end)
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
  const here = useCallback((): Stop => stopOf({ ...live.current, query: typed.get() }, scrollRef.current?.scrollTop ?? 0, kept.top()), [typed, kept, scrollRef]);
  const trail = useTrail(here);
  // where the page comes back to, once it is drawn
  const scrollTo = useRef<number | null>(null);
  const [moves, setMoves] = useState(0);
  /**
   * Goes to a page of the library; a book being read stays in its tab. A book's form with something
   * typed in it is not left before the user agrees (`leavingForm.ts`): `refused` when they do not.
   */
  const setView = useCallback(
    (next: SetStateAction<View>, refused?: () => void) => {
      const from = live.current.view;
      const to = typeof next === "function" ? next(from) : next;
      const another = viewKey(to) !== viewKey(from);
      const go = () => {
        // (the page already shown is shown from its top, and is no new stop)
        if (another) trail.visit({ ...here(), view: to, scroll: 0, book: null });
        kept.bringBack(null);
        setViewOnly(to);
        showTab(null);
      };
      const may = another && from.kind === "book" ? mayLeaveForm() : true;
      if (may === true) go();
      else void may.then((yes) => (yes ? go() : refused?.()));
    },
    [showTab, trail, here, kept, setViewOnly],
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
    [trail, showTab, setQuery, kept, setViewOnly, setFilters, setByRelevance, setFromShelf],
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

  // the books that left the library since it was last read whole: "back" passes them over
  const goneBooks = useRef(new Set<number>());
  useLibraryEvents(events, (event) => {
    if (event.kind === "whole") goneBooks.current.clear();
    else if (event.kind === "gone") for (const id of event.ids) goneBooks.current.add(id);
  });

  // another page, another order, another library: from the top. (Not when the books change: a
  // book removed or a cover made must not send the reader back to the top of a long page.)
  // Coming back to a page ("back", "forward") finds it where it was left.
  // (read by the frames below: the answer to the search may come while they run)
  const awaited = useLatest(answer.pending);
  // (an order changed from Settings, by a setup brought back, is no order of the page shown)
  const [order, column] = page.kind === "settings" ? [null, null] : [sort, tableSort];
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
  }, [page, order, column, libraryKey, moves, kept, awaited, scrollRef]);
  // another library: the pages of the one before lead nowhere
  useEffect(() => trail.restart(), [libraryKey, trail]);

  // Words typed, or put in the box by a tip: the next words are answered by relevance again once
  // the box is emptied, and words typed on a page that lists no books of the search lead to one that does.
  // (set below, once the window is drawn: no word is typed before)
  const typedNow = useRef<(value: string, before: string) => void>(() => {});
  useEffect(() => {
    typedNow.current = (value: string, before: string) => {
      if (!value.trim()) setByRelevance(true);
      const shown = live.current.view;
      if (shown.kind === "serie" || shown.kind === "book" || shown.kind === "shelf" || shown.kind === "shelves" || shown.kind === "userShelf" || shown.kind === "text")
        // (a book's form kept: the box holds again what it held)
        setView({ kind: shown.kind === "shelf" && shown.by === "author" ? "authors" : "library" }, () => setQuery(before));
    };
  }, [setView, setByRelevance, setQuery]);
  useEffect(() => {
    let before = typed.get();
    return typed.listen((value, how) => {
      const was = before;
      before = value;
      if (how === "typed") typedNow.current(value, was);
    });
  }, [typed]);
  const onSearch = (value: string) => {
    typedNow.current(value, typed.get());
    setQuery(value);
  };

  // what the page is now, read by back and forward and by the keys (as `useLatest`, for a ref read above)
  useInsertionEffect(() => {
    live.current = {
      view,
      // (the words typed are read from the box when a stop is kept)
      query: "",
      filters,
      byRelevance,
      fromShelf,
      reading,
      // a book removed since, a series that is no more: passed over on the way back
      stillThere: (stop) => {
        const at = stop.view.kind === "book" ? stop.view : null;
        if (at) return !goneBooks.current.has(at.id);
        if (stop.view.kind === "userShelf") return shelves.some((s) => s.id === (stop.view as { id: string }).id);
        // (a series that is no more shows the library's page in its place)
        return true;
      },
    };
  });

  return { live, kept, setView, travel, leaveTo, onSearch };
}
