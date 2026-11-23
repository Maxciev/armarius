import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { CreateProblem, CreateProgress, CreateReport, LibraryPlan, LibraryView, ScanReport } from "../types";
import { errorMessage, fmtBytes, fmtDuration } from "../library";

/** Creating Librarian's library runs in the background: its state lives in the app, not in this page. */
export interface Creation {
  running: boolean;
  stopping: boolean;
  progress: CreateProgress | null;
  report: CreateReport | null;
}

interface Props {
  lib: LibraryView | null;
  creation: Creation;
  onCreate: (target: string) => void;
  onStop: () => void;
  rescan: () => Promise<ScanReport | null>;
}

/** The sentence under the progress bar while the library is being created. */
export function creationLabel(t: TFunction, language: string, p: CreateProgress): string {
  const nf = new Intl.NumberFormat(language);
  if (p.step === "copy") return t("folder.stepCopy", { done: nf.format(p.done), total: nf.format(p.total), size: fmtBytes(p.bytesDone) });
  return p.step === "index" ? t("folder.stepIndex") : t("folder.stepPrepare");
}

function Problems({ items }: { items: CreateProblem[] }) {
  return (
    <ul className="folder-problems">
      {items.slice(0, 50).map((p, i) => (
        <li key={i}>
          <bdi>{p.title}</bdi> — <span dir="ltr">{p.detail}</span>
        </li>
      ))}
    </ul>
  );
}

