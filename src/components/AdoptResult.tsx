import { useTranslation } from "react-i18next";
import type { AdoptReport, BookProblem } from "../types";
import { fmtDuration } from "../library";

/** The last part of a path: the file's own name. */
function fileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}

/** The reasons the taking in gives by name, said in the user's language (`folder/adopt.rs`); the others are the system's words. */
const REASONS = new Map([["sameName", "welcome.sameName"]]);

function Problems({ items, files }: { items: BookProblem[]; files?: boolean }) {
  const { t } = useTranslation();
  return (
    <ul>
      {items.slice(0, 100).map((p, i) => (
        <li key={i}>
          <bdi>{files ? fileName(p.title) : p.title}</bdi> — {REASONS.has(p.detail) ? t(REASONS.get(p.detail)!) : <span dir="ltr">{p.detail}</span>}
        </li>
      ))}
    </ul>
  );
}

/** What taking a folder as the library did, and what the user can do next. */
export function AdoptResult({ report, onClose, onOrganize }: { report: AdoptReport; onClose: () => void; onOrganize: () => void }) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const count = (key: string, n: number) => t(key, { count: n, n: nf.format(n) });
  const problem = report.failed.length > 0;
  // only a calibre library had a program of its own: a folder of books, a library Armarius
  // already managed or a new one, had none to leave
  const taken = report.kind === "calibre";
  return (
    <div className={`banner add-result ${problem ? "banner-error" : "banner-ok"}`} role={problem ? "alert" : "status"}>
      <div className="add-result-head">
        <p>
          {t("welcome.done", { count: report.books, n: nf.format(report.books), duration: fmtDuration(report.seconds) })} {taken ? t("welcome.uninstall") : ""}
        </p>
        <button type="button" className="link small" onClick={onClose}>
          {t("add.close")}
        </button>
      </div>
      {report.moved ? <p>{count("welcome.moved", report.moved)}</p> : null}
      {report.cut ? <p>{t("fields.cut", { n: nf.format(report.cut) })}</p> : null}
      {report.books ? (
        <>
          <p>{t("welcome.next")}</p>
          <div className="folder-actions">
            <button type="button" className="primary" onClick={onOrganize}>
              {t("welcome.organize")}
            </button>
          </div>
        </>
      ) : null}
      {report.failed.length ? (
        <>
          <p>{count("welcome.failed", report.failed.length)}</p>
          <Problems items={report.failed} files={report.kind === "books"} />
          {/* (a folder of loose books: what was left is taken in at the next start, `take_in_left`) */}
          {report.kind === "books" ? <p>{t("found.leftAlone")}</p> : null}
        </>
      ) : null}
      {report.missingFiles.length ? (
        <>
          <p>{count("welcome.missingFiles", report.missingFiles.length)}</p>
          <Problems items={report.missingFiles} />
        </>
      ) : null}
      {report.duplicates.length ? (
        <>
          <p>{count("welcome.duplicates", report.duplicates.length)}</p>
          <Problems items={report.duplicates} files />
        </>
      ) : null}
    </div>
  );
}
