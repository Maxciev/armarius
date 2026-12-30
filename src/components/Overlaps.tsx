import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { sayFailed } from "../messages";
import { sayWhereItWent } from "../libraryBin";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, DuplicateGroup, Gone, LibraryView, OverlapsFound } from "../types";
import { errorMessage, thumbUrl } from "../library";
import { readableFormat } from "../reading";
import { confirmFirst } from "../dialogs";
import { useLibraryEvents, type LibraryEvents } from "../libraryEvents";

interface Props {
  lib: LibraryView;
  /** What changed in the library: books that left it are no longer shown. */
  events: LibraryEvents;
  /** Opens a book in Armarius's reader. */
  onRead: (book: Book) => void;
  /** Opens a book's page. */
  onOpenBook: (book: Book) => void;
  /** A book was removed from the library (its folder is in the recycle bin). */
  onRemoved: (title: string) => void;
  /** The cases "Duplicates" lists: two books that are the same text are said to be there too. */
  duplicates: DuplicateGroup[];
  /** The texts were compared, or two books set apart: what "Duplicates" lists may have changed. */
  onCompared: () => void;
}

// what was found last, kept while Armarius is open: coming back from a book's page shows it again
let last: OverlapsFound | null = null;

/**
 * "Books found in others", in "To organize": a collection and the stories published elsewhere,
 * an omnibus and its volumes, the same book under two titles. Armarius compares the text of
 * the books; it removes nothing by itself: the user reads, looks at each book, and decides. A
 * book can be removed from here, once the user said yes: its folder goes to the recycle bin.
 */
