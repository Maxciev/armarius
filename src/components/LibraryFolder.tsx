import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView, ScanReport } from "../types";
import { LibraryChooser, type Adoption } from "./LibraryChooser";

interface Props {
  lib: LibraryView | null;
  adoption: Adoption;
  onAdopt: (target: string) => void;
  onStop: () => void;
  rescan: () => Promise<ScanReport | null>;
}

/** "My library" in Settings: where the library is, reading it again, choosing another folder. */
export function LibraryFolder({ lib, adoption, onAdopt, onStop, rescan }: Props) {
  const { t, i18n } = useTranslation();
  const [scanning, setScanning] = useState(false);
  const [scan, setScan] = useState<ScanReport | null>(null);
  const nf = new Intl.NumberFormat(i18n.language);

  const readAgain = async () => {
    setScanning(true);
    setScan(await rescan());
    setScanning(false);
  };

  if (!lib || lib.kind !== "folder" || !lib.folder) {
    return (
      <section className="panel settings folder" aria-labelledby="t-folder">
        <h2 id="t-folder">{t("folder.title")}</h2>
        <p>{lib ? t("welcome.legacy") : t("welcome.intro")}</p>
        <LibraryChooser adoption={adoption} onAdopt={onAdopt} onStop={onStop} suggest={lib?.calibreLibrary || undefined} first />
        <p className="muted">{t("welcome.backup")}</p>
      </section>
    );
  }

  return (
    <section className="panel settings folder" aria-labelledby="t-folder">
      <h2 id="t-folder">{t("folder.title")}</h2>
      <p>{t("folder.current")}</p>
      <p className="folder-path" dir="ltr">
        {lib.folder}
      </p>
      {lib.folderReachable ? null : <p className="banner banner-error">{t("folder.unreachable")}</p>}
      <p className="muted">{t("folder.rescanHint")}</p>
      <div className="folder-actions">
        <button type="button" className="secondary" onClick={readAgain} disabled={scanning || adoption.running || !lib.folderReachable}>
          {scanning ? t("folder.rescanning") : t("foot.rescan")}
        </button>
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
      <hr className="folder-rule" />
      <p className="muted">{t("welcome.change")}</p>
      <LibraryChooser adoption={adoption} onAdopt={onAdopt} onStop={onStop} first={false} />
    </section>
  );
}
