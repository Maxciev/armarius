import { useContext, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Book, LibraryView } from "../types";
import { BookCard } from "./BookCard";
import { COVER_WIDTH, DesignContext } from "../design";

const GAP_X = 20;
const GAP_Y = 28;
const TEXT_HEIGHT = 58;
/** Room taken by the shelf under the covers, when they stand on shelves. */
const SHELF = 14;

interface Props {
  lib: LibraryView;
  books: Book[];
  scrollRef: RefObject<HTMLElement | null>;
  onOpen: (book: Book) => void;
}

/** Cover wall: only the visible rows are drawn, even with 20,000 books. */
export function CoverGrid({ lib, books, scrollRef, onOpen }: Props) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [offset, setOffset] = useState(0);
  const { density, shelves } = useContext(DesignContext);
  const MIN_CARD = COVER_WIDTH[density];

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

  const cols = Math.max(1, Math.floor((width + GAP_X) / (MIN_CARD + GAP_X)));
  const cardWidth = width > 0 ? (width - (cols - 1) * GAP_X) / cols : MIN_CARD;
  const rowHeight = Math.round(cardWidth * 1.5 + TEXT_HEIGHT + GAP_Y + (shelves ? SHELF : 0));
  const rows = Math.ceil(books.length / cols);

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

  return (
    <div ref={boxRef} className={shelves ? "cover-grid shelves" : "cover-grid"} style={{ height: virtualizer.getTotalSize() }}>
      {virtualizer.getVirtualItems().map((row) => (
        <div
          key={row.key}
          className="cover-row"
          style={{
            transform: `translateY(${row.start - offset}px)`,
            gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
            columnGap: GAP_X,
            // where the shelf runs: just under the covers
            ["--cover-height" as string]: `${Math.round(cardWidth * 1.5)}px`,
          }}
        >
          {books.slice(row.index * cols, row.index * cols + cols).map((book) => (
            <BookCard key={book.id} lib={lib} book={book} onOpen={onOpen} />
          ))}
        </div>
      ))}
    </div>
  );
}
