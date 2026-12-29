// The time and the pages read, noted for "My reading" (`readingLife.ts`): nothing is drawn.

import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { sayAgain, sayFailed } from "../messages";
import { readingKey } from "../reading";
import { Reading, RESTS_AFTER, noteStretch } from "../readingLife";
import type { Reader } from "./reader";
import { ALOUD } from "./voices";

/** The pages the foot counts, in a book whose pages do not flow (a PDF, a comic) too. */
export const pagesOf = ({ fixed, at }: Pick<Reader, "fixed" | "at">) => (fixed ? at.page?.[1] : at.ofBook?.[1]) ?? 0;

export function Stretches({ reader }: { reader: Reader }) {
  const { t } = useTranslation();
  const { book, ready, shown, kept } = reader;
  const { fraction } = reader.at;
  const total = pagesOf(reader);
  const latest = useLatest({ fraction, total, key: readingKey(book), title: book.title, t });
  const [reading] = useState(
    () =>
      new Reading((stretch) => {
        const { key, title, t: say } = latest.current;
        noteStretch(key, stretch).then(
          () => sayAgain("reading.stretch"),
          (e) => sayFailed(say("readingLife.notKept"), e, { once: "reading.stretch", about: title }),
        );
      }),
  );
  // a window minimised, or behind a locked screen, is not a book being read, unless it is read aloud
  const [seen, setSeen] = useState(() => !document.hidden);
  useEffect(() => {
    const changed = () => setSeen(!document.hidden);
    document.addEventListener("visibilitychange", changed);
    return () => document.removeEventListener("visibilitychange", changed);
  }, []);
  const open = ready && shown && (seen || !!kept[ALOUD]);
  useEffect(() => {
    if (!open) return;
    reading.shown(latest.current.fraction, latest.current.total, Date.now());
    return () => reading.hidden(Date.now());
  }, [open, reading, latest]);
  useEffect(() => {
    if (!open) return;
    reading.moved(fraction, total, Date.now());
    const resting = window.setTimeout(() => reading.rested(Date.now()), RESTS_AFTER);
    return () => window.clearTimeout(resting);
  }, [open, fraction, total, reading]);
  return null;
}
