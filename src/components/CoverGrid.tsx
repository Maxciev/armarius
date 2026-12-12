import { memo, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useVirtualizer } from "@tanstack/react-virtual";
import type { LibraryView } from "../types";
import { BookCard } from "./BookCard";
import { COVER_WIDTH, DesignContext, useWheelZoom } from "../design";
import { useBookList, type BookListProps } from "../bookList";
import { thumbUrl } from "../library";
import { useLines, type LineSource } from "../lines";
import type { Grouped, Grouping } from "../questions";

/** How long after the last scroll the covers take the pointer again. */
const SCROLL_SETTLES_MS = 150;

const GAP_X = 20;
const GAP_Y = 28;
const TEXT_HEIGHT = 58;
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
 * The place of a book whose line has not come yet: a cover's shape, and nothing to read. It takes
 * the keyboard as a cover does (the arrows go through it), and nothing else.
 */
const BookPlace = memo(function BookPlace({ index, tabStop }: { index: number; tabStop: boolean }) {
  return (
    <div className="book-place" role="button" aria-disabled="true" data-index={index} tabIndex={tabStop ? 0 : -1} aria-busy="true">
      <span className="cover" />
      <span className="book-place-line" />
    </div>
  );
});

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

/**
 * While the wall scrolls, the covers do not take the pointer. A pointer held still over a
 * scrolling wall passes over a cover at each frame, and each one lifts and shows its round mark
 * (`:hover`): it is drawn apart from its row for that moment, then in it again. The window waits
 * on the GPU for those drawings, the page itself idle: frames of 0.1 to 0.5 s, the most when the
 * processor is busy elsewhere. Marked on the element itself, at each scroll: the wall is not
 * drawn again for it.
 */
