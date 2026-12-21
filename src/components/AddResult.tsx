import { useTranslation } from "react-i18next";
import { isolated } from "../languages";
import type { AddReport } from "../types";

/** The last part of a path: the file's own name. */
function fileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

/** What adding books did: how many were added, which were already there, which failed. */
export function AddResult({ report, onClose, onOrganize }: { report: AddReport; onClose: () => void; onOrganize: (books: number[]) => void }) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const count = (key: string, n: number) => t(key, { count: n, n: nf.format(n) });
  const problem = report.failed.length > 0;
  return (
    <div className={`banner add-result ${problem ? "banner-error" : "banner-ok"}`} role={problem ? "alert" : "status"}>
      <div className="add-result-head">
        <p>
          {report.added.length ? count("add.done", report.added.length) : t("add.none")} {report.moved ? t("add.moved") : ""}
        </p>
        <button type="button" className="link small" onClick={onClose}>
          {t("add.close")}
        </button>
      </div>
      {report.added.length ? (
        <div className="folder-actions">
          <button type="button" className="primary" onClick={() => onOrganize(report.added)}>
            {t("add.organize")}
          </button>
        </div>
      ) : null}
      {report.left.length ? (
        <>
          <p>{count("add.left", report.left.length)}</p>
          <ul>
            {report.left.slice(0, 100).map((l, i) => (
              <li key={i}>
                {l.reason === "reader" ? t("add.leftReader", { file: isolated(fileName(l.file)) }) : t("add.leftFailed", { file: isolated(fileName(l.file)), detail: isolated(l.detail) })}
              </li>
            ))}
          </ul>
        </>
      ) : null}
      {report.duplicates.length ? (
        <>
          <p>{count("add.duplicates", report.duplicates.length)}</p>
          <ul>
            {report.duplicates.slice(0, 100).map((d, i) => (
              <li key={i}>{t("add.duplicateOf", { file: isolated(fileName(d.file)), title: isolated(d.detail) })}</li>
            ))}
          </ul>
        </>
      ) : null}
      {report.failed.length ? (
        <>
          <p>{count("add.failed", report.failed.length)}</p>
          <ul>
            {report.failed.slice(0, 100).map((f, i) => (
              <li key={i}>
                <bdi>{fileName(f.file)}</bdi> — <span dir="ltr">{f.detail}</span>
              </li>
            ))}
          </ul>
        </>
      ) : null}
      {report.ignored ? <p>{count("add.ignored", report.ignored)}</p> : null}
    </div>
  );
}
