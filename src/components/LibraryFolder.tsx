import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { LibraryChanged, LibraryView, ScanReport } from "../types";
import { CalibreColumnsKept } from "./CalibreColumns";
import { FolderFound } from "./FolderFound";
import { HistoryKept } from "./HistoryKept";
import { LibraryBinPanel } from "./LibraryBinPanel";
import { LibraryChooser, type Adoption } from "./LibraryChooser";
import { onPhone } from "../phone";
import { OrganizeRules } from "./OrganizeRules";
import { OwnFields } from "./OwnFields";
import { Readings } from "./Readings";
import { RenameFolders } from "./RenameFolders";
import { Taking } from "./Taking";
import { TextIndexKept } from "./TextIndex";

interface Props {
  lib: LibraryView | null;
  /** On a phone, no folder is chosen: books are taken from a computer. */
  phone: boolean;
  onLibrary: (view: LibraryView) => void;
  adoption: Adoption;
  onAdopt: (target: string, columns: string[]) => void;
  rescan: () => Promise<ScanReport | null>;
  /** What the window shows of the library changed (a conflict settled, a book put back or added). */
  onChanged: (changed: LibraryChanged) => void;
  /** A shelf came back from the library's bin. */
  onShelvesChanged: () => void;
  /** The user's shelves at Hardcover can be asked for. */
  hardcover: boolean;
}

/**
 * "My library" in Settings: where the library is, reading it again, what the last reading found
 * that is no book and what to do with it, the library's own bin, the fields the user adds to the
 * books, calibre's columns brought in as such, the rules for "To organize",
 * what was read brought from elsewhere, the index of the books' text, how
 * many earlier versions each book keeps, every folder renamed Author/Title, choosing another folder.
 * On a phone, the computer the books are taken from comes first.
 */
export function LibraryFolder({ lib, phone, onLibrary, adoption, onAdopt, rescan, onChanged, onShelvesChanged, hardcover }: Props) {
  const { t } = useTranslation();
  const [scanning, setScanning] = useState(false);
  // (each reading, and each thing sent to the library's bin, asks what is shown again)
  const [readings, setReadings] = useState(0);
  const [binned, setBinned] = useState(0);

  const readAgain = async () => {
    setScanning(true);
    await rescan();
    setScanning(false);
    setReadings((n) => n + 1);
  };

  const taking = (
    <section className="panel settings folder" aria-labelledby="t-taking">
      <h2 id="t-taking">{t("taking.title")}</h2>
      {lib ? null : <p>{t("taking.intro")}</p>}
      <Taking onLibrary={onLibrary} />
    </section>
  );
  if (!lib && phone) return taking;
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

  const folder = (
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
      {lib.folderReachable ? (
        <>
          <FolderFound readings={readings} onChanged={onChanged} onBinned={() => setBinned((n) => n + 1)} />
          <LibraryBinPanel asked={binned + readings} onChanged={onChanged} onShelvesChanged={onShelvesChanged} />
          <OwnFields />
          {onPhone() ? null : <CalibreColumnsKept folder={lib.folder} onChanged={onChanged} />}
          <OrganizeRules />
          <Readings onChanged={onChanged} onShelvesChanged={onShelvesChanged} hardcover={hardcover} />
          <TextIndexKept />
          <HistoryKept />
          <RenameFolders onChanged={onChanged} />
        </>
      ) : null}
      {/* (a phone keeps its books in the application's own folder: no other is chosen) */}
      {phone || onPhone() ? null : (
        <>
          <hr className="folder-rule" />
          <p className="muted">{t("welcome.change")}</p>
          <LibraryChooser adoption={adoption} onAdopt={onAdopt} first={false} />
        </>
      )}
    </section>
  );
  return phone ? (
    <>
      {taking}
      {folder}
    </>
  ) : (
    folder
  );
}
