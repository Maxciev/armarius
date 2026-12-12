import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type { AdoptProgress, AdoptReport, LibraryFound } from "../types";
import { errorMessage } from "../library";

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
  onAdopt: (target: string) => void;
  /** False when a library is already open: the button then says "another folder". */
  first: boolean;
}

/**
 * Choosing the folder of the library: Armarius says what it found there and what it will do,
 * and only then, on the user's word, takes the folder as its library.
 */
export function LibraryChooser({ adoption, onAdopt, first }: Props) {
  const { t, i18n } = useTranslation();
  const [found, setFound] = useState<LibraryFound | null>(null);
  const [looking, setLooking] = useState(false);
  const [error, setError] = useState<unknown>(null);
  const nf = new Intl.NumberFormat(i18n.language);
  const count = (key: string, n: number) => t(key, { count: n, n: nf.format(n) });

  const look = async (target: string) => {
    setError(null);
    setLooking(true);
    try {
      setFound(await invoke<LibraryFound>("library_inspect", { target }));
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
  return (
    <div className="chooser">
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {adoption.report && !adoption.report.view ? (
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
            <p>
              <strong>{t("welcome.foundEmpty")}</strong>
            </p>
          ) : (
            <p className="banner banner-error">{t("welcome.foundNothing")}</p>
          )}
        </div>
      ) : null}
      <div className="folder-actions">
        {usable && found ? (
          <button type="button" className="primary" onClick={() => onAdopt(found.target)}>
            {t("welcome.use")}
          </button>
        ) : null}
        <button type="button" className={usable || !first ? "secondary" : "primary"} onClick={choose} disabled={looking}>
          {looking ? t("welcome.looking") : found || !first ? t("welcome.chooseAnother") : t("welcome.choose")}
        </button>
      </div>
    </div>
  );
}