export function LibraryFolder({ lib, creation, onCreate, onStop, rescan }: Props) {
  const { t, i18n } = useTranslation();
  const [plan, setPlan] = useState<LibraryPlan | null>(null);
  const [checking, setChecking] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [scan, setScan] = useState<ScanReport | null>(null);
  const [error, setError] = useState<unknown>(null);
  if (!lib) return null;
  const nf = new Intl.NumberFormat(i18n.language);

  const choose = async () => {
    const picked = await open({ directory: true, multiple: false, title: t("folder.dialogTitle") });
    if (typeof picked !== "string") return;
    setError(null);
    setChecking(true);
    try {
      setPlan(await invoke<LibraryPlan>("library_plan", { target: picked }));
    } catch (e) {
      setPlan(null);
      setError(e);
    } finally {
      setChecking(false);
    }
  };

  const readAgain = async () => {
    setScanning(true);
    setScan(await rescan());
    setScanning(false);
  };

  const report = creation.report;
  const noSpace = !!plan && plan.state === "new" && plan.freeBytes !== null && plan.freeBytes < plan.bytes;
  const usable = !!plan && (plan.state === "new" || plan.state === "resume") && !noSpace;
  const progress = creation.progress;

  const outcome = report ? (
    <>
      {report.view ? (
        <p className="banner banner-ok" role="status">
          {t("folder.done", { count: report.verified, n: nf.format(report.verified), duration: fmtDuration(report.seconds) })}
        </p>
      ) : (
        <p className="banner" role="status">
          {report.cancelled ? t("folder.stopped") : t("folder.incomplete")}
        </p>
      )}
      {report.failed.length ? (
        <>
          <p>{t("folder.failedBooks", { count: report.failed.length, n: nf.format(report.failed.length) })}</p>
          <Problems items={report.failed} />
        </>
      ) : null}
      {report.missingFiles.length ? (
        <>
          <p>{t("folder.missingFiles", { count: report.missingFiles.length, n: nf.format(report.missingFiles.length) })}</p>
          <Problems items={report.missingFiles} />
        </>
      ) : null}
    </>
  ) : null;

  const running = creation.running ? (
    <div className="folder-progress" role="status">
      <span>{progress ? creationLabel(t, i18n.language, progress) : t("folder.stepPrepare")}</span>
      <progress max={1} value={progress && progress.step === "copy" && progress.bytesTotal ? Math.min(1, progress.bytesDone / progress.bytesTotal) : undefined} />
      <button type="button" className="secondary" onClick={onStop} disabled={creation.stopping}>
        {creation.stopping ? t("folder.stopping") : t("folder.stop")}
      </button>
    </div>
  ) : null;

  const banner = error ? (
    <p className="banner banner-error" role="alert">
      {errorMessage(error)}
    </p>
  ) : null;

  if (lib.kind === "folder" && lib.folder) {
    return (
      <section className="panel settings folder" aria-labelledby="t-folder">
        <h2 id="t-folder">{t("folder.title")}</h2>
        {banner}
        <p>{t("folder.current")}</p>
        <p className="folder-path" dir="ltr">
          {lib.folder}
        </p>
        {lib.folderReachable ? null : <p className="banner banner-error">{t("folder.unreachable")}</p>}
        {outcome}
        {running}
        <p className="muted">{t("folder.rescanHint")}</p>
        <div className="folder-actions">
          <button type="button" className="secondary" onClick={readAgain} disabled={scanning || creation.running || !lib.folderReachable}>
            {scanning ? t("folder.rescanning") : t("foot.rescan")}
          </button>
          {lib.calibreLibrary ? (
            <button type="button" className="secondary" onClick={() => onCreate(lib.folder!)} disabled={creation.running || !lib.folderReachable}>
              {t("folder.fromCalibre")}
            </button>
          ) : null}
        </div>
        {scan ? (
          <p className="muted" role="status">
            {t("folder.rescanDone", { count: scan.books, n: nf.format(scan.books), added: nf.format(scan.added), updated: nf.format(scan.updated), removed: nf.format(scan.removed) })}
          </p>
        ) : null}
        {scan && scan.unreadable.length ? (
          <>
            <p>{t("folder.unreadable", { count: scan.unreadable.length, n: nf.format(scan.unreadable.length) })}</p>
            <ul className="folder-problems" dir="ltr">
              {scan.unreadable.slice(0, 50).map((f) => (
                <li key={f}>{f}</li>
              ))}
            </ul>
          </>
        ) : null}
        {lib.calibreLibrary ? (
          <p className="muted">
            {t("folder.fromCalibreHint")} {t("folder.calibreKept")}{" "}
            <span dir="ltr" className="folder-inline-path">
              {lib.calibreLibrary}
            </span>
          </p>
        ) : null}
      </section>
    );
  }

  return (
    <section className="panel settings folder" aria-labelledby="t-folder">
      <h2 id="t-folder">{t("folder.title")}</h2>
      {banner}
      <p>{t("folder.intro")}</p>
      <ul className="folder-points">
        <li>{t("folder.pointFolder")}</li>
        <li>{t("folder.pointSync")}</li>
        <li>{t("folder.pointCopy")}</li>
      </ul>
      {outcome}
      {running}
      {plan && !creation.running ? (
        <div className="folder-plan">
          <p className="muted small">{t("folder.target")}</p>
          <p className="folder-path" dir="ltr">
            {plan.target}
          </p>
          <p>
            {t("sort.bookCount", { count: plan.books, n: nf.format(plan.books) })} ·{" "}
            {plan.freeBytes !== null
              ? t("folder.planSize", { size: fmtBytes(plan.bytes), free: fmtBytes(plan.freeBytes) })
              : t("folder.planSizeOnly", { size: fmtBytes(plan.bytes) })}
          </p>
          <p className={usable ? "muted" : "banner banner-error"}>
            {noSpace
              ? t("folder.noSpace")
              : plan.state === "new"
                ? t("folder.stateNew")
                : plan.state === "resume"
                  ? t("folder.stateResume")
                  : plan.state === "notEmpty"
                    ? t("folder.stateNotEmpty")
                    : t("folder.stateInsideCalibre")}
          </p>
        </div>
      ) : null}
      {creation.running ? null : (
        <div className="folder-actions">
          {usable && plan ? (
            <button type="button" className="primary" onClick={() => onCreate(plan.target)}>
              {t("folder.create")}
            </button>
          ) : null}
          <button type="button" className={usable ? "secondary" : "primary"} onClick={choose} disabled={checking}>
            {checking ? t("folder.checking") : plan ? t("folder.chooseAnother") : t("folder.choose")}
          </button>
        </div>
      )}
    </section>
  );
}
