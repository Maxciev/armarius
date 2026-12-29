import { useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useTranslation } from "react-i18next";
import type { Book, LibraryChanged, ReadingFound, ReadingsLook, ReadingsToSend } from "../types";
import { errorMessage } from "../library";
import { dayText } from "../readingLife";
import { sayFailed } from "../messages";
import { sayDone, sayWhat } from "../undo";
import { doing, over } from "../underWay";
import { ReadingsSend } from "./ReadingsSend";

/** How many books not found are named one by one; the others are counted. */
const NAMED = 200;

/** Where each site gives the file, in its own words: both speak English alone. */
const WHERE = [
  ["Goodreads", "My Books › Import and export › Export Library"],
  ["The StoryGraph", "Manage Account › Export"],
] as const;

interface Done {
  changed: Book[];
  failed: { id: number; error: { code: string; detail: string } }[];
}

/**
 * Settings › My library: what was read, brought from the file another service gives its members
 * (Babelio, Goodreads, The StoryGraph: `folder/readings/`), or from their shelves at Hardcover, asked
 * for. First what it would change, each book to be left out by the user; those not found can be
 * looked for by their original titles, asked of the BnF on the user's word. Then the writing, one
 * gesture, which Ctrl+Z takes back. The other way, Hardcover is told what is read here
 * (`ReadingsSend.tsx`).
 */
interface Props {
  onChanged: (changed: LibraryChanged) => void;
  /** "To read" was given books: the shelves are to be read again. */
  onShelvesChanged: () => void;
  /** The user's shelves at Hardcover can be asked for (`Settings.hardcoverShelves`). */
  hardcover: boolean;
}

