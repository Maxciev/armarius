import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { useLatest } from "../latest";
import type { EnhanceStatus } from "../types";
import type { Cover } from "../sorting";
import { errorMessage, fmtBytes } from "../library";
import { enhanceCovers, stopEnhancing, useEnhanceLine, type EnhanceDone } from "../enhancing";

/** A cover is worth enlarging below this, in both directions (the same bar as `enhance.rs`). */
export const SMALL_BELOW = 1500;

interface Props {
  /** The book of the library whose cover may be sharpened. */
  id: number;
  /** A cover found online that is chosen instead of the book's own: the tool then works on it. */
  candidate?: Cover | null;
  /** The batch of "To organize" the book is looked at in: its choice of cover follows. */
  batch?: string;
  disabled?: boolean;
  /** Changes when the book's cover was changed from outside: what can be done is asked again. */
  stamp?: number;
  /** The cover was sharpened while this screen was shown: what shows it is to be drawn again. */
  onDone: (done: EnhanceDone) => void;
}

/**
 * "Sharper cover", where covers are chosen: offered when the cover is small, blurry, or on a white
 * page (which is left out). The cover is enlarged four times on this computer, in the background: the user can go to another book
 * meanwhile, and ask for other covers, which wait for their turn. The earlier cover is kept.
 */
export function CoverSharpen({ id, candidate, batch, disabled, stamp, onDone }: Props) {
  const { t, i18n } = useTranslation();
  const [status, setStatus] = useState<EnhanceStatus | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [asking, setAsking] = useState(false);
  // a cover found online, large in pixels: blurry or not, on a white page or not, once downloaded
  // and read
  const [candidateWorth, setCandidateWorth] = useState<{ full: string; blurry: boolean; margins: boolean; engine: boolean } | null>(null);
  const line = useEnhanceLine();
  const running = line.running.find((r) => r.book === id);
  const waiting = line.waiting.includes(id);
  const done = line.done.find((d) => d.book === id);
  const failed = line.failed.find((f) => f.book === id);
  const nf = new Intl.NumberFormat(i18n.language);
  const size = (s: { w: number; h: number }) => `${nf.format(s.w)} × ${nf.format(s.h)}`;

  const load = useCallback(() => {
    invoke<EnhanceStatus>("book_enhance_status", { id })
      .then(setStatus)
      // (improving the cover is only offered: unasked, it is not offered, and the cover is as it was)
      .catch(() => setStatus(null));
  }, [id]);
  // (the book's page is drawn anew for each book: nothing of another one is left here)
  useEffect(load, [load]);
  useEffect(() => {
    if (stamp) load();
  }, [stamp, load]);
  const candidateLarge = !!candidate && (candidate.w >= SMALL_BELOW || candidate.h >= SMALL_BELOW);
  useEffect(() => {
    if (!candidate || !candidateLarge) return;
    let current = true;
    invoke<{ blurry: boolean; margins: boolean; engine: boolean }>("enhance_candidate_blurry", { cover: candidate })
      .then((worth) => current && setCandidateWorth({ full: candidate.full, blurry: worth.blurry, margins: worth.margins, engine: worth.engine }))
      // (only changes the words of the offer: a cover not looked at is offered as a large one)
      .catch(() => current && setCandidateWorth({ full: candidate.full, blurry: false, margins: false, engine: true }));
    return () => {
      current = false;
    };
  }, [candidate, candidateLarge]);

  // the cover of this book was just done (or could not be): the screen shows it as it is now
  const busy = !!running || waiting;
  const was = useRef(busy);
  const told = useLatest(onDone);
  useEffect(() => {
    if (was.current && !busy) {
      load();
      if (done) told.current(done);
    }
    was.current = busy;
  }, [busy, done, load, told]);

  // what the tool would work on: the cover found online that is chosen, else the book's own
  // (a large one only once it was found blurry, or on a white page that would be left out)
  const read = candidate && candidateLarge && candidateWorth?.full === candidate.full ? candidateWorth : null;
  const blurry = candidate ? !!read?.blurry : !!status?.blurry;
  const margins = candidate ? !!read?.margins : !!status?.margins;
  const target = candidate ? (!candidateLarge || blurry || margins ? { w: candidate.w, h: candidate.h } : null) : status?.small ? status.cover : null;

  // (a cover only taken out of its white page is done without the engine: nothing to download, and
  // a computer the engine does not exist for does it as well)
  const engine = candidate ? (read?.engine ?? true) : !!status?.engine;
  const able = !!status && (status.supported || !engine);
  const download = !!status && engine && !status.installed;

  const sharpen = async () => {
    if (!able || !target) return;
    setError(null);
    setAsking(true);
    try {
      // the engine is downloaded first when it is not here: the button said so, with its size
      await enhanceCovers([{ book: id, cover: candidate ?? undefined, batch, download }]);
    } catch (e) {
      setError(e);
    } finally {
      setAsking(false);
    }
  };

  const said =
    done && !busy ? (
      <p className="banner banner-ok" role="status">
        {t("book.enhanced", { before: size(done.before), after: size(done.after) })}
      </p>
    ) : null;
  const problem = error ?? (!busy ? failed?.error : null);
  const step = running ? (running.progress ?? (status && download ? { phase: "download" as const, done: 0, total: status.downloadBytes } : { phase: "enhance" as const, percent: 0 })) : null;
  if (!busy && !problem && (!status || !target)) return said;
  return (
    <div className="book-enhance">
      {said}
      {problem ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(problem)}
        </p>
      ) : null}
      {busy || !status || !target ? null : (
        <p className="muted small">
          {able ? t(margins ? "book.enhanceOfferMargins" : blurry ? "book.enhanceOfferBlurry" : "book.enhanceOffer", { size: size(target) }) : errorMessage({ code: "enhanceUnsupported" })}
          {able && download ? ` ${t("book.enhanceNeedsEngine", { size: fmtBytes(status.downloadBytes) })}` : ""}
        </p>
      )}
      {busy ? (
        <div className="book-enhance-run">
          {step ? step.phase === "download" ? <progress value={step.done} max={step.total || 1} /> : <progress value={step.percent} max={100} /> : <progress value={0} max={100} />}
          <span className="small" role="status">
            {!step
              ? t("enhance.waiting")
              : step.phase === "download"
                ? t("book.enhanceDownloading", { done: fmtBytes(step.done), total: fmtBytes(step.total) })
                : t("book.enhanceWorking", { percent: new Intl.NumberFormat(i18n.language, { style: "percent" }).format(step.percent / 100) })}
          </span>
          <button type="button" className="secondary" onClick={() => stopEnhancing(id)}>
            {t("folder.stop")}
          </button>
          <span className="muted small book-enhance-free">{t("enhance.goOn")}</span>
        </div>
      ) : status && target ? (
        <button type="button" className="secondary" onClick={sharpen} disabled={disabled || asking || !able}>
          {!download || !able ? t("book.enhance") : t("book.enhanceDownload")}
        </button>
      ) : null}
    </div>
  );
}