export function Overlaps({ lib, events, onRead, onOpenBook, onRemoved, duplicates, onCompared }: Props) {
  const { t, i18n } = useTranslation();
  const [found, setFound] = useState<OverlapsFound | null>(last);
  const [running, setRunning] = useState<{ done: number; total: number } | null>(null);
  const [error, setError] = useState<unknown>(null);
  const nf = new Intl.NumberFormat(i18n.language);
  const percent = new Intl.NumberFormat(i18n.language, { style: "percent" });
  const listed = (a: Book, b: Book) => duplicates.some((group) => [a, b].every((book) => group.books.some((twin) => twin.book.id === book.id)));

  // books that left the library since are no longer shown: asked of the index when found, and when books go
  const [here, setHere] = useState<Set<number> | null>(null);
  const foundIds = useMemo(() => [...new Set((found?.wholes ?? []).flatMap((w) => [w.book.id, ...w.parts.map((p) => p.book.id)]))], [found]);
  const lookHere = useCallback(() => {
    if (!foundIds.length) return;
    invoke<Book[]>("library_lines", { ids: foundIds }).then(
      (books) => setHere(new Set(books.map((b) => b.id))),
      () => {},
    );
  }, [foundIds]);
  useEffect(lookHere, [lookHere, lib.importedAt]);
  useLibraryEvents(events, (event) => {
    if (event.kind !== "books") lookHere();
  });
  const isHere = (id: number) => !here || here.has(id);
  const wholes = (found?.wholes ?? []).filter((w) => isHere(w.book.id)).map((w) => ({ ...w, parts: w.parts.filter((p) => isHere(p.book.id)) }));
  const shown = wholes.filter((w) => w.parts.length);

  useEffect(() => {
    last = found;
  }, [found]);

  const find = async () => {
    setError(null);
    setRunning({ done: 0, total: 0 });
    const unlisten = await listen<[number, number]>("overlaps", (e) => setRunning({ done: e.payload[0], total: e.payload[1] }));
    try {
      setFound(await invoke<OverlapsFound>("overlaps_find"));
      onCompared();
    } catch (e) {
      // stopped by the user: nothing to say
      if (!(e && typeof e === "object" && "code" in e && e.code === "cancelled")) setError(e);
    } finally {
      unlisten();
      setRunning(null);
    }
  };

  /** These two are not to be shown together again (kept with the library, like duplicates set apart). */
  const dismiss = async (whole: Book, part: Book) => {
    setError(null);
    try {
      await invoke("duplicates_apart", { ids: [whole.id, part.id] });
      setFound((current) => (current ? { ...current, wholes: current.wholes.map((w) => (w.book.id === whole.id ? { ...w, parts: w.parts.filter((p) => p.book.id !== part.id) } : w)) } : current));
      onCompared();
    } catch (e) {
      setError(e);
    }
  };

  /** Removes a book from the library, once the user said yes: its folder goes to the recycle bin. */
  const [removing, setRemoving] = useState<number | null>(null);
  const remove = async (book: Book) => {
    if (!(await confirmFirst(t("book.removeConfirm", { title: book.title }), { yes: t("settings.remove"), no: t("book.cancel"), danger: true }))) return;
    setError(null);
    setRemoving(book.id);
    try {
      const gone = await invoke<Gone>("book_remove", { id: book.id });
      onRemoved(book.title);
      sayWhereItWent(gone, { book: book.title });
    } catch (e) {
      setError(e);
    } finally {
      setRemoving(null);
    }
  };

  const face = (book: Book, small: boolean) => {
    const thumb = thumbUrl(lib, book);
    return thumb ? (
      <img className={small ? "overlap-cover overlap-cover-small" : "overlap-cover"} src={thumb} alt="" loading="lazy" />
    ) : (
      <span className={small ? "overlap-cover overlap-cover-small book-nocover" : "overlap-cover book-nocover"} aria-hidden="true" />
    );
  };
  const links = (book: Book) => (
    <>
      <button type="button" className="link small" onClick={() => onRead(book)} disabled={!readableFormat(book)}>
        {t("reading.read")}
      </button>
      <button type="button" className="link small" onClick={() => onOpenBook(book)}>
        {t("overlap.open")}
      </button>
    </>
  );
  const removal = (book: Book) => (
    <button type="button" className="link small overlap-remove" onClick={() => remove(book)} disabled={removing !== null}>
      {t("book.remove")}
    </button>
  );

  return (
    <section className="panel working" aria-labelledby="t-overlaps">
      <div className="section-head">
        <h2 id="t-overlaps">{t("overlap.title")}</h2>
        {shown.length ? <span className="muted small">{t("overlap.count", { count: shown.length, n: nf.format(shown.length) })}</span> : null}
      </div>
      <p className="muted">{t("overlap.intro")}</p>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {running ? (
        <div className="import-bar enhance-bar" role="status">
          <span>{running.total ? t("overlap.reading", { done: nf.format(running.done), total: nf.format(running.total) }) : t("overlap.comparing")}</span>
          <progress max={running.total || undefined} value={running.total ? running.done : undefined} />
          <button type="button" className="secondary" onClick={() => invoke("cancel_overlaps").catch((e) => sayFailed(t("said.overlapsNotStopped"), e))}>
            {t("folder.stop")}
          </button>
        </div>
      ) : (
        <div>
          <button type="button" className="secondary" onClick={find}>
            {found ? t("overlap.again") : t("overlap.find")}
          </button>
        </div>
      )}
      {found && !running && shown.length === 0 ? <p>{t("overlap.none")}</p> : null}
      {shown.map((whole) => (
        <div key={whole.book.id} className="dup-group overlap-group">
          <div className="overlap-whole">
            {face(whole.book, false)}
            <div className="overlap-text">
              <strong>
                <bdi>{whole.book.title}</bdi>
              </strong>
              <span className="muted small">
                <bdi>{whole.book.authors.join(", ")}</bdi>
              </span>
              <span className="overlap-links">
                {links(whole.book)}
                {removal(whole.book)}
              </span>
            </div>
          </div>
          <p className="muted small">{t("overlap.holds")}</p>
          <ul className="overlap-parts">
            {whole.parts.map((part) => (
              <li key={part.book.id}>
                {face(part.book, true)}
                <div className="overlap-text">
                  <span>
                    <strong>
                      <bdi>{part.book.title}</bdi>
                    </strong>{" "}
                    <span className="muted small">
                      <bdi>{part.book.authors.join(", ")}</bdi>
                    </span>
                  </span>
                  <span className="small">{part.sameText ? t("overlap.sameText") : t("overlap.share", { percent: percent.format(part.share) })}</span>
                  {part.names.length ? <span className="small">{t("overlap.names", { names: part.names.join(" · ") })}</span> : null}
                  {part.sameText && listed(whole.book, part.book) ? <span className="muted small">{t("overlap.alsoDuplicate", { duplicates: t("nav.duplicates") })}</span> : null}
                  <span className="overlap-links">
                    {links(part.book)}
                    <button type="button" className="link small" onClick={() => dismiss(whole.book, part.book)}>
                      {t("overlap.dismiss")}
                    </button>
                    {removal(part.book)}
                  </span>
                </div>
              </li>
            ))}
          </ul>
        </div>
      ))}
      {found && !running ? (
        <p className="muted small">
          {t("overlap.note")}
          {found.skipped ? ` ${t("overlap.skipped", { count: found.skipped, n: nf.format(found.skipped) })}` : ""}
        </p>
      ) : null}
    </section>
  );
}
