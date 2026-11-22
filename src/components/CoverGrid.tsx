import { useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { Book, LibraryView } from "../types";
import { BookCard } from "./BookCard";

const MIN_CARD = 132;
const GAP_X = 20;
const GAP_Y = 28;
const TEXT_HEIGHT = 58;

interface Props {
  lib: LibraryView;
  books: Book[];
  scrollRef: RefObject<HTMLElement | null>;
  onOpen: (book: Book) => void;
}

/** Mur de couvertures : seules les rangées visibles sont dessinées, même avec 20 000 livres. */
export function CoverGrid({ lib, books, scrollRef, onOpen }: Props) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [offset, setOffset] = useState(0);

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
  const rowHeight = Math.round(cardWidth * 1.5 + TEXT_HEIGHT + GAP_Y);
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
    <div ref={boxRef} className="cover-grid" style={{ height: virtualizer.getTotalSize() }}>
      {virtualizer.getVirtualItems().map((row) => (
        <div
          key={row.key}
          className="cover-row"
          style={{
            transform: `translateY(${row.start - offset}px)`,
            gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
            columnGap: GAP_X,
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
