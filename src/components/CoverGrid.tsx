import { memo, useContext, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { LibraryView } from "../types";
import { BookCard } from "./BookCard";
import { COVER_WIDTH, DesignContext, useWheelZoom } from "../design";
import { useBookList, type BookListProps } from "../bookList";
import { thumbUrl } from "../library";
import { shelfOf } from "../textures";
import { useLines, type LineSource } from "../lines";

/** How long after the last scroll the covers take the pointer again. */
const SCROLL_SETTLES_MS = 150;

const GAP_X = 20;
const GAP_Y = 28;
/** A card's title and series; on a bookcase the shelf runs under them (`--shelf-under`, `styles/15-bookcase.css`). */
export const TEXT_HEIGHT = 58;
/** Room taken by the shelf under the covers, when they stand on shelves. */
const SHELF = 40;

interface Props extends BookListProps {
  lib: LibraryView;
  /** The books' numbers, in the order the wall shows them. */
  ids: readonly number[];
  /** Their lines: asked for as the wall scrolls, a place drawn for each until it comes. */
  lines: LineSource;
  scrollRef: RefObject<HTMLElement | null>;
}

/** How many covers a row of the wall holds, how wide each is, and how tall a row is. */
export function measure(width: number, minCard: number, shelves: boolean) {
  const cols = Math.max(1, Math.floor((width + GAP_X) / (minCard + GAP_X)));
  const cardWidth = width > 0 ? (width - (cols - 1) * GAP_X) / cols : minCard;
  const rowHeight = Math.round(cardWidth * 1.5 + TEXT_HEIGHT + GAP_Y + (shelves ? SHELF : 0));
  return { cols, cardWidth, rowHeight };
}

/** The width a wall has for its covers: its own, less what it keeps at its end (a bookcase's right upright, `--case-clear` in `styles/15-bookcase.css`). */
export function wallWidth(box: HTMLElement) {
  const style = getComputedStyle(box);
  return box.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0);
}

/** A row's own shelf (`shelfOf`), as `styles/15-bookcase.css` takes it. */
export function shelfStyle(row: number) {
  const { strip, cut } = shelfOf(row);
  return { ["--strip" as string]: String(strip), ["--cut" as string]: `${-cut}px` };
}

