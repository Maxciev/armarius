import type { Book, LibraryView } from "../types";
import { cycleOf, fmtIndex, thumbUrl, year } from "../library";

interface Props {
  lib: LibraryView;
  book: Book;
  /** Subtitle; by default the series and number, otherwise the author and year. */
  subtitle?: string;
  badge?: string;
  dotColor?: string;
  onOpen?: (book: Book) => void;
}

export function defaultSubtitle(book: Book): string {
  if (book.series) return `${book.series} ${fmtIndex(book.seriesIndex)}`;
  return [book.authors[0], year(book)].filter(Boolean).join(" · ");
}

export function BookCard({ lib, book, subtitle, badge, dotColor, onOpen }: Props) {
  const src = thumbUrl(lib, book);
  const cycle = cycleOf(book);
  return (
    <button
      type="button"
      className="book-card"
      onClick={() => onOpen?.(book)}
      title={[book.title, book.authors.join(" & "), cycle ? `${cycle.value} ${fmtIndex(cycle.index)}` : ""].filter(Boolean).join("\n")}
    >
      <span className="cover">
        {src ? (
          <img src={src} alt="" loading="lazy" decoding="async" draggable={false} />
        ) : (
          <span className="cover-missing">{book.title}</span>
        )}
        {badge ? <span className="badge">{badge}</span> : null}
      </span>
      <span className="book-title" dir="auto">
        {book.title}
      </span>
      <span className="book-sub">
        {dotColor ? <span className="dot" style={{ background: dotColor }} aria-hidden="true" /> : null}
        <span className="ellipsis" dir="auto">
          {subtitle ?? defaultSubtitle(book)}
        </span>
      </span>
    </button>
  );
}
