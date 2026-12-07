import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryView, ScanReport } from "../types";
import { LibraryChooser, type Adoption } from "./LibraryChooser";

interface Props {
  lib: LibraryView | null;
  adoption: Adoption;
  onAdopt: (target: string) => void;
  rescan: () => Promise<ScanReport | null>;
}

/** "My library" in Settings: where the library is, reading it again, choosing another folder. */
export function LibraryFolder({ lib, adoption, onAdopt, rescan }: Props) {
  const { t, i18n } = useTranslation();
  const [scanning, setScanning] = useState(false);
  const [scan, setScan] = useState<ScanReport | null>(null);
  const nf = new Intl.NumberFormat(i18n.language);

  const readAgain = async () => {
    setScanning(true);
    setScan(await rescan());
    setScanning(false);
  };

  if (!lib) {
    return (
      <section className="panel settings folder" aria-labelledby="t-folder">
        <h2 id="t-folder">{t("folder.title")}</h2>
        <p>{t("welcome.intro")}</p>
        <LibraryChooser adoption={adoption} onAdopt={onAdopt} first />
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
      {/* (a folder out of reach may be back: reading it again is how it is found, and watched again;
          how far the reading is, and what it found, are with what is being done and in the messages) */}
      <div className="folder-actions">
        <button type="button" className="secondary" onClick={readAgain} disabled={scanning || adoption.running}>
          {scanning ? t("folder.rescanning") : t("foot.rescan")}
        </button>
      </div>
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
      <LibraryChooser adoption={adoption} onAdopt={onAdopt} first={false} />
    </section>
  );
}
