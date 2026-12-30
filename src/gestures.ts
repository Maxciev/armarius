// Everyday gestures: several books chosen, the right click, the keyboard. What each gesture does
// to the books is in `bookActions.ts` and `menus.ts`; here is how the window hears them.

import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "./latest";
import type { Book } from "./types";
import { authorNames, personOf } from "./library";
import { sayPut, type Filters, type Shelf, type Shelves } from "./finding";
import type { Menu, MenuItem } from "./components/ContextMenu";
import type { Point } from "./bookList";
import { CONVERTIBLE, type useBookActions } from "./bookActions";
import { offerBooks, takeDrops } from "./dragging";
import { pluggedSoon } from "./plugged";
import type { KnownReader } from "./readers";
import { sendTargets, type SendTarget } from "./sending";
import { say } from "./messages";
import { underWay } from "./underWay";
import { bookMenu, groupMenu, shelfMenu, type BookMenuActions } from "./menus";
import { confirmFirst } from "./dialogs";
import { sayWhereItWent } from "./libraryBin";
import { TO_READ } from "./readingLife";
import { NOTHING, allOf, among, toggled, type Selection } from "./selection";
import { asksShortcuts, typing } from "./keys";
import { onMac } from "./mac";
import { onPhone } from "./phone";
import { layered } from "./popover";

/**
 * The books chosen on the wall or in the table, by their numbers (session 25 of the audit): a
 * choice, Ctrl+A and what leaves the page need no book's line. `listed`: the numbers of the books
 * of the page shown, in order, when it is a wall or a table of books; `page`: the page shown
 * (another page, none is chosen); `booksOf`: the books of these numbers, for an action on those
 * chosen (their lines, those not kept asked of the index).
 */
export function useChoosing(listed: readonly number[] | null, page: object, editable: boolean, listAwaited: boolean, booksOf: (ids: readonly number[]) => Promise<Book[]>) {
  const [selection, setSelection] = useState<Selection>(NOTHING);
  // a book that left the page (removed, filtered out) is no longer chosen; another page, none is
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- a book that left the page is no longer chosen
    setSelection((now) => (!now.ids.size && now.anchor === null ? now : listed ? among(now, new Set(listed)) : now.ids.size ? NOTHING : now));
  }, [listed]);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- another page, nothing chosen
  useEffect(() => setSelection((now) => (now.ids.size || now.anchor !== null ? NOTHING : now)), [page]);
  const chooseAll = () => {
    if (!editable || !listed?.length || listAwaited) return false;
    setSelection(allOf(listed));
    return true;
  };
  /** The books chosen, in the order shown, as an action needs them (looked up then, not at each drawing). */
  const chosenBooks = useCallback((): Promise<Book[]> => (listed && selection.ids.size ? booksOf(listed.filter((id) => selection.ids.has(id))) : Promise.resolve([])), [listed, selection, booksOf]);
  // books dragged from this page: the one under the pointer, or those chosen (see `dragging.ts`)
  useEffect(() => {
    offerBooks(listed ? { editable, chosen: () => (selection.ids.size ? listed.filter((id) => selection.ids.has(id)) : []) } : null);
  }, [listed, selection, editable]);
  useEffect(() => () => offerBooks(null), []);
  return { selection, setSelection, chosenBooks, chosenCount: selection.ids.size, chooseAll };
}

interface MenuOptions {
  editable: boolean;
  /** The e-readers the library knows: those that have an address are sent to by mail. */
  readers: readonly KnownReader[];
  shelves: Shelves;
  /** The shelf whose page is shown, if any. */
  userShelf: Shelf | undefined;
  /** The books a filter keeps (a series', an author's), asked of the index when their menu opens. */
  booksOfGroup: (filters: Filters) => Promise<Book[]>;
  selection: Selection;
  setSelection: (selection: Selection | ((now: Selection) => Selection)) => void;
  chosenBooks: () => Promise<Book[]>;
  chooseAll: () => boolean;
  actions: ReturnType<typeof useBookActions>;
  openBook: (book: Book) => void;
  readBook: (book: Book) => void;
  organize: (books: Book[], name?: string) => void;
  openAuthor: (name: string) => void;
  setView: (view: { kind: "serie"; name: string }) => void;
  startWatch: (force: boolean, series?: string[]) => void;
  /** Opens the page of a shelf; with `rename`, its name ready to be typed again. */
  openShelf: (id: string, rename?: boolean) => void;
  /** A shelf was deleted from its menu. */
  shelfRemoved: (shelf: Shelf) => void;
  /** Opens the search of a smart shelf in the library, to change it. */
  openShelfSearch: (shelf: Shelf) => void;
}

