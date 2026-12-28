import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import { thumbUrl } from "../library";
import { useMoreAcross } from "../narrow";
import { readingKey } from "../reading";

interface Props {
  lib: LibraryView;
  /** The books open, in the order of their tabs. */
  books: Book[];
  /** The book shown; nothing when the library is. */
  active: string | null;
  /** Part of each book read, 0 to 1. */
  progress: Record<string, number>;
  onSelect: (key: string | null) => void;
  onClose: (key: string) => void;
}

/**
 * The tabs above the window, shown once a book is open: the library first, then one tab per
 * book being read. They are still there when Armarius is opened again.
 */
export function ReadingTabs({ lib, books, active, progress, onSelect, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" });
  // (a narrow window: the tabs keep some of their title, scroll, and the one shown is brought in sight)
  const row = useRef<HTMLDivElement>(null);
  useMoreAcross(row);
  useEffect(() => {
    const tab = row.current?.querySelector("[data-active]")?.getBoundingClientRect();
    const seen = row.current?.getBoundingClientRect();
    if (!row.current || !tab || !seen) return;
    // (sideways only: `scrollIntoView` also moved the row by the pixel the tab goes over its line)
    if (tab.left < seen.left) row.current.scrollLeft -= seen.left - tab.left;
    else if (tab.right > seen.right) row.current.scrollLeft += tab.right - seen.right;
  }, [active, books.length]);
  return (
    <div ref={row} className="tabs" role="tablist" aria-label={t("reading.tabs")}>
      <div className="tab" data-active={active === null || undefined}>
        <button type="button" role="tab" aria-selected={active === null} className="tab-open" onClick={() => onSelect(null)}>
          {t("nav.library")}
        </button>
      </div>
      {books.map((book) => {
        const key = readingKey(book);
        const thumb = thumbUrl(lib, book);
        const read = progress[key];
        return (
          <div
            key={key}
            className="tab"
            data-active={active === key || undefined}
            onAuxClick={(e) => {
              // the middle button closes a tab, as in a browser
              if (e.button === 1) onClose(key);
            }}
          >
            <button type="button" role="tab" aria-selected={active === key} className="tab-open" onClick={() => onSelect(key)} title={book.title}>
              {thumb ? <img src={thumb} alt="" /> : null}
              <span className="tab-title" dir="auto">
                {book.title}
              </span>
              {read !== undefined && read > 0 ? <span className="tab-progress">{percent.format(read)}</span> : null}
            </button>
            <button type="button" className="tab-close" onClick={() => onClose(key)} aria-label={t("reading.closeTab", { title: book.title })} title={t("reading.closeTab", { title: book.title })}>
              <span aria-hidden="true">×</span>
            </button>
          </div>
        );
      })}
    </div>
  );
}
