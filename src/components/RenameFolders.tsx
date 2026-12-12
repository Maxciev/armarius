import { useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import type { FolderLeft, LibraryChanged, RenameDone, RenamePlan } from "../types";
import { errorMessage } from "../library";
import { say, sayFailed } from "../messages";
import { sayDone, sayWhat } from "../undo";
import { doing, over } from "../underWay";

/** How many folders left as they are are named one by one; the others are counted. */
const NAMED = 50;

const WHY: Record<string, string> = { tooLong: "rename.whyTooLong", sameName: "rename.whySameName", inUse: "rename.whyInUse" };

/** The folders left as they are, each with why. */
function Left({ cannot }: { cannot: FolderLeft[] }) {
  const { t } = useTranslation();
  return (
    <ul className="rename-examples small">
      {cannot.slice(0, NAMED).map((left) => (
        <li key={left.id}>
          <bdi>{left.title}</bdi>{" "}
          <span className="muted" dir="ltr">
            {left.from}
          </span>{" "}
          — {t(WHY[left.why] ?? left.why)}
        </li>
      ))}
      {cannot.length > NAMED ? <li className="muted">{t("rename.more", { n: cannot.length - NAMED })}</li> : null}
    </ul>
  );
}

/**
 * Settings › My library: every folder renamed `Author/Title`, without calibre's number. First what
 * it would do (how many, ten of them, what cannot be renamed and why), then the doing, under
 * "under way" with a Stop; one gesture, which Ctrl+Z takes back.
 */
export function RenameFolders({ onChanged }: { onChanged: (changed: LibraryChanged) => void }) {
  const { t } = useTranslation();
  const [plan, setPlan] = useState<RenamePlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const id = useId();

  const look = async () => {
    setBusy(true);
    setError(null);
    try {
      setPlan(await invoke<RenamePlan>("folders_rename_plan"));
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  const rename = async () => {
    if (!plan) return;
    setBusy(true);
    setError(null);
    const kind = "renaming" as const;
    const stop = { run: () => invoke("cancel_folders_rename"), failed: "rename.notStopped" };
    doing({ kind, done: 0, total: plan.folders }, stop);
    const unlisten = await listen<[number, number]>("folders-rename", (e) => doing({ kind, done: e.payload[0], total: e.payload[1] }, stop));
    try {
      const done = await invoke<RenameDone>("folders_rename");
      setPlan(null);
      onChanged({ books: [], gone: [], whole: true });
      if (done.renamed) await sayDone(sayWhat({ kind: "rename", count: done.renamed, name: "" }));
      else say(t("rename.none"));
      if (done.stopped) say(t("rename.stopped"));
      if (done.cannot.length)
        sayFailed(t("rename.left", { folders: t("count.folders", { count: done.cannot.length }) }), {
          code: "booksFailed",
          detail: done.cannot.map((c) => `“${c.title}” (${t(WHY[c.why] ?? c.why)})`).join("; "),
        });
    } catch (e) {
      setError(e);
    } finally {
      unlisten();
      over(kind);
      setBusy(false);
    }
  };

  return (
    <section className="found" aria-labelledby={`${id}-t`}>
      <h3 id={`${id}-t`}>{t("rename.title")}</h3>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {plan ? (
        <>
          <p>{plan.folders ? t("rename.would", { folders: t("count.folders", { count: plan.folders }), books: t("count.books", { count: plan.books }) }) : t("rename.nothing")}</p>
          {plan.examples.length ? (
            <ul className="rename-examples small" dir="ltr">
              {plan.examples.map((move) => (
                <li key={move.id}>
                  <span className="muted">{move.from}</span> → {move.to}
                </li>
              ))}
            </ul>
          ) : null}
          {plan.cannot.length ? (
            <>
              <p>{t("rename.cannot", { folders: t("count.folders", { count: plan.cannot.length }) })}</p>
              <Left cannot={plan.cannot} />
            </>
          ) : null}
          {plan.calibre ? <p className="banner">{t("rename.calibre")}</p> : null}
          <div className="folder-actions">
            <button type="button" className="secondary" onClick={() => setPlan(null)} disabled={busy}>
              {t("book.cancel")}
            </button>
            {plan.folders ? (
              <button type="button" className="primary" onClick={rename} disabled={busy}>
                {t("rename.apply", { folders: t("count.folders", { count: plan.folders }) })}
              </button>
            ) : null}
          </div>
        </>
      ) : (
        <div className="folder-actions">
          <button type="button" className="secondary" onClick={look} disabled={busy}>
            {t("rename.open")}
          </button>
        </div>
      )}
    </section>
  );
}
