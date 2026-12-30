// What is being done in the background, as the window shows it (see `underWay.ts`): at the bottom
// of the menu, the same on every page. One thing being done takes one line; several make a list.
// Under them, the library folder, only when there is something to say of it (out of reach, its
// reading failed, not watched), with "Read the folder again" beside it. A folder watched as it
// should be says nothing here: "Read the folder again" is then in the palette and in Settings.
// An assistant connected (`connector.ts`) is one quiet line, which opens Settings › Assistant.

import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import type { Book, LibraryView, ReadingProgress, WatchState } from "../types";
import { errorMessage, fmtDuration } from "../library";
import { enhancing, stopEnhancing, useEnhanceLine, type EnhanceLine } from "../enhancing";
import { say, sayFailed } from "../messages";
import { stopJob, useJobs, type Job, type Work } from "../underWay";
import { useConnector } from "../connector";
import { adoptionLabel } from "./LibraryChooser";

/** One line as it is drawn: what it is, what it is about, where it is, how far (0 to 1). */
interface Line {
  key: string;
  what: string;
  about?: string;
  step?: string;
  part?: number;
  stop?: () => void;
  stopping: boolean;
}

/** A part of a whole, when both are known. */
function part(done: number, total: number): number | undefined {
  return total > 0 ? Math.min(1, Math.max(0, done / total)) : undefined;
}

/** Where a reading of the folder is, and how far: the steps without a count have no bar. */
function readingStep(t: TFunction, p: ReadingProgress): { step: string; part?: number } {
  const counted = { done: p.done, total: p.total };
  switch (p.step) {
    case "opening":
      return { step: t("folder.readingOpening") };
    case "folders":
      return { step: t("folder.readingFolders", counted), part: part(p.done, p.total) };
    case "books":
      return { step: t("folder.readingBooks", { total: p.total }) };
    case "cards":
      return { step: t("folder.readingCards", counted), part: part(p.done, p.total) };
    case "writing":
      return { step: t("folder.readingWriting", counted), part: part(p.done, p.total) };
    case "order":
      return { step: t("folder.readingOrder") };
    case "covers":
      return { step: t("folder.readingCovers", counted), part: part(p.done, p.total) };
  }
}

function lineOf(t: TFunction, language: string, work: Work): Omit<Line, "key" | "stop" | "stopping"> {
  const nf = new Intl.NumberFormat(language);
  const of = (done: number, total: number) => t("work.of", { done: nf.format(done), total: nf.format(total) });
  switch (work.kind) {
    case "reading": {
      const p = work.progress;
      if (!p) return { what: t("work.reading") };
      return { what: t("work.reading"), ...readingStep(t, p) };
    }
    case "thumbnails":
      return { what: t("work.thumbnails"), step: of(work.done, work.total), part: part(work.done, work.total) };
    case "adding":
      return { what: t("work.adding"), step: work.total ? of(work.done, work.total) : undefined, part: part(work.done, work.total) };
    case "adopting":
      return { what: t("work.adopting"), step: adoptionLabel(t, language, work.progress), part: work.progress ? part(work.progress.done, work.progress.total) : undefined };
    case "taking": {
      const p = work.progress;
      if (!p) return { what: t("work.taking") };
      const at = p.done + (p.size > 0 ? p.came / p.size : 0);
      return { what: t("work.taking"), about: p.title || undefined, step: p.total ? of(p.done, p.total) : undefined, part: part(at, p.total) };
    }
    case "releases":
      return { what: t("work.releases"), about: work.current || undefined, step: work.total ? of(work.done, work.total) : undefined, part: part(work.done, work.total) };
    case "sending":
    case "mailing": {
      const at = nf.format(Math.min(work.done + 1, work.total));
      const total = nf.format(work.total);
      // how long is left at the pace so far: a guess, drawn again at each book sent
      const left = work.done >= 1 ? (((Date.now() - work.startedAt) / 1000) * (work.total - work.done)) / work.done : null;
      const step = work.converting
        ? t("reader.converting", { done: at, total, title: work.converting.title, format: work.converting.to, percent: Math.round(work.converting.percent) })
        : t("reader.sending", { done: at, total, title: work.title || "…" });
      return {
        what: t(work.kind === "mailing" ? "work.mailing" : work.refresh ? "work.updating" : "work.sending"),
        about: work.reader,
        step: left !== null && left >= 5 ? `${step} · ${t("reader.timeLeft", { duration: fmtDuration(left) })}` : step,
        part: part(work.done, work.total),
      };
    }
    case "converting": {
      const percent = new Intl.NumberFormat(language, { style: "percent", maximumFractionDigits: 0 }).format(work.percent / 100);
      // several books: which one of how many, and how far it is
      const several = work.total !== undefined && work.total > 1 ? work.total : 0;
      const done = work.done ?? 0;
      return {
        what: t("work.converting", { format: work.to }),
        about: work.title,
        step: several ? `${of(Math.min(done + 1, several), several)} · ${percent}` : percent,
        part: several ? part(done + work.percent / 100, several) : work.percent / 100,
      };
    }
    case "editing":
      return { what: t("work.editing"), step: of(work.done, work.total), part: part(work.done, work.total) };
    case "renaming":
      return { what: t("work.renaming"), step: of(work.done, work.total), part: part(work.done, work.total) };
    case "readings":
    case "hardcoverShelves":
    case "hardcoverSend":
      return { what: t(`work.${work.kind}`), step: work.total ? of(work.done, work.total) : undefined, part: part(work.done, work.total) };
    case "text":
      return { what: t("text.work"), step: of(work.done, work.total), part: part(work.done, work.total) };
    case "undoing":
      return { what: t(work.back ? "work.undoing" : "work.redoing"), step: of(work.done, work.total), part: part(work.done, work.total) };
  }
}

