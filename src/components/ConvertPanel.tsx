import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BookFile, ConvertEngine } from "../types";
import { errorMessage } from "../library";
import { ConverterDownload } from "./ConverterDownload";

interface Props {
  /** The book of the library. */
  id: number;
  /** Its files, as its card lists them: what can be offered changes with them. */
  files: BookFile[];
  disabled?: boolean;
  /** A file was added to the book. */
  onDone: () => void;
}

/** Formats whose pages are rebuilt into text: the result has to be checked. */
const PAGES = ["PDF", "DJVU", "CBZ", "CBR"];

/**
 * "Convert", on a book's page: the formats the book lacks that can be made, EPUB and KEPUB by
 * Librarian itself, the others by calibre's converter. The new file is kept in the book's folder
 * next to the one it was made from, which is not touched.
 */
export function ConvertPanel({ id, files, disabled, onDone }: Props) {
  const { t, i18n } = useTranslation();
  const [engine, setEngine] = useState<ConvertEngine | null | undefined>(undefined);
  /** [from, to, made by Librarian itself] */
  const [offers, setOffers] = useState<[string, string, boolean][]>([]);
  const [running, setRunning] = useState<{ to: string; percent: number } | null>(null);
  const [made, setMade] = useState<string | null>(null);
  const [error, setError] = useState<unknown>(null);
  const alive = useRef(true);
  const pf = new Intl.NumberFormat(i18n.language, { style: "percent", maximumFractionDigits: 0 });
  const formats = files.map((f) => f.format).join(",");

  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);

  useEffect(() => {
    invoke<ConvertEngine | null>("convert_engine")
      .then((found) => alive.current && setEngine(found))
      .catch(() => alive.current && setEngine(null));
  }, []);

  useEffect(() => {
    invoke<[string, string, boolean][]>("convert_offers", { id })
      .then((found) => alive.current && setOffers(found))
      .catch(() => alive.current && setOffers([]));
  }, [id, formats]);

  const run = async (from: string, to: string) => {
    setError(null);
    setMade(null);
    setRunning({ to, percent: 0 });
    const unlisten = await listen<[number, number]>("book-convert", (e) => {
      if (e.payload[0] === id && alive.current) setRunning({ to, percent: e.payload[1] });
    });
    try {
      await invoke("convert_book", { id, from, to });
      if (!alive.current) return;
      setMade(to);
      onDone();
    } catch (e) {
      if (alive.current) setError(e);
    } finally {
      unlisten();
      if (alive.current) setRunning(null);
    }
  };

  if (engine === undefined || offers.length === 0) return null;
  const source = offers[0][0];
  // without calibre, what Librarian makes by itself is offered all the same; the rest is greyed
  const needsCalibre = !engine && offers.some(([, , native]) => !native);
  return (
    <details className="convert-panel">
      <summary>{t("convert.title")}</summary>
      <p className="muted small">
        {t("convert.hint", { format: source })} {engine ? t("convert.by", { engine: engine.version }) : null}
      </p>
      {PAGES.includes(source) && engine ? <p className="small">{t("convert.pagesWarning", { format: source })}</p> : null}
      {running ? (
        <div className="folder-progress" role="status">
          <span>{t("convert.running", { format: running.to, percent: pf.format(running.percent / 100) })}</span>
          <progress max={100} value={running.percent} />
          <button type="button" className="secondary" onClick={() => invoke("cancel_convert")}>
            {t("reader.stop")}
          </button>
        </div>
      ) : (
        <div className="pills">
          {offers.map(([from, to, native]) => (
            <button key={to} type="button" className="chip" disabled={disabled || (!native && !engine)} title={!native && !engine ? t("convert.needsCalibre") : undefined} onClick={() => run(from, to)}>
              {to}
            </button>
          ))}
        </div>
      )}
      {needsCalibre && !running ? (
        <>
          <p className="muted small">{t("convert.noEngine")}</p>
          <ConverterDownload disabled={disabled} onEngine={setEngine} />
        </>
      ) : null}
      {made ? (
        <p className="small" role="status">
          {t("convert.done", { format: made })}
        </p>
      ) : null}
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
    </details>
  );
}
