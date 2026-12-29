// The text's index as the user sees it (docs/TEXT.md, decision 5): what it is and what it costs
// before anything is read, how far its making is, and its line in Settings › My library. Read with
// the pages that show it, never with the window's first file.

import { useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { confirmFirst } from "../dialogs";
import { errorMessage, fmtBytes, fmtDuration } from "../library";
import { say, sayFailed } from "../messages";
import { pauseTextIndex, readTextIndex, setTextIndex, useTextState, type TextIndex } from "../textSearch";

/** Runs one change of the index, one at a time; what fails is said. */
function useChange() {
  const [busy, setBusy] = useState(false);
  const change = async (run: () => Promise<TextIndex>, failed: string): Promise<boolean> => {
    setBusy(true);
    try {
      await run();
      return true;
    } catch (e) {
      sayFailed(failed, e);
      return false;
    } finally {
      setBusy(false);
    }
  };
  return { busy, change };
}

/** The index off: what it is, what it would cost for this library, and the button that makes it. */
export function IndexOffer({ index }: { index: TextIndex }) {
  const { t, i18n } = useTranslation();
  const { busy, change } = useChange();
  const books = new Intl.NumberFormat(i18n.language).format(index.books);
  return (
    <>
      <p>{t("text.what")}</p>
      <p>{index.books ? t("text.cost", { books, size: fmtBytes(index.guessBytes), duration: fmtDuration(index.guessSeconds) }) : t("text.noText")}</p>
      <div className="folder-actions">
        <button type="button" className="primary" disabled={busy || !index.books} onClick={() => void change(() => setTextIndex(true), t("text.notMade"))}>
          {t("text.make")}
        </button>
      </div>
    </>
  );
}

/** The index being made, or its making stopped: how far it is, and the button that stops it or takes it up again. */
export function IndexProgress({ index }: { index: TextIndex }) {
  const { t, i18n } = useTranslation();
  const { busy, change } = useChange();
  const nf = new Intl.NumberFormat(i18n.language);
  const making = index.state === "making";
  const counted = { done: nf.format(index.done), total: nf.format(index.books) };
  return (
    <div className="import-bar enhance-bar text-making">
      <span>{t(making ? "text.making" : "text.paused", counted)}</span>
      <progress aria-label={t("text.work")} max={index.books || undefined} value={index.books ? index.done : undefined} />
      <button type="button" className="secondary" disabled={busy} onClick={() => void change(() => pauseTextIndex(making), t(making ? "text.notPaused" : "text.notMade"))}>
        {t(making ? "text.pause" : "text.goOn")}
      </button>
    </div>
  );
}

/** What the index holds, once made, and the books it could not read. */
export function IndexHeld({ index }: { index: TextIndex }) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  return (
    <p className="muted">
      {t("text.held", { books: nf.format(index.done), size: fmtBytes(index.bytes) })}
      {index.failed ? ` ${t("text.failed", { n: nf.format(index.failed) })}` : ""}
    </p>
  );
}

/** The index's state could not be read: why, and the button that asks again. */
export function IndexUnread({ error }: { error: unknown }) {
  const { t } = useTranslation();
  return (
    <p className="banner banner-error" role="alert">
      {t("text.notRead")} {errorMessage(error)}{" "}
      <button type="button" className="link" onClick={() => void readTextIndex()}>
        {t("text.readAgain")}
      </button>
    </p>
  );
}

/** The index in Settings › My library: turned on, its size, removed. */
export function TextIndexKept() {
  const { t } = useTranslation();
  const { index, error } = useTextState();
  const { busy, change } = useChange();
  const remove = async () => {
    if (!(await confirmFirst(t("text.removeConfirm"), { yes: t("text.remove"), no: t("book.cancel"), danger: true }))) return;
    if (await change(() => setTextIndex(false), t("text.notRemoved"))) say(t("text.removed"));
  };
  let shown: ReactNode = null;
  if (index?.on)
    shown = (
      <>
        {index.state === "ready" ? null : <IndexProgress index={index} />}
        <IndexHeld index={index} />
        <div className="folder-actions">
          <button type="button" className="secondary danger" disabled={busy} onClick={() => void remove()}>
            {t("text.remove")}
          </button>
        </div>
      </>
    );
  else if (index) shown = <IndexOffer index={index} />;
  else if (error) shown = <IndexUnread error={error} />;
  if (!shown) return null;
  return (
    <section className="found" aria-labelledby="t-text-index">
      <h3 id="t-text-index">{t("text.index")}</h3>
      {shown}
    </section>
  );
}