/** The covers being enhanced (`enhancing.ts`), as a line among the others. */
function coversLine(t: TFunction, language: string, line: EnhanceLine): Line {
  const nf = new Intl.NumberFormat(language);
  // the covers being done count for the part of them that is done
  const partial = line.running.reduce((sum, r) => sum + (r.progress?.phase === "enhance" ? r.progress.percent / 100 : 0), 0);
  return {
    key: "covers",
    what: t("work.covers"),
    step: t("work.of", { done: nf.format(line.finished), total: nf.format(line.asked) }),
    part: part(line.finished + partial, line.asked),
    stop: () => stopEnhancing(),
    stopping: false,
  };
}

/**
 * Once the covers' line is over, what it did is said in the list of messages: the covers enhanced,
 * and those that could not be, each with its book (several in one message).
 */
function useCoversSaid(line: EnhanceLine) {
  const { t, i18n } = useTranslation();
  const busy = enhancing(line);
  const was = useRef(busy);
  useEffect(() => {
    const ended = was.current && !busy;
    was.current = busy;
    if (!ended) return;
    const nf = new Intl.NumberFormat(i18n.language);
    if (line.done.length) say(t("enhance.over", { count: line.done.length, n: nf.format(line.done.length) }));
    if (!line.failed.length) return;
    // the titles of the books whose covers failed, asked of the index (said without, if it cannot answer)
    const failed = line.failed;
    const ids = failed.length > 3 ? [failed[0].book] : failed.map((f) => f.book);
    invoke<Book[]>("library_lines", { ids })
      .catch((): Book[] => [])
      .then((books) => {
        const title = (id: number) => books.find((b) => b.id === id)?.title;
        if (failed.length > 3) sayFailed(t("said.coversNotEnhanced", { n: nf.format(failed.length) }), failed[0].error, { about: title(failed[0].book) });
        else for (const f of failed) sayFailed(t("said.coverNotEnhanced"), f.error, { about: title(f.book) });
      });
  }, [busy, line, t, i18n.language]);
}

/** What there is to say of the library folder (out of reach, its reading failed, the index made again, not watched): nothing when all is well. */
function folderState(t: TFunction, lib: LibraryView, watch: WatchState | null): { text: string; tone: "warn" | "error" } | null {
  if (!lib.folderReachable) return { text: t("folder.unreachable"), tone: "error" };
  if (lib.readingFailed) return { text: t("folder.readingFailed", { detail: errorMessage(lib.readingFailed) }), tone: "error" };
  if (lib.indexRemade) return { text: errorMessage(lib.indexRemade), tone: "warn" };
  if (!watch) return null;
  if (watch.notWatched) return { text: errorMessage(watch.notWatched), tone: "warn" };
  if (watch.readingFailed) return { text: `${t("work.watchFailing")} (${errorMessage(watch.readingFailed)})`, tone: "warn" };
  return null;
}

interface Props {
  lib: LibraryView | null;
  /** Whether the folder is watched, as last told. */
  watch: WatchState | null;
  /** Reads the library folder again. */
  onReadAgain: () => void;
  /** Reading the folder again cannot be asked now (the folder is being read or taken in). */
  readBusy: boolean;
  /** Opens Settings › Assistant. */
  onAssistant: () => void;
  /** In the narrow menu, where only the bars are drawn: shows the whole column (see `narrow.ts`). */
  onShowAll?: () => void;
}

