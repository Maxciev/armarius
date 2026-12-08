import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookFile } from "../types";
import { say, sayFailed } from "../messages";
import { doing, over } from "../underWay";

interface Props {
  /** The book of the library. */
  id: number;
  /** Its title: what the conversion is said to be about, wherever it is shown. */
  title: string;
  /** Its files, as its card lists them: what can be offered changes with them. */
  files: BookFile[];
  disabled?: boolean;
  /** A file was added to the book. */
  onDone: () => void;
}

/** Formats whose pages are rebuilt into text: the result has to be checked. */
const PAGES = ["PDF", "DJVU", "CBZ", "CBR"];

/**
 * "Convert", on a book's page: the formats the book lacks that Armarius can make (EPUB, KEPUB,
 * AZW3, and CBZ from a PDF). The new file is kept in the book's folder next to the one it was
 * made from, which is not touched.
 */
export function ConvertPanel({ id, title, files, disabled, onDone }: Props) {
  const { t } = useTranslation();
  /** [from, to] */
  const [offers, setOffers] = useState<[string, string][]>([]);
  const [running, setRunning] = useState(false);
  /** The PDF was found to hold only pictures of pages: the CBZ among the offers is pointed to. */
  const [pictures, setPictures] = useState(false);
  const alive = useRef(true);
  const formats = files.map((f) => f.format).join(",");

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  useEffect(() => {
    invoke<[string, string][]>("convert_offers", { id })
      .then((found) => alive.current && setOffers(found))
      // (converting is offered when it can be: unasked, it is not offered, and the book is as it was)
      .catch(() => alive.current && setOffers([]));
  }, [id, formats]);

  /**
   * Converts the book. How far it is, and its Stop, are with what is being done (`underWay.ts`),
   * on every page: the conversion goes on when the book's page is closed, and says how it ended in
   * the list of messages.
   */
  const run = async (from: string, to: string) => {
    setRunning(true);
    const stop = { run: () => invoke("cancel_convert"), failed: "said.convertNotStopped" };
    doing({ kind: "converting", title, to, percent: 0 }, stop);
    const unlisten = await listen<[number, number]>("book-convert", (e) => {
      if (e.payload[0] === id) doing({ kind: "converting", title, to, percent: e.payload[1] }, stop);
    });
    try {
      await invoke("convert_book", { id, from, to });
      say(t("convert.done", { format: to }), { about: title });
      if (alive.current) onDone();
    } catch (e) {
      // (stopped by the user: nothing was made, and nothing failed)
      const code = (e as { code?: string } | null)?.code;
      if (code !== "cancelled") sayFailed(t("said.convertFailed", { format: to }), e, { about: title });
      if (code === "convertPdfNoText" && from === "PDF" && alive.current) setPictures(true);
    } finally {
      unlisten();
      over("converting");
      if (alive.current) setRunning(false);
    }
  };

  if (offers.length === 0) return null;
  const source = offers[0][0];
  const comic = pictures && offers.some(([from, to]) => from === "PDF" && to === "CBZ");
  return (
    <details className="convert-panel">
      <summary>{t("convert.title")}</summary>
      <p className="muted small">{t("convert.hint", { format: source })}</p>
      {PAGES.includes(source) ? <p className="small">{t("convert.pagesWarning", { format: source })}</p> : null}
      {comic && !running ? (
        // (the CBZ is among the formats below from the start: said again once the PDF is known to
        // hold pictures only)
        <div className="convert-instead">
          <p className="small">{t("convert.cbzInstead")}</p>
          <button type="button" className="chip" disabled={disabled} onClick={() => run("PDF", "CBZ")}>
            {t("convert.makeCbz")}
          </button>
        </div>
      ) : null}
      {running ? (
        // (how far it is, and its Stop, are with what is being done, at the bottom of the menu)
        <p className="small muted" role="status">
          {t("work.seeBelow")}
        </p>
      ) : (
        <div className="pills">
          {offers.map(([from, to]) => (
            <button key={to} type="button" className="chip" disabled={disabled} onClick={() => run(from, to)}>
              {to}
            </button>
          ))}
        </div>
      )}
    </details>
  );
}
