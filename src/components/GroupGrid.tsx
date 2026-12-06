// The grid of the Series and Authors pages: a card per series or per author, drawn only where
// it can be seen, as the wall of covers is (a library of 100,000 books has tens of thousands of
// authors). The arrows go from card to card, and Tab stops at one card, as on the wall.

import { useContext, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { menuPoint, type Point } from "../bookList";
import { nextIndex } from "../keys";
import { DesignContext, STACK_WIDTH, useWheelZoom } from "../design";

/** The room between two cards. */
const GAP = 18;

interface Props<T> {
  items: T[];
  name: (item: T) => string;
  /** What a card holds. */
  card: (item: T) => ReactNode;
  onOpen: (name: string) => void;
  /** A right click, or the menu key. */
  onMenu?: (name: string, at: Point) => void;
  scrollRef: RefObject<HTMLElement | null>;
}

export function GroupGrid<T>({ items, name, card, onOpen, onMenu, scrollRef }: Props<T>) {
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
  const rows = Math.ceil(items.length / cols);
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
  useEffect(() => setCursor(0), [items]);

  const drawn = virtualizer.getVirtualItems();
  const first = (drawn[0]?.index ?? 0) * cols;
  const last = Math.min(items.length, ((drawn[drawn.length - 1]?.index ?? 0) + 1) * cols) - 1;
  const stop = cursor >= first && cursor <= last ? cursor : first;

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.altKey || e.metaKey || e.shiftKey || (e.ctrlKey && e.key !== "Home" && e.key !== "End")) return;
    const element = (e.target as HTMLElement).closest<HTMLElement>("[data-card]");
    if (!element) return;
    const at = Number(element.dataset.card);
    const rowHeight = drawn[0]?.size ?? CARD_HEIGHT + GAP;
    const page = Math.floor((scrollRef.current?.clientHeight ?? rowHeight) / rowHeight);
    const to = nextIndex(e.key, at, items.length, cols, { page, rtl: getComputedStyle(element).direction === "rtl", ctrl: e.ctrlKey });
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
          {items.slice(row.index * cols, row.index * cols + cols).map((item, i) => {
            const index = row.index * cols + i;
            const key = name(item);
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
                {card(item)}
              </button>
            );
          })}
        </div>
      ))}
    </div>
  );
}
