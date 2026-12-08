import { useContext, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Book, LibraryView } from "../types";
import { BookCard } from "./BookCard";
import { COVER_WIDTH, DesignContext, useWheelZoom } from "../design";
import { useBookList, type BookListProps } from "../bookList";
import { thumbUrl } from "../library";

const GAP_X = 20;
const GAP_Y = 28;
const TEXT_HEIGHT = 58;
/** Room taken by the shelf under the covers, when they stand on shelves. */
const SHELF = 40;

interface Props extends BookListProps {
  lib: LibraryView;
  books: Book[];
  scrollRef: RefObject<HTMLElement | null>;
}

/** How many covers a row of the wall holds, how wide each is, and how tall a row is. */
function measure(width: number, minCard: number, shelves: boolean) {
  const cols = Math.max(1, Math.floor((width + GAP_X) / (minCard + GAP_X)));
  const cardWidth = width > 0 ? (width - (cols - 1) * GAP_X) / cols : minCard;
  const rowHeight = Math.round(cardWidth * 1.5 + TEXT_HEIGHT + GAP_Y + (shelves ? SHELF : 0));
  return { cols, cardWidth, rowHeight };
}

/** A row of the wall, at its place: the books it holds, or none. */
function rowStyle(top: number, cols: number, cardWidth: number) {
  return {
    transform: `translateY(${top}px)`,
    gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
    columnGap: GAP_X,
    // where the shelf runs: just under the covers
    ["--cover-height" as string]: `${Math.round(cardWidth * 1.5)}px`,
  };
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
    const update = () => setRoom({ width: box.clientWidth, height: Math.max(0, page.clientHeight - box.offsetTop - (parseFloat(getComputedStyle(page).paddingBottom) || 0)) });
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
        <div key={row} className="cover-row" style={rowStyle(row * rowHeight, cols, cardWidth)} />
      ))}
    </div>
  );
}

/** Cover wall: only the visible rows are drawn, even with 20,000 books. */
export function CoverGrid({ lib, books, scrollRef, onOpen, selection, onSelection, onMenu, awaited }: Props) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [offset, setOffset] = useState(0);
  const { design } = useContext(DesignContext);
  const { density, shelves } = design;
  const MIN_CARD = COVER_WIDTH[density];

  useWheelZoom(scrollRef);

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

  const { cols, cardWidth, rowHeight } = measure(width, MIN_CARD, shelves);
  const rows = Math.ceil(books.length / cols);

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
    books,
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
  const range: [number, number] = [(drawn[0]?.index ?? 0) * cols, Math.min(books.length, ((drawn[drawn.length - 1]?.index ?? 0) + 1) * cols) - 1];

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
        <div key={row.key} className="cover-row" style={rowStyle(row.start - offset, cols, cardWidth)}>
          {books.slice(row.index * cols, row.index * cols + cols).map((book, i) => {
            const index = row.index * cols + i;
            const place = list.place(book, index, range);
            return <BookCard key={book.id} src={thumbUrl(lib, book)} book={book} index={index} tabStop={place.stop} chosen={place.chosen} handlers={list.handlers} pickable={list.canChoose} />;
          })}
        </div>
      ))}
    </div>
  );
}
