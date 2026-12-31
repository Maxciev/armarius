import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import type { PageName } from "../view";
import { thumbUrl } from "../library";
import { useLatest } from "../latest";
import { useMoreAcross } from "../narrow";
import { nextIndex } from "../keys";
import { readingKey } from "../reading";

interface Props {
  lib: LibraryView;
  /** The books open, in the order of their tabs. */
  books: Book[];
  /** The book shown; nothing when the library is. */
  active: string | null;
  /** The page the first tab shows: its name is the tab's. */
  page: PageName;
  /** Part of each book read, 0 to 1. */
  progress: Record<string, number>;
  onSelect: (key: string | null) => void;
  onClose: (key: string) => void;
}

/** With less room than this for each book's tab, in pixels, the percent goes: the title keeps what there is. */
const ROOM_FOR_PERCENT = 190;
/** The smallest width of a book's tab (`grid-auto-columns` of `.tabs-row`). */
const SMALLEST_TAB = 156;

/** What the strip has room for: nothing more than its tabs, or an arrow at each end, those that lead somewhere. */
interface Room {
  over: boolean;
  before: boolean;
  after: boolean;
  tight: boolean;
}
const ROOMY: Room = { over: false, before: false, after: false, tight: false };

/**
 * The tabs above the window, shown once a book is open: the page under the books first, then one
 * tab per book being read. They are still there when Armarius is opened again.
 *
 * Every book's tab has the same smallest width: when the strip cannot hold them it scrolls, with an
 * arrow at each end. The keyboard stops once on the tabs, goes from one to the next with the
 * arrows, opens one with Enter and closes it with Delete; one more stop is the cross of the tab it
 * is on. The crosses stand beside the list of tabs, not in it (a `tablist` holds tabs alone), each
 * laid over the end of its tab.
 */
