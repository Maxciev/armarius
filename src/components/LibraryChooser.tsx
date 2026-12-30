import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { AdoptProgress, AdoptReport, LibraryFound, LibraryProposed } from "../types";
import { errorMessage } from "../library";
import { CalibreColumnsChoice, CalibreColumnsSaid, offeredOf, proposedOf } from "./CalibreColumns";

/** Taking a folder as the library runs in the background: its state lives in the app. */
export interface Adoption {
  running: boolean;
  progress: AdoptProgress | null;
  report: AdoptReport | null;
}

/** Where a folder taken as the library is, in words (shown with what is being done, `UnderWay.tsx`). */
export function adoptionLabel(t: TFunction, language: string, p: AdoptProgress | null): string {
  if (!p || p.step === "read") return t("welcome.stepRead");
  // the reading of the folder into the index, in the words of the first opening after an
  // update (the thumbnails are made once the library is open)
  if (p.step === "opening") return t("folder.readingOpening");
  if (p.step === "order") return t("folder.readingOrder");
  if (!p.total) return t("welcome.stepRead");
  const counted = { done: p.done, total: p.total };
  if (p.step === "folders") return t("folder.readingFolders", counted);
  if (p.step === "index") return t("folder.readingCards", counted);
  if (p.step === "writing") return t("folder.readingWriting", counted);
  const nf = new Intl.NumberFormat(language);
  return t("welcome.stepCards", { done: nf.format(p.done), total: nf.format(p.total) });
}

interface Props {
  adoption: Adoption;
  /** `columns`: calibre's own columns to bring in as fields, by their labels. */
  onAdopt: (target: string, columns: string[]) => void;
  /** False when a library is already open: the button then says "another folder". */
  first: boolean;
}

/** The last part of a path: the folder's own name. */
function folderName(path: string): string {
  return (
    path
      .replace(/[\\/]+$/, "")
      .split(/[\\/]/)
      .pop() || path
  );
}

/**
 * Choosing the folder of the library: Armarius says what it found there and what it will do,
 * and only then, on the user's word, takes the folder as its library. At the first opening the
 * folders likely to hold one are proposed, calibre's first (session 52 of the audit): one click
 * says what is in it.
 */
export function LibraryChooser({ adoption, onAdopt, first }: Props) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const [found, setFound] = useState<LibraryFound | null>(null);
  const [columns, setColumns] = useState<ReadonlySet<string>>(new Set());
  const [looking, setLooking] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const nf = new Intl.NumberFormat(i18n.language);
  const count = (key: string, n: number) => t(key, { count: n, n: nf.format(n) });
  // the folders likely to hold the library: at the first opening only
  const [proposed, setProposed] = useState<LibraryProposed[]>([]);
  useEffect(() => {
    if (!first) return;
    let gone = false;
    invoke<LibraryProposed[] | null>("library_proposed").then(
      (found) => !gone && setProposed(found ?? []),
      () => {
        // (nothing proposed: the folder is chosen as before)
      },
    );
    return () => {
      gone = true;
    };
  }, [first]);

  const look = async (target: string) => {
    setError(null);
    setLooking(true);
    try {
      const now = await invoke<LibraryFound>("library_inspect", { target });
      setFound(now);
      setColumns(proposedOf(now.columns));
    } catch (e) {
      setFound(null);
      setError(e);
    } finally {
      setLooking(false);
    }
  };

  const choose = async () => {
    const picked = await open({ directory: true, multiple: false, title: t("welcome.dialogTitle") });
    if (typeof picked === "string") await look(picked);
  };

  // (how far it is, and its Stop, are with what is being done, at the bottom of the menu)
  if (adoption.running) {
    return (
      <p className="muted" role="status">
        {t("work.seeBelow")}
      </p>
    );
  }

  const usable = !!found && found.kind !== "nothing";
  const kindOf = (p: LibraryProposed) =>
    p.kind === "calibre" ? `${t("welcome.kindCalibre")} · ${t("count.books", { count: p.books ?? 0 })}` : p.kind === "armarius" ? t("welcome.kindArmarius") : t("welcome.kindBooks");
  return (
    <div className="chooser">
      {proposed.length ? (
        <ul className="proposed" aria-label={t("welcome.proposed")}>
          {proposed.map((p) => (
            <li key={p.target}>
              <button type="button" className="proposed-folder" aria-pressed={found?.target === p.target} onClick={() => void look(p.target)} disabled={looking}>
                <span className="proposed-name">
                  <bdi>{folderName(p.target)}</bdi>
                </span>
                <span className="proposed-kind">{kindOf(p)}</span>
                <span className="proposed-path" dir="ltr">
                  {p.target}
                </span>
              </button>
            </li>
          ))}
        </ul>
      ) : null}
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {adoption.report?.cancelled ? (
        <p className="banner" role="status">
          {t("welcome.stopped")}
        </p>
      ) : null}
      {found ? (
        <div className="folder-plan">
          <p className="folder-path" dir="ltr">
            {found.target}
          </p>
          {found.kind === "calibre" ? (
            <>
              <p>
                <strong>{count("welcome.foundCalibre", found.books)}</strong>
              </p>
              <p>{t("welcome.calibrePlan")}</p>
              {offeredOf(found.columns).length ? (
                <>
                  <p id={`${id}-c`}>{t("fields.calibreAdopt")}</p>
                  <CalibreColumnsChoice columns={found.columns} chosen={columns} onChoose={setColumns} labelledBy={`${id}-c`} />
                </>
              ) : null}
              <CalibreColumnsSaid columns={found.columns} />
              <p className="muted">{t("welcome.calibreAfter")}</p>
            </>
          ) : found.kind === "books" ? (
            <>
              <p>
                <strong>{count("welcome.foundBooks", found.books)}</strong>
              </p>
              <p>{found.toMove ? count("welcome.booksMove", found.toMove) : t("welcome.booksStay")}</p>
            </>
          ) : found.kind === "armarius" ? (
            <p>
              <strong>{count("welcome.foundArmarius", found.books)}</strong>
            </p>
          ) : found.kind === "empty" ? (
            <>
              <p>
                <strong>{t("welcome.foundEmpty")}</strong>
              </p>
              {/* (where the folder should be, said while it is still a choice: for a library that begins) */}
              {first ? <p className="muted">{t("welcome.backup")}</p> : null}
            </>
          ) : (
            <p className="banner banner-error">{t("welcome.foundNothing")}</p>
          )}
        </div>
      ) : null}
      <div className="folder-actions">
        {usable && found ? (
          <button
            type="button"
            className="primary"
            onClick={() =>
              onAdopt(
                found.target,
                offeredOf(found.columns).flatMap((c) => (columns.has(c.label) ? [c.label] : [])),
              )
            }
          >
            {t("welcome.use")}
          </button>
        ) : null}
        <button type="button" className={usable || !first || proposed.length ? "secondary" : "primary"} onClick={choose} disabled={looking}>
          {looking ? t("welcome.looking") : found || !first || proposed.length ? t("welcome.chooseAnother") : t("welcome.choose")}
        </button>
      </div>
    </div>
  );
}
