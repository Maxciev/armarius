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
  stopping: boolean;
  progress: AdoptProgress | null;
  report: AdoptReport | null;
}

/** The sentence next to the progress bar while a folder is taken as the library. */
export function adoptionLabel(t: TFunction, language: string, p: AdoptProgress | null): string {
  if (!p || p.step === "read" || !p.total) return t("welcome.stepRead");
  const nf = new Intl.NumberFormat(language);
  return t(p.step === "cards" ? "welcome.stepCards" : "welcome.stepIndex", { done: nf.format(p.done), total: nf.format(p.total) });
}

interface Props {
  adoption: Adoption;
  onAdopt: (target: string) => void;
  onStop: () => void;
  /** A folder to propose with one click (the calibre library Librarian was showing). */
  suggest?: string;
  /** False when a library is already open: the button then says "another folder". */
  first: boolean;
}

/**
 * Choosing the folder of the library: Librarian says what it found there and what it will do,
 * and only then, on the user's word, takes the folder as its library.
 */
export function LibraryChooser({ adoption, onAdopt, onStop, suggest, first }: Props) {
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

  if (adoption.running) {
    const p = adoption.progress;
    return (
      <div className="folder-progress" role="status">
        <span>{adoptionLabel(t, i18n.language, p)}</span>
        <progress max={1} value={p && p.total ? Math.min(1, p.done / p.total) : undefined} />
        <button type="button" className="secondary" onClick={onStop} disabled={adoption.stopping}>
          {adoption.stopping ? t("folder.stopping") : t("folder.stop")}
        </button>
      </div>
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
          ) : found.kind === "librarian" ? (
            <p>
              <strong>{count("welcome.foundLibrarian", found.books)}</strong>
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
        {suggest && found?.target !== suggest ? (
          <button type="button" className="secondary" onClick={() => look(suggest)} disabled={looking}>
            {t("welcome.useCalibre")}
          </button>
        ) : null}
      </div>
    </div>
  );
}
