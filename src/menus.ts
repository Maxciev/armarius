// What the right-click menus offer: on a book (or on the books chosen), a series, an author, a shelf, a tag.

import type { TFunction } from "i18next";
import type { Book } from "./types";
import type { Shelf } from "./finding";
import type { MenuItem } from "./components/ContextMenu";
import { readableFormat } from "./reading";
import { keyName } from "./keys";
import { editBooks } from "./editBooks";
import { mergeTwo } from "./merge";
import { sendLabel, targetKey, type SendTarget } from "./sending";

export interface BookMenuActions {
  open: (book: Book) => void;
  read: (book: Book) => void;
  setRead: (books: Book[], read: boolean) => void;
  /** Puts books on "To read", or takes them off it; which of them are on it. */
  toRead?: { on: (book: Book) => boolean; run: (books: Book[], on: boolean) => void };
  /** Sets a book aside, or takes it up again. */
  aside?: (book: Book, aside: boolean) => void;
  organize: (books: Book[]) => void;
  /** Not on a phone, which has neither the engine that sharpens a cover nor folders to show. */
  enhance?: (books: Book[]) => void;
  reveal?: (book: Book) => void;
  remove: (books: Book[]) => void;
  openSeries: (name: string) => void;
  openAuthor: (name: string) => void;
  /** Chooses the book (the first of a selection), or all those shown. */
  choose: (book: Book) => void;
  chooseAll: () => void;
  chooseNone: () => void;
  /** Opens the list of the shelves made by hand, to put the books on one or take them off. */
  shelve?: (books: Book[]) => void;
  /** The e-readers plugged in, then those sent to by mail, each offered to send the books to (none: not offered). */
  send?: { targets: readonly SendTarget[]; run: (books: Book[], to: SendTarget) => void };
  /** Opens the list of the formats the books can be converted into. */
  convert?: (books: Book[]) => void;
  /** A conversion is under way: another waits for it (one at a time). */
  converting?: boolean;
  /** On the page of a shelf made by hand: takes the books off it. */
  takeOff?: { name: string; run: (books: Book[]) => void };
  /** On the page of a smart shelf: its books follow its search, none is taken off by hand; its search can be changed. */
  smartShelf?: { name: string; openSearch: () => void };
}

interface BookMenuOptions {
  /** The books the menu acts on: the one pointed at, or all those chosen when it is one of them. */
  books: Book[];
  /** False for a library that is only read: nothing can be changed. */
  editable: boolean;
  /** Books can be chosen on this page. */
  choosable: boolean;
  /** The menu was opened on books already chosen. */
  chosen: boolean;
}

export function bookMenu(t: TFunction, { books, editable, choosable, chosen }: BookMenuOptions, act: BookMenuActions): MenuItem[] {
  const one = books.length === 1 ? books[0] : null;
  const items: MenuItem[] = [];
  if (one) {
    items.push({ key: "open", label: t("menu.open"), keys: keyName(t, "enter"), onSelect: () => act.open(one) });
    items.push({ key: "read", label: t("reading.read"), disabled: !readableFormat(one), onSelect: () => act.read(one) });
    if (one.series) items.push({ key: "series", label: t("menu.series", { name: one.series }), separated: true, onSelect: () => act.openSeries(one.series!) });
    one.authors
      .slice(0, 3)
      .forEach((author, i) => items.push({ key: `author-${author}`, label: t("menu.author", { name: author }), separated: i === 0 && !one.series, onSelect: () => act.openAuthor(author) }));
  }
  if (editable) {
    const first = items.length;
    // (both when several books are chosen: some may be read and others not)
    items.push({ key: "edit", label: t("editMany.open"), keys: "E", onSelect: () => editBooks(books) });
    if (!one || one.read !== "read") items.push({ key: "markRead", label: t("book.markRead"), onSelect: () => act.setRead(books, true) });
    if (!one || one.read === "read") items.push({ key: "markUnread", label: t("book.markUnread"), onSelect: () => act.setRead(books, false) });
    if (act.toRead) {
      const all = books.every(act.toRead.on);
      items.push({ key: "toRead", label: t(all ? "readingLife.readNextOff" : "readingLife.readNext"), onSelect: () => act.toRead!.run(books, !all) });
    }
    if (one && one.read !== "read" && act.aside)
      items.push({ key: "aside", label: t(one.read === "aside" ? "readingLife.resume" : "readingLife.setAside"), onSelect: () => act.aside!(one, one.read !== "aside") });
    items.push({ key: "organize", label: t(one ? "collect.thisBook" : "collect.theseBooks"), onSelect: () => act.organize(books) });
    if (books.length === 2) items.push({ key: "merge", label: t("merge.open"), onSelect: () => mergeTwo(books) });
    if (act.shelve) items.push({ key: "shelves", label: t("menu.shelves"), onSelect: () => act.shelve!(books) });
    if (act.takeOff) items.push({ key: "takeOff", label: t("menu.takeOff", { name: act.takeOff.name }), onSelect: () => act.takeOff!.run(books) });
    if (act.smartShelf) {
      items.push({ key: "takeOff", label: t("menu.takeOff", { name: act.smartShelf.name }), note: t("menu.smartShelfNote"), disabled: true, onSelect: () => {} });
      items.push({ key: "openSearch", label: t("shelves.openSearch"), onSelect: act.smartShelf.openSearch });
    }
    if (act.convert) items.push({ key: "convert", label: t("menu.convert"), disabled: act.converting, note: act.converting ? t("work.seeBelow") : undefined, onSelect: () => act.convert!(books) });
    if (act.enhance) items.push({ key: "enhance", label: t(one ? "book.enhance" : "enhance.batch"), disabled: !books.some((b) => b.hasCover), onSelect: () => act.enhance!(books) });
    if (one && act.reveal) items.push({ key: "reveal", label: t("book.openFolder"), onSelect: () => act.reveal!(one) });
    if (items[first]) items[first].separated = first > 0;
  }
  // (sending changes nothing in the library: offered for a library that is only read, too)
  const send = act.send;
  if (send) send.targets.forEach((to, i) => items.push({ key: `send-${targetKey(to)}`, label: sendLabel(to), separated: i === 0 && items.length > 0, onSelect: () => send.run(books, to) }));
  if (choosable) {
    const first = items.length;
    if (!chosen && one) items.push({ key: "choose", label: t("menu.choose"), keys: keyName(t, "space"), onSelect: () => act.choose(one) });
    items.push({ key: "all", label: t("selection.all"), keys: `${keyName(t, "ctrl")}+A`, onSelect: act.chooseAll });
    if (chosen) items.push({ key: "none", label: t("selection.clear"), keys: keyName(t, "esc"), onSelect: act.chooseNone });
    if (items[first]) items[first].separated = first > 0;
  }
  if (editable) items.push({ key: "remove", label: t("book.remove"), keys: keyName(t, "delete"), danger: true, separated: true, onSelect: () => act.remove(books) });
  return items;
}

