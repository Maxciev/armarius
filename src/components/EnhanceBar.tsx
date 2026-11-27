import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book, EnhanceStatus } from "../types";
import { errorMessage, fmtBytes } from "../library";
import { confirmFirst } from "../dialogs";
import { enhanceCovers, enhancing, forgetEnhanced, stopEnhancing, useEnhanceLine, type EnhanceJob } from "../enhancing";

/**
 * Above every page while covers are being enhanced in the background: how far the line is, and
 * the way to stop it. Once it is over, what was done, until closed.
 */
export function EnhanceBar({ books }: { books: Book[] }) {
  const { t, i18n } = useTranslation();
  const line = useEnhanceLine();
  const nf = new Intl.NumberFormat(i18n.language);
  if (enhancing(line)) {
    // the covers being done count for the part of them that is done
    const partial = line.running.reduce((sum, r) => sum + (r.progress?.phase === "enhance" ? r.progress.percent / 100 : 0), 0);
    return (
      <div className="import-bar enhance-bar" role="status">
        <span>{t("enhance.bar", { done: nf.format(line.finished), total: nf.format(line.asked) })}</span>
        <progress max={Math.max(1, line.asked)} value={Math.min(line.asked, line.finished + partial)} />
        <button type="button" className="secondary" onClick={() => stopEnhancing()}>
          {t("folder.stop")}
        </button>
      </div>
    );
  }
  if (!line.done.length && !line.failed.length) return null;
  const title = (id: number) => books.find((b) => b.id === id)?.title ?? String(id);
  return (
    <div className={line.failed.length ? "banner banner-error enhance-over" : "banner banner-ok enhance-over"} role="status">
      <div>
        {line.done.length ? <span>{t("enhance.over", { count: line.done.length, n: nf.format(line.done.length) })}</span> : null}
        {line.failed.length ? (
          <ul>
            {line.failed.slice(0, 8).map((f) => (
              <li key={f.book}>
                <bdi>{title(f.book)}</bdi> — {errorMessage(f.error)}
              </li>
            ))}
            {line.failed.length > 8 ? <li>…</li> : null}
          </ul>
        ) : null}
      </div>
      <button type="button" className="secondary" onClick={forgetEnhanced}>
        {t("add.close")}
      </button>
    </div>
  );
}

/**
 * Asks for several covers at once. The engine is downloaded first when it is not here, once the
 * user agreed. Says how many covers were put in the line; null when the user said no.
 */
export async function enhanceMany(t: TFunction, jobs: Omit<EnhanceJob, "download">[]): Promise<number | null> {
  if (!jobs.length) return 0;
  const status = await invoke<EnhanceStatus>("book_enhance_status", { id: jobs[0].book });
  if (!status.supported) throw { code: "enhanceUnsupported", detail: "" };
  if (!status.installed && !(await confirmFirst(t("book.enhanceNeedsEngine", { size: fmtBytes(status.downloadBytes) })))) return null;
  return enhanceCovers(
    jobs.map((job) => ({ ...job, download: !status.installed })),
    true,
  );
}

/**
 * "Covers", in "To organize": every cover of the library that is not in high definition,
 * enhanced in one go, in the background.
 */
export function SmallCovers() {
  const { t, i18n } = useTranslation();
  const line = useEnhanceLine();
  const [found, setFound] = useState<number[] | null>(null);
  const [finding, setFinding] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<unknown>(null);
  const nf = new Intl.NumberFormat(i18n.language);

  const find = async () => {
    setFinding(true);
    setError(null);
    setNote(null);
    try {
      setFound(await invoke<number[]>("enhance_small_covers"));
    } catch (e) {
      setError(e);
    } finally {
      setFinding(false);
    }
  };
  const all = async () => {
    if (!found?.length || !(await confirmFirst(t("enhance.confirm", { count: found.length, n: nf.format(found.length) })))) return;
    setError(null);
    try {
      const added = await enhanceMany(
        t,
        found.map((book) => ({ book })),
      );
      if (added === null) return;
      setNote(added ? t("enhance.queued", { count: added, n: nf.format(added) }) : t("enhance.noneSmall"));
      setFound(null);
    } catch (e) {
      setError(e);
    }
  };

  return (
    <section className="panel" aria-labelledby="t-small-covers">
      <h2 id="t-small-covers">{t("enhance.title")}</h2>
      <p className="muted">{t("enhance.intro")}</p>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {note ? (
        <p className="banner banner-ok" role="status">
          {note}
        </p>
      ) : null}
      {found === null ? (
        <div>
          <button type="button" className="secondary" onClick={find} disabled={finding || enhancing(line)}>
            {finding ? t("enhance.finding") : t("enhance.find")}
          </button>
        </div>
      ) : found.length === 0 ? (
        <p>{t("enhance.foundNone")}</p>
      ) : (
        <>
          <p>
            <strong>{t("enhance.found", { count: found.length, n: nf.format(found.length) })}</strong>
          </p>
          <div>
            <button type="button" className="primary" onClick={all} disabled={enhancing(line)}>
              {t("enhance.all", { count: found.length, n: nf.format(found.length) })}
            </button>
          </div>
        </>
      )}
    </section>
  );
}
