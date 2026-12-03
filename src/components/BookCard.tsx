import { useContext } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import { ReaderDots, readerInitial, readerLabel } from "../readers";
import { cycleOf, fmtIndex, thumbUrl, year } from "../library";
import { menuPoint, type BookListItem, type Point } from "../bookList";

interface Props {
  lib: LibraryView;
  book: Book;
  /** Subtitle; by default the series and number, otherwise the author and year. */
  subtitle?: string;
  badge?: string;
  dotColor?: string;
  onOpen?: (book: Book) => void;
  /** A right click, or the menu key (outside the wall, which has its own). */
  onMenu?: (book: Book, at: Point) => void;
  /** On the wall: what choosing, the arrows and the right click need (see `bookList.ts`). */
  item?: BookListItem;
  /** The round mark that chooses the book is drawn on its cover. */
  pickable?: boolean;
}

export function defaultSubtitle(book: Book): string {
  if (book.series) return `${book.series} ${fmtIndex(book.seriesIndex)}`;
  return [book.authors[0], year(book)].filter(Boolean).join(" · ");
}

export function BookCard({ lib, book, subtitle, badge, dotColor, onOpen, onMenu, item, pickable }: Props) {
  const { t } = useTranslation();
  const src = thumbUrl(lib, book);
  const cycle = cycleOf(book);
  // the e-readers that hold this book, each with its colour
  const dots = useContext(ReaderDots).get(book.id);
  return (
    <button
      type="button"
      className="book-card"
      onClick={() => onOpen?.(book)}
      onContextMenu={
        onMenu
          ? (e) => {
              e.preventDefault();
              onMenu(book, menuPoint(e));
            }
          : undefined
      }
      {...item}
      title={[book.title, book.authors.join(" & "), cycle ? `${cycle.value} ${fmtIndex(cycle.index)}` : "", book.read ? t(book.read === "read" ? "book.read" : "book.reading") : "", ...(dots ?? []).map((d) => readerLabel(d))].filter(Boolean).join("\n")}
    >
      <span className="cover">
        {src ? (
          <img src={src} alt="" loading="lazy" decoding="async" draggable={false} />
        ) : (
          <span className="cover-missing">{book.title}</span>
        )}
        {badge ? <span className="badge">{badge}</span> : null}
        {pickable ? (
          <span className="pick" data-pick="" aria-hidden="true">
            ✓
          </span>
        ) : null}
        {book.read ? (
          <span className="read-mark" aria-label={t(book.read === "read" ? "book.read" : "book.reading")}>
            {book.read === "read" ? "✓" : "…"}
          </span>
        ) : null}
        {dots ? (
          <span className="reader-dots" aria-hidden="true">
            {dots.map((d) => (
              <span key={d.key} className={d.owner ? "reader-dot reader-dot-initial" : "reader-dot"} style={{ background: d.color }}>
                {readerInitial(d.owner)}
              </span>
            ))}
          </span>
        ) : null}
      </span>
      <span className="book-title" dir="auto">
        {book.title}
      </span>
      {item?.["data-chosen"] ? <span className="sr-only">{t("selection.chosen")}</span> : null}
      <span className="book-sub">
        {dotColor ? <span className="dot" style={{ background: dotColor }} aria-hidden="true" /> : null}
        <span className="ellipsis" dir="auto">
          {subtitle ?? defaultSubtitle(book)}
        </span>
      </span>
    </button>
  );
}
