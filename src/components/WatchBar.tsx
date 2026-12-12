import { useTranslation } from "react-i18next";
import type { ReleaseStore, Settings } from "../types";
import { fmtDateTime } from "../releases";

interface Props {
  store: ReleaseStore | null;
  settings: Settings | null;
  running: boolean;
  onCheck: () => void;
  onOpenSettings: () => void;
}

/**
 * State of the release watch, with the button to check now. While a check runs, how far it is and
 * its Stop are with what is being done, at the bottom of the menu (`UnderWay.tsx`).
 */
export function WatchBar({ store, settings, running, onCheck, onOpenSettings }: Props) {
  const { t } = useTranslation();
  const last = store?.lastRun;
  // (no last check kept, but series checked: when the last of them was)
  const checkedAt = Math.max(0, ...Object.values(store?.units ?? {}).map((unit) => unit.checkedAt));
  return (
    <section className="watch-bar" aria-label={t("watch.title")}>
      <div className="watch-state">
        {running ? (
          <span className="muted">{t("work.seeBelow")}</span>
        ) : last ? (
          <>
            <span>{t("watch.lastRun", { date: fmtDateTime(last.finishedAt || last.startedAt) })}</span>
            <span className="muted">{t("watch.summary", { checked: last.checked, notFound: last.notFound, errors: last.errors })}</span>
          </>
        ) : checkedAt ? (
          <span>{t("watch.lastRun", { date: fmtDateTime(checkedAt) })}</span>
        ) : (
          <span>{t("watch.never")}</span>
        )}
      </div>
      {running ? null : (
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
