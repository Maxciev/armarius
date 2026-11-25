import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Enhanced, EnhanceProgress, EnhanceStatus } from "../types";
import { errorMessage, fmtBytes } from "../library";

/** A cover is worth enlarging below this, in both directions (the same bar as `enhance.rs`). */
const SMALL_BELOW = 1500;

interface Props {
  /** The book of the library whose cover may be sharpened. */
  id: number;
  /** A cover found online that is chosen instead of the book's own: the tool then works on it. */
  candidate?: { key: string; w: number; h: number } | null;
  disabled?: boolean;
  /** Changes when the book's cover was changed from outside: what can be done is asked again. */
  stamp?: number;
  /** The cover was sharpened: what shows it is to be drawn again. */
  onDone: (done: Enhanced) => void;
}

/**
 * "Sharper cover", where covers are chosen: offered when the book's own cover is small. The
 * cover is enlarged four times on this computer; the earlier one is kept in the book's history.
 */
export function CoverSharpen({ id, candidate, disabled, stamp, onDone }: Props) {
  const { t, i18n } = useTranslation();
  const [status, setStatus] = useState<EnhanceStatus | null>(null);
  const [run, setRun] = useState<EnhanceProgress | { phase: "start" } | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [done, setDone] = useState<Enhanced | null>(null);
  const nf = new Intl.NumberFormat(i18n.language);
  const size = (s: { w: number; h: number }) => `${nf.format(s.w)} × ${nf.format(s.h)}`;

  const load = useCallback(() => {
    invoke<EnhanceStatus>("book_enhance_status", { id })
      .then(setStatus)
      .catch(() => setStatus(null));
  }, [id]);
  useEffect(() => {
    setStatus(null);
    setDone(null);
    setError(null);
    load();
  }, [load]);
  useEffect(() => {
    if (!stamp) return;
    setDone(null);
    load();
  }, [stamp, load]);
  // a run still going when the screen is left is stopped
  useEffect(
    () => () => {
      invoke("cancel_book_enhance").catch(() => {});
    },
    [],
  );

  // what the tool would work on: the cover found online that is chosen, else the book's own
  const target = candidate ? (candidate.w < SMALL_BELOW && candidate.h < SMALL_BELOW ? { w: candidate.w, h: candidate.h } : null) : status?.small ? status.cover : null;

  const sharpen = async () => {
    if (!status?.supported || !target) return;
    setError(null);
    setDone(null);
    setRun({ phase: "start" });
    const unlisten = await listen<EnhanceProgress>("book-enhance", (e) => setRun((current) => (current ? e.payload : current)));
    try {
      // the engine is downloaded first when it is not here: the button said so, with its size
      const result = candidate
        ? await invoke<Enhanced>("book_enhance_candidate", { id, cover: candidate, download: !status.installed })
        : await invoke<Enhanced>("book_enhance_cover", { id, download: !status.installed });
      setDone(result);
      onDone(result);
    } catch (e) {
      // stopped by the user: nothing to say
      if (!(e && typeof e === "object" && "code" in e && e.code === "cancelled")) setError(e);
    } finally {
      unlisten();
      setRun(null);
      load();
    }
  };

  const said = done ? (
    <p className="banner banner-ok" role="status">
      {t("book.enhanced", { before: size(done.before), after: size(done.after) })}
    </p>
  ) : null;
  // (after a cover was done, the tool is offered again for another cover that is chosen)
  if (!status || !target) return said;
  const step = run?.phase === "start" ? (status.installed ? { phase: "enhance" as const, percent: 0 } : { phase: "download" as const, done: 0, total: status.downloadBytes }) : run;
  const label = !step
    ? ""
    : step.phase === "download"
      ? t("book.enhanceDownloading", { done: fmtBytes(step.done), total: fmtBytes(step.total) })
      : t("book.enhanceWorking", { percent: new Intl.NumberFormat(i18n.language, { style: "percent" }).format(step.percent / 100) });
  return (
    <div className="book-enhance">
      {said}
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      <p className="muted small">
        {status.supported ? t("book.enhanceOffer", { size: size(target) }) : errorMessage({ code: "enhanceUnsupported" })}
        {status.supported && !status.installed ? ` ${t("book.enhanceNeedsEngine", { size: fmtBytes(status.downloadBytes) })}` : ""}
      </p>
      {step ? (
        <div className="book-enhance-run">
          {step.phase === "download" ? <progress value={step.done} max={step.total || 1} /> : <progress value={step.percent} max={100} />}
          <span className="small" role="status">
            {label}
          </span>
          <button type="button" className="secondary" onClick={() => invoke("cancel_book_enhance").catch(() => {})}>
            {t("folder.stop")}
          </button>
        </div>
      ) : (
        <button type="button" className="secondary" onClick={sharpen} disabled={disabled || !status.supported}>
          {status.installed || !status.supported ? t("book.enhance") : t("book.enhanceDownload")}
        </button>
      )}
    </div>
  );
}
