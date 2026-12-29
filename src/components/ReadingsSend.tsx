import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import type { ReadingSent, ReadingsToSend } from "../types";
import { dayText } from "../readingLife";
import { say, sayFailed } from "../messages";
import { doing, over } from "../underWay";

/** Whether a book is chosen before the user says anything: not one given up here that is being read there. */
const agreed = (one: ReadingSent) => !(one.status === "aside" && one.there === "reading");

interface Props {
  look: ReadingsToSend;
  onClose: () => void;
}

/**
 * What the user's account at Hardcover would be told, book by book, each to be left out; then the
 * writing there (`folder/readings/hardcover.rs`). No gesture of the journal: Ctrl+Z takes back
 * what is in the library, not what is on a site.
 */
export function ReadingsSend({ look, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const [chosen, setChosen] = useState<ReadonlySet<number>>(() => new Set(look.books.filter(agreed).map((one) => one.id)));
  const [busy, setBusy] = useState(false);
  const nf = new Intl.NumberFormat(i18n.language);
  const lf = new Intl.ListFormat(i18n.language, { type: "conjunction" });
  const books = (count: number) => t("count.books", { count });

  const marks = { toRead: "readingLife.toRead", aside: "readingLife.aside", reading: "book.reading", read: "book.read" } as const;
  const says = (one: ReadingSent) =>
    [
      one.status ? t(marks[one.status]) : "",
      one.finished.length ? `${t("readingLife.finished")} ${lf.format(one.finished.map((day) => dayText(day, i18n.language)))}` : "",
      one.rating ? `${nf.format(one.rating)} ★` : "",
      one.status && one.there ? t("readings.sendThere", { mark: t(marks[one.there]) }) : "",
    ]
      .filter(Boolean)
      .join(" · ");

  const toggle = (book: number) =>
    setChosen((was) => {
      const now = new Set(was);
      if (!now.delete(book)) now.add(book);
      return now;
    });

  const send = async () => {
    const kind = "hardcoverSend" as const;
    const stop = { run: () => invoke("cancel_readings_look"), failed: "readings.sendNotStopped" };
    setBusy(true);
    doing({ kind, done: 0, total: chosen.size }, stop);
    const unlisten = await listen<[number, number]>("readings-send", (e) => doing({ kind, done: e.payload[0], total: e.payload[1] }, stop));
    try {
      const told = await invoke<{ sent: number; failed: number; stopped: boolean; dated: string[] }>("readings_send", {
        books: look.books.filter((one) => chosen.has(one.id)).map(({ id }) => ({ id })),
      });
      // (one message is shown at a time: it says all of it)
      const dated = told.dated.length ? ` · ${t("readings.sendDated", { titles: lf.format(told.dated) })}` : "";
      const done = `${t("readings.sendDone", { books: books(told.sent) })}${dated}`;
      if (told.failed) sayFailed(done, { code: "hardcoverNotSent", detail: books(told.failed) });
      else say(done);
    } catch (e) {
      sayFailed(t("readings.sendOpen"), e);
    } finally {
      unlisten();
      over(kind);
      // (what is there has changed, or may have: it is asked again before anything more is sent)
      onClose();
    }
  };

  return (
    <>
      <p role="status">{look.books.length ? t("readings.sendWould", { books: books(look.books.length) }) : t("readings.sendNothing")}</p>
      {look.books.length ? (
        <ul className="rename-examples readings-list">
          {look.books.map((one) => (
            <li key={one.id}>
              <label className="check">
                <input type="checkbox" checked={chosen.has(one.id)} disabled={busy} onChange={() => toggle(one.id)} />
                <span>
                  <bdi>{one.title}</bdi> — {says(one)}
                </span>
              </label>
            </li>
          ))}
        </ul>
      ) : null}
      {look.same ? <p className="muted">{t("readings.same", { books: books(look.same) })}</p> : null}
      {look.missing ? <p className="muted">{t("readings.sendMissing", { books: books(look.missing) })}</p> : null}
      {look.books.length ? <p className="muted">{t("readings.sendHint")}</p> : null}
      <div className="folder-actions">
        <button type="button" className="secondary" onClick={onClose} disabled={busy}>
          {t("book.cancel")}
        </button>
        {chosen.size ? (
          <button type="button" className="primary" onClick={send} disabled={busy}>
            {t("readings.sendApply", { books: books(chosen.size) })}
          </button>
        ) : null}
      </div>
    </>
  );
}
