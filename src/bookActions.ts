// What is done to one book or to all the books chosen, from the bar under the wall, the
// right-click menu and the keyboard.

import { useCallback, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useTranslation } from "react-i18next";
import type { Book, BookDetails, MergeDone, MergePicks, Settings } from "./types";
import { confirmFirst } from "./dialogs";
import { enhanceMany } from "./components/EnhanceBar";
import { errorMessage } from "./library";
import { sayWhereItWent } from "./libraryBin";
import { say as sayInList, sayFailed } from "./messages";
import { readerLabel } from "./readers";
import { sendByMail, sendChosen, type MailAccountWays, type SendTarget } from "./sending";
import { setAside } from "./readingLife";
import { sayDone, sayWhat } from "./undo";
import { doing, over } from "./underWay";
import type { Change } from "./editBooks";
import { tidyName } from "./questions";

/** The formats several books can be converted into, as `convert/plan.rs` writes them. */
export const CONVERTIBLE = ["EPUB", "KEPUB", "AZW3"] as const;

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
  /** The settings, for the mail account (null until they are read). */
  settings: Settings | null;
  /** Leads to where the mail account is set up, and takes in that its sign-in was lost. */
  mailAccount: MailAccountWays;
  /** Books were sent: what each reader holds is read again (their dots). */
  sent: () => void;
}

export interface Progress {
  done: number;
  total: number;
}

/** What `books_to_each` does to each book, or the change `books_edit` writes into each. */
type ToEach = "read" | "unread" | "remove" | { change: Change };

/** What `convert_books` did. */
interface EachConverted {
  changed: Book[];
  /** Those that had the format already, left as they were. */
  had: number[];
  failed: { id: number; error: { code: string; detail: string } }[];
  stopped: boolean;
}

/** What `books_to_each` did. */
interface EachDone {
  changed: Book[];
  removed: number[];
  /** Those of them that went to the library's bin, not the system's (the disk has none). */
  libraryBin: number[];
  failed: { id: number; error: { code: string; detail: string } }[];
  /** Stopped before the last book: the books after were not touched. */
  stopped: boolean;
}

