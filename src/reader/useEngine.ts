// The engine (foliate-js) and the book open in it: the file read, the pages dressed, the place said
// at each page and kept. What a page hears (a key, the wheel, a click, a passage selected) is for
// those who ask (`hear`), each a file of its own.

import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book } from "../types";
import type { TocItem, View as FoliateView } from "../vendor/foliate-js/view.js";
import { readAsPages } from "../pageBook";
import { useLatest } from "../latest";
import { say, sayAgain, sayFailed } from "../messages";
import { guardBook } from "../bookGuard.js";
import { readingFileName, type BookLook, type Direction, type ReadingLook, type ReadingPlace, type ReadingStart } from "../reading";
import { MARGIN_LAYOUT, fontFaces, pageStyles } from "../readingPage";
import type { Reader, Target, Where } from "./reader";
import { LINES, atEdge, screenOf, screens } from "./scrolled";

/**
 * Pages turned forward before Armarius notes on the book's card that it is being read: leafing
 * through a book to see what it is (two books that look the same, say) is not reading it. A comic
 * or a PDF shorter than that is read once every page was turned; two pages shown count for two.
 */
const TURNS_TO_COUNT = 10;

/**
 * A place asked for from elsewhere (words found in the text, `readBook`) is looked at first, not
 * read: the page where the book was left stays the one kept, until the reader goes back to it, or
 * goes forward from a place, page after page, as many times as counts as reading.
 */
interface Visit {
  /** Where the book was left, as its history holds it: "Back to where I was" leads there. */
  home: string | { fraction: number } | null;
  /** The page shown now. */
  at: ReadingPlace | null;
  /** The pages turned forward since the last jump. */
  forward: number;
}

/**
 * The engine counts a book in "places" of 1,500 bytes of its files. A page of a printed novel
 * holds nearly twice as much (about 2,000 letters, plus what marks the paragraphs): with this,
 * a novel of 650 printed pages counts about 600 here.
 */
const PLACES_A_PAGE = 1.8;

/** Called with each page of the book as it is laid out, and the part of the book it is in. */
export type PageListener = (doc: Document, index: number) => void;
/** Has every page laid out from now on passed to a listener; returns what stops it. */
export type Hear = (listener: PageListener) => () => void;

interface Options {
  book: Book;
  format: string | null;
  place: ReadingPlace | null;
  look: ReadingLook;
  /** What was chosen for this book alone, when its pages do not flow. */
  own: BookLook;
  /** Where it was asked to be opened (`Reader.start`). */
  start: ReadingStart | null;
  /** The place asked was gone to, or could not be: the book is where it is from now on. */
  onArrived: () => void;
  onPlace: (place: ReadingPlace) => void;
  /** Closed at a place only looked at (`Visit`), which is not kept: to be asked again if the book comes back. */
  onAway?: (place: ReadingPlace) => void;
  onBookChanged: (book: Book) => void;
}

export interface Engine extends Pick<Reader, "view" | "toc" | "fixed" | "rtl" | "at" | "goTo" | "turn"> {
  /** Its chapters are scrolled, each from its beginning to its end. */
  scrolled: boolean;
  /** An arrow up or down: some lines of a chapter scrolled, else a page. `held`: the key is kept down, which does not leave the chapter. */
  line: (by: 1 | -1, held: boolean) => void;
  /** The element the engine's view is put in. */
  host: RefObject<HTMLDivElement | null>;
  status: "opening" | "ready" | "failed";
  error: unknown;
  /** The page on that side of the one shown is turned to (a book in Arabic or Hebrew goes the other way). */
  side: (to: "left" | "right") => void;
  /** An arrow left or right: a page larger than the window is moved that way first. `held`: the key is kept down, which does not turn it. */
  arrow: (to: "left" | "right", held: boolean) => void;
  /** There is a place to go back to (a link was followed). */
  canBack: boolean;
  /** What was last asked (`start`), once its place was gone to (`Reader.start`). */
  arrived: ReadingStart | null;
  hear: Hear;
}

/** What the pages of each book are dressed with. */
const dressed = new WeakMap<FoliateView, string>();

/** The formats whose file may say which way its pages turn, outside of what the engine reads (`reading_hints`). */
const HINTED = ["CBZ", "CBR"];

