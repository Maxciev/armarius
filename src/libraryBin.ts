// What the window says when something removed did not go to the system's recycle bin but to the
// library's own (`.armarius/bin`): on a disk without a recycle bin (a network share, a USB
// stick), nothing is deleted for good without a question. The page that shows the library's bin
// is to come; until then the message says where to find it.

import i18n from "i18next";
import { say } from "./messages";
import { LIBRARY_BIN, type Gone } from "./types";

/** What went to the library's bin: one book, several, the copies a merge set aside, a shelf. */
export type InLibraryBin = { book: string } | { books: true } | { copies: true } | { shelf: string };

/**
 * Says where a removal went when it was the library's bin, and nothing otherwise. Called after
 * the removal itself was said, so that it shows on top.
 */
export function sayWhereItWent(gone: Gone | null | undefined | false, what: InLibraryBin): void {
  if (gone !== "libraryBin") return;
  const place = LIBRARY_BIN;
  if ("book" in what) say(i18n.t("libraryBin.book", { title: what.book, place }), { about: what.book });
  else if ("shelf" in what) say(i18n.t("libraryBin.shelf", { name: what.shelf, place }), { about: what.shelf });
  else if ("books" in what) say(i18n.t("libraryBin.books", { place }));
  else say(i18n.t("libraryBin.copies", { place }));
}