export interface GroupMenuActions {
  open: () => void;
  setRead: (books: Book[], read: boolean) => void;
  organize: (books: Book[]) => void;
  /** Not on a phone. */
  enhance?: (books: Book[]) => void;
  /** Asks the sources for new volumes of the series (a series only). */
  check?: () => void;
}

/** The menu of a series or of an author: what is done applies to all their books. */
export function groupMenu(t: TFunction, books: Book[], editable: boolean, act: GroupMenuActions): MenuItem[] {
  const items: MenuItem[] = [{ key: "open", label: t("menu.open"), keys: keyName(t, "enter"), onSelect: act.open }];
  if (act.check) items.push({ key: "check", label: t("missing.checkSeries"), onSelect: act.check });
  if (editable) {
    items.push({ key: "markRead", label: t("menu.allRead"), separated: true, disabled: books.every((b) => b.read === "read"), onSelect: () => act.setRead(books, true) });
    items.push({ key: "markUnread", label: t("menu.allUnread"), disabled: !books.some((b) => b.read === "read"), onSelect: () => act.setRead(books, false) });
    items.push({ key: "organize", label: t("collect.theseBooks"), onSelect: () => act.organize(books) });
    if (act.enhance) items.push({ key: "enhance", label: t("enhance.batch"), disabled: !books.some((b) => b.hasCover), onSelect: () => act.enhance!(books) });
  }
  return items;
}

export interface ShelfMenuActions {
  open: () => void;
  rename: () => void;
  /** Shows the shelf in the menu at the left, or no longer. */
  pin: (pinned: boolean) => void;
  remove: () => void;
}

/** The menu of a shelf (its name in the menu at the left, in the list of shelves, at the top of its page). */
export function shelfMenu(t: TFunction, shelf: Shelf, act: ShelfMenuActions): MenuItem[] {
  return [
    { key: "open", label: t("menu.open"), keys: keyName(t, "enter"), onSelect: act.open },
    { key: "rename", label: t("shelves.rename"), separated: true, onSelect: act.rename },
    { key: "pin", label: t("shelves.pinned"), checked: shelf.pinned, onSelect: () => act.pin(!shelf.pinned) },
    { key: "remove", label: t("shelves.remove"), danger: true, separated: true, onSelect: act.remove },
  ];
}

export interface TagMenuActions {
  /** The Library, filtered on the tag. */
  open: () => void;
  /** Its name changed on every book that has it, or the tag made one with another. */
  rename: () => void;
}

/** The menu of a tag, on the Tags page. */
export function tagMenu(t: TFunction, editable: boolean, act: TagMenuActions): MenuItem[] {
  const items: MenuItem[] = [{ key: "open", label: t("menu.open"), keys: keyName(t, "enter"), onSelect: act.open }];
  if (editable) items.push({ key: "rename", label: t("tags.renameOpen"), keys: "F2", separated: true, onSelect: act.rename });
  return items;
}