export function useBookActions({ changed, dropped, say, fail, settings, mailAccount, sent }: Options) {
  const { t, i18n } = useTranslation();
  // what the mail account lacks, if anything: nothing is said to be lacking until the settings are read
  const lacking = !settings ? null : !settings.mail ? "mailNoAccount" : settings.mail.signIn ? (settings.hasMailSession ? null : "mailSignInLost") : settings.hasMailPassword ? null : "mailNoPassword";
  const [busy, setBusy] = useState<Progress | null>(null);
  // the gesture on several books that runs now, if one does: it ends when this does
  const running = useRef<Promise<void> | null>(null);

  /**
   * Waits for the gesture that runs, if one does, said once ("waiting for its turn"), then is the
   * one that runs until the function given back is called. A gesture made meanwhile is never
   * dropped (session 75d of the audit: an edit of several books made while a thousand were being
   * marked as read was lost, its dialog closed, nothing said).
   */
  const takeTurn = useCallback(async (): Promise<() => void> => {
    let said = false;
    while (running.current) {
      if (!said) say(t("gesture.waiting"));
      said = true;
      await running.current;
    }
    let release = () => {};
    running.current = new Promise<void>((done) => (release = done));
    return () => {
      running.current = null;
      release();
    };
  }, [say, t]);

  /**
   * Does the same thing to each book, in one command that can be stopped (`stop`): each book is
   * looked up again by its number and its card's id just before it changes. The library shown
   * then changes those books alone, once, at the end; what failed is said then. How many books
   * were done, and how many of them went to the library's bin. Made while another runs, it waits
   * for its turn.
   */
  const toEach = useCallback(
    async (books: Book[], what: ToEach): Promise<{ count: number; libraryBin: number }> => {
      if (!books.length) return { count: 0, libraryBin: 0 };
      const ended = await takeTurn();
      // (one book is changed at once: no bar for it)
      const several = books.length > 1;
      if (several) setBusy({ done: 0, total: books.length });
      // (an edit of several books is shown under "under way" too, with its Stop)
      const editing = typeof what === "object";
      let unlisten: (() => void) | null = null;
      try {
        unlisten = several
          ? await listen<[number, number]>("books-each", (e) => {
              setBusy({ done: e.payload[0], total: e.payload[1] });
              if (editing) doing({ kind: "editing", done: e.payload[0], total: e.payload[1] }, { run: () => invoke("cancel_books_to_each"), failed: "editMany.notStopped" });
            })
          : null;
        const chosen = books.map((b) => ({ id: b.id, uuid: b.uuid ?? "" }));
        const done = editing ? await invoke<EachDone>("books_edit", { books: chosen, change: what.change }) : await invoke<EachDone>("books_to_each", { books: chosen, what });
        changed(done.changed);
        dropped(done.removed);
        const byId = new Map(books.map((b) => [b.id, b]));
        const failed = done.failed.flatMap(({ id, error }) => {
          const book = byId.get(id);
          // (the number names another book now: the one chosen is named by its title)
          return book ? [{ book, error: error.code === "bookNotInLibrary" ? { ...error, detail: book.title } : error }] : [];
        });
        if (failed.length) fail(failures(failed, books.length));
        const count = done.changed.length + done.removed.length;
        if (done.stopped) say(t("selection.stopped", { done: count + done.failed.length, total: books.length }));
        return { count, libraryBin: done.libraryBin.length };
      } catch (e) {
        fail(e);
        return { count: 0, libraryBin: 0 };
      } finally {
        unlisten?.();
        if (editing) over("editing");
        setBusy(null);
        ended();
      }
    },
    [changed, dropped, fail, say, t, takeTurn],
  );

  return useMemo(() => {
    const nf = new Intl.NumberFormat(i18n.language);
    return {
      busy,
      /** Marks the books as read, or as not read. */
      async setRead(books: Book[], read: boolean) {
        const { count } = await toEach(books, read ? "read" : "unread");
        if (count) await sayDone(sayWhat({ kind: read ? "read" : "unread", count, name: books.length === 1 ? books[0].title : "" }));
        return count;
      },

      /** Sets a book aside, or takes it up again. */
      async setAside(book: Book, aside: boolean) {
        try {
          changed([await setAside(book.id, aside)]);
          await sayDone(sayWhat({ kind: aside ? "aside" : "notAside", count: 1, name: book.title }));
        } catch (e) {
          fail(e);
        }
      },

      /**
       * Writes the same change into each book (the dialog of the books chosen), in their order: one
       * gesture, said with "Undo". How many books changed.
       */
      async edit(books: Book[], change: Change) {
        const { count } = await toEach(books, { change });
        if (count) await sayDone(sayWhat({ kind: "editMany", count, name: count === 1 && books.length === 1 ? books[0].title : "" }));
        return count;
      },

      /**
       * Renames a tag on every book that has it, or makes it one with the tag `to` names
       * (`tag_rename`, the Tags page): one write a book, under "under way" with its Stop, one
       * gesture said with "Undo". How many books changed.
       */
      async renameTag(from: string, to: string) {
        const ended = await takeTurn();
        let total = 0;
        let unlisten = () => {};
        try {
          unlisten = await listen<[number, number]>("books-each", (e) => {
            total = e.payload[1];
            doing({ kind: "editing", done: e.payload[0], total }, { run: () => invoke("cancel_books_to_each"), failed: "editMany.notStopped" });
          });
          const done = await invoke<EachDone>("tag_rename", { from, to });
          changed(done.changed);
          const failed = done.failed;
          if (failed.length)
            fail(
              failed.length === 1
                ? failed[0].error
                : {
                    code: "booksFailed",
                    detail: failed
                      .slice(0, NAMED)
                      .map(({ id, error }) => `${id} (${errorMessage(error)})`)
                      .join("; "),
                  },
            );
          const count = done.changed.length;
          if (done.stopped) say(t("selection.stopped", { done: count + failed.length, total }));
          if (count) await sayDone(sayWhat({ kind: "tagRenamed", count, name: tidyName(to) }));
          return count;
        } catch (e) {
          fail(e);
          return 0;
        } finally {
          unlisten();
          over("editing");
          ended();
        }
      },

      /**
       * Makes books that are the same one into one (`books_merge`): the kept book receives the
       * others' formats and, field by field, what was chosen; the others' folders go to the bin.
       * One gesture, said with "Undo".
       */
      async merge(keep: Book, others: { book: Book; picks: MergePicks }[], done?: () => void): Promise<MergeDone | null> {
        if (!others.length) return null;
        const ended = await takeTurn();
        try {
          const merged = await invoke<MergeDone>("books_merge", { keep: keep.id, others: others.map(({ book, picks }) => ({ id: book.id, picks })) });
          changed([merged.book]);
          dropped(merged.gone);
          await sayDone([t("merge.done", { title: merged.book.title }), merged.formats.length ? t("dup.doneFormats", { formats: merged.formats.join(", ") }) : ""].filter(Boolean).join(" "));
          sayWhereItWent(merged.libraryBin ? "libraryBin" : null, { copies: true });
          return merged;
        } catch (e) {
          fail(e);
          return null;
        } finally {
          ended();
          done?.();
        }
      },

      /**
       * Converts the books into `to`, one after the other, each from its best file, kept in its
       * folder beside it: one line under "under way", with its Stop. Not a gesture Ctrl+Z takes
       * back. How many books were given the format.
       */
      async convert(books: Book[], to: string) {
        if (!books.length) return 0;
        const stop = { run: () => invoke("cancel_convert"), failed: "said.convertNotStopped" };
        const total = books.length;
        doing({ kind: "converting", title: books[0].title, to, percent: 0, done: 0, total }, stop);
        const unlisten = await listen<[number, number, string, number]>("books-convert", (e) => {
          const [done, all, title, percent] = e.payload;
          if (title) doing({ kind: "converting", title, to, percent, done, total: all }, stop);
        });
        const one = total === 1 ? books[0].title : undefined;
        try {
          const done = await invoke<EachConverted>("convert_books", { books: books.map((b) => ({ id: b.id, uuid: b.uuid ?? "" })), to });
          changed(done.changed);
          const byId = new Map(books.map((b) => [b.id, b]));
          const failed = done.failed.flatMap(({ id, error }) => {
            const book = byId.get(id);
            return book ? [{ book, error: error.code === "bookNotInLibrary" ? { ...error, detail: book.title } : error }] : [];
          });
          const made = done.changed.length;
          // (one message: what was made, and what was left as it was)
          const what = [
            made ? (one ? t("convert.done", { format: to }) : t("convert.doneMany", { count: made, format: to })) : "",
            done.had.length ? (one ? t("convert.hadOne", { format: to }) : t("convert.had", { count: done.had.length, format: to })) : "",
          ].filter(Boolean);
          if (what.length) sayInList(what.join(" "), { about: one });
          if (failed.length) sayFailed(t("said.convertFailed", { format: to }), failures(failed, total), { about: one });
          if (done.stopped) sayInList(t("selection.stopped", { done: made + done.had.length + done.failed.length, total }));
          return made;
        } catch (e) {
          // (stopped by the user: nothing was made, and nothing failed)
          if ((e as { code?: string } | null)?.code !== "cancelled") sayFailed(t("said.convertFailed", { format: to }), e, { about: one });
          return 0;
        } finally {
          unlisten();
          over("converting");
        }
      },

      /**
       * Sends the books to a reader plugged in, or by mail to one that has an address, converting
       * first what it cannot open once the user said so: under "under way", with its Stop. Not a
       * gesture Ctrl+Z takes back. `format`: the one file chosen by hand, by mail. With no mail
       * account yet, it leads to where it is set up.
       */
      async send(ids: number[], to: SendTarget, format: string | null = null) {
        if (to.by === "mail" && lacking) {
          say(t(`errors.${lacking}`));
          mailAccount.open();
          return 0;
        }
        const report = to.by === "mail" ? await sendByMail(to.reader, ids, mailAccount, format) : await sendChosen(to.device, readerLabel({ name: to.device.name }, t("reader.title")), ids);
        if (report?.sent.length) sent();
        return report?.sent.length ?? 0;
      },

      /** Stops the books being marked, removed or edited, after the one being done. */
      stop() {
        invoke("cancel_books_to_each").catch(fail);
      },

      /** Removes the books from the library, once the user has agreed: their folders go to the recycle bin. */
      async remove(books: Book[]): Promise<number> {
        if (!books.length) return 0;
        const question = books.length === 1 ? t("book.removeConfirm", { title: books[0].title }) : t("selection.removeConfirm", { count: books.length });
        if (!(await confirmFirst(question, { yes: t("settings.remove"), no: t("book.cancel"), danger: true }))) return 0;
        const { count: removed, libraryBin } = await toEach(books, "remove");
        const one = removed === 1 && books.length === 1;
        // (all in the library's bin: the recycle bin is not named)
        if (libraryBin < removed) await sayDone(one ? t("book.removed", { title: books[0].title }) : t("selection.removed", { count: removed }));
        if (libraryBin) sayWhereItWent("libraryBin", one ? { book: books[0].title } : { books: true });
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
  }, [busy, toEach, takeTurn, t, i18n.language, say, fail, changed, dropped, lacking, mailAccount, sent]);
}

export type BookActions = ReturnType<typeof useBookActions>;
