import { useTranslation } from "react-i18next";
import type { ReleaseStore, Settings } from "../types";
import { fmtDateTime } from "../releases";

export interface WatchProgress {
  done: number;
  total: number;
  current: string;
}

interface Props {
  store: ReleaseStore | null;
  settings: Settings | null;
  progress: WatchProgress | null;
  running: boolean;
  onCheck: () => void;
  onStop: () => void;
  onOpenSettings: () => void;
}

/** State of the release watch, with the button to check now. */
export function WatchBar({ store, settings, progress, running, onCheck, onStop, onOpenSettings }: Props) {
  const { t } = useTranslation();
  const last = store?.lastRun;
  return (
    <section className="watch-bar" aria-label={t("watch.title")}>
      <div className="watch-state">
        {running && progress ? (
          <>
            <span>{t("watch.progress", { done: progress.done, total: progress.total })}</span>
            {progress.current ? <span className="muted">{t("watch.current", { name: progress.current })}</span> : null}
            <progress max={Math.max(progress.total, 1)} value={progress.done} />
          </>
        ) : last ? (
          <>
            <span>{t("watch.lastRun", { date: fmtDateTime(last.finishedAt || last.startedAt) })}</span>
            <span className="muted">{t("watch.summary", { checked: last.checked, notFound: last.notFound, errors: last.errors })}</span>
          </>
        ) : (
          <span>{t("watch.never")}</span>
        )}
      </div>
      {running ? (
        <button type="button" className="secondary" onClick={onStop}>
          {t("watch.stop")}
        </button>
      ) : (
        <button type="button" className="primary" onClick={onCheck}>
          {t("watch.checkNow")}
        </button>
      )}
      {settings && !settings.hasHardcoverToken ? (
        <p className="watch-note">
          {t(settings.hardcoverSignIn ? "watch.noSignIn" : "watch.noKey")}{" "}
          <button type="button" className="link" onClick={onOpenSettings}>
            {t(settings.hardcoverSignIn ? "watch.signIn" : "watch.openSettings")}
          </button>
        </p>
      ) : null}
    </section>
  );
}
