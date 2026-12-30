// The palette (Ctrl+K) and what it offers: what is done to the book open or to those chosen (lot G of
// docs/DESIGN-AUDIT.md), every page and every action by its name, the themes, and the books,
// series and authors that answer the words typed in it. A file of its own, loaded when the palette
// is first opened or read ahead before (see `Pages.tsx`).

import type { RefObject } from "react";
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book } from "../types";
import type { Theme } from "../theme";
import { useCustomThemes, type CustomTheme } from "../customThemes";
import { CONVERTIBLE } from "../bookActions";
import { useOpenBook, type OpenBook } from "../openBook";
import { usePlugged } from "../plugged";
import type { KnownReader } from "../readers";
import { sendTargets, type SendTarget } from "../sending";
import { SORT_KEYS } from "../library";
import type { Shelf } from "../finding";
import { askIndex } from "../asking";
import type { AuthorLine, Listed, SeriesLine } from "../questions";
import { chord } from "../keys";
import { onPhone } from "../phone";
import { settingsParts, type View } from "../view";
import type { LibraryPageState } from "../useLibraryPage";
import { CommandPalette, type Command } from "./CommandPalette";
import type { MenuItem } from "./ContextMenu";
import { ALL_THEMES, isLook, lookName } from "./Looks";

/** How many books the palette offers for what is typed. */
const PALETTE_BOOKS = 12;

/** What is not done to a book while it is read: what its page does, and what would take it away. */
const NOT_WHILE_READ = ["open", "read", "edit", "undo", "remove"];

interface Doers {
  /** The Library page: its order, the wall or the table, the books chosen. */
  library: LibraryPageState;
  /** A book's page is open: its books are not chosen. */
  bookShown: boolean;
  setView: (view: View) => void;
  /** "Add books…", when books can be added. */
  addBooks: (() => void) | null;
  searchRef: RefObject<HTMLInputElement | null>;
  travel: (by: -1 | 1) => void;
  rescan: () => void;
  startWatch: (force: boolean) => void;
  /** "Open a batch folder…" (a batch prepared by the reference scripts): in the palette alone. */
  openBatchFolder: () => void;
  /** "In the text", its box ready to be typed in. */
  openText: () => void;
  /** The list of the shortcuts, over the page. */
  showShortcuts: () => void;
  theme: Theme;
  onTheme: (theme: Theme) => void;
}

/** What is done to the book open, to those chosen or to the one the keyboard was on, each by the way of its button. */
function bookCommands({ title, items }: OpenBook, reading: boolean): Command[] {
  return items
    .filter((item) => (!item.disabled || item.note) && !(reading && NOT_WHILE_READ.includes(item.key)))
    .map(({ key, label, keys, note, disabled, onSelect }) => ({ key: `book-${key}`, label, hint: title, keys, note, disabled, run: onSelect }));
}

/** The same actions with no book to do them to: named for whoever types them, with what to do first. */
function noBookCommands(t: TFunction): Command[] {
  const labels = [t("reading.read"), t("editMany.open"), t("book.markRead"), ...CONVERTIBLE.map((format) => t("book.convertTo", { format })), t("menu.sendTo", { name: "…" })];
  return labels.map((label) => ({ key: `no-book-${label}`, label, note: t("palette.chooseFirst"), disabled: true, typedOnly: true, run: () => {} }));
}

/** The themes, as Settings › Look has them; the word "theme" finds them all. */
function themeCommands(t: TFunction, custom: readonly CustomTheme[], theme: Theme, onTheme: (theme: Theme) => void): Command[] {
  const one = (look: Theme, name: string): Command => ({
    key: `theme-${look}`,
    label: `${t("settings.parts.look")} › ${name}`,
    words: t("welcome.whichLook"),
    checked: isLook(theme, look) || undefined,
    run: () => onTheme(look),
  });
  return [...ALL_THEMES.map((look) => one(look, lookName(t, look))), one("system", lookName(t, "system")), ...custom.map(({ id, file }) => one(`custom:${id}`, file.name))];
}

