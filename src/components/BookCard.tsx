import { type ReactNode, type Ref, memo, useContext, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import { ReaderDots, dotStyle, readerLabel } from "../readers";
import { cycleOf, fmtIndex, thumbUrl, year } from "../library";
import { itemProps, menuPoint, type ListHandlers, type ListPlace, type Point } from "../bookList";
import { pressBook } from "../dragging";
import { sharpLost, useSharp } from "../sharp";

interface Props {
  /** Where the thumbnail is; or `src`, the thumbnail's address already made. */
  lib?: LibraryView;
  src?: string | null;
  book: Book;
  /** Subtitle; by default the series and number, otherwise the author and year. */
  subtitle?: string;
  badge?: string;
  dotColor?: string;
  onOpen?: (book: Book) => void;
  /** A right click, or the menu key (outside the wall, which has its own). */
  onMenu?: (book: Book, at: Point) => void;
  /** On the wall: where the book stands, and what a click and a right click do (see `bookList.ts`). */
  index?: number;
  tabStop?: boolean;
  chosen?: boolean;
  handlers?: ListHandlers;
  /** The round mark that chooses the book is drawn on its cover. */
  pickable?: boolean;
}

/** What is said of a book read, being read or set aside, and its mark on the cover. */
const READ_WORDS = { read: "book.read", reading: "book.reading", aside: "readingLife.aside" } as const;
export const READ_MARKS = { read: "✓", reading: "…", aside: "–" } as const;

/** What a cover's place is drawn for: two wide for three high. */
const PLACE = 2 / 3;
/** The shapes of the pictures seen that do not fill their place (width over height), by book: a cover drawn again as the wall scrolls has its own at once. */
const shapes = new Map<number, number>();

/**
 * A cover's place, and the picture in it, whole: lower than the place when it is wide, narrower
 * when it is tall; without a picture, the book's title. Its shape is known once the picture is
 * there: the place alone is drawn again then, not the card (what stands on the cover, `children`,
 * is the same).
 */
function Cover({ id, title, src, onError, place, children }: { id: number; title: string; src: string | null; onError: () => void; place: Ref<HTMLSpanElement>; children: ReactNode }) {
  const [shape, setShape] = useState(() => shapes.get(id));
  const seen = ({ naturalWidth, naturalHeight }: HTMLImageElement) => {
    const ratio = naturalWidth / naturalHeight;
    // (a drawing may have no size of its own; a hundredth off is less than two pixels: the place is filled)
    if (ratio > 0 && Number.isFinite(ratio) && Math.abs(ratio / PLACE - 1) >= 0.01) shapes.set(id, ratio);
    else shapes.delete(id);
    setShape(shapes.get(id));
  };
  return (
    <span className="cover" data-cover={id} ref={place} {...(src && shape && { "data-shape": shape > PLACE ? "wide" : "tall", style: { ["--shape" as string]: shape.toFixed(4) } })}>
      {src ? (
        <img src={src} alt="" loading="lazy" decoding="async" draggable={false} onLoad={(e) => seen(e.currentTarget)} onError={onError} />
      ) : (
        <span className="cover-missing" dir="auto">
          <span>{title}</span>
        </span>
      )}
      {children}
    </span>
  );
}

export function defaultSubtitle(book: Book): string {
  if (book.series) return [book.series, fmtIndex(book.seriesIndex)].filter(Boolean).join(" ");
  return [book.authors[0], year(book)].filter(Boolean).join(" · ");
}

/**
 * A book's cover and title. Drawn again only when what it shows changes: on the wall, choosing
 * a book or scrolling does not draw every cover again (its props are plain values, and the
 * wall's handlers stay the same object).
 */
export const BookCard = memo(function BookCard({ lib, src: given, book, subtitle, badge, dotColor, onOpen, onMenu, index, tabStop, chosen, handlers, pickable }: Props) {
  const { t } = useTranslation();
  // a thumbnail not made yet (they are made after the library opens) shows the title until its
  // address changes, once it is made; a sharp picture that cannot be shown leaves the first one,
  // and is asked for again (its file gone: see `sharpLost`)
  const [failed, setFailed] = useState<string | null>(null);
  const plain = given !== undefined ? given : lib ? thumbUrl(lib, book) : null;
  // drawn taller than its thumbnail (a screen of 2×, a large size): a sharp picture in its place, once made
  const coverRef = useRef<HTMLSpanElement>(null);
  const sharp = useSharp(coverRef, book.id, plain);
  const src = sharp && failed !== sharp ? sharp : plain;
  const item = handlers && index !== undefined ? itemProps(book, { index, stop: !!tabStop, chosen: !!chosen } satisfies ListPlace, handlers) : undefined;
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
      // (on the wall: dragged onto a shelf or the e-reader, in the menu's column, see `dragging.ts`)
      onPointerDown={item ? (e) => pressBook(e, book.id) : undefined}
      title={[book.title, book.authors.join(" & "), cycle ? `${cycle.value} ${fmtIndex(cycle.index)}` : "", book.read ? t(READ_WORDS[book.read]) : "", ...(dots ?? []).map((d) => readerLabel(d))]
        .filter(Boolean)
        .join("\n")}
    >
      <Cover
        id={book.id}
        title={book.title}
        src={src && failed !== src ? src : null}
        place={coverRef}
        onError={() => {
          if (src && !(src === sharp && plain && sharpLost(plain, src))) setFailed(src);
        }}
      >
        {badge ? <span className="badge">{badge}</span> : null}
        {pickable ? (
          <span className="pick" data-pick="" aria-hidden="true">
            ✓
          </span>
        ) : null}
        {book.read ? (
          <span className="read-mark" aria-label={t(READ_WORDS[book.read])}>
            {READ_MARKS[book.read]}
          </span>
        ) : null}
        {dots ? (
          // (each dot says its reader by a letter too, not by its colour alone: see `readerLetters`)
          <span className="reader-dots" aria-hidden="true">
            {dots.map((d) => (
              <span key={d.key} className="reader-dot reader-dot-initial" style={dotStyle(d.color)}>
                {d.letter}
              </span>
            ))}
          </span>
        ) : null}
      </Cover>
      <span className="book-title" dir="auto">
        {book.title}
      </span>
      {item?.["data-chosen"] ? <span className="sr-only">{t("selection.chosen")}</span> : null}
      {dots ? <span className="sr-only">{dots.map((d) => t("find.onReader", { name: readerLabel(d) })).join(", ")}</span> : null}
      <span className="book-sub">
        {dotColor ? <span className="dot" style={{ background: dotColor }} aria-hidden="true" /> : null}
        <span className="ellipsis" dir="auto">
          {subtitle ?? defaultSubtitle(book)}
        </span>
      </span>
    </button>
  );
});
