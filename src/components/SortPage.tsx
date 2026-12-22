import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useLatest } from "../latest";
import type { Book, LibraryView } from "../types";
import { errorMessage, thumbUrl } from "../library";
import { Duplicates } from "./Duplicates";
import { Overlaps } from "./Overlaps";
import { confirmFirst } from "../dialogs";
import { inOrder } from "../inOrder";
import { fmtDateTime } from "../releases";
import { changeSummary, choiceOf, chosenCover, isCertain, renderMessage, type BatchOutcome, type BatchSummary, type BookChoice, type ReviewBatch } from "../sorting";
import { enhancing, useEnhanceLine } from "../enhancing";
import { sayFailed } from "../messages";
import { SMALL_BELOW } from "./CoverSharpen";
import { enhanceMany } from "./EnhanceBar";
import { SortBook } from "./SortBook";
import { SortCollect } from "./SortCollect";
import { takeEnded, useCollecting } from "../collecting";
import type { LibraryEvents } from "../libraryEvents";

interface Props {
  lib: LibraryView | null;
  /** How many books are still to organize, as the index counts them (null: not known yet). */
  toOrganize: number | null;
  /** What changed in the library: the duplicates are looked for again when books come or go. */
  events: LibraryEvents;
  /** Books were written into the library (or a change was undone): show them as they are now. */
  onLibraryChanged: () => void;
  onOpenSettings: () => void;
  /** Books to sort chosen from a book's page or a series: the picking screen opens with them. */
  preset: { ids: number[]; name: string } | null;
  onPresetUsed: () => void;
  /** Opens a book in Armarius's reader. */
  onRead: (book: Book) => void;
  /** Opens a book's page. */
  onOpenBook: (book: Book) => void;
  /** A book was removed from the library: say so, and show the library as it is now. */
  onBookRemoved: (title: string) => void;
  /** "Open a batch folder…" was chosen in the palette: the folder is asked for as the page opens. */
  askFolder: boolean;
  onFolderAsked: () => void;
}

type Filter = "pending" | "validated" | "all";

/**
 * The covers of the library that are not in high definition, counted as the page opens, and the
 * way to enhance them all in the background.
 */
function useSmallCovers(lib: LibraryView | null) {
  const { t, i18n } = useTranslation();
  const line = useEnhanceLine();
  const [found, setFound] = useState<number[] | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<unknown>(null);
  useEffect(() => {
    if (!lib) return;
    let live = true;
    invoke<number[] | null>("enhance_small_covers").then(
      (ids) => live && setFound(ids ?? []),
      // (not counted: the line is not shown, the rest of the page is)
      () => {},
    );
    return () => {
      live = false;
    };
  }, [lib]);
  const all = async () => {
    const nf = new Intl.NumberFormat(i18n.language);
    if (!found?.length || !(await confirmFirst(t("enhance.confirm", { count: found.length, n: nf.format(found.length) })))) return;
    setError(null);
    try {
      const added = await enhanceMany(
        t,
        found.map((book) => ({ book })),
      );
      if (added === null) return;
      setNote(added ? t("enhance.queued", { count: added, n: nf.format(added) }) : t("enhance.noneSmall"));
      setFound(null);
    } catch (e) {
      setError(e);
    }
  };
  return { found, note, error, all, busy: enhancing(line) };
}

