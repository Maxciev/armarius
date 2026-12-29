import { useTranslation } from "react-i18next";
import { onPhone } from "../phone";
import type { Updates } from "../updates";
import { WhatIsNewAgain } from "./WhatIsNew";

/** What is said while an update is found, downloaded and installed; null when there is nothing to say. */
function Progress({ updates }: { updates: Updates }) {
  const { t, i18n } = useTranslation();
  const state = updates.state;
  if (state.phase === "downloading") {
    const percent = state.share === null ? "" : new Intl.NumberFormat(i18n.language, { style: "percent" }).format(state.share);
    return (
      <>
        <span>{t("update.downloading", { percent }).trim()}</span>
        <progress max={1} value={state.share ?? undefined} />
      </>
    );
  }
  if (state.phase === "installing") {
    return (
      <>
        <span>{t("update.installing")}</span>
        <progress />
      </>
    );
  }
  return null;
}

/** At the top of every page: a new version is there, with the button that installs it. */
export function UpdateBanner({ updates, onLater }: { updates: Updates; onLater: () => void }) {
  const { t } = useTranslation();
  const state = updates.state;
  if (state.phase === "available") {
    return (
      <div className="banner update-banner" role="status">
        <span>{t("update.available", { version: state.version })}</span>
        <span className="update-actions">
          <button type="button" className="primary" onClick={updates.install}>
            {t("update.install")}
          </button>
          <button type="button" className="link small" onClick={onLater}>
            {t("update.later")}
          </button>
        </span>
      </div>
    );
  }
  if (state.phase === "downloading" || state.phase === "installing") {
    return (
      <div className="import-bar" role="status">
        <Progress updates={updates} />
      </div>
    );
  }
  if (state.phase === "failed" && state.step === "install") {
    return (
      <p className="banner banner-error" role="alert">
        {t("update.failed", { detail: state.detail })}
      </p>
    );
  }
  return null;
}

/** "Updates" in Settings: the running version, and looking for a new one now. */
export function UpdateSettings({ updates }: { updates: Updates }) {
  const { t } = useTranslation();
  const { info, state } = updates;
  const busy = state.phase === "checking" || state.phase === "downloading" || state.phase === "installing";
  return (
    <section className="panel settings" aria-labelledby="t-update">
      <h2 id="t-update">{t("update.title")}</h2>
      {info ? <p>{t("update.current", { version: info.version })}</p> : null}
      {info ? <WhatIsNewAgain version={info.version} /> : null}
      {onPhone() ? null : <p className="muted">{info && !info.updates ? t("update.notYet") : t("update.auto")}</p>}
      {state.phase === "available" ? (
        <>
          <p>
            <strong>{t("update.available", { version: state.version })}</strong>
          </p>
          {state.notes ? (
            <details className="update-notes">
              <summary>{t("update.notes")}</summary>
              <p dir="auto">{state.notes}</p>
            </details>
          ) : null}
        </>
      ) : null}
      {state.phase === "upToDate" ? (
        <p className="muted" role="status">
          {t("update.upToDate")}
        </p>
      ) : null}
      {state.phase === "failed" ? (
        <p className="banner banner-error" role="alert">
          {t(state.step === "check" ? "update.checkFailed" : "update.failed", { detail: state.detail })}
        </p>
      ) : null}
      {state.phase === "downloading" || state.phase === "installing" ? (
        <div className="folder-progress" role="status">
          <Progress updates={updates} />
        </div>
      ) : (
        <div className="folder-actions">
          {state.phase === "available" ? (
            <button type="button" className="primary" onClick={updates.install}>
              {t("update.install")}
            </button>
          ) : null}
          {/* (a phone's applications are updated by its shop) */}
          {onPhone() ? null : (
            <button type="button" className="secondary" onClick={updates.look} disabled={busy || !info?.updates}>
              {state.phase === "checking" ? t("update.checking") : t("update.check")}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