/** The columns of a row, for the names that stand over its covers. */
export const besideStyle = (cols: number) => ({ display: "grid", gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`, columnGap: GAP_X });

/** A row of the wall, at its place, the `row`th: the books it holds, or none. */
export function rowStyle(row: number, top: number, cols: number, cardWidth: number) {
  return {
    transform: `translateY(${top}px)`,
    gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
    columnGap: GAP_X,
    // where the shelf runs: just under the covers
    ["--cover-height" as string]: `${Math.round(cardWidth * 1.5)}px`,
    ...shelfStyle(row),
  };
}

/**
 * The place of a book whose line has not come yet: a cover's shape, and nothing to read. It takes
 * the keyboard as a cover does (the arrows go through it), and nothing else.
 */
export const BookPlace = memo(function BookPlace({ index, tabStop }: { index: number; tabStop: boolean }) {
  return (
    <div className="book-place" role="button" aria-disabled="true" data-index={index} tabIndex={tabStop ? 0 : -1} aria-busy="true">
      <span className="cover" />
      <span className="book-place-line" />
    </div>
  );
});

/**
 * A bookcase with no book on it (an empty shelf, a search that finds nothing): its uprights alone,
 * down to the foot of the page, as on a page of books.
 */
export function BareCase() {
  const { design } = useContext(DesignContext);
  return design.shelves ? <div className="cover-grid shelves" aria-hidden="true" /> : null;
}

/**
 * The wall while its books are awaited (the library opening): its rows as the books will stand
 * on them, empty (bare shelves, on a bookcase), as many as the page shows, and nothing to choose.
 */
export function EmptyWall() {
  const boxRef = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState({ width: 0, height: 0 });
  const { design } = useContext(DesignContext);
  useLayoutEffect(() => {
    // (the page it stands on, which scrolls: its parent. Not the page's ref, which is not set yet
    // when the wall is first drawn with the page)
    const box = boxRef.current;
    const page = box?.parentElement;
    if (!box || !page) return;
    // (what the page shows under its head, above its own margin at the bottom)
    const update = () => setRoom({ width: wallWidth(box), height: Math.max(0, page.clientHeight - box.offsetTop - (parseFloat(getComputedStyle(page).paddingBottom) || 0)) });
    update();
    const observer = new ResizeObserver(update);
    observer.observe(box);
    observer.observe(page);
    return () => observer.disconnect();
  }, []);
  const { cols, cardWidth, rowHeight } = measure(room.width, COVER_WIDTH[design.density], design.shelves);
  const rows = Math.max(1, Math.ceil(room.height / rowHeight));
  return (
    <div
      ref={boxRef}
      className={design.shelves ? "cover-grid shelves empty-wall" : "cover-grid empty-wall"}
      // (the page does not scroll for rows that hold nothing)
      style={{ height: Math.min(rows * rowHeight, room.height) }}
      aria-hidden="true"
    >
      {Array.from({ length: rows }, (_, row) => (
        <div key={row} className="cover-row" style={rowStyle(row, row * rowHeight, cols, cardWidth)} />
      ))}
    </div>
  );
}

/**
 * While the wall scrolls, a cover under the pointer neither lifts nor shows its round mark. A
 * pointer held still over a scrolling wall passes over a cover at each frame, and each one would
 * lift (`:hover`): drawn apart from its row for that moment, then in it again. The window waits on
 * the GPU for those drawings, the page itself idle: frames of 0.1 to 0.5 s, the most when the
 * processor is busy elsewhere. Marked on the element itself, at each scroll: the wall is not drawn
 * again for it. The covers still take the pointer meanwhile (`05-wall.css`): until 0.9.0 they did
 * not, and a click in the 150 ms after a scroll was lost (session 60).
 */
export function useScrolling(scrollRef: RefObject<HTMLElement | null>, boxRef: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const scroller = scrollRef.current;
    const box = boxRef.current;
    if (!scroller || !box) return;
    let settled: ReturnType<typeof setTimeout> | undefined;
    const scrolled = () => {
      box.dataset.scrolling = "";
      clearTimeout(settled);
      settled = setTimeout(() => delete box.dataset.scrolling, SCROLL_SETTLES_MS);
    };
    scroller.addEventListener("scroll", scrolled, { passive: true });
    return () => {
      scroller.removeEventListener("scroll", scrolled);
      clearTimeout(settled);
      delete box.dataset.scrolling;
    };
  }, [scrollRef, boxRef]);
}

/**
 * Cover wall: only the visible rows are drawn, even with 100,000 books. It holds the books'
 * numbers; the lines of the rows drawn and of a screen ahead and behind are asked for, and a book
 * whose line has not come shows its place: the scroll never waits for them.
 */
export function CoverGrid({ lib, ids, lines, scrollRef, onOpen, selection, onSelection, onMenu, awaited, kept }: Props) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [offset, setOffset] = useState(0);
  const { design } = useContext(DesignContext);
  const { density, shelves } = design;
  const MIN_CARD = COVER_WIDTH[density];
  useLines(lines);

  useWheelZoom(scrollRef);
  useScrolling(scrollRef, boxRef);

  useLayoutEffect(() => {
    const box = boxRef.current;
    if (!box) return;
    const update = () => {
      setWidth(wallWidth(box));
      setOffset(box.offsetTop);
    };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(box);
    return () => observer.disconnect();
  }, []);

  const { cols, cardWidth, rowHeight } = measure(width, MIN_CARD, shelves);
  const rows = Math.ceil(ids.length / cols);

  // eslint-disable-next-line react-hooks/incompatible-library -- the React Compiler is not used: the virtualizer is read again at each drawing
  const virtualizer = useVirtualizer({
    count: rows,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => rowHeight,
    overscan: 3,
    scrollMargin: offset,
  });

  useLayoutEffect(() => {
    virtualizer.measure();
  }, [rowHeight, cols, virtualizer]);

  const list = useBookList({
    ids,
    box: boxRef,
    cols,
    page: () => Math.floor((scrollRef.current?.clientHeight ?? 0) / rowHeight),
    // (the first row comes with the head of the page above it)
    reveal: (index) => (index < cols ? scrollRef.current?.scrollTo({ top: 0 }) : virtualizer.scrollToIndex(Math.floor(index / cols), { align: "auto" })),
    onOpen,
    selection,
    onSelection,
    onMenu,
  });
  const drawn = virtualizer.getVirtualItems();
  const firstRow = drawn[0]?.index ?? 0;
  const lastRow = drawn[drawn.length - 1]?.index ?? 0;
  const range: [number, number] = [firstRow * cols, Math.min(ids.length, (lastRow + 1) * cols) - 1];

  // The lines of the rows drawn, and of a screen ahead and behind: asked once the wall is drawn.
  useEffect(() => {
    if (!ids.length) return;
    const screen = Math.ceil((scrollRef.current?.clientHeight ?? 0) / rowHeight) + 1;
    const from = Math.max(0, firstRow - screen) * cols;
    const to = Math.min(ids.length, (lastRow + 1 + screen) * cols);
    lines.need(ids.slice(from, to));
  });

  // Where the wall is, as the book at its top; and a place to bring back, once the answer is there.
  const top = () => {
    const scroller = scrollRef.current;
    if (!scroller || !ids.length) return null;
    const row = Math.max(0, Math.floor((scroller.scrollTop - offset) / rowHeight));
    return ids[Math.min(ids.length - 1, row * cols)] ?? null;
  };
  useEffect(() => kept?.showing(top));
  useLayoutEffect(() => {
    if (!kept || kept.awaited() === null || awaited || width === 0) return;
    const at = ids.indexOf(kept.take()!);
    if (at < 0) return;
    const row = Math.floor(at / cols);
    scrollRef.current?.scrollTo({ top: row === 0 ? 0 : offset + row * rowHeight });
  });

  return (
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- the arrow keys of the covers, caught once for all of them
    <div
      ref={boxRef}
      className={shelves ? "cover-grid shelves" : "cover-grid"}
      style={{ height: virtualizer.getTotalSize() }}
      data-choosing={list.choosing || undefined}
      data-awaited={awaited || undefined}
      aria-busy={awaited || undefined}
      onKeyDown={list.onKeyDown}
      onKeyUp={list.onKeyUp}
      onFocus={list.onFocus}
    >
      {drawn.map((row) => (
        <div key={row.key} className="cover-row" style={rowStyle(row.index, row.start - offset, cols, cardWidth)}>
          {ids.slice(row.index * cols, row.index * cols + cols).map((id, i) => {
            const index = row.index * cols + i;
            const place = list.place(id, index, range);
            const book = lines.get(id);
            return book ? (
              <BookCard key={id} src={thumbUrl(lib, book)} book={book} index={index} tabStop={place.stop} chosen={place.chosen} handlers={list.handlers} pickable={list.canChoose} />
            ) : (
              <BookPlace key={id} index={index} tabStop={place.stop} />
            );
          })}
        </div>
      ))}
    </div>
  );
}