/** The palette: every page and every action, by its name. */
function paletteCommands(t: TFunction, { library, bookShown, setView, addBooks, searchRef, travel, rescan, startWatch, openBatchFolder, openText, showShortcuts }: Doers): Command[] {
  const { editable, listed, listAwaited, chooseAll, showAs, setSort, setByRelevance } = library;
  const go = (kind: "home" | "library" | "series" | "authors" | "tags" | "shelves" | "missing" | "sort" | "reader" | "settings", label: string): Command => ({
    key: kind,
    label,
    run: () => setView({ kind }),
  });
  return [
    go("home", t("nav.home")),
    go("library", t("nav.library")),
    go("series", t("nav.series")),
    go("authors", t("nav.authors")),
    go("tags", t("nav.tags")),
    { key: "text", label: t("text.title"), keys: chord(t, "ctrl", "shift", "F"), run: openText },
    go("shelves", t("shelves.title")),
    go("missing", t("nav.missing")),
    go("sort", t("nav.toSort")),
    ...(onPhone() ? [] : [go("reader", t("nav.reader"))]),
    go("settings", t("nav.settings")),
    // each part of Settings by its name
    ...settingsParts().map((part) => ({ key: `settings-${part}`, label: `${t("nav.settings")} › ${t(`settings.parts.${part}`)}`, run: () => setView({ kind: "settings", part }) })),
    ...(addBooks ? [{ key: "add", label: t("add.button"), run: addBooks }] : []),
    { key: "search", label: t("search.label"), keys: chord(t, "ctrl", "F"), run: () => searchRef.current?.focus() },
    { key: "back", label: t("shortcuts.back"), keys: chord(t, "Alt", "←"), run: () => travel(-1) },
    { key: "forward", label: t("shortcuts.forward"), keys: chord(t, "Alt", "→"), run: () => travel(1) },
    ...(editable && listed?.length && !listAwaited && !bookShown ? [{ key: "all", label: t("selection.all"), keys: chord(t, "ctrl", "A"), run: () => void chooseAll() }] : []),
    { key: "wall", label: `${t("library.viewLabel")} › ${t("library.viewWall")}`, run: () => showAs(false) },
    { key: "table", label: `${t("library.viewLabel")} › ${t("library.viewTable")}`, run: () => showAs(true) },
    ...SORT_KEYS.map((key) => ({
      key: `sort-${key}`,
      label: `${t("library.sortBy")} › ${t(`library.sort.${key}`)}`,
      run: () => {
        setSort(key);
        // (an order chosen by name is that order, not the best answers first)
        setByRelevance(false);
        showAs(false);
        setView({ kind: "library" });
      },
    })),
    { key: "rescan", label: t("foot.rescan"), run: rescan },
    { key: "watch", label: `${t("watch.title")} › ${t("watch.checkNow")}`, run: () => startWatch(true) },
    ...(onPhone() ? [] : [{ key: "batch-folder", label: `${t("nav.toSort")} › ${t("sort.openBatch")}`, run: openBatchFolder }]),
    { key: "shortcuts", label: t("shortcuts.title"), keys: "?", run: showShortcuts },
  ];
}

/** The palette's books: the library's question for the words (the best first), then the lines of the first of them. */
async function findBooks(words: string, language: string): Promise<Book[]> {
  const question = { query: words, filters: {}, order: "title" as const, descending: false, relevance: true, language };
  const ids = (await askIndex(question)).ids.slice(0, PALETTE_BOOKS);
  return ids.length ? await invoke<Book[]>("library_lines", { ids }) : [];
}

/** The palette's series and authors: the index's lists for the words (their names, then those of their books). */
async function findGroups(words: string, language: string): Promise<{ series: string[]; authors: string[] }> {
  const question = { query: words, order: "name", language, from: 0, count: 50 };
  const [series, authors] = await Promise.all([invoke<Listed<SeriesLine>>("library_series", { question }), invoke<Listed<AuthorLine>>("library_authors", { question })]);
  return { series: series.rows.map((s) => s.name), authors: authors.rows.map((a) => a.name) };
}

interface Props extends Doers {
  /** The books chosen, the one the keyboard was on or the one being read (none: an empty list; null until they are known). */
  books: Book[] | null;
  /** A book's page is open: what it offers itself is what is done to its book (`openBook.ts`). */
  onPage: boolean;
  /** A book is being read. */
  reading: boolean;
  /** What is done to these books: the entries of their menu. */
  bookItems: (books: Book[], targets: readonly SendTarget[]) => MenuItem[];
  readers: readonly KnownReader[];
  shelves: Shelf[];
  onBook: (book: Book) => void;
  onAuthor: (name: string) => void;
  onClose: () => void;
}

/** The palette, open. */
export function Palette({ shelves, onBook, onAuthor, onClose, books, onPage, reading, bookItems, readers, ...doers }: Props) {
  const { t, i18n } = useTranslation();
  // (a reader plugged in is looked for while the palette is open, as on a book's page)
  const plugged = usePlugged(true);
  const page = useOpenBook();
  const custom = useCustomThemes();
  const about = onPage
    ? page
    : books?.length
      ? { title: books.length === 1 ? books[0].title : t("count.books", { count: books.length }), items: bookItems(books, sendTargets(plugged, readers)) }
      : null;
  const ofBook = about ? bookCommands(about, reading) : [];
  // (what takes a book away is the last of all: never under an Enter meant for something else)
  const last = ofBook.filter((c) => c.key === "book-remove");
  const commands = [
    ...ofBook.filter((c) => c.key !== "book-remove"),
    ...paletteCommands(t, doers),
    ...themeCommands(t, custom, doers.theme, doers.onTheme),
    ...(!onPage && books && !books.length ? noBookCommands(t) : []),
    ...last,
  ];
  return (
    <CommandPalette
      commands={commands}
      findBooks={(words) => findBooks(words, i18n.language)}
      findGroups={(words) => findGroups(words, i18n.language)}
      shelves={shelves}
      onBook={onBook}
      onSeries={(name) => doers.setView({ kind: "serie", name })}
      onAuthor={onAuthor}
      onShelf={(id) => doers.setView({ kind: "userShelf", id })}
      onClose={onClose}
    />
  );
}
