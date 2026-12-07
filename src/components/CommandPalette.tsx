import { useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Book } from "../types";
import { normalize, searchText, wideMatch, type AuthorInfo, type SeriesInfo } from "../library";

export interface Command {
  key: string;
  label: string;
  /** Said beside the label: where it leads, whose book it is. */
  hint?: string;
  /** The keys that do the same. */
  keys?: string;
  run: () => void;
}

interface Props {
  /** The pages and the actions, in the order they are offered. */
  commands: Command[];
  /**
   * The books that answer what is typed, best first: the library's own search (the index, where
   * there is one), not a rule of the palette's own.
   */
  findBooks: (query: string) => Promise<Book[]>;
  series: SeriesInfo[];
  authors: AuthorInfo[];
  /** The shelves the user made. */
  shelves: { id: string; name: string }[];
  onBook: (book: Book) => void;
  onSeries: (name: string) => void;
  onAuthor: (name: string) => void;
  onShelf: (id: string) => void;
  onClose: () => void;
}

/** How many shelves, series, authors and books are offered for what was typed. */
const MOST = { shelves: 5, series: 5, authors: 5, books: 12 };

/**
 * The palette (Ctrl+K): every page and every action by its name, and the books, series and
 * authors of the library. Typed in, walked with the arrows, done with Enter.
 */
export function CommandPalette({ commands, findBooks, series, authors, shelves, onBook, onSeries, onAuthor, onShelf, onClose }: Props) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  const typed = useDeferredValue(query);
  // the books found for what was typed (the answer comes later than the rest)
  const [booksFound, setBooksFound] = useState<{ typed: string; books: Book[] }>({ typed: "", books: [] });
  const asked = useRef(0);
  useEffect(() => {
    const mine = ++asked.current;
    if (!normalize(typed).trim()) return;
    findBooks(typed)
      .then((books) => {
        if (mine === asked.current) setBooksFound({ typed, books: books.slice(0, MOST.books) });
      })
      // (`findBooks` falls back on the window's own search: nothing is left to fail but the drawing)
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps -- asked when what is typed changes: the window gives a new `findBooks` at each drawing
  }, [typed]);
  const found = useMemo((): Command[] => {
    const words = normalize(typed).split(" ").filter(Boolean);
    if (!words.length) return commands;
    const out = commands.filter((c) => wideMatch(searchText(c.label), words));
    const take = <T,>(all: T[], most: number, matches: (one: T, i: number) => boolean) => {
      const some: T[] = [];
      for (let i = 0; i < all.length && some.length < most; i++) if (matches(all[i], i)) some.push(all[i]);
      return some;
    };
    for (const s of take(shelves, MOST.shelves, (s) => wideMatch(searchText(s.name), words))) out.push({ key: `shelf:${s.id}`, label: s.name, hint: t("shelves.title"), run: () => onShelf(s.id) });
    for (const s of take(series, MOST.series, (s) => wideMatch(searchText(s.name), words)))
      out.push({ key: `series:${s.name}`, label: s.name, hint: t("sort.fields.series"), run: () => onSeries(s.name) });
    for (const a of take(authors, MOST.authors, (a) => wideMatch(searchText(a.name), words)))
      out.push({ key: `author:${a.name}`, label: a.name, hint: t("sort.fields.authors"), run: () => onAuthor(a.name) });
    if (booksFound.typed === typed) for (const b of booksFound.books) out.push({ key: `book:${b.id}`, label: b.title, hint: b.authors.join(", "), run: () => onBook(b) });
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the handlers and `t` are new at each of the window's drawings and do the same
  }, [typed, commands, series, authors, shelves, booksFound]);
  const active = Math.min(at, found.length - 1);

  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    input.current?.focus();
    return () => {
      // (unless what was done took the keyboard elsewhere)
      if (before?.isConnected && document.activeElement === document.body) before.focus({ preventScroll: true });
    };
  }, []);

  // the entry the arrows are on stays in view
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  }, [active, found]);

  const run = (command: Command | undefined) => {
    if (!command) return;
    onClose();
    command.run();
  };

  return (
    <div
      className="palette-layer"
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- no key reaches the page under the palette */}
      <div
        className="palette"
        role="dialog"
        aria-modal="true"
        aria-label={t("palette.label")}
        onKeyDown={(e) => {
          // no key reaches the page under the palette
          e.stopPropagation();
          const held = e.ctrlKey || e.metaKey;
          if (e.key === "Escape" || (held && e.key.toLowerCase() === "k")) {
            // (the keys that opened it close it too)
            e.preventDefault();
            onClose();
          } else if (held && e.key.toLowerCase() === "f") {
            // the search of the browser's own page has no place over the palette
            e.preventDefault();
          } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            if (found.length) setAt((active + (e.key === "ArrowDown" ? 1 : -1) + found.length) % found.length);
          } else if (e.key === "Home" && !query) {
            e.preventDefault();
            setAt(0);
          } else if (e.key === "Enter") {
            e.preventDefault();
            run(found[active]);
          } else if (e.key === "Tab") {
            // the keyboard stays in the palette while it is open
            e.preventDefault();
          }
        }}
      >
        <input
          ref={input}
          type="text"
          dir="auto"
          role="combobox"
          aria-expanded="true"
          aria-controls="palette-list"
          aria-activedescendant={found[active] ? `palette-${active}` : undefined}
          aria-label={t("palette.label")}
          placeholder={t("palette.placeholder")}
          value={query}
          spellCheck={false}
          autoComplete="off"
          onChange={(e) => {
            setQuery(e.currentTarget.value);
            setAt(0);
          }}
        />
        <div ref={list} id="palette-list" className="palette-list" role="listbox" aria-label={t("palette.label")}>
          {found.map((command, i) => (
            // eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus -- the keyboard stays in the field, which names the option it is on (aria-activedescendant)
            <div
              key={command.key}
              id={`palette-${i}`}
              role="option"
              aria-selected={i === active}
              className="palette-item"
              onPointerMove={() => {
                if (i !== active) setAt(i);
              }}
              onClick={() => run(command)}
            >
              <span className="ellipsis" dir="auto">
                {command.label}
              </span>
              {command.hint ? (
                <span className="muted small ellipsis" dir="auto">
                  {command.hint}
                </span>
              ) : null}
              {command.keys ? (
                <kbd className="menu-keys" dir="ltr">
                  {command.keys}
                </kbd>
              ) : null}
            </div>
          ))}
          {found.length ? null : <p className="muted palette-none">{t("palette.none")}</p>}
        </div>
      </div>
    </div>
  );
}
