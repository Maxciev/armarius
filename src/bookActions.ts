// What is done to one book or to all the books chosen, from the bar under the wall, the
// right-click menu and the keyboard.

import { useCallback, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import type { Book, BookDetails } from "./types";
import { confirmFirst } from "./dialogs";
import { enhanceMany } from "./components/EnhanceBar";
import { errorMessage } from "./library";

/** How many failures are named one by one; the others are counted. */
const NAMED = 10;

/**
 * What is said when books were not all changed: a single book's own failure as it is; for
 * several, each book with what went wrong.
 */
export function failures(failed: { book: Book; error: unknown }[], total: number): unknown {
  if (total === 1 && failed.length === 1) return failed[0].error;
  const named = failed.slice(0, NAMED).map(({ book, error }) => `“${book.title}” (${errorMessage(error)})`);
  const more = failed.length > NAMED ? ` … (+${failed.length - NAMED})` : "";
  return { code: "booksFailed", detail: `${named.join("; ")}${more}` };
}

interface Options {
  /** The books as the commands gave them back: they alone change in the library shown. */
  changed: (books: Book[]) => void;
  /** Books that left the library. */
  dropped: (ids: number[]) => void;
  /** Says what was done. */
  say: (message: string) => void;
  fail: (error: unknown) => void;
}

export interface Progress {
  done: number;
  total: number;
}

export function useBookActions({ changed, dropped, say, fail }: Options) {
  const { t, i18n } = useTranslation();
  const [busy, setBusy] = useState<Progress | null>(null);
  const running = useRef(false);

  /**
   * Does the same thing to each book in turn; what failed is said once all are done. `change`
   * gives back the book as it is now, or null when it left the library; the library shown then
   * changes those books alone, once, at the end.
   */
  const each = useCallback(
    async (books: Book[], change: (book: Book) => Promise<Book | null>): Promise<number> => {
      if (running.current || !books.length) return 0;
      running.current = true;
      let done = 0;
      let ok = 0;
      const now: Book[] = [];
      const gone: number[] = [];
      const failed: { book: Book; error: unknown }[] = [];
      let shown = 0;
      // (one book is changed at once: no bar for it)
      if (books.length > 1) setBusy({ done, total: books.length });
      try {
        for (const book of books) {
          try {
            const after = await change(book);
            if (after) now.push(after);
            else gone.push(book.id);
            ok += 1;
          } catch (e) {
            failed.push({ book, error: e });
          }
          done += 1;
          // how far it is, a few times a second: the wall is not drawn again for each book
          if (books.length > 1 && performance.now() - shown > 150) {
            shown = performance.now();
            setBusy({ done, total: books.length });
          }
        }
      } finally {
        running.current = false;
        setBusy(null);
      }
      changed(now);
      dropped(gone);
      if (failed.length) fail(failures(failed, books.length));
      return ok;
    },
    [changed, dropped, fail],
  );

  return useMemo(() => {
    const nf = new Intl.NumberFormat(i18n.language);
    return {
      busy,
      /** Marks the books as read, or as not read. */
      setRead: (books: Book[], read: boolean) => each(books, (book) => invoke<Book>("book_set_read", { id: book.id, read })),

      /** Removes the books from the library, once the user has agreed: their folders go to the recycle bin. */
      async remove(books: Book[]): Promise<number> {
        if (!books.length || running.current) return 0;
        const question = books.length === 1 ? t("book.removeConfirm", { title: books[0].title }) : t("selection.removeConfirm", { count: books.length });
        if (!(await confirmFirst(question))) return 0;
        const removed = await each(books, async (book) => {
          // the number still names the book that was chosen (the index may have been built again)
          const now = (await invoke<BookDetails>("book_details", { id: book.id })).book;
          if (now.uuid !== book.uuid || now.path !== book.path) throw { code: "bookNotInLibrary", detail: book.title };
          await invoke("book_remove", { id: book.id });
          return null;
        });
        if (removed === 1 && books.length === 1) say(t("book.removed", { title: books[0].title }));
        else if (removed) say(t("selection.removed", { count: removed }));
        return removed;
      },

      /** Puts the books' covers in the line of those to sharpen (the small ones only). */
      async enhance(books: Book[]) {
        try {
          const added = await enhanceMany(
            t,
            books.filter((b) => b.hasCover).map((b) => ({ book: b.id })),
          );
          if (added !== null) say(added ? t("enhance.queued", { count: added, n: nf.format(added) }) : t("enhance.noneSmall"));
        } catch (e) {
          fail(e);
        }
      },

      /** Shows the book's folder in the system's file manager. */
      async reveal(book: Book) {
        try {
          await revealItemInDir((await invoke<BookDetails>("book_details", { id: book.id })).folder);
        } catch (e) {
          fail(e);
        }
      },
    };
  }, [busy, each, t, i18n.language, say, fail]);
}

export type BookActions = ReturnType<typeof useBookActions>;