/** How pages that do not flow are shown; what was not chosen stays as the engine has it. */
function arrange({ renderer }: FoliateView, own: BookLook, direction: Direction | null) {
  const give = (name: "spread" | "direction" | "zoom", value: string | null) => {
    // (given again, it would lay the pages out again)
    if (value !== null && renderer.getAttribute(name) !== value) renderer.setAttribute(name, value);
  };
  give("spread", own.pages ? { one: "none", two: "both", auto: "auto" }[own.pages] : null);
  give("direction", own.direction ?? direction);
  give("zoom", own.fit === "width" ? "fit-width" : own.fit ? String(own.fit) : renderer.getAttribute("zoom") ? "fit-page" : null);
}

/** Size of a line and number of pages; the styles of the page itself. */
function dress(shown: FoliateView, look: ReadingLook) {
  const renderer = shown.renderer;
  // (the voice that reads aloud is in the look too, and changes nothing of the page)
  const same = JSON.stringify({ ...look, rate: undefined, voices: undefined });
  if (dressed.get(shown) === same) return;
  dressed.set(shown, same);
  // (given again, it would lay the page out again)
  const flow = look.flow === "scrolled" ? "scrolled" : "paginated";
  if (renderer.getAttribute("flow") !== flow) renderer.setAttribute("flow", flow);
  renderer.setAttribute("max-column-count", String(look.pages));
  const white = MARGIN_LAYOUT[look.margins];
  renderer.setAttribute("max-inline-size", `${Math.round(white.line * look.size)}px`);
  renderer.setAttribute("gap", white.gap);
  renderer.setAttribute("margin", white.margin);
  renderer.setStyles?.(pageStyles(look));
}

/** A place of the book, as it is gone back to in its file of that format: exact in the file it was taken in. */
const backTo = (place: ReadingPlace, format: string | null): string | { fraction: number } => (place.format === format && place.cfi ? place.cfi : { fraction: place.fraction });

/** Goes to the place a book was asked to be opened at; false when none was, or it is not in this file. */
async function reach(shown: FoliateView, start: ReadingStart | null, format: string | null): Promise<boolean> {
  if (start?.href && (!start.format || start.format === format) && (await shown.goTo(start.href))) return true;
  if (typeof start?.fraction !== "number" || !Number.isFinite(start.fraction)) return false;
  await shown.goToFraction(Math.min(1, Math.max(0, start.fraction)));
  return true;
}

