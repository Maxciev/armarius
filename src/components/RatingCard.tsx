// A book finished: its rating asked, and the day, on a small card at the foot of the page, never a
// dialog in the way (docs/READING-LIFE.md, decision 7). Nothing is written until "Save".

import { useEffect, useId, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book, BookDetails } from "../types";
import { errorMessage } from "../library";
import { sayFailed } from "../messages";
import { sayDone, sayWhat } from "../undo";
import { daysWith, rateBook, setFinished, today } from "../readingLife";
import { StarsChoice } from "./StarsChoice";

type Day = "today" | "other" | "none";

interface Props {
  book: Book;
  /** Read once more: the day is not on its card yet. */
  again?: boolean;
  /** The day its card was just given, when it was. */
  written?: string | null;
  /** The day proposed. */
  day?: Day;
  /** The book as its card says it now. */
  onChanged: (book: Book) => void;
  onClose: () => void;
}

export function RatingCard({ book, again = false, written = null, day: proposed = "today", onChanged, onClose }: Props) {
  const { t } = useTranslation();
  const id = useId();
  const had = Math.round((book.rating ?? 0) / 2);
  const [stars, setStars] = useState(had);
  const [day, setDay] = useState<Day>(proposed);
  const [other, setOther] = useState("");
  const [busy, setBusy] = useState(false);
  // (said to a screen reader once the card is there: it takes no focus from the page being read)
  const [said, setSaid] = useState("");
  const title = t(again ? "readingLife.askAgainTitle" : "readingLife.askTitle", { title: book.title });
  useEffect(() => {
    const later = window.setTimeout(() => setSaid(title), 100);
    return () => window.clearTimeout(later);
  }, [title]);

  const save = async () => {
    setBusy(true);
    try {
      const chosen = day === "today" ? today() : day === "other" ? other || null : null;
      let now: Book | null = null;
      let done: "finished" | "rated" | null = null;
      if (chosen !== written) {
        const { finished } = await invoke<BookDetails>("book_details", { id: book.id });
        const days = daysWith(finished ?? [], written, chosen);
        if (days.join() !== (finished ?? []).join()) {
          now = await setFinished(book.id, days);
          done = "finished";
        }
      }
      if (now) onChanged(now);
      if (stars !== had) {
        now = await rateBook(book.id, stars || null);
        done = "rated";
        onChanged(now);
      }
      onClose();
      if (done) await sayDone(sayWhat({ kind: done, count: 1, name: book.title }), { about: book.title });
    } catch (e) {
      sayFailed(errorMessage(e), undefined, { about: book.title });
      setBusy(false);
    }
  };
  const escape = (e: KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    onClose();
  };
  const choice = (one: Day, label: string) => (
    <button type="button" role="radio" className="chip" aria-checked={day === one} onClick={() => setDay(one)}>
      {t(label)}
    </button>
  );

  return (
    // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Escape closes the card, from whichever of its controls has the focus
    <section className="rating-card" aria-labelledby={`${id}-title`} onKeyDown={escape}>
      <p className="sr-only" role="status">
        {said}
      </p>
      <h2 id={`${id}-title`}>{title}</h2>
      <span className="sr-only" id={`${id}-stars`}>
        {t("book.rating")}
      </span>
      <StarsChoice value={stars} onChange={(n) => setStars(n ?? 0)} labelledBy={`${id}-stars`} />
      <p className="rating-card-ask" id={`${id}-day`}>
        {t("readingLife.whichDay")}
      </p>
      <div className="rating-card-days">
        <div className="chips" role="radiogroup" aria-labelledby={`${id}-day`}>
          {choice("today", "readingLife.today")}
          {choice("other", "readingLife.anotherDay")}
          {choice("none", "readingLife.noDay")}
        </div>
        {day === "other" ? <input type="date" max={today()} value={other} aria-label={t("readingLife.anotherDay")} onChange={(e) => setOther(e.currentTarget.value)} /> : null}
      </div>
      <div className="rating-card-end">
        <button type="button" className="secondary" onClick={onClose} disabled={busy}>
          {t("readingLife.notNow")}
        </button>
        <button type="button" className="primary" onClick={() => void save()} disabled={busy || (day === "other" && !other)}>
          {t("book.save")}
        </button>
      </div>
    </section>
  );
}
