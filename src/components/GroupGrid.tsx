// The grid of the Series, Authors and Tags pages: a card per series, per author or per tag, drawn only where
// it can be seen, as the wall of covers is (a library of 100,000 books has tens of thousands of
// authors). The rows come from the index a page at a time (`groupPages.ts`): a card whose row has
// not come yet holds its place, empty. The arrows go from card to card, and Tab stops at one
// card, as on the wall.

import { useContext, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { menuPoint, type Point } from "../bookList";
import { nextIndex } from "../keys";
import { DesignContext, STACK_WIDTH, useWheelZoom } from "../design";

/** The room between two cards. */
const GAP = 18;

interface Props<T> {
  /** How many cards the list has. */
  count: number;
  /** The row at a place, when it has come. */
  item: (index: number) => T | undefined;
  /** Another list (another question): the keyboard goes back to its first card. */
  list: unknown;
  /** The places drawn, and a few rows around them: their rows are wanted. */
  onDrawn?: (from: number, to: number) => void;
  name: (item: T) => string;
  /** What a card holds. */
  card: (item: T) => ReactNode;
  onOpen: (name: string) => void;
  /** A right click, or the menu key. */
  onMenu?: (name: string, at: Point) => void;
  /** F2 on a card: its name changed (a tag's). */
  onRename?: (name: string) => void;
  scrollRef: RefObject<HTMLElement | null>;
}

export function GroupGrid<T>({ count, item, list, onDrawn, name, card, onOpen, onMenu, onRename, scrollRef }: Props<T>) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [offset, setOffset] = useState(0);
  // the cards follow the size of the covers (Settings › Design, or Ctrl and the wheel), as the wall does
  useWheelZoom(scrollRef);
  const { density } = useContext(DesignContext).design;
  const stack = STACK_WIDTH[density];
  // the narrowest a card can be: room for its three covers fanned out; and its height before one is measured
  const MIN_CARD = Math.round(stack * 2.3);
  const CARD_HEIGHT = Math.round(stack * 1.5 + 106);
  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const update = () => {
      setWidth(box.clientWidth);
      setOffset(box.offsetTop);
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(box);
    return () => observer.disconnect();
  }, []);
  const cols = Math.max(1, Math.floor((width + GAP) / (MIN_CARD + GAP)));
  const rows = Math.ceil(count / cols);
  // eslint-disable-next-line react-hooks/incompatible-library -- the React Compiler is not used: the virtualizer is read again at each drawing
  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => CARD_HEIGHT + GAP,
    overscan: 3,
    scrollMargin: offset,
  });
  useLayoutEffect(() => {
    virtualizer.measure();
    // (the places worked out again from the estimates, now: a row found as tall as it was before
    // they were forgotten would else be taken for known, and the next row drawn over its foot)
    virtualizer.getTotalSize();
    // (the sizes are forgotten, and a row already drawn at its size is not measured again by
    // itself: it would keep the estimate until it changed size. Its height is given here, not asked
    // of `measureElement`, which measures nothing while the page scrolls, and a window made
    // narrower scrolls its page)
    for (const row of boxRef.current?.querySelectorAll<HTMLElement>(".group-row") ?? []) virtualizer.resizeItem(Number(row.dataset.index), row.offsetHeight);
  }, [cols, stack, virtualizer]);

  // the card the keyboard is on (Tab stops there), and the one that takes it once drawn
  const [cursor, setCursor] = useState(0);
  const wanted = useRef<number | null>(null);
  useEffect(() => {
    if (wanted.current === null) return;
    const element = boxRef.current?.querySelector<HTMLElement>(`[data-card="${wanted.current}"]`);
    if (!element) return;
    wanted.current = null;
    element.focus({ preventScroll: true });
  });
  // (another list: from its first card)
  useEffect(() => setCursor(0), [list]);

  const drawn = virtualizer.getVirtualItems();
  const first = (drawn[0]?.index ?? 0) * cols;
  const last = Math.min(count, ((drawn[drawn.length - 1]?.index ?? 0) + 1) * cols) - 1;
  const stop = cursor >= first && cursor <= last ? cursor : first;
  // the rows drawn, and three rows of cards on each side
  const wantFrom = Math.max(0, first - 3 * cols);
  const wantTo = last + 3 * cols;
  useEffect(() => {
    if (count) onDrawn?.(wantFrom, wantTo);
  }, [count, wantFrom, wantTo, onDrawn]);

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    // (F2 renames the card the keyboard is on, as in a file manager)
    if (e.key === "F2" && onRename && !e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey) {
      const at = Number((e.target as HTMLElement).closest<HTMLElement>("[data-card]")?.dataset.card);
      const shown = Number.isInteger(at) ? item(at) : undefined;
      if (shown === undefined) return;
      e.preventDefault();
      onRename(name(shown));
      return;
    }
    if (e.altKey || e.metaKey || e.shiftKey || (e.ctrlKey && e.key !== "Home" && e.key !== "End")) return;
    const element = (e.target as HTMLElement).closest<HTMLElement>("[data-card]");
    if (!element) return;
    const at = Number(element.dataset.card);
    const rowHeight = drawn[0]?.size ?? CARD_HEIGHT + GAP;
    const page = Math.floor((scrollRef.current?.clientHeight ?? rowHeight) / rowHeight);
    const to = nextIndex(e.key, at, count, cols, { page, rtl: getComputedStyle(element).direction === "rtl", ctrl: e.ctrlKey });
    if (to === null) {
      if (e.key.startsWith("Arrow")) e.preventDefault();
      return;
    }
    e.preventDefault();
    setCursor(to);
    wanted.current = to;
    // (the first row comes with the head of the page above it)
    if (to < cols) scrollRef.current?.scrollTo({ top: 0 });
    else virtualizer.scrollToIndex(Math.floor(to / cols), { align: "auto" });
  };

  return (
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- the arrow keys of the cards, caught once for all of them
    <div ref={boxRef} className="group-grid" style={{ height: virtualizer.getTotalSize(), "--stack-w": `${stack}px` } as CSSProperties} onKeyDown={onKeyDown}>
      {drawn.map((row) => (
        <div
          key={row.key}
          ref={virtualizer.measureElement}
          data-index={row.index}
          className="series-grid group-row"
          style={{ transform: `translateY(${row.start - offset}px)`, gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`, paddingBottom: GAP }}
        >
          {Array.from({ length: Math.max(0, Math.min(cols, count - row.index * cols)) }, (_, i) => {
            const index = row.index * cols + i;
            const shown = item(index);
            // (a row not come yet: its place, empty)
            if (shown === undefined) return <span key={`waiting-${index}`} className="series-card" aria-hidden="true" />;
            const key = name(shown);
            return (
              <button
                key={key}
                type="button"
                className="series-card"
                data-card={index}
                tabIndex={index === stop ? 0 : -1}
                onFocus={() => setCursor(index)}
                onClick={() => onOpen(key)}
                onContextMenu={
                  onMenu
                    ? (e) => {
                        e.preventDefault();
                        setCursor(index);
                        onMenu(key, menuPoint(e));
                      }
                    : undefined
                }
              >
                {card(shown)}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}