export function SortPage({ lib, toOrganize, events, onLibraryChanged, onOpenSettings, preset, onPresetUsed, onRead, onOpenBook, onBookRemoved, askFolder, onFolderAsked }: Props) {
  const { t, i18n } = useTranslation();
  const [batches, setBatches] = useState<BatchSummary[] | null>(null);
  const [batch, setBatch] = useState<ReviewBatch | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  // how many books seem to be in the library twice (the cases `Duplicates` found)
  const [twice, setTwice] = useState(0);
  const small = useSmallCovers(lib);
  // choosing books of the library to ask the sources about
  const [collecting, setCollecting] = useState(!!preset);
  // the sources being asked (kept outside the page: it goes on when the page is left), or how it ended
  const asking = useCollecting();
  useEffect(() => {
    if (preset) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- a batch asked for from elsewhere opens the choosing
      setBatch(null);
      setCollecting(true);
    }
  }, [preset]);

  const refresh = useCallback(async () => {
    try {
      setBatches(await invoke<BatchSummary[]>("sort_batches"));
    } catch (e) {
      setError(e);
    }
  }, []);

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the batches are read when the page opens
    refresh();
  }, [refresh]);

  // the asking ended with a batch, here or while the page was left: it is opened
  const presetUsed = useLatest(onPresetUsed);
  useEffect(() => {
    if (!asking.ended || !("batch" in asking.ended)) return;
    const taken = takeEnded();
    if (!taken || !("batch" in taken)) return;
    /* eslint-disable react-hooks/set-state-in-effect -- the batch made, kept outside the page, taken in once */
    setCollecting(false);
    setBatch(taken.batch);
    /* eslint-enable react-hooks/set-state-in-effect */
    presetUsed.current();
  }, [asking.ended, presetUsed]);

  const openFolder = async () => {
    const folder = await open({ directory: true, title: t("sort.openBatch") });
    if (typeof folder !== "string") return;
    setBusy(true);
    setError(null);
    try {
      setBatch(await invoke<ReviewBatch>("sort_open_batch", { folder }));
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  // "Open a batch folder…" is in the palette alone: it brings here and asks for the folder
  useEffect(() => {
    if (!askFolder) return;
    onFolderAsked();
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the system's dialog, asked for from the palette
    void openFolder();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once each time the palette asks
  }, [askFolder]);

  const openBatch = async (id: string) => {
    setError(null);
    try {
      setBatch(await invoke<ReviewBatch>("sort_batch", { id }));
    } catch (e) {
      setError(e);
    }
  };

  const forget = async (b: BatchSummary) => {
    if (!(await confirmFirst(t("sort.forgetConfirm", { name: b.name }), { yes: t("sort.forget"), no: t("book.cancel"), danger: true }))) return;
    try {
      await invoke("sort_remove_batch", { id: b.id });
      refresh();
    } catch (e) {
      setError(e);
    }
  };

  const banner = error ? (
    <p className="banner banner-error" role="alert">
      {errorMessage(error)}
    </p>
  ) : null;

  if (batch) {
    return (
      <BatchView
        lib={lib}
        batch={batch}
        onChange={setBatch}
        onLibraryChanged={onLibraryChanged}
        onOpenSettings={onOpenSettings}
        onBack={() => {
          setBatch(null);
          refresh();
        }}
      />
    );
  }

  // (the page come back to while the sources are asked, or after the asking was stopped or failed:
  // the progress, or the books ticked again with the reason)
  if ((collecting || asking.run || (asking.ended && "error" in asking.ended)) && lib) {
    return (
      <SortCollect
        key={preset ? preset.ids.join(",") : "free"}
        lib={lib}
        toOrganize={toOrganize}
        initial={preset}
        onBack={() => {
          setCollecting(false);
          onPresetUsed();
        }}
      />
    );
  }

  const nf = new Intl.NumberFormat(i18n.language);
  const todo = toOrganize ?? 0;
  // what can be done, one line and one button each; what is at nought is not shown
  const tasks: { key: string; text: string; action: ReactNode }[] = [];
  if (lib && todo)
    tasks.push({
      key: "organize",
      text: t("sort.todo", { count: todo, n: nf.format(todo) }),
      action: (
        <button type="button" className="primary" onClick={() => setCollecting(true)} disabled={busy}>
          {t("sort.organize")}
        </button>
      ),
    });
  if (lib && small.found?.length)
    tasks.push({
      key: "covers",
      text: t("enhance.found", { count: small.found.length, n: nf.format(small.found.length) }),
      action: (
        <button type="button" className="secondary" onClick={small.all} disabled={small.busy}>
          {t("enhance.all", { count: small.found.length, n: nf.format(small.found.length) })}
        </button>
      ),
    });
  if (lib && twice)
    tasks.push({
      key: "twice",
      text: t("dup.count", { count: twice, n: nf.format(twice) }),
      action: (
        <button
          type="button"
          className="secondary"
          onClick={() => {
            const heading = document.getElementById("t-duplicates");
            heading?.scrollIntoView?.({ block: "start" });
            heading?.focus({ preventScroll: true });
          }}
        >
          {t("sort.seeThem")}
        </button>
      ),
    });
  return (
    <>
      <header className="page-head">
        <h1>{t("sort.title")}</h1>
      </header>
      {banner}
      {small.error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(small.error)}
        </p>
      ) : null}
      {small.note ? (
        <p className="banner banner-ok" role="status">
          {small.note}
        </p>
      ) : null}
      {busy ? (
        <p className="muted small" role="status">
          {t("sort.opening")}
        </p>
      ) : null}
      {lib ? (
        <section className="panel sort-tasks" aria-label={t("sort.title")}>
          {tasks.length ? (
            <ul>
              {tasks.map((task) => (
                <li key={task.key} className="sort-task">
                  <span>{task.text}</span>
                  {task.action}
                </li>
              ))}
            </ul>
          ) : toOrganize !== null ? (
            <p>{t("sort.todoNone")}</p>
          ) : null}
        </section>
      ) : (
        <div className="banner sort-write">
          <span>{t("collect.needLibrary")}</span>
          <button type="button" className="secondary" onClick={onOpenSettings}>
            {t("folder.bannerAction")}
          </button>
        </div>
      )}
      {batches && batches.length > 0 ? (
        <section className="panel" aria-labelledby="t-batches">
          <h2 id="t-batches">{t("sort.batches")}</h2>
          <ul className="batch-list">
            {batches.map((b) => (
              <li key={b.id} className="batch-row">
                <span className="batch-main">
                  <span className="batch-name">
                    <bdi>{b.name}</bdi>
                  </span>
                  <span className="muted small">
                    {t("sort.bookCount", { count: b.books, n: nf.format(b.books) })} · {t("sort.validatedCount", { count: b.validated, n: nf.format(b.validated) })} ·{" "}
                    {b.applied ? `${t("sort.appliedCount", { count: b.applied, n: nf.format(b.applied) })} · ` : ""}
                    {t("sort.openedAt", { date: fmtDateTime(b.openedAt) })}
                  </span>
                  {/* validated is not written: said, or the books stay as they were without the user knowing */}
                  {b.validated ? <span className="small batch-unwritten">{t("sort.notWritten")}</span> : null}
                </span>
                <button type="button" className="secondary" onClick={() => openBatch(b.id)}>
                  {t("sort.open")}
                </button>
                <button type="button" className="link small" onClick={() => forget(b)}>
                  {t("sort.forget")}
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      {lib ? <Duplicates lib={lib} events={events} onLibraryChanged={onLibraryChanged} onRead={onRead} onFound={setTwice} /> : null}
      {lib ? <Overlaps lib={lib} events={events} onRead={onRead} onOpenBook={onOpenBook} onRemoved={onBookRemoved} /> : null}
    </>
  );
}

interface BatchProps {
  lib: LibraryView | null;
  batch: ReviewBatch;
  onChange: (b: ReviewBatch) => void;
  onBack: () => void;
  onLibraryChanged: () => void;
  onOpenSettings: () => void;
}

/** A book's choices are written in the order they were made (a second click before the first is written). */
const choices = inOrder();

function BatchView({ lib, batch, onChange, onBack, onLibraryChanged, onOpenSettings }: BatchProps) {
  const { t, i18n } = useTranslation();
  const [filter, setFilter] = useState<Filter>("pending");
  const [current, setCurrent] = useState<number>(batch.batch.books[0]?.id ?? 0);
  const [error, setError] = useState<unknown>(null);
  const [applying, setApplying] = useState<{ done: number; total: number } | null>(null);
  const [outcome, setOutcome] = useState<BatchOutcome | null>(null);
  // a book written whose choice could not be noted is not among those that could not be written
  const notNoted = outcome?.failed.filter((f) => f.code === "choiceNotNoted") ?? [];
  const notWritten = outcome?.failed.filter((f) => f.code !== "choiceNotNoted") ?? [];
  // the book whose choices were just saved: said under it until another is opened
  const [savedBook, setSavedBook] = useState<number | null>(null);
  const books = batch.batch.books;
  const status = (id: number) => choiceOf(batch, id).status;
  // "validated" in the list means decided: validated, or already written
  const decided = (id: number) => status(id) === "validated" || status(id) === "applied";
  const counts = useMemo(() => {
    const all = batch.batch.books;
    const validated = all.filter((b) => choiceOf(batch, b.id).status === "validated").length;
    const applied = all.filter((b) => choiceOf(batch, b.id).status === "applied").length;
    return { validated, applied, pending: all.length - validated - applied };
  }, [batch]);
  const shown = books.filter((b) => filter === "all" || (filter === "validated" ? decided(b.id) : !decided(b.id)));
  const canWrite = lib;
  /**
   * The number a book of the batch has in the library now: the batch keeps the number the book
   * had when it was made, and the library may have given that one to another book since.
   * Undefined when the book is no longer in the library.
   */
  const inLibrary = (id: number): number | undefined => (batch.inLibrary ? batch.inLibrary[String(id)] : id);

  const reload = async () => onChange(await invoke<ReviewBatch>("sort_batch", { id: batch.id }));

  // A cover chosen in this batch was enlarged in the background: it is the book's own now, and
  // the choice kept with the batch says so (see `keep_current_cover`). The batch is read again.
  const line = useEnhanceLine();
  const madeHere = line.done.filter((d) => d.batch === batch.id).length;
  const madeSeen = useRef(madeHere);
  const reloadNow = useLatest(reload);
  useEffect(() => {
    if (madeHere > madeSeen.current) reloadNow.current().catch((e) => sayFailed(t("said.batchNotRead"), e));
    madeSeen.current = madeHere;
  }, [madeHere, reloadNow, t]);

  /**
   * Every cover of the batch that is small, enhanced in the background: the book's own cover
   * when it is the one kept, or the cover chosen online once the book is validated.
   */
  const [coverNote, setCoverNote] = useState<string | null>(null);
  const enhanceAll = async () => {
    setError(null);
    setCoverNote(null);
    const jobs = books.flatMap((d) => {
      const book = inLibrary(d.id);
      if (book === undefined) return [];
      const choice = choiceOf(batch, d.id);
      const key = choice.status === "applied" ? "current" : chosenCover(d, choice);
      if (key === "current") return [{ book }];
      const cover = d.covers.find((c) => c.key === key);
      return choice.status === "validated" && cover && cover.w < SMALL_BELOW && cover.h < SMALL_BELOW ? [{ book, cover, batch: batch.id }] : [];
    });
    try {
      const added = await enhanceMany(t, jobs);
      if (added !== null) setCoverNote(added ? t("enhance.queued", { count: added, n: new Intl.NumberFormat(i18n.language).format(added) }) : t("enhance.noneSmall"));
    } catch (e) {
      setError(e);
    }
  };

  /** Writes the validated books into the library; the earlier card and cover of each are kept. */
  const apply = async (): Promise<boolean> => {
    setError(null);
    setOutcome(null);
    setTakenBack(null);
    setApplying({ done: 0, total: counts.validated });
    const unlisten = await listen<[number, number]>("sort-apply", (e) => setApplying({ done: e.payload[0], total: e.payload[1] }));
    try {
      const result = await invoke<BatchOutcome>("sort_apply", { id: batch.id });
      setOutcome(result);
      await reload();
      if (result.applied.length) onLibraryChanged();
      return result.failed.length === 0;
    } catch (e) {
      setError(e);
      return false;
    } finally {
      unlisten();
      setApplying(null);
    }
  };

  /**
   * Back to the list of batches. Validating a book writes nothing yet: books validated and not
   * written would stay as they were without the user knowing, so writing them is offered first.
   */
  const leave = async () => {
    if (canWrite && counts.validated > 0 && !applying && (await confirmFirst(t("sort.leaveUnwritten", { name: batch.name })))) {
      if (!(await apply())) return;
    }
    onBack();
  };

  /**
   * Every book that is certain (`isCertain`) validated in one gesture, as proposed and with what
   * was already chosen for it kept. Nothing is written yet: "Write" does.
   */
  const certain = books.filter((d) => isCertain(batch, d));
  const [accepting, setAccepting] = useState(false);
  const acceptCertain = async () => {
    setError(null);
    setAccepting(true);
    let next = batch;
    try {
      for (const d of certain) {
        const choice: BookChoice = { ...choiceOf(next, d.id), status: "validated" };
        await choices(() => invoke("sort_set_choice", { id: batch.id, book: d.id, choice }));
        next = { ...next, choices: { ...next.choices, [String(d.id)]: choice } };
      }
    } catch (e) {
      setError(e);
    } finally {
      // (those accepted before a failure stay so)
      onChange(next);
      setAccepting(false);
      // the doubtful books are seen next, from the first
      const doubtful = books.find((d) => choiceOf(next, d.id).status === "pending");
      if (doubtful) setCurrent(doubtful.id);
    }
  };

  /**
   * The books just written, put back as they were, each by the entry of its `history/` the batch
   * made (`sort_revert`): what was changed in them since stays. They are to check again.
   */
  const [takingBack, setTakingBack] = useState<{ done: number; total: number } | null>(null);
  const [takenBack, setTakenBack] = useState<{ back: number; failed: BatchOutcome["failed"] } | null>(null);
  const takeBack = async (written: number[]) => {
    setError(null);
    setTakenBack(null);
    const failed: BatchOutcome["failed"] = [];
    let back = 0;
    setTakingBack({ done: 0, total: written.length });
    for (const [n, id] of written.entries()) {
      try {
        await invoke("sort_revert", { id: batch.id, book: id });
        back++;
      } catch (e) {
        const { code, detail } = (e ?? {}) as { code?: string; detail?: string };
        failed.push({ book: id, title: books.find((d) => d.id === id)?.proposed.title ?? "", code: code ?? "internal", detail: detail ?? String(e) });
      }
      setTakingBack({ done: n + 1, total: written.length });
    }
    setTakingBack(null);
    setOutcome(null);
    setTakenBack({ back, failed });
    try {
      await reload();
    } catch (e) {
      setError(e);
    }
    if (back) onLibraryChanged();
  };

  const revert = async (id: number) => {
    setError(null);
    setOutcome(null);
    try {
      await invoke("sort_revert", { id: batch.id, book: id });
      await reload();
      onLibraryChanged();
    } catch (e) {
      setError(e);
    }
  };
  const decision = books.find((b) => b.id === current) ?? shown[0] ?? books[0];
  const position = books.findIndex((b) => b.id === decision?.id) + 1;
  // the batch's books as the library has them now (their covers), asked of the index
  const libraryIds = useMemo(() => batch.batch.books.flatMap((b) => (batch.inLibrary ? (batch.inLibrary[String(b.id)] ?? []) : [b.id])), [batch]);
  const [byId, setById] = useState<Map<number, Book>>(new Map());
  useEffect(() => {
    if (!lib || !libraryIds.length) return;
    let live = true;
    invoke<Book[]>("library_lines", { ids: libraryIds }).then(
      (found) => live && setById(new Map(found.map((b) => [b.id, b]))),
      // (no cover shown: the batch's own choices still are)
      () => {},
    );
    return () => {
      live = false;
    };
  }, [lib, libraryIds]);
  const thumbOf = (id: number) => {
    const number = inLibrary(id);
    const book = number === undefined ? undefined : byId.get(number);
    return lib && book ? thumbUrl(lib, book) : null;
  };

  const save = async (id: number, choice: BookChoice, advance: boolean) => {
    setError(null);
    try {
      await choices(() => invoke("sort_set_choice", { id: batch.id, book: id, choice }));
      const next = { ...batch, choices: { ...batch.choices, [String(id)]: choice } };
      onChange(next);
      setSavedBook(choice.status === "validated" ? id : null);
      if (advance) {
        // next book still to check, after this one
        const order = books.map((b) => b.id);
        const start = order.indexOf(id);
        const after = [...order.slice(start + 1), ...order.slice(0, start)].find((b) => choiceOf(next, b).status === "pending");
        if (after !== undefined) setCurrent(after);
      }
    } catch (e) {
      setError(e);
    }
  };

  const nf = new Intl.NumberFormat(i18n.language);
  return (
    <>
      <header className="page-head sort-head">
        <div>
          <button type="button" className="link small" onClick={leave}>
            {t("sort.back")}
          </button>
          <h1>
            <bdi>{batch.name}</bdi>
          </h1>
          <p className="muted small">{t("sort.bookCount", { count: books.length, n: nf.format(books.length) })}</p>
        </div>
        <div className="sort-counts">
          {counts.applied ? <span className="pill pill-ok">{t("sort.appliedCount", { count: counts.applied, n: nf.format(counts.applied) })}</span> : null}
          <span className="pill pill-ok">{t("sort.validatedCount", { count: counts.validated, n: nf.format(counts.validated) })}</span>
          <span className="pill">{t("sort.toCheckCount", { count: counts.pending, n: nf.format(counts.pending) })}</span>
        </div>
      </header>
      {canWrite ? (
        <div className="banner sort-write">
          <span>
            {applying
              ? t("sort.applying", { done: nf.format(applying.done), total: nf.format(applying.total) })
              : takingBack
                ? t("sort.takingBack", { done: nf.format(takingBack.done), total: nf.format(takingBack.total) })
                : t("sort.noteWrite")}
          </span>
          <span className="sort-write-actions">
            {/* the certain accepted in one gesture: the page's main button while there are some */}
            {certain.length ? (
              <button type="button" className="primary" onClick={acceptCertain} disabled={accepting || !!applying || !!takingBack}>
                {t("sort.acceptCertain", { count: certain.length, n: nf.format(certain.length) })}
              </button>
            ) : null}
            {/* (nothing to write: no button, the sentence beside says what writes) */}
            {counts.validated === 0 ? null : (
              <button type="button" className={certain.length ? "secondary" : "primary"} onClick={apply} disabled={accepting || !!applying || !!takingBack}>
                {t("sort.apply", { count: counts.validated, n: nf.format(counts.validated) })}
              </button>
            )}
          </span>
        </div>
      ) : (
        <div className="banner sort-write">
          <span>{t("sort.needLibrary")}</span>
          <button type="button" className="secondary" onClick={onOpenSettings}>
            {t("folder.bannerAction")}
          </button>
        </div>
      )}
      {canWrite && batch.libraryIds ? (
        <div className="sort-tools">
          <button type="button" className="secondary" onClick={enhanceAll}>
            {t("enhance.batch")}
          </button>
          {coverNote ? (
            <span className="small" role="status">
              {coverNote}
            </span>
          ) : null}
        </div>
      ) : null}
      {batch.warnings?.length ? (
        <div className="banner banner-error" role="alert">
          <ul className="sort-warnings">
            {batch.warnings.map((warning, i) => (
              <li key={i}>{renderMessage(t, warning)}</li>
            ))}
          </ul>
        </div>
      ) : null}
      {outcome && outcome.applied.length ? (
        // how to take it back, said where it was done
        <div className="banner banner-ok sort-written" role="status">
          <span>{t("sort.applied", { count: outcome.applied.length, n: nf.format(outcome.applied.length) })}</span>
          <button type="button" className="secondary" onClick={() => takeBack(outcome.applied.map((w) => w.book))} disabled={!!takingBack || !!applying}>
            {t("sort.takeBack", { count: outcome.applied.length, n: nf.format(outcome.applied.length) })}
          </button>
        </div>
      ) : null}
      {takenBack && takenBack.back ? (
        <p className="banner banner-ok" role="status">
          {t("sort.takenBack", { count: takenBack.back, n: nf.format(takenBack.back) })}
        </p>
      ) : null}
      {takenBack && takenBack.failed.length ? (
        <div className="banner banner-error" role="alert">
          <p>{t("sort.takeBackFailed", { count: takenBack.failed.length, n: nf.format(takenBack.failed.length) })}</p>
          <ul>
            {takenBack.failed.map((f) => (
              <li key={f.book}>
                <bdi>{f.title}</bdi> — {errorMessage(f)}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      {/* the books not written, then those written whose choice the batch could not note (session 75g) */}
      {[notWritten, notNoted].map((failed, i) =>
        failed.length ? (
          <div key={i} className="banner banner-error" role="alert">
            <p>{t(i ? "sort.notNoted" : "sort.applyFailed", { count: failed.length, n: nf.format(failed.length) })}</p>
            <ul>
              {failed.map((f) => (
                <li key={f.book}>
                  <bdi>{f.title}</bdi> — {errorMessage(f)}
                </li>
              ))}
            </ul>
          </div>
        ) : null,
      )}
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      <div className="sort-layout">
        <aside className="panel sort-queue" aria-label={t("sort.queue")}>
          <div className="chips" role="radiogroup" aria-label={t("sort.filterLabel")}>
            {(["pending", "validated", "all"] as Filter[]).map((f) => (
              <button key={f} type="button" role="radio" className="chip" aria-checked={filter === f} onClick={() => setFilter(f)}>
                {t(`sort.filter.${f}`)}
              </button>
            ))}
          </div>
          {shown.length === 0 && !(filter === "pending" && canWrite && counts.validated > 0) ? <p className="muted small">{filter === "pending" ? t("sort.allDone") : t("sort.emptyFilter")}</p> : null}
          {counts.pending === 0 && canWrite && counts.validated > 0 ? (
            <div className="sort-ready" role="status">
              <p className="small">
                {t("sort.allDone")} <strong>{t("sort.notWritten")}</strong>
              </p>
              <button type="button" className="primary" onClick={apply} disabled={!!applying}>
                {t("sort.apply", { count: counts.validated, n: nf.format(counts.validated) })}
              </button>
            </div>
          ) : null}
          {/* eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the arrows of its buttons, caught once for the list */}
          <ul
            onKeyDown={(e) => {
              // the keyboard goes from one book to the next (the doubtful ones, once the certain are accepted)
              const keys: Record<string, (at: number) => number> = { ArrowDown: (at) => at + 1, ArrowUp: (at) => at - 1, Home: () => 0, End: () => shown.length - 1 };
              const move = keys[e.key];
              if (!move || !shown.length || e.altKey || e.ctrlKey || e.metaKey) return;
              e.preventDefault();
              const at = shown.findIndex((b) => b.id === decision?.id);
              const next = shown[Math.max(0, Math.min(shown.length - 1, move(at)))];
              setCurrent(next.id);
              e.currentTarget.querySelector<HTMLElement>(`[data-book="${next.id}"]`)?.focus();
            }}
          >
            {shown.map((b) => {
              const thumb = thumbOf(b.id);
              const s = status(b.id);
              const sure = s === "pending" && isCertain(batch, b);
              return (
                <li key={b.id}>
                  <button
                    type="button"
                    data-book={b.id}
                    className={b.id === decision?.id ? "queue-item active" : "queue-item"}
                    aria-current={b.id === decision?.id}
                    // one stop of Tab in the list: the arrows go within it
                    tabIndex={b.id === decision?.id || (!shown.some((x) => x.id === decision?.id) && b === shown[0]) ? 0 : -1}
                    onClick={() => setCurrent(b.id)}
                  >
                    {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span className="queue-noimg" aria-hidden="true" />}
                    <span className="queue-text">
                      <span className="ellipsis queue-title" dir="auto">
                        {b.proposed.title}
                      </span>
                      <span className="ellipsis muted small" title={changeSummary(t, b)}>
                        {changeSummary(t, b)}
                      </span>
                    </span>
                    <span className={`queue-status status-${sure ? "certain" : s}`}>
                      {sure ? t("sort.status.certain") : s === "pending" && b.flags.length ? t("sort.flagCount", { count: b.flags.length, n: nf.format(b.flags.length) }) : t(`sort.status.${s}`)}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </aside>
        {decision ? (
          <SortBook
            key={decision.id}
            decision={decision}
            choice={choiceOf(batch, decision.id)}
            position={position}
            total={books.length}
            currentThumb={thumbOf(decision.id)}
            onSave={(choice, advance) => save(decision.id, choice, advance)}
            onRevert={() => revert(decision.id)}
            toWrite={counts.validated}
            onWrite={canWrite ? apply : undefined}
            writing={!!applying}
            saved={savedBook === decision.id}
            timing={batch.timings?.[String(decision.id)]}
            bookId={batch.libraryIds ? inLibrary(decision.id) : undefined}
            sharpenId={batch.libraryIds && canWrite && status(decision.id) !== "applied" ? inLibrary(decision.id) : undefined}
            batchId={batch.id}
            onCoverChanged={onLibraryChanged}
          />
        ) : null}
      </div>
    </>
  );
}