export function ReadingTabs({ lib, books, active, page, progress, onSelect, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" });
  const strip = useRef<HTMLElement>(null);
  const row = useRef<HTMLDivElement>(null);
  useMoreAcross(row);

  const [room, setRoom] = useState<Room>(ROOMY);
  const measure = useLatest(() => {
    const box = row.current;
    const all = strip.current;
    if (!box || !all) return;
    // (against the whole strip, not against what its arrows leave: they do not come and go by themselves)
    const over = box.scrollWidth > all.clientWidth + 1;
    // (read from the right, a box scrolls from 0 down to less than nothing)
    const gone = Math.abs(box.scrollLeft);
    const first = box.querySelector<HTMLElement>(".tab")?.offsetWidth ?? 0;
    const next: Room = {
      over,
      before: over && gone > 1,
      after: over && gone + box.clientWidth < box.scrollWidth - 1,
      tight: books.length > 0 && (all.clientWidth - first) / books.length < ROOM_FOR_PERCENT,
    };
    setRoom((was) => (was.over === next.over && was.before === next.before && was.after === next.after && was.tight === next.tight ? was : next));
  });
  // (at each drawing: a tab came or went, a title changed)
  useLayoutEffect(() => measure.current());
  useEffect(() => {
    const box = row.current;
    const all = strip.current;
    if (!box || !all) return;
    const again = () => measure.current();
    box.addEventListener("scroll", again, { passive: true });
    const sizes = new ResizeObserver(again);
    sizes.observe(box);
    sizes.observe(all);
    return () => {
      box.removeEventListener("scroll", again);
      sizes.disconnect();
    };
  }, [measure]);

  // the tab shown is brought in sight, and the one the keyboard goes to
  const bring = (tab: Element | null | undefined) => {
    const box = row.current;
    const at = tab?.getBoundingClientRect();
    const seen = box?.getBoundingClientRect();
    if (!box || !at || !seen) return;
    // (sideways only: `scrollIntoView` also moved the row by the pixel the tab goes over its line)
    const all = [...box.querySelectorAll(".tab")];
    const place = all.indexOf(tab!);
    // (the first and the last to the very end of the strip: the arrow there leads nowhere any more)
    if (place === 0) box.scrollLeft = 0;
    else if (place === all.length - 1) box.scrollLeft = (getComputedStyle(box).direction === "rtl" ? -1 : 1) * box.scrollWidth;
    else if (at.left < seen.left) box.scrollLeft -= seen.left - at.left;
    else if (at.right > seen.right) box.scrollLeft += at.right - seen.right;
  };
  const showActive = useLatest(() => bring(row.current?.querySelector("[data-active]")));
  useEffect(() => showActive.current(), [showActive, active, books.length, room.over]);
  // (a window made narrower does not leave it behind)
  useEffect(() => {
    const all = strip.current;
    if (!all) return;
    const sizes = new ResizeObserver(() => showActive.current());
    sizes.observe(all);
    return () => sizes.disconnect();
  }, [showActive]);
  // the arrows, for the mouse: the keyboard goes from tab to tab, and each comes into sight
  const turn = (way: 1 | -1) => {
    const box = row.current;
    if (!box) return;
    const rtl = getComputedStyle(box).direction === "rtl";
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    // (what is seen but for one tab, which stays as a mark of where one was)
    const by = Math.max(SMALLEST_TAB + 8, box.clientWidth - SMALLEST_TAB);
    box.scrollBy({ left: way * (rtl ? -1 : 1) * by, behavior: still ? "auto" : "smooth" });
  };

  // the tab the keyboard is on: the only one Tab stops at; the one shown while it is elsewhere
  const keys: (string | null)[] = [null, ...books.map(readingKey)];
  const [cursor, setCursor] = useState<string | null | undefined>(undefined);
  const stop = cursor !== undefined && keys.includes(cursor) ? cursor : active;
  const tabs = () => [...(row.current?.querySelectorAll<HTMLElement>('[role="tab"]') ?? [])];
  // a tab closed from the keyboard: the keyboard stays in the strip
  const closing = useRef(false);
  useEffect(() => {
    if (!closing.current) return;
    closing.current = false;
    if (!document.activeElement || document.activeElement === document.body) tabs()[Math.max(0, keys.indexOf(stop))]?.focus({ preventScroll: true });
  });
  const close = (key: string) => {
    closing.current = !!strip.current?.contains(document.activeElement);
    onClose(key);
  };
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const at = tabs().indexOf(e.target as HTMLElement);
    if (at < 0) return;
    const key = keys[at];
    // (the up and down arrows, one row down or up, lead nowhere here: they stay the book's)
    const moves = ["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key);
    if (!moves && !(e.key === "Delete" && key !== null)) return;
    e.preventDefault();
    // (not the reader's, which would turn its page, nor the wall's, which would remove its books)
    e.stopPropagation();
    if (!moves) return close(key!);
    const to = nextIndex(e.key, at, keys.length, keys.length, { rtl: getComputedStyle(e.currentTarget).direction === "rtl" });
    if (to === null) return;
    const tab = tabs()[to];
    tab?.focus({ preventScroll: true });
    bring(tab?.parentElement);
  };
  const onBlur = (e: FocusEvent<HTMLElement>) => {
    if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setCursor(undefined);
  };
  /** The place of a tab in the strip, and of its cross. */
  const place = (at: number) => ({ gridColumn: String(at + 1), gridRow: "1" });

  return (
    // (a landmark: what is on screen is in one, over the page as beside the menu)
    <nav ref={strip} className="tabs" aria-label={t("reading.tabs")} data-tight={room.tight || undefined} onBlur={onBlur}>
      {room.over ? (
        <button type="button" className="tabs-more" tabIndex={-1} aria-hidden="true" disabled={!room.before} onClick={() => turn(-1)}>
          ‹
        </button>
      ) : null}
      <div ref={row} className="tabs-row">
        {/* eslint-disable-next-line jsx-a11y/interactive-supports-focus -- the focus is on its tabs, one of which Tab stops at */}
        <div className="tabs-list" role="tablist" aria-label={t("reading.tabs")} onKeyDown={onKeyDown}>
          <div className="tab" role="presentation" data-active={active === null || undefined} style={place(0)}>
            <button
              type="button"
              role="tab"
              aria-selected={active === null}
              tabIndex={stop === null ? 0 : -1}
              className="tab-open"
              title={page.name}
              onFocus={() => setCursor(null)}
              onClick={() => onSelect(null)}
            >
              {/* (a name of the user's is read its own way, and keeps its case) */}
              <span className="tab-title" dir={page.own ? "auto" : undefined}>
                {page.name}
              </span>
            </button>
          </div>
          {books.map((book, i) => {
            const key = readingKey(book);
            const thumb = thumbUrl(lib, book);
            const read = progress[key];
            const reached = read !== undefined && read > 0 ? percent.format(read) : null;
            return (
              <div
                key={key}
                className="tab"
                role="presentation"
                data-active={active === key || undefined}
                style={place(i + 1)}
                onAuxClick={(e) => {
                  // the middle button closes a tab, as in a browser
                  if (e.button === 1) onClose(key);
                }}
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={active === key}
                  aria-keyshortcuts="Delete"
                  tabIndex={stop === key ? 0 : -1}
                  className="tab-open"
                  onFocus={() => setCursor(key)}
                  onClick={() => onSelect(key)}
                  title={reached ? `${book.title} · ${reached}` : book.title}
                >
                  {thumb ? <img src={thumb} alt="" /> : null}
                  <span className="tab-title" dir="auto">
                    {book.title}
                  </span>
                  {reached ? <span className="tab-progress">{reached}</span> : null}
                </button>
              </div>
            );
          })}
        </div>
        {books.map((book, i) => {
          const key = readingKey(book);
          const name = t("reading.closeTab", { title: book.title });
          return (
            <button
              key={key}
              type="button"
              className="tab-close"
              tabIndex={stop === key ? 0 : -1}
              style={place(i + 1)}
              onClick={() => close(key)}
              onAuxClick={(e) => {
                if (e.button === 1) onClose(key);
              }}
              aria-label={name}
              title={name}
            >
              <span aria-hidden="true">×</span>
            </button>
          );
        })}
      </div>
      {room.over ? (
        <button type="button" className="tabs-more" tabIndex={-1} aria-hidden="true" disabled={!room.after} onClick={() => turn(1)}>
          ›
        </button>
      ) : null}
    </nav>
  );
}