/** The menus of a right click: on a book (or on the books chosen), a series, an author. */
export function useBookMenus({
  editable,
  readers: known,
  shelves,
  userShelf,
  booksOfGroup,
  selection,
  setSelection,
  chosenBooks,
  chooseAll,
  actions,
  openBook,
  readBook,
  organize,
  openAuthor,
  setView,
  startWatch,
  openShelf,
  shelfRemoved,
  openShelfSearch,
}: MenuOptions) {
  const { t } = useTranslation();
  const enhance = onPhone() ? undefined : actions.enhance;
  const [menu, setMenu] = useState<Menu | null>(null);
  /** Puts the books on a shelf made by hand, or takes them off it, and says so. */
  const putOnShelf = async (shelf: Pick<Shelf, "id">, books: readonly Pick<Book, "id">[], on: boolean) => {
    const ids = books.map((b) => b.id);
    const done = await shelves.put(shelf.id, ids, on);
    if (done) sayPut(done, ids, on);
  };
  // the shelf made by hand whose page is shown: its books can be taken off it
  const handShelf = userShelf && !userShelf.search ? userShelf : null;
  // a smart shelf: what it holds follows its search
  const smartShelf = userShelf?.search ? userShelf : null;
  /** The formats the books can be converted into: those they all have greyed. */
  const convertItems = (books: Book[], label: (to: string) => string): MenuItem[] =>
    CONVERTIBLE.map((to) => {
      const all = books.every((b) => b.formats.some((f) => f.toUpperCase() === to));
      return {
        key: to,
        label: label(to),
        disabled: all,
        note: all ? t(books.length === 1 ? "convert.hadOne" : "convert.allHad", { format: to }) : undefined,
        onSelect: () => void actions.convert(books, to),
      };
    });
  /** Those formats, in place of the menu it was opened from. */
  const openConvertMenu = (books: Book[], at: Point) => setMenu({ at, title: t("menu.convert"), items: convertItems(books, (to) => to) });
  /** The shelves made by hand, in place of the menu it was opened from: ticked when the books are all on one. */
  const openShelvesMenu = (books: readonly Pick<Book, "id">[], at: Point) => {
    const manual = shelves.list.filter((s) => !s.search);
    setMenu({
      at,
      title: t("menu.shelves"),
      items: manual.length
        ? manual.map((shelf) => {
            const on = books.every((b) => shelf.books.includes(b.id));
            return { key: shelf.id, label: shelf.name, checked: on, onSelect: () => void putOnShelf(shelf, books, !on) };
          })
        : [{ key: "none", label: t("menu.noShelf"), disabled: true, onSelect: () => {} }],
    });
  };
  const menuActions: BookMenuActions = {
    open: openBook,
    read: readBook,
    setRead: actions.setRead,
    toRead: {
      on: (book) => !!shelves.list.find((shelf) => shelf.id === TO_READ)?.books.includes(book.id),
      run: (books, on) => void putOnShelf({ id: TO_READ }, books, on),
    },
    aside: (book, aside) => void actions.setAside(book, aside),
    organize,
    enhance,
    reveal: onPhone() ? undefined : actions.reveal,
    remove: actions.remove,
    openSeries: (name) => setView({ kind: "serie", name }),
    openAuthor,
    choose: (book) => setSelection((now) => toggled(now, book.id)),
    chooseAll,
    chooseNone: () => setSelection(NOTHING),
    takeOff: handShelf && handShelf.id !== TO_READ ? { name: handShelf.name, run: (books) => void putOnShelf(handShelf, books, false) } : undefined,
    smartShelf: smartShelf ? { name: smartShelf.name, openSearch: () => openShelfSearch(smartShelf) } : undefined,
  };
  const sendingTo = (targets: readonly SendTarget[]): BookMenuActions["send"] =>
    targets.length
      ? {
          targets,
          run: (all, to) =>
            void actions.send(
              all.map((b) => b.id),
              to,
            ),
        }
      : undefined;
  /** What the palette offers for these books: the entries of their menu, each format they can be converted into by its name (the shelves have a menu of their own). */
  const bookItems = (books: Book[], targets: readonly SendTarget[]): MenuItem[] => {
    const converting = underWay("converting");
    const items = bookMenu(
      t,
      { books, editable: !!editable, choosable: false, chosen: false },
      {
        ...menuActions,
        // (the book read is not always on the shelf whose page is under it)
        takeOff: books.some((b) => handShelf?.books.includes(b.id)) ? menuActions.takeOff : undefined,
        smartShelf: undefined,
        convert: editable ? () => {} : undefined,
        converting,
        send: sendingTo(targets),
      },
    );
    return items.flatMap((item) =>
      item.key !== "convert"
        ? [item]
        : convertItems(books, (to) => t("book.convertTo", { format: to })).map((one) => ({
            ...one,
            key: `convert-${one.key}`,
            // (one at a time: another waits for the one under way)
            ...(converting ? { disabled: true, note: t("work.seeBelow") } : {}),
          })),
    );
  };
  /** The menu of a book; of all the books chosen when it is one of them. */
  const openBookMenu = async (book: Book, at: Point, choosable = true) => {
    const chosen = choosable && selection.ids.has(book.id);
    const [books, plugged] = await Promise.all([chosen ? chosenBooks() : Promise.resolve([book]), pluggedSoon()]);
    const targets = sendTargets(plugged, known);
    setMenu({
      at,
      title: books.length === 1 ? books[0].title : t("count.books", { count: books.length }),
      items: bookMenu(
        t,
        { books, editable: !!editable, choosable: choosable && !!editable, chosen },
        {
          ...menuActions,
          shelve: editable ? (all) => openShelvesMenu(all, at) : undefined,
          convert: editable ? (all) => openConvertMenu(all, at) : undefined,
          converting: underWay("converting"),
          send: sendingTo(targets),
        },
      ),
    });
  };
  // books dropped on a shelf of the menu's column, or on the e-reader (see `dragging.ts`)
  const drops = useRef({ shelves, actions, editable, openShelvesMenu });
  useEffect(() => {
    drops.current = { shelves, actions, editable, openShelvesMenu };
  });
  useEffect(() => {
    takeDrops({
      onShelf: (id, ids) => {
        const { shelves, editable } = drops.current;
        const shelf = shelves.list.find((s) => s.id === id);
        if (!shelf || !editable) return;
        // (a smart shelf holds what its search finds: said, so that a drop there is not taken for a fault)
        if (shelf.search) {
          say(t("shelves.smartTakesNone", { name: shelf.name }));
          return;
        }
        // (all there already: nothing is done, and no "Undo" is offered for another gesture)
        if (ids.every((b) => shelf.books.includes(b))) {
          say(t("shelves.already", { count: ids.length, name: shelf.name }));
          return;
        }
        void shelves.put(shelf.id, ids, true).then((done) => done && sayPut(done, ids, true));
      },
      onReader: (device, ids) => void drops.current.actions.send(ids, { by: "cable", device }),
      onShelves: (ids, at) => {
        if (drops.current.editable)
          drops.current.openShelvesMenu(
            ids.map((id) => ({ id })),
            at,
          );
      },
    });
    return () => takeDrops(null);
  }, [t]);
  const openSeriesMenu = async (name: string, at: Point) => {
    const books = await booksOfGroup({ series: name });
    setMenu({
      at,
      title: name,
      items: groupMenu(t, books, !!editable, {
        open: () => setView({ kind: "serie", name }),
        setRead: actions.setRead,
        organize: (all) => organize(all, name),
        enhance,
        check: () => startWatch(true, [name]),
      }),
    });
  };
  const openAuthorMenu = async (name: string, at: Point) => {
    const books = await booksOfGroup({ author: name });
    // (under the name the most of their books give them, whatever way it was written where the menu was asked)
    const shown = authorNames(books).get(personOf(name)) ?? name;
    setMenu({
      at,
      title: shown,
      items: groupMenu(t, books, !!editable, { open: () => openAuthor(shown), setRead: actions.setRead, organize: (all) => organize(all, shown), enhance }),
    });
  };
  /** The menu of a shelf: open it, rename it, show it in the menu at the left, delete it. */
  const openShelfMenu = (shelf: Shelf, at: Point) => {
    setMenu({
      at,
      title: shelf.name,
      items: shelfMenu(t, shelf, {
        open: () => openShelf(shelf.id),
        rename: () => openShelf(shelf.id, true),
        pin: (pinned) => void shelves.change(shelf.id, { pinned }),
        remove: async () => {
          if (!(await confirmFirst(t("shelves.removeConfirm", { name: shelf.name }), { yes: t("shelves.remove"), no: t("book.cancel"), danger: true }))) return;
          const gone = await shelves.remove(shelf.id);
          if (!gone) return;
          shelfRemoved(shelf);
          sayWhereItWent(gone, { shelf: shelf.name });
        },
      }),
    });
  };
  return { menu, setMenu, bookItems, openBookMenu, openSeriesMenu, openAuthorMenu, openShelfMenu };
}

