import { useTranslation } from "react-i18next";
import { errorMessage } from "../library";
import { renderMessage, type BatchOutcome, type ReviewBatch } from "../sorting";
import type { useBatch } from "../useBatch";

/** Books that something could not be done for, each with the reason. */
function Failed({ words, failed }: { words: string; failed: BatchOutcome["failed"] }) {
  return (
    <div className="banner banner-error" role="alert">
      <p>{words}</p>
      <ul>
        {failed.map((f) => (
          <li key={f.book}>
            <bdi>{f.title}</bdi> — {errorMessage(f)}
          </li>
        ))}
      </ul>
    </div>
  );
}

/**
 * What a batch has to say over its books, whatever draws them: the sources that failed, what was
 * written, with the way to take it back (`written`; false when the page says it itself), what was
 * taken back, what could not be, and the books an assistant changed meanwhile.
 */
export function BatchSaid({ batch, work, written }: { batch: ReviewBatch; work: ReturnType<typeof useBatch>; written: boolean }) {
  const { t, i18n } = useTranslation();
  const { outcome, applying, takeBack, takingBack, takenBack, leftToCheck, error } = work;
  const counted = (count: number) => ({ count, n: new Intl.NumberFormat(i18n.language).format(count) });
  // a book written whose choice could not be noted is not among those that could not be written
  const notNoted = outcome?.failed.filter((f) => f.code === "choiceNotNoted") ?? [];
  const notWritten = outcome?.failed.filter((f) => f.code !== "choiceNotNoted") ?? [];
  return (
    <>
      {batch.warnings?.length ? (
        <div className="banner banner-error" role="alert">
          <ul className="sort-warnings">
            {batch.warnings.map((warning, i) => (
              <li key={i}>{renderMessage(t, warning)}</li>
            ))}
          </ul>
        </div>
      ) : null}
      {written && outcome?.applied.length ? (
        // how to take it back, said where it was done
        <div className="banner banner-ok sort-written" role="status">
          <span>{t("sort.applied", counted(outcome.applied.length))}</span>
          <button type="button" className="secondary" onClick={() => takeBack(outcome.applied.map((w) => w.book))} disabled={!!takingBack || !!applying}>
            {t("sort.takeBack", counted(outcome.applied.length))}
          </button>
        </div>
      ) : null}
      {takenBack?.back ? (
        <p className="banner banner-ok" role="status">
          {t("sort.takenBack", counted(takenBack.back))}
        </p>
      ) : null}
      {takenBack?.failed.length ? <Failed words={t("sort.takeBackFailed", counted(takenBack.failed.length))} failed={takenBack.failed} /> : null}
      {/* the books not written, then those written whose choice the batch could not note (session 75g) */}
      {notWritten.length ? <Failed words={t("sort.applyFailed", counted(notWritten.length))} failed={notWritten} /> : null}
      {notNoted.length ? <Failed words={t("sort.notNoted", counted(notNoted.length))} failed={notNoted} /> : null}
      {leftToCheck ? (
        <p className="banner" role="status">
          {t("sort.changedMeanwhile", counted(leftToCheck))}
        </p>
      ) : null}
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
    </>
  );
}
