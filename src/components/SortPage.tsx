import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type { Book, LibraryView } from "../types";
import { errorMessage, thumbUrl } from "../library";
import { Duplicates } from "./Duplicates";
import { Overlaps } from "./Overlaps";
import { confirmFirst } from "../dialogs";
import { inOrder } from "../inOrder";
import { fmtDateTime } from "../releases";
import { changeSummary, choiceOf, chosenCover, renderMessage, type BatchOutcome, type BatchSummary, type BookChoice, type ReviewBatch } from "../sorting";
import { useEnhanceLine } from "../enhancing";
import { sayFailed } from "../messages";
import { SMALL_BELOW } from "./CoverSharpen";
import { SmallCovers, enhanceMany } from "./EnhanceBar";
import { SortBook } from "./SortBook";
import { SortCollect } from "./SortCollect";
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
}

type Filter = "pending" | "validated" | "all";

export function SortPage({ lib, toOrganize, events, onLibraryChanged, onOpenSettings, preset, onPresetUsed, onRead, onOpenBook, onBookRemoved }: Props) {
  const { t, i18n } = useTranslation();
  const [batches, setBatches] = useState<BatchSummary[] | null>(null);
  const [batch, setBatch] = useState<ReviewBatch | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<unknown>(null);
  // choosing books of the library to ask the sources about
  const [collecting, setCollecting] = useState(!!preset);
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

  const openBatch = async (id: string) => {
    setError(null);
    try {
      setBatch(await invoke<ReviewBatch>("sort_batch", { id }));
    } catch (e) {
      setError(e);
    }
  };

  const forget = async (b: BatchSummary) => {
    if (!(await confirmFirst(t("sort.forgetConfirm", { name: b.name })))) return;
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

  if (collecting && lib) {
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
        onDone={(created) => {
          setCollecting(false);
          onPresetUsed();
          setBatch(created);
        }}
      />
    );
  }

  const nf = new Intl.NumberFormat(i18n.language);
  const todo = toOrganize ?? 0;
  return (
    <>
      <header className="page-head">
        <h1>{t("sort.title")}</h1>
      </header>
      {banner}
      <section className="panel sort-intro">
        <p>{t("sort.intro")}</p>
        {lib ? (
          <>
            <p>
              <strong>{todo ? t("sort.todo", { count: todo, n: nf.format(todo) }) : t("sort.todoNone")}</strong>
            </p>
            <div>
              <button type="button" className="primary" onClick={() => setCollecting(true)} disabled={busy}>
                {t("collect.open")}
              </button>
            </div>
          </>
        ) : (
          <div className="banner sort-write">
            <span>{t("collect.needLibrary")}</span>
            <button type="button" className="secondary" onClick={onOpenSettings}>
              {t("folder.bannerAction")}
            </button>
          </div>
        )}
        <p className="muted">{t("sort.bridge")}</p>
        <div>
          <button type="button" className="secondary" onClick={openFolder} disabled={busy}>
            {busy ? t("sort.opening") : t("sort.openBatch")}
          </button>
        </div>
      </section>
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
      {lib ? <SmallCovers /> : null}
      {lib ? <Duplicates lib={lib} events={events} onLibraryChanged={onLibraryChanged} onRead={onRead} /> : null}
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
  useEffect(() => {
    if (madeHere > madeSeen.current) reload().catch((e) => sayFailed(t("said.batchNotRead"), e));
    madeSeen.current = madeHere;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- read again when a cover is made: `reload` is new at each drawing
  }, [madeHere]);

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
          <span>{applying ? t("sort.applying", { done: nf.format(applying.done), total: nf.format(applying.total) }) : t("sort.noteWrite")}</span>
          <button type="button" className="primary" onClick={apply} disabled={!!applying || counts.validated === 0}>
            {t("sort.apply", { count: counts.validated, n: nf.format(counts.validated) })}
          </button>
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
        <p className="banner banner-ok" role="status">
          {t("sort.applied", { count: outcome.applied.length, n: nf.format(outcome.applied.length) })}
        </p>
      ) : null}
      {outcome && outcome.failed.length ? (
        <div className="banner banner-error" role="alert">
          <p>{t("sort.applyFailed", { count: outcome.failed.length, n: nf.format(outcome.failed.length) })}</p>
          <ul>
            {outcome.failed.map((f) => (
              <li key={f.book}>
                <bdi>{f.title}</bdi> — {errorMessage(f)}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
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
          <ul>
            {shown.map((b) => {
              const thumb = thumbOf(b.id);
              const s = status(b.id);
              return (
                <li key={b.id}>
                  <button type="button" className={b.id === decision?.id ? "queue-item active" : "queue-item"} aria-current={b.id === decision?.id} onClick={() => setCurrent(b.id)}>
                    {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span className="queue-noimg" aria-hidden="true" />}
                    <span className="queue-text">
                      <span className="ellipsis queue-title">
                        <bdi>{b.proposed.title}</bdi>
                      </span>
                      <span className="ellipsis muted small">{changeSummary(t, b)}</span>
                    </span>
                    <span className={`queue-status status-${s}`}>
                      {s === "pending" && b.flags.length ? t("sort.flagCount", { count: b.flags.length, n: nf.format(b.flags.length) }) : t(`sort.status.${s}`)}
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