/** What the keys that work wherever one is do, as the page is now. */
export interface WindowKeys {
  /** Back (-1) or forward (1). */
  travel: (by: -1 | 1) => void;
  /** A library is there (the palette opens only then). */
  ready: boolean;
  /** Ctrl+K: the palette, for the books chosen or the one the keyboard is on. */
  palette: (target: EventTarget | null) => void;
  /** "?": the list of the shortcuts. */
  shortcuts: () => void;
  chooseAll: () => boolean;
  /** Ctrl+Shift+F: the page "In the text". */
  text: () => void;
  remove: (target: EventTarget | null) => void;
  /** E: the dialog of the books chosen, or of the book the keyboard is on (see `editBooks.ts`). */
  edit: (target: EventTarget | null) => void;
  escape: () => void;
  /** Ctrl+Z takes back the newest gesture (`back`), Ctrl+Shift+Z does it again (see `undo.ts`). */
  undo: (back: boolean) => void;
}

/**
 * The keys that work wherever one is, and the mouse's back and forward buttons. `live` says
 * whether a book is being read (it has its own keys); `searchRef` is the library's search field.
 */
export function useWindowKeys(now: WindowKeys, live: RefObject<{ reading: boolean }>, searchRef: RefObject<HTMLInputElement | null>) {
  const keys = useLatest(now);
  useEffect(() => {
    // Whether something was laid over the page when the key or the button was pressed, seen
    // before anything else hears it: a panel that closes itself on that same Escape or click
    // (the filters, the shelves) is gone by the time the page would ask.
    let over = false;
    const before = () => {
      over = layered();
    };
    const key = (e: KeyboardEvent) => {
      const now = keys.current;
      const ctrl = e.ctrlKey || e.metaKey;
      const letter = e.key.toLowerCase();
      if (ctrl && !e.altKey && !e.shiftKey && letter === "k") {
        e.preventDefault();
        if (now.ready && !over && !layered()) now.palette(e.target);
        return;
      }
      if (e.defaultPrevented || over || layered()) return;
      // (in a field of a Mac, ⌥ and an arrow go from word to word)
      const words = onMac() && typing(e.target);
      if ((e.altKey && !ctrl && !words && (e.key === "ArrowLeft" || e.key === "ArrowRight")) || e.key === "BrowserBack" || e.key === "BrowserForward") {
        e.preventDefault();
        now.travel(e.key === "ArrowLeft" || e.key === "BrowserBack" ? -1 : 1);
        return;
      }
      if (asksShortcuts(e) && !typing(e.target)) {
        e.preventDefault();
        now.shortcuts();
        return;
      }
      // (a book being read has its own keys)
      if (live.current.reading) return;
      if (ctrl && e.shiftKey && !e.altKey && letter === "f") {
        e.preventDefault();
        if (now.ready) now.text();
        return;
      }
      if ((ctrl && !e.altKey && letter === "f") || (e.key === "/" && !ctrl && !e.altKey && !typing(e.target))) {
        if (!searchRef.current) return;
        e.preventDefault();
        searchRef.current.focus();
        searchRef.current.select();
        return;
      }
      if (typing(e.target) || e.altKey) return;
      if (ctrl && letter === "z") {
        e.preventDefault();
        now.undo(!e.shiftKey);
        return;
      }
      if (ctrl && letter === "a") {
        if (now.chooseAll()) e.preventDefault();
      } else if ((e.key === "Delete" || (e.key === "Backspace" && onMac())) && !ctrl) now.remove(e.target);
      else if (letter === "e" && !ctrl && !e.shiftKey) {
        e.preventDefault();
        now.edit(e.target);
      } else if (e.key === "Escape") now.escape();
    };
    // (the side buttons: what was over the page is seen when the button goes down)
    let overAtPress = false;
    const press = (e: PointerEvent) => {
      if (e.button === 3 || e.button === 4) overAtPress = layered();
    };
    const mouse = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      if (e.type === "mouseup" && !overAtPress && !layered()) keys.current.travel(e.button === 3 ? -1 : 1);
    };
    window.addEventListener("keydown", before, true);
    window.addEventListener("pointerdown", press, true);
    window.addEventListener("keydown", key);
    window.addEventListener("mousedown", mouse);
    window.addEventListener("mouseup", mouse);
    return () => {
      window.removeEventListener("keydown", before, true);
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("keydown", key);
      window.removeEventListener("mousedown", mouse);
      window.removeEventListener("mouseup", mouse);
    };
  }, [keys, live, searchRef]);
}