export function Readings({ onChanged, onShelvesChanged, hardcover }: Props) {
  const { t, i18n } = useTranslation();
  const [path, setPath] = useState("");
  const [look, setLook] = useState<ReadingsLook | null>(null);
  const [toSend, setToSend] = useState<ReadingsToSend | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const id = useId();
  const nf = new Intl.NumberFormat(i18n.language);
  const lf = new Intl.ListFormat(i18n.language, { type: "conjunction" });
  const books = (count: number) => t("count.books", { count });

  const during = async (run: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await run();
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  const choose = () =>
    during(async () => {
      const picked = await open({ filters: [{ name: "CSV", extensions: ["csv"] }] });
      if (typeof picked !== "string") return;
      const seen = await invoke<ReadingsLook>("readings_look", { path: picked, online: false });
      setPath(picked);
      setLook(seen);
      setChosen(new Set(seen.found.filter((f) => f.sure).map((f) => f.id)));
    });

  /** Hardcover asked for the user's shelves there: how far it is, and its Stop, are with what is being done. */
  const askHardcover = async <Answer,>(command: string, args?: Record<string, unknown>) => {
    const kind = "hardcoverShelves" as const;
    const stop = { run: () => invoke("cancel_readings_look"), failed: "readings.notStopped" };
    doing({ kind, done: 0, total: 0 }, stop);
    const unlisten = await listen<[number, number]>("readings-look", (e) => doing({ kind, done: e.payload[0], total: e.payload[1] }, stop));
    try {
      return await invoke<Answer>(command, args);
    } catch (e) {
      if ((e as { code?: string } | null)?.code === "cancelled") return null;
      throw e;
    } finally {
      unlisten();
      over(kind);
    }
  };

  const fromHardcover = () =>
    during(async () => {
      const seen = await askHardcover<ReadingsLook>("readings_look", { path: null, online: false });
      if (!seen) return;
      setLook(seen);
      setChosen(new Set(seen.found.filter((f) => f.sure).map((f) => f.id)));
    });

  const toHardcover = () => during(async () => setToSend(await askHardcover<ReadingsToSend>("readings_send_look")));

  const ask = () =>
    during(async () => {
      const kind = "readings" as const;
      const stop = { run: () => invoke("cancel_readings_look"), failed: "readings.notStopped" };
      doing({ kind, done: 0, total: look?.askable ?? 0 }, stop);
      const unlisten = await listen<[number, number]>("readings-look", (e) => doing({ kind, done: e.payload[0], total: e.payload[1] }, stop));
      try {
        const seen = await invoke<ReadingsLook>("readings_look", { path, online: true });
        // (what the user chose or left out is kept; a book that is sure only now is chosen)
        const known = new Set(look?.found.filter((f) => f.sure).map((f) => f.id));
        setChosen((was) => new Set(seen.found.filter((f) => was.has(f.id) || (f.sure && !known.has(f.id))).map((f) => f.id)));
        setLook(seen);
      } finally {
        unlisten();
        over(kind);
      }
    });

  const bring = () =>
    during(async () => {
      if (!look) return;
      const taken = look.found.filter((f) => chosen.has(f.id));
      const kind = "editing" as const;
      const stop = { run: () => invoke("cancel_books_to_each"), failed: "editMany.notStopped" };
      const unlisten = await listen<[number, number]>("books-each", (e) => doing({ kind, done: e.payload[0], total: e.payload[1] }, stop));
      try {
        const done = await invoke<Done>("readings_bring", {
          books: taken.map(({ id, uuid, status, rating, finished, toRead, aside }) => ({ id, uuid, status, rating, finished, toRead, aside })),
          kind: look.kind,
        });
        setLook(null);
        onChanged({ books: done.changed, gone: [], whole: false });
        if (taken.some((f) => f.toRead)) onShelvesChanged();
        if (done.changed.length) await sayDone(sayWhat({ kind: "readings", count: done.changed.length, name: "" }));
        if (done.failed.length) {
          const titles = new Map(taken.map((f) => [f.id, f.title]));
          sayFailed(t("readings.title"), { code: "booksFailed", detail: done.failed.map((f) => `“${titles.get(f.id) ?? f.id}” (${errorMessage(f.error)})`).join("; ") });
        }
      } finally {
        unlisten();
        over(kind);
      }
    });

  const toggle = (book: number) =>
    setChosen((was) => {
      const now = new Set(was);
      if (!now.delete(book)) now.add(book);
      return now;
    });

  const says = (f: ReadingFound) =>
    [
      f.status ? t(f.status === "read" ? "book.read" : "book.reading") : "",
      f.aside ? t("readingLife.aside") : "",
      f.toRead ? t("readingLife.toRead") : "",
      f.finished.length ? `${t("readingLife.finished")} ${lf.format(f.finished.map((day) => dayText(day, i18n.language)))}` : "",
      f.rating ? `${nf.format(f.rating)} ★` : "",
      f.by === "original" ? t("readings.original") : "",
      f.begun ? t("readings.begun") : f.sure ? "" : t("readings.unsure"),
    ]
      .filter(Boolean)
      .join(" · ");

  const asked = look?.kind === "hardcover";
  return (
    <section className="found" aria-labelledby={`${id}-t`}>
      <h3 id={`${id}-t`}>{t("readings.title")}</h3>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {toSend ? (
        <ReadingsSend look={toSend} onClose={() => setToSend(null)} />
      ) : look ? (
        <>
          <p role="status">
            {look.found.length
              ? t(asked ? "readings.hardcoverWould" : "readings.would", { books: books(look.lines), found: books(look.found.length) })
              : t(asked ? "readings.hardcoverNothing" : "readings.nothing")}
          </p>
          {look.found.length ? (
            <ul className="rename-examples readings-list">
              {look.found.map((f) => (
                <li key={f.id}>
                  <label className="check">
                    <input type="checkbox" checked={chosen.has(f.id)} disabled={busy} onChange={() => toggle(f.id)} />
                    <span>
                      <bdi>{f.title}</bdi> — {says(f)}
                    </span>
                  </label>
                  {f.from.some((title) => title !== f.title) ? (
                    <div className="muted small readings-from">
                      <bdi>{f.from.join(" + ")}</bdi>
                    </div>
                  ) : null}
                </li>
              ))}
            </ul>
          ) : null}
          {look.rounded ? <p className="muted">{t("readings.rounded", { books: books(look.rounded) })}</p> : null}
          {look.same ? <p className="muted">{t("readings.same", { books: books(look.same) })}</p> : null}
          {look.missing.length ? (
            <details>
              <summary>{t("readings.missing", { books: books(look.missing.length) })}</summary>
              <ul className="rename-examples readings-list small">
                {look.missing.slice(0, NAMED).map((m, at) => (
                  <li key={at}>
                    <bdi>{m.title}</bdi>{" "}
                    <span className="muted">
                      <bdi>{m.author}</bdi>
                    </span>
                  </li>
                ))}
                {look.missing.length > NAMED ? <li className="muted">{t("rename.more", { n: look.missing.length - NAMED })}</li> : null}
              </ul>
            </details>
          ) : null}
          {asked ? (
            <p className="muted">{t("readings.hardcoverLeft", { reviews: nf.format(look.left.reviews) })}</p>
          ) : look.left.reviews || look.left.shelves ? (
            <p className="muted">{t("readings.left", { reviews: nf.format(look.left.reviews), shelves: nf.format(look.left.shelves) })}</p>
          ) : null}
          {look.unanswered ? <p className="banner">{t("readings.unanswered")}</p> : null}
          {look.askable ? <p className="muted">{t("readings.askHint")}</p> : null}
          <div className="folder-actions">
            <button type="button" className="secondary" onClick={() => setLook(null)} disabled={busy}>
              {t("book.cancel")}
            </button>
            {look.askable ? (
              <button type="button" className="secondary" onClick={ask} disabled={busy}>
                {t("readings.ask")}
              </button>
            ) : null}
            {chosen.size ? (
              <button type="button" className="primary" onClick={bring} disabled={busy}>
                {t("readings.apply", { books: books(chosen.size) })}
              </button>
            ) : null}
          </div>
        </>
      ) : (
        <>
          <p className="muted">{t("readings.hint")}</p>
          <div className="muted small">
            <p id={`${id}-w`}>{t("readings.where")}</p>
            <ul className="readings-where" aria-labelledby={`${id}-w`}>
              {WHERE.map(([site, path]) => (
                <li key={site}>
                  <bdi>
                    {site}: {path}
                  </bdi>
                </li>
              ))}
            </ul>
          </div>
          <div className="folder-actions">
            <button type="button" className="secondary" onClick={choose} disabled={busy}>
              {t("readings.open")}
            </button>
          </div>
          <p className="muted">{t("readings.hardcoverHint")}</p>
          {hardcover ? (
            <div className="folder-actions">
              <button type="button" className="secondary" onClick={fromHardcover} disabled={busy}>
                {t("readings.hardcoverOpen")}
              </button>
              <button type="button" className="secondary" onClick={toHardcover} disabled={busy}>
                {t("readings.sendOpen")}
              </button>
            </div>
          ) : (
            <p className="muted">{t("readings.hardcoverLeave")}</p>
          )}
        </>
      )}
    </section>
  );
}