function useScrolling(scrollRef: RefObject<HTMLElement | null>, boxRef: RefObject<HTMLElement | null>) {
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
      setWidth(box.clientWidth);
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
        <div key={row.key} className="cover-row" style={rowStyle(row.start - offset, cols, cardWidth)}>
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

/** How tall a group's head is on the wall grouped, its space under the row above included. */
const HEAD_HEIGHT = 52;

/** A row of the wall grouped: a group's head, or some of its books (from `from` in the answer's numbers, `at` in the books shown). */
type WallRow = { head: true; group: number } | { head: false; group: number; from: number; count: number; at: number };

/** How a group is known from one answer to the next, to keep it folded: its name. */
function groupKey(name: string | null): string {
  return name ?? "\u0000";
}

/**
 * The rows of the wall grouped: each group's head, then its books, so many a row, unless it is
 * folded. Also the books shown, group after group (a book in two groups twice), as the keyboard
 * and the choice go through them, and the row of each group's head.
 */
function wallRows(grouped: Grouped, folded: ReadonlySet<string>, cols: number) {
  const rows: WallRow[] = [];
  const shown: number[] = [];
  const heads: number[] = [];
  let from = 0;
  grouped.groups.forEach((group, g) => {
    heads.push(rows.length);
    rows.push({ head: true, group: g });
    if (!folded.has(groupKey(group.name))) {
      for (let done = 0; done < group.count; done += cols) {
        const count = Math.min(cols, group.count - done);
        rows.push({ head: false, group: g, from: from + done, count, at: shown.length });
        for (let i = 0; i < count; i++) shown.push(grouped.ids[from + done + i]);
      }
    }
    from += group.count;
  });
  // (the row of each book shown, for the keyboard)
  const rowOf = new Int32Array(shown.length);
  rows.forEach((row, r) => {
    if (!row.head) rowOf.fill(r, row.at, row.at + row.count);
  });
  return { rows, shown, heads, rowOf };
}

interface GroupedProps extends BookListProps {
  lib: LibraryView;
  /** The groups and their books, as the index answers them. */
  grouped: Grouped;
  by: Grouping;
  lines: LineSource;
  scrollRef: RefObject<HTMLElement | null>;
}

/** A group's head: its name and how many books, a click folding or unfolding it. */
function GroupHead({ name, count, by, folded, onFold, stuck }: { name: string | null; count: number; by: Grouping; folded: boolean; onFold: () => void; stuck?: boolean }) {
  const { t, i18n } = useTranslation();
  const label = name ?? t(`library.group.without.${by}`);
  return (
    <h2 className={stuck ? "group-head group-head-stuck" : "group-head"}>
      <button type="button" className="group-fold" aria-expanded={!folded} onClick={onFold} tabIndex={stuck ? -1 : undefined}>
        <span className="group-chevron" aria-hidden="true">
          {folded ? (i18n.dir() === "rtl" ? "◂" : "▸") : "▾"}
        </span>
        <bdi className="group-name">{label}</bdi>
        <span className="group-count">{new Intl.NumberFormat(i18n.language).format(count)}</span>
      </button>
    </h2>
  );
}

/**
 * The wall grouped (by series, author, tag or year): each group's head, its name and how many
 * books, then its covers; the head of the group at the top of the page stays there while its
 * books scroll, and a click on a head folds its group. As the wall: only the rows in sight are
 * drawn, the lines of those and of a screen ahead are asked, a book whose line has not come shows
 * its place, and the scroll never waits.
 */
export function GroupedWall({ lib, grouped, by, lines, scrollRef, onOpen, selection, onSelection, onMenu, awaited, kept }: GroupedProps) {
  const boxRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [offset, setOffset] = useState(0);
  const [folded, setFolded] = useState<ReadonlySet<string>>(() => new Set());
  const { design } = useContext(DesignContext);
  const { density, shelves } = design;
  useLines(lines);
  useWheelZoom(scrollRef);
  useScrolling(scrollRef, boxRef);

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

  const { cols, cardWidth, rowHeight } = measure(width, COVER_WIDTH[density], shelves);
  const { rows, shown, heads, rowOf } = useMemo(() => wallRows(grouped, folded, cols), [grouped, folded, cols]);

  // eslint-disable-next-line react-hooks/incompatible-library -- the React Compiler is not used: the virtualizer is read again at each drawing
  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (index) => (rows[index]?.head ? HEAD_HEIGHT : rowHeight),
    overscan: 3,
    scrollMargin: offset,
  });
  useLayoutEffect(() => {
    virtualizer.measure();
  }, [rowHeight, rows, virtualizer]);

  const list = useBookList({
    ids: shown,
    box: boxRef,
    cols,
    page: () => Math.floor((scrollRef.current?.clientHeight ?? 0) / rowHeight),
    reveal: (index) => virtualizer.scrollToIndex(rowOf[index] ?? 0, { align: "auto" }),
    onOpen,
    selection,
    onSelection,
    onMenu,
  });

  const drawn = virtualizer.getVirtualItems();
  const firstRow = drawn[0]?.index ?? 0;
  const lastRow = drawn[drawn.length - 1]?.index ?? 0;
  const bookAt = (row: number, last: boolean): number => {
    for (let r = row; last ? r >= 0 : r < rows.length; r += last ? -1 : 1) {
      const one = rows[r];
      if (!one.head) return last ? one.at + one.count - 1 : one.at;
    }
    return last ? -1 : 0;
  };
  const range: [number, number] = [bookAt(firstRow, false), bookAt(lastRow, true)];

  // The lines of the rows drawn, and of a screen ahead and behind: asked once the wall is drawn.
  useEffect(() => {
    if (!shown.length) return;
    const screen = Math.ceil((scrollRef.current?.clientHeight ?? 0) / rowHeight) + 1;
    const from = bookAt(Math.max(0, firstRow - screen), false);
    const to = bookAt(Math.min(rows.length - 1, lastRow + screen), true);
    if (to >= from) lines.need(shown.slice(from, to + 1));
  });

  // The group at the top of the page, whose head stays there (`position: sticky`), pushed up by
  // the next group's head as it comes. Looked at on each scroll, apart from the drawing: the wall is
  // drawn again when the group changes, the push is written on the element itself.
  const stuckRef = useRef<HTMLDivElement>(null);
  const [current, setCurrent] = useState<number | null>(null);
  const placeStuck = useRef(() => {});
  placeStuck.current = () => {
    const top = scrollRef.current?.scrollTop ?? 0;
    const item = top > offset + 1 ? virtualizer.getVirtualItemForOffset(top) : undefined;
    // (none while a group's own head is at the top: it is seen there)
    const row = item ? rows[item.index] : undefined;
    const group = row && !row.head ? row.group : null;
    setCurrent(group);
    const next = group === null ? undefined : virtualizer.measurementsCache[heads[group + 1]];
    if (stuckRef.current) stuckRef.current.style.transform = `translateY(${next ? Math.min(0, next.start - top - HEAD_HEIGHT) : 0}px)`;
  };
  useEffect(() => {
    const scroller = scrollRef.current;
    const scrolled = () => placeStuck.current();
    scroller?.addEventListener("scroll", scrolled, { passive: true });
    return () => scroller?.removeEventListener("scroll", scrolled);
  }, [scrollRef]);
  useLayoutEffect(() => placeStuck.current());

  const fold = (g: number, fromTop: boolean) => {
    const key = groupKey(grouped.groups[g].name);
    setFolded((now) => {
      const next = new Set(now);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
    // (folded from the head kept at the top: its head is brought there, the next group under it)
    const head = virtualizer.measurementsCache[heads[g]];
    if (fromTop && head) scrollRef.current?.scrollTo({ top: head.start });
  };

  // Where the wall is, as the book at its top; and a place to bring back, once the answer is there.
  const top = () => {
    if (!shown.length) return null;
    const item = virtualizer.getVirtualItemForOffset(Math.max(scrollRef.current?.scrollTop ?? 0, offset));
    return item ? (shown[bookAt(item.index, false)] ?? null) : null;
  };
  useEffect(() => kept?.showing(top));
  useLayoutEffect(() => {
    if (!kept || kept.awaited() === null || awaited || width === 0) return;
    const at = shown.indexOf(kept.take()!);
    if (at < 0) return;
    const row = virtualizer.measurementsCache[rowOf[at]];
    if (row) scrollRef.current?.scrollTo({ top: row.index <= 1 ? 0 : row.start });
  });

  return (
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- the arrow keys of the covers, caught once for all of them
    <div
      ref={boxRef}
      className={shelves ? "cover-grid grouped shelves" : "cover-grid grouped"}
      style={{ height: virtualizer.getTotalSize() }}
      data-choosing={list.choosing || undefined}
      data-awaited={awaited || undefined}
      aria-busy={awaited || undefined}
      onKeyDown={list.onKeyDown}
      onKeyUp={list.onKeyUp}
      onFocus={list.onFocus}
    >
      {current !== null && grouped.groups[current] ? (
        // (the head of the group in sight, again: read once, in its own place)
        <div ref={stuckRef} className="group-stuck" aria-hidden="true">
          <GroupHead
            name={grouped.groups[current].name}
            count={grouped.groups[current].count}
            by={by}
            folded={folded.has(groupKey(grouped.groups[current].name))}
            onFold={() => fold(current, true)}
            stuck
          />
        </div>
      ) : null}
      {drawn.map((item) => {
        const row = rows[item.index];
        const group = grouped.groups[row.group];
        if (row.head)
          return (
            <div key={`h${row.group}`} className="group-row" style={{ transform: `translateY(${item.start - offset}px)`, height: HEAD_HEIGHT }}>
              <GroupHead name={group.name} count={group.count} by={by} folded={folded.has(groupKey(group.name))} onFold={() => fold(row.group, false)} />
            </div>
          );
        return (
          <div key={`${row.group}:${row.from}`} className="cover-row" style={rowStyle(item.start - offset, cols, cardWidth)}>
            {grouped.ids.slice(row.from, row.from + row.count).map((id, i) => {
              const index = row.at + i;
              const place = list.place(id, index, range);
              const book = lines.get(id);
              return book ? (
                <BookCard key={id} src={thumbUrl(lib, book)} book={book} index={index} tabStop={place.stop} chosen={place.chosen} handlers={list.handlers} pickable={list.canChoose} />
              ) : (
                <BookPlace key={id} index={index} tabStop={place.stop} />
              );
            })}
          </div>
        );
      })}
    </div>
  );
}