export function useEngine({ book, format, place, look, own, start, onArrived, onPlace, onAway, onBookChanged }: Options): Engine {
  const { t } = useTranslation();
  const [status, setStatus] = useState<Engine["status"]>("opening");
  const [error, setError] = useState<unknown>(null);
  const [view, setView] = useState<FoliateView | null>(null);
  const [toc, setToc] = useState<TocItem[]>([]);
  const [fixed, setFixed] = useState(false);
  /** Which way the book says it turns: the engine's word, or its details'. */
  const [turning, setTurning] = useState<Direction | null>(null);
  const rtl = ((fixed && own.direction) || turning) === "rtl";
  const [at, setAt] = useState<Where>({ fraction: place?.fraction ?? 0, label: "", href: null });
  const [canBack, setCanBack] = useState(false);
  const [arrived, setArrived] = useState<ReadingStart | null>(null);
  const host = useRef<HTMLDivElement>(null);
  const started = useRef(place);
  const turns = useRef(0);
  /** In a book of pages: how many show, of how many. */
  const spread = useRef<{ shown: number; of: number } | null>(null);
  const fraction = useRef(place?.fraction ?? 0);
  const marked = useRef(-1);
  /** The last place asked that was gone to. */
  const reached = useRef<ReadingStart | null>(null);
  /** The page kept, or about to be: where the book is left when a place is asked. */
  const kept = useRef(place);
  const visit = useRef<Visit | null>(null);
  /** Writes the place reached now, not a moment later. */
  const keepNow = useRef(() => {});
  /** Goes to a place asked for, to look at it; false when none was, or it is not in this file. */
  const visitAt = useCallback(
    async (shown: FoliateView, asked: ReadingStart | null) => {
      if (typeof asked?.href !== "string" && typeof asked?.fraction !== "number") return false;
      keepNow.current();
      const left = kept.current;
      // (a place asked for while another is looked at: where the book was left is still the same)
      const home = left && left.fraction > 0 ? backTo(left, format) : null;
      if (home && !visit.current) shown.history.pushState(home);
      const before = visit.current;
      visit.current = { home: before ? before.home : home, at: null, forward: 0 };
      if (await reach(shown, asked, format)) return true;
      visit.current = before;
      return false;
    },
    [format],
  );
  const [listeners] = useState(() => new Set<PageListener>());
  const hear = useCallback<Hear>(
    (listener) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    [listeners],
  );

  /** Next or previous page, or as much of a chapter scrolled; pages turned forward are counted as reading. */
  const scrolled = look.flow === "scrolled" && !fixed;
  const move = useCallback(
    (by: 1 | -1, distance?: number) => {
      if (!view) return;
      // (what is scrolled inside a chapter is counted as it goes by, the wheel's with it: `scroll`)
      if (by > 0 && (!view.renderer.scrolled || distance === undefined || atEdge(view.renderer, 1))) turns.current += spread.current?.shown ?? 1;
      // (a page that cannot be turned is said once, not at each key pressed)
      (by > 0 ? view.next(distance) : view.prev(distance)).then(
        () => sayAgain("reading.turn"),
        (e) => sayFailed(t("said.pageNotTurned"), e, { once: "reading.turn", about: book.title }),
      );
    },
    [view, t, book.title],
  );
  const turn = useCallback((by: 1 | -1) => move(by, view ? screenOf(view.renderer) : undefined), [move, view]);
  const line = useCallback(
    (by: 1 | -1, held: boolean) => {
      if (!view?.renderer.scrolled) turn(by);
      else if (!held || !atEdge(view.renderer, by)) move(by, LINES);
    },
    [move, turn, view],
  );
  const side = useCallback(
    (to: "left" | "right") => {
      const by = (to === "right") !== rtl ? 1 : -1;
      // (a page larger than the window is turned all the same)
      if (fixed) move(by);
      else turn(by);
    },
    [move, turn, rtl, fixed],
  );
  const arrow = useCallback(
    (to: "left" | "right", held: boolean) => {
      if (fixed && view?.renderer.scrolled && (view.renderer.aside?.(to) || held)) return;
      side(to);
    },
    [fixed, side, view],
  );
  const goTo = useCallback(
    async (target: Target) => {
      try {
        await (typeof target === "string" ? view?.goTo(target) : view?.goToFraction(target.fraction));
      } catch (e) {
        sayFailed(t("said.notReached"), e, { about: book.title });
      }
    },
    [view, t, book.title],
  );

  /** Notes on the card how far the book was read, once it is really being read. */
  const mark = () => {
    const all = !!spread.current && turns.current > 0 && turns.current + spread.current.shown >= spread.current.of;
    if (visit.current || (turns.current < TURNS_TO_COUNT && !all)) return;
    const percent = Math.round(fraction.current * 100);
    if (percent === marked.current) return;
    marked.current = percent;
    invoke<Book>("book_mark_reading", { id: book.id, percent })
      .then((changed) => {
        latest.current.onBookChanged(changed);
        sayAgain("reading.mark");
      })
      .catch((e) => sayFailed(t("said.readingNotMarked"), e, { once: "reading.mark", about: book.title }));
  };
  // what is set up once, when the book opens, calls the handlers of the last drawing
  const latest = useLatest({ look, own, start, onArrived, onPlace, onAway, onBookChanged, mark, goTo });

  // the book opens once: its file is read, its pages are shown where it was left
  useEffect(() => {
    let closed = false;
    let shown: FoliateView | null = null;
    let saving: number | undefined;
    let marking: number | undefined;
    let pending: ReadingPlace | null = null;
    const flush = () => {
      window.clearTimeout(saving);
      if (pending) latest.current.onPlace(pending);
      pending = null;
    };
    keepNow.current = flush;
    (async () => {
      try {
        if (!format) throw { code: "bookFileMissing", detail: book.formats.join(", ") };
        const [{ makeBook }, bytes, hints] = await Promise.all([
          import("../vendor/foliate-js/view.js"),
          invoke<ArrayBuffer>("book_file", { id: book.id, format }),
          // (details that cannot be read are no reason not to open a comic)
          HINTED.includes(format) ? invoke<{ direction: Direction | null } | null>("reading_hints", { id: book.id, format }).catch(() => null) : null,
        ]);
        const opened = await makeBook(new File([bytes], readingFileName(format)));
        if (closed || !host.current) return;
        guardBook(opened);
        // a book of pages that does not say so (a comic passed through calibre): read as pages
        if (["EPUB", "KEPUB", "AZW3", "AZW", "MOBI", "PRC"].includes(format)) await readAsPages(opened);
        if (closed || !host.current) return;
        shown = document.createElement("foliate-view") as FoliateView;
        host.current.replaceChildren(shown);
        shown.addEventListener("relocate", ({ detail }) => {
          const part = Number.isFinite(detail.fraction) ? Math.min(1, Math.max(0, detail.fraction as number)) : 0;
          fraction.current = part;
          const { section } = detail;
          spread.current = shown?.isFixedLayout && section ? { shown: (section.last ?? section.current) - section.current + 1, of: section.total } : null;
          // pages of the whole book: a page is a fixed amount of text, as in a printed book, so
          // its number does not change with the size of the window or of the letters; pages of
          // the chapter: the pages as they are laid out now
          const flowing = !!shown?.renderer.scrolled && !shown.isFixedLayout;
          const inChapter = flowing
            ? screens(shown!.renderer)
            : shown?.renderer.pages && shown.renderer.pages > 2
              ? ([Math.min(Math.max(1, shown.renderer.page ?? 1), shown.renderer.pages - 2), shown.renderer.pages - 2] as [number, number])
              : undefined;
          setAt({
            fraction: part,
            label: detail.tocItem?.label?.trim() ?? "",
            href: detail.tocItem?.href ?? null,
            page: detail.section ? [detail.section.current + 1, detail.section.total] : undefined,
            pageTo: detail.section?.last === undefined ? undefined : detail.section.last + 1,
            ofBook:
              detail.location && detail.location.total > 0
                ? [Math.min(Math.floor(detail.location.current / PLACES_A_PAGE) + 1, Math.ceil(detail.location.total / PLACES_A_PAGE)), Math.max(1, Math.ceil(detail.location.total / PLACES_A_PAGE))]
                : undefined,
            ofChapter: inChapter,
          });
          const here: ReadingPlace = { format, cfi: detail.cfi ?? null, fraction: part };
          const looked = visit.current;
          if (looked) {
            // (a chapter scrolled says each turn of the wheel: its heights gone by are counted below)
            if (looked.at && part > looked.at.fraction && !flowing) looked.forward += 1;
            looked.at = here;
            if (looked.forward < TURNS_TO_COUNT && !(here.cfi && here.cfi === looked.home)) return;
            visit.current = null;
          }
          pending = kept.current = here;
          window.clearTimeout(saving);
          saving = window.setTimeout(flush, 400);
          window.clearTimeout(marking);
          marking = window.setTimeout(() => latest.current.mark(), part >= 0.99 ? 1500 : 20000);
        });
        shown.addEventListener("load", ({ detail: { doc, index } }) => {
          // (while developing: the page shown, for a test to look at)
          if (import.meta.env.DEV) (window as unknown as { __readingPage?: Document }).__readingPage = doc;
          for (const listener of listeners) listener(doc, index);
        });
        // (a link to a website inside a book opens nothing here)
        shown.addEventListener("external-link", (e) => e.preventDefault());
        // (back where the book was left: what is read from there is kept again)
        shown.history.addEventListener("popstate", (e) => {
          if (visit.current?.home && (e as CustomEvent<{ state: unknown }>).detail?.state === visit.current.home) visit.current = null;
        });
        shown.history.addEventListener("index-change", () => {
          setCanBack(!!shown?.history.canGoBack);
          // (a jump, from one place found to the next: the pages read are counted from there)
          if (visit.current) visit.current.forward = 0;
        });
        await shown.open(opened);
        if (closed) return;
        // a chapter scrolled is read as it goes by: a height of the window counts as a page turned
        let seen = { index: -1, start: 0 };
        shown.renderer.addEventListener("relocate", (event) => {
          const { index, reason } = (event as CustomEvent<{ index: number; reason: string | null }>).detail;
          const { scrolled: flowing, start: from = 0, size = 0 } = shown!.renderer;
          if (!flowing || shown!.isFixedLayout) return;
          const gone = index === seen.index && size > 0 && (reason === null || reason === "scroll") ? Math.min(1, Math.max(0, (from - seen.start) / size)) : 0;
          turns.current += gone;
          // (of a place looked at, the next chapter is a page more: the jump to another place counts from 0)
          if (visit.current) visit.current.forward += index > seen.index && seen.index >= 0 ? 1 : gone;
          seen = { index, start: from };
        });
        setView(shown);
        setToc(opened.toc ?? []);
        setFixed(shown.isFixedLayout);
        const says = hints?.direction ?? (opened.dir === "rtl" ? "rtl" : null);
        setTurning(says);
        if (shown.isFixedLayout) arrange(shown, latest.current.own, says);
        dress(shown, latest.current.look);
        const left = started.current;
        const exact = left && left.format === format ? left.cfi : null;
        const asked = latest.current.start;
        if (asked) {
          reached.current = asked;
          latest.current.onArrived();
        }
        // (a place asked for that is not in this file: the book opens where it was left)
        if (!(await visitAt(shown, asked))) {
          // left later on another computer: it is said, and this one's own page is a step back
          const elsewhere = !!left?.from && left.fraction > 0 && !(left.here && JSON.stringify(backTo(left.here, format)) === JSON.stringify(backTo(left, format)));
          const here = elsewhere && left.here && left.here.fraction > 0 ? backTo(left.here, format) : null;
          if (here) shown.history.pushState(here);
          let lost = false;
          // (a book never opened starts at its very first page: its cover, as on an e-reader)
          if (exact || !left || left.fraction <= 0)
            await shown.init({ lastLocation: exact, showTextStart: false }).catch((e) => {
              // (the engine throws at a place that leads nowhere in its page, once the page is laid out)
              if (!exact) throw e;
              console.warn("the place kept is not in this file", e);
              lost = true;
            });
          else await shown.goToFraction(left.fraction);
          // the place could not be found again (the file changed): the part read is used instead
          if (exact && left && (lost || !shown.lastLocation)) await shown.goToFraction(left.fraction);
          if (!closed && elsewhere)
            say(t("reading.elsewhere", { name: left.from }), { about: book.title, next: here ? { label: t("reading.back"), run: () => void latest.current.goTo(here) } : undefined });
        }
        if (closed) return;
        setArrived(asked);
        setStatus("ready");
      } catch (e) {
        if (!closed) {
          console.error("book could not be opened", e);
          setError(e);
          setStatus("failed");
        }
      }
    })();
    return () => {
      closed = true;
      window.clearTimeout(marking);
      flush();
      const { at } = visit.current ?? {};
      visit.current = null;
      if (at) latest.current.onAway?.(at);
      // eslint-disable-next-line react-hooks/exhaustive-deps -- the handler of the last drawing is the one wanted
      latest.current.mark();
      setView(null);
      try {
        shown?.close();
      } catch {
        // a book half opened has nothing to close
      }
      shown?.remove();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the book and its format do not change while the tab is open
  }, [book.id, format]);

  // a place asked for while the book is open: gone to, as a link is ("Back to where I was" leads back)
  useEffect(() => {
    if (status !== "ready" || !view || !start || start === reached.current) return;
    reached.current = start;
    latest.current.onArrived();
    visitAt(view, start)
      .catch((e) => sayFailed(t("said.notReached"), e, { about: book.title }))
      .finally(() => reached.current === start && setArrived(start));
  }, [start, status, view, latest, visitAt, t, book.title]);

  // the look chosen applies at once, to every book open (a paper, to the books it was chosen for: `lookKept`)
  useEffect(() => {
    if (status === "ready" && view) dress(view, look);
  }, [look, status, view]);
  useEffect(() => {
    if (status === "ready" && view?.isFixedLayout) arrange(view, own, turning);
  }, [own, turning, status, view]);

  // the typefaces offered, for their names in the choice of typeface (the pages get their own)
  useEffect(() => {
    if (document.getElementById("reading-fonts")) return;
    const style = document.createElement("style");
    style.id = "reading-fonts";
    style.textContent = fontFaces();
    document.head.append(style);
  }, []);

  return { host, status, error, view, toc, fixed, rtl, at, canBack, arrived, scrolled, turn, line, side, arrow, goTo, hear };
}