/**
 * The one place for what is being done: each work with what it is, where it is, how far, and its
 * Stop where it can be stopped. Read out when a work begins or ends (not at each step: the bars
 * and the steps are not live), and when the folder's state changes.
 */
export function UnderWay({ lib, watch, onReadAgain, readBusy, onAssistant, onShowAll }: Props) {
  const { t, i18n } = useTranslation();
  const jobs = useJobs();
  const covers = useEnhanceLine();
  useCoversSaid(covers);

  const lines: Line[] = jobs.map((job: Job) => ({
    key: job.work.kind,
    ...lineOf(t, i18n.language, job.work),
    stop: job.stop ? () => stopJob(job.work.kind) : undefined,
    stopping: job.stopping,
  }));
  if (enhancing(covers)) lines.push(coversLine(t, i18n.language, covers));
  const folder = lib ? folderState(t, lib, watch) : null;
  const assistants = [...new Set(useConnector()?.hosts.map((host) => host.name || t("connector.other")))];
  const here = assistants.length ? t("connector.here", { names: new Intl.ListFormat(i18n.language, { type: "conjunction" }).format(assistants) }) : "";
  // what is read out when a work begins or ends: the works by their names, not their steps (the
  // folder's state is read out by its own line, and how a work ended by the list of messages)
  const told = lines.length ? `${t("work.title")}: ${lines.map((l) => l.what).join(", ")}` : "";

  if (!lib && !lines.length && !here) return null;
  // (with nothing to say the place stays, for what will be read out in it, but draws nothing)
  return (
    <section className={lines.length || folder || here ? "under-way" : "under-way under-way-quiet"} aria-label={t("work.title")}>
      <p className="sr-only" aria-live="polite">
        {told}
      </p>
      {lines.length > 1 ? (
        <h2 className="work-title">
          {t("work.title")} <span className="work-count">{new Intl.NumberFormat(i18n.language).format(lines.length)}</span>
        </h2>
      ) : null}
      {lines.length ? (
        <ul className="work-list">
          {lines.map((line) => (
            <li key={line.key} className="work">
              <div className="work-head">
                <span className="work-what">{line.what}</span>
                {line.stop ? (
                  <button
                    type="button"
                    className="secondary work-stop"
                    onClick={line.stop}
                    disabled={line.stopping}
                    aria-label={`${line.stopping ? t("folder.stopping") : t("folder.stop")}: ${line.what}`}
                  >
                    {line.stopping ? t("folder.stopping") : t("folder.stop")}
                  </button>
                ) : null}
              </div>
              {line.about ? (
                <bdi className="work-about" dir="auto">
                  {line.about}
                </bdi>
              ) : null}
              {line.step ? <span className="work-step">{line.step}</span> : null}
              <progress aria-label={line.what} max={1} value={line.part} />
            </li>
          ))}
        </ul>
      ) : null}
      {lib && folder ? (
        <div className={`work-folder work-folder-${folder.tone}`}>
          <span className="work-folder-state" role="status">
            {folder.text}
          </span>
          <button type="button" className="link work-read-again" onClick={onReadAgain} disabled={readBusy}>
            {t("foot.rescan")}
          </button>
        </div>
      ) : null}
      {here ? (
        <button type="button" className="work-assistant" title={t("connector.saidName")} onClick={onAssistant}>
          <span className="connector-dot" aria-hidden="true" />
          <bdi>{here}</bdi>
        </button>
      ) : null}
      {onShowAll && (lines.length || folder || here) ? (
        // (the narrow column draws the bars alone: a click on them shows what they are)
        <button type="button" className="under-way-open" aria-label={told || folder?.text || here} title={told || folder?.text || here} onClick={onShowAll} />
      ) : null}
    </section>
  );
}

/**
 * The line under the library's title while the library is awaited: while the folder is read
 * (the first opening after an update, which can take minutes), it says so; else it holds the
 * line's place, so that the head does not move when the books come.
 */
export function OpeningLine() {
  const { t } = useTranslation();
  const reading = useJobs().some((job) => job.work.kind === "reading");
  return (
    <p className="muted" role="status">
      {reading ? t("work.opening") : "\u00a0"}
    </p>
  );
}

/**
 * Another page while the library is first read: nothing to show yet, so it says where how far
 * the reading is can be seen.
 */
export function OpeningNote() {
  const { t } = useTranslation();
  const reading = useJobs().some((job) => job.work.kind === "reading");
  if (!reading) return null;
  return (
    <section className="empty">
      <p>{t("work.opening")}</p>
    </section>
  );
}
