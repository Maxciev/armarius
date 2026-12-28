import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "../types";
import { thumbUrl } from "../library";
import { confirmFirst } from "../dialogs";
import { isolated } from "../languages";
import { sourceLabel } from "../releases";
import { agreement, choiceAt, isToLookAt, orderLines, placeOf, type OrderLine, type Said } from "../order";
import { choiceOf, fmtIndex, reasonsOf, renderMessage, typedNumber, type BookChoice, type ReviewBatch, type SagaOrder } from "../sorting";
import { useBatch, type SetBatch } from "../useBatch";
import { AcrossBox } from "./AcrossBox";
import { BatchSaid } from "./BatchSaid";

interface Props {
  lib: LibraryView | null;
  batch: ReviewBatch;
  order: SagaOrder;
  onChange: SetBatch;
  onBack: () => void;
  onLibraryChanged: () => void;
  onOpenSettings: () => void;
}

/** What the batch is at: another figure, and an assistant changed it. */
const stateOf = (batch: ReviewBatch) => `${batch.batch.books.length} ${JSON.stringify(batch.revisions ?? {})}`;

/** The number typed for a book: null for none, NaN for what is no number of a book. */
const placeTyped = (text: string): number | null => {
  const number = typedNumber(text);
  return (number ?? 0) > 99999 ? NaN : number;
};

/**
 * The order of a saga (docs/CONNECTOR.md, decision 13), as one list: each book at the place the
 * assistant proposes, with the one it has now and whether the sources' lists agree. "Keep this
 * order" writes the whole of it, as "Write" does any batch; before that, a number is typed over
 * the proposed one, or a book left out. Each of those is saved as it is made.
 */
export function OrderView({ lib, batch, order, onChange, onBack, onLibraryChanged, onOpenSettings }: Props) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const id = useId();
  const work = useBatch(batch, onChange, onLibraryChanged);
  const { save, refused, accept, accepting, apply, applying, takeBack, takingBack } = work;
  const busy = accepting || !!applying || !!takingBack;

  const lines = useMemo(() => orderLines(t, batch, order), [t, batch, order]);
  const written = lines.filter((line) => line.choice.status === "applied");
  const validated = lines.filter((line) => line.choice.status === "validated");
  const toKeep = lines.filter((line) => !line.out && line.choice.status !== "applied");
  const out = lines.filter((line) => line.out).length;
  const differ = lines.filter(isToLookAt).length;
  const parts = lines.some((line) => line.part || line.partBefore);

  const [onlyDiffer, setOnlyDiffer] = useState(false);
  const [open, setOpen] = useState<number | null>(null);
  // the number typed in the line open, until it is kept
  const [typed, setTyped] = useState<{ book: number; text: string } | null>(null);
  // (another line may have been opened, and typed in, while this one was being saved)
  const letGo = (book: number) => setTyped((now) => (now?.book === book ? null : now));
  // (the line open stays: its number typed may have put the lists in agreement)
  const shown = onlyDiffer ? lines.filter((line) => isToLookAt(line) || line.d.id === open) : lines;

  // the assistant changed the order while it is looked at: said until something is decided
  const [seen, setSeen] = useState(() => stateOf(batch));
  const changed = stateOf(batch) !== seen;

  // a number typed moves its line: the page follows it, with the keyboard's place in it
  const list = useRef<HTMLTableElement>(null);
  const [moved, setMoved] = useState<{ book: number } | null>(null);
  useEffect(() => {
    if (!moved) return;
    const line = list.current?.querySelector<HTMLElement>(`[data-line="${moved.book}"]`);
    line?.querySelector("button")?.focus({ preventScroll: true });
    line?.scrollIntoView?.({ block: "nearest" });
  }, [moved]);

  const choose = async (line: OrderLine, choice: BookChoice): Promise<boolean> => {
    // (what is decided is to be kept again)
    if (!(await save(line.d.id, choice))) return false;
    setSeen(stateOf(batch));
    return true;
  };
  const place = async (line: OrderLine, number: number | null) => {
    const kept = await choose(line, { ...choiceAt(order, line.d, line.choice, number), status: line.choice.status === "skipped" ? "skipped" : "pending" });
    if (!kept) return;
    letGo(line.d.id);
    setMoved({ book: line.d.id });
  };

  /**
   * The whole order written, with the number typed in the line open, confirmed or not; nothing is
   * when that number is wrong, or when the assistant changed a book of it meanwhile.
   */
  const keep = async (): Promise<boolean> => {
    const line = typed ? toKeep.find((one) => one.d.id === typed.book) : undefined;
    const number = line && typed ? placeTyped(typed.text) : null;
    if (Number.isNaN(number)) {
      // (the line says what is wrong, under its number)
      const box = list.current?.querySelector<HTMLElement>(".order-number input");
      box?.scrollIntoView?.({ block: "center" });
      box?.focus({ preventScroll: true });
      return false;
    }
    setSeen(stateOf(batch));
    const books = toKeep.map((one) => one.d);
    const moved = line && number !== line.place ? { book: line.d.id, choice: choiceAt(order, line.d, line.choice, number) } : null;
    const after = await accept(books, moved);
    if (!after || books.some((d) => choiceOf(after, d.id).status !== "validated")) return false;
    if (line) {
      // (a book accepted before, whose number could not be saved, is still so with the earlier one)
      if (placeOf(order, line.d, choiceOf(after, line.d.id)).place !== number) return false;
      letGo(line.d.id);
    }
    return apply(books.length);
  };

  /** (books accepted that could not be written: the batch would keep them, unsaid) */
  const leave = async () => {
    if (lib && validated.length && !busy && (await confirmFirst(t("sort.leaveUnwritten", { name: batch.name }))) && !(await keep())) return;
    onBack();
  };

  // the books as the library has them now, for their covers
  const numbers = useMemo(() => batch.batch.books.flatMap((d) => (batch.inLibrary ? (batch.inLibrary[String(d.id)] ?? []) : [d.id])), [batch]);
  const [byId, setById] = useState<Map<number, Book>>(new Map());
  useEffect(() => {
    if (!lib || !numbers.length) return;
    let live = true;
    invoke<Book[]>("library_lines", { ids: numbers }).then(
      (found) => live && setById(new Map(found.map((b) => [b.id, b]))),
      // (the list is read without its covers)
      () => {},
    );
    return () => {
      live = false;
    };
  }, [lib, numbers]);
  const thumbOf = (book: number) => {
    const found = byId.get(batch.inLibrary ? (batch.inLibrary[String(book)] ?? -1) : book);
    return lib && found ? thumbUrl(lib, found) : null;
  };

  return (
    <>
      <header className="page-head sort-head">
        <div>
          <button type="button" className="link small" onClick={leave}>
            {t("sort.back")}
          </button>
          <h1>
            <bdi>{order.name}</bdi>
          </h1>
          <p className="muted">{t(`order.numbers.${order.numbers}`)}</p>
        </div>
        <div className="sort-counts">
          {written.length ? <span className="pill pill-ok">{t("sort.appliedCount", { count: written.length, n: nf.format(written.length) })}</span> : null}
          <span className="pill">{t("sort.bookCount", { count: lines.length, n: nf.format(lines.length) })}</span>
          {out ? <span className="pill">{t("order.out", { count: out, n: nf.format(out) })}</span> : null}
        </div>
      </header>
      {lib ? (
        <div className={written.length && !toKeep.length ? "banner banner-ok sort-written" : "banner sort-write"} role="status">
          <span>
            {applying
              ? t("sort.applying", { done: nf.format(applying.done), total: nf.format(applying.total) })
              : takingBack
                ? t("sort.takingBack", { done: nf.format(takingBack.done), total: nf.format(takingBack.total) })
                : written.length
                  ? t("sort.applied", { count: written.length, n: nf.format(written.length) })
                  : t("order.note")}
          </span>
          <span className="sort-write-actions">
            {toKeep.length ? (
              <button type="button" className="primary" onClick={() => void keep()} disabled={busy}>
                {t("order.keep")}
              </button>
            ) : null}
            {written.length ? (
              <button type="button" className="secondary" onClick={() => void takeBack(written.map((line) => line.d.id))} disabled={busy}>
                {t("sort.takeBack", { count: written.length, n: nf.format(written.length) })}
              </button>
            ) : null}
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
      <BatchSaid batch={batch} work={work} written={false} />
      {changed ? (
        <p className="banner sort-changed" role="status">
          {t("order.changed")}
        </p>
      ) : null}
      {order.read.length ? (
        <section className="panel order-read" aria-labelledby={`${id}-read`}>
          <h2 id={`${id}-read`}>{t("order.read")}</h2>
          {/* (names and addresses the assistant gives: read, never opened) */}
          <ul>
            {order.read.map((what, i) => (
              <li key={i}>
                <bdi>{what}</bdi>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <section className="panel order-panel" aria-label={t("order.list")}>
        <div className="chips" role="radiogroup" aria-label={t("sort.filterLabel")}>
          <button type="button" role="radio" className="chip" aria-checked={!onlyDiffer} onClick={() => setOnlyDiffer(false)}>
            {t("sort.filter.all")}
          </button>
          <button type="button" role="radio" className="chip" aria-checked={onlyDiffer} disabled={!differ && !onlyDiffer} onClick={() => setOnlyDiffer(true)}>
            {t("order.onlyDiffer", { n: nf.format(differ) })}
          </button>
        </div>
        {shown.length ? (
          <AcrossBox>
            <table className="order-list" ref={list}>
              <thead>
                <tr>
                  <td />
                  <th scope="col">{t("order.place")}</th>
                  <th scope="col">{t("order.book")}</th>
                  {parts ? <th scope="col">{t("order.part")}</th> : null}
                  <th scope="col">{t("order.before")}</th>
                  <th scope="col">{t("order.lists")}</th>
                </tr>
              </thead>
              {shown.map((line) => (
                <Line
                  key={line.d.id}
                  line={line}
                  parts={parts}
                  thumb={thumbOf(line.d.id)}
                  open={open === line.d.id}
                  onOpen={() => {
                    setOpen((now) => (now === line.d.id ? null : line.d.id));
                    setTyped(null);
                  }}
                  typed={typed?.book === line.d.id ? typed.text : null}
                  onType={(text) => setTyped({ book: line.d.id, text })}
                  refused={refused === line.d.id}
                  busy={busy}
                  onOut={(left) => void choose(line, { ...line.choice, status: left ? "skipped" : "pending" })}
                  onPlace={(number) => void place(line, number)}
                />
              ))}
            </table>
          </AcrossBox>
        ) : (
          <p className="muted small">{t("sort.emptyFilter")}</p>
        )}
      </section>
    </>
  );
}

interface LineProps {
  line: OrderLine;
  /** The list has a column for the sub-series. */
  parts: boolean;
  thumb: string | null;
  open: boolean;
  onOpen: () => void;
  /** The number typed in it and not kept yet; null when none is. */
  typed: string | null;
  onType: (text: string) => void;
  /** What was just asked for this book was not saved: the assistant had changed it. */
  refused: boolean;
  busy: boolean;
  onOut: (out: boolean) => void;
  onPlace: (place: number | null) => void;
}

/** One book of the order, and under it, once opened, what the lists and the assistant say of it. */
function Line({ line, parts, thumb, open, onOpen, typed, onType, refused, busy, onOut, onPlace }: LineProps) {
  const { t, i18n } = useTranslation();
  const nf = new Intl.NumberFormat(i18n.language);
  const id = useId();
  // (a sentence in Arabic about a title in French keeps its own order)
  const named = (name: string) => (i18n.dir() === "rtl" ? isolated(name) : name);
  const { d, place, before } = line;
  const title = d.proposed.title;
  const done = line.choice.status === "applied";
  const { same, elsewhere } = agreement(line);
  const none = t("sort.none");
  const state = [line.out ? "out" : "", !line.out && place !== before.place ? "moved" : "", open ? "open" : ""].filter(Boolean).join(" ");
  return (
    <tbody data-line={d.id} className={state || undefined}>
      <tr>
        <td className="order-tick">
          <input type="checkbox" checked={!line.out} disabled={busy || done || line.gone} aria-label={t("order.include", { title: named(title) })} onChange={(e) => onOut(!e.currentTarget.checked)} />
        </td>
        <td className="order-place">{place === null ? none : fmtIndex(place)}</td>
        <th scope="row">
          <button type="button" className="order-book" aria-expanded={open} aria-controls={open ? `${id}-more` : undefined} onClick={onOpen}>
            {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span className="queue-noimg" aria-hidden="true" />}
            <span className="queue-text">
              <span className="queue-title" dir="auto">
                {title}
              </span>
              <span className="muted small" dir="auto">
                {d.proposed.authors.join(", ")}
              </span>
            </span>
          </button>
          {line.gone ? <span className="small order-doubt">{t("order.gone")}</span> : null}
          {refused ? (
            <span className="small order-doubt" role="status">
              {t("sort.changedRefused")}
            </span>
          ) : null}
        </th>
        {parts ? (
          <td>
            <span dir="auto">{line.part || none}</span>
            {line.partBefore ? <span className="small muted order-was">{t("order.was", { value: named(line.partBefore) })}</span> : null}
          </td>
        ) : null}
        <td className="muted">{before.place !== null ? fmtIndex(before.place) : before.other ? <span dir="auto">{before.other}</span> : none}</td>
        <td className="order-lists">
          {line.out && !line.gone ? (
            <span className="muted">{t("order.leftOut")}</span>
          ) : elsewhere ? (
            <span className="order-doubt">{t("order.differ", { count: elsewhere, n: nf.format(elsewhere) })}</span>
          ) : same ? (
            <span className="order-agree">{t("order.agree", { count: same, n: nf.format(same) })}</span>
          ) : line.gone ? null : (
            <span className="muted">{t("order.noList")}</span>
          )}
          {line.beside.length ? <span className="small muted order-was">{t("order.beside", { title: named(line.beside[0]) })}</span> : null}
        </td>
      </tr>
      {open ? (
        <tr className="order-more" id={`${id}-more`}>
          <td />
          <td colSpan={parts ? 5 : 4}>
            <More line={line} typed={typed} onType={onType} busy={busy || done || line.gone} onPlace={onPlace} />
          </td>
        </tr>
      ) : null}
    </tbody>
  );
}

function More({ line, typed, onType, busy, onPlace }: Pick<LineProps, "line" | "typed" | "onType" | "busy" | "onPlace">) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const named = (name: string) => (i18n.dir() === "rtl" ? isolated(name) : name);
  const { d } = line;
  // the reasons of its place and of its sub-series; else the assistant's note on the book
  const note = d.flags.find((f) => f.code === "aiPlacement")?.params?.note;
  const said = reasonsOf(Object.values(d.sources));
  const reasons = said.length ? said : note ? [String(note)] : [];
  const says = (s: Said): string =>
    s.says === "same"
      ? t("order.same")
      : s.says === "elsewhere"
        ? s.after === null
          ? t("order.first")
          : t("order.after", { title: named(s.after) })
        : s.says === "another" && s.list.numbers !== "none"
          ? t(`order.numbers.${s.list.numbers}`)
          : t("order.unplaced");

  const shown = typed ?? (line.place === null ? "" : String(line.place));
  const number = placeTyped(shown);
  const wrong = Number.isNaN(number);
  const { proposed } = line;
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!wrong && !busy && number !== line.place) onPlace(number);
  };
  return (
    <div className="order-details">
      {line.alerts.length ? (
        <ul className="order-doubt">
          {line.alerts.map((alert, i) => (
            <li key={i}>{renderMessage(t, alert)}</li>
          ))}
        </ul>
      ) : null}
      {reasons.length ? (
        <div role="group" aria-labelledby={`${id}-why`}>
          <h3 id={`${id}-why`}>{t("order.why")}</h3>
          {reasons.map((reason, i) => (
            <p key={i} dir="auto">
              {reason}
            </p>
          ))}
        </div>
      ) : null}
      <div>
        <h3 id={`${id}-lists`}>{t("order.said")}</h3>
        {line.said.length ? (
          <ul className="order-said" aria-labelledby={`${id}-lists`}>
            {line.said.map((s, i) => (
              <li key={i}>
                <span>
                  <strong>{sourceLabel(s.list.source)}</strong> <bdi className="muted">{s.part ?? s.list.name}</bdi>
                </span>
                <span className="order-place">{s.place === null ? t("sort.none") : fmtIndex(s.place)}</span>
                <span className={s.says === "elsewhere" ? "order-doubt" : s.says === "same" ? "order-agree" : "muted"}>{says(s)}</span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="muted">{t("order.noList")}</p>
        )}
      </div>
      <form className="key-form order-number" onSubmit={submit}>
        <label>
          {t("order.number")}
          <input
            type="text"
            inputMode="decimal"
            className="own-index"
            value={shown}
            disabled={busy}
            aria-invalid={wrong ? true : undefined}
            aria-describedby={wrong ? `${id}-wrong` : undefined}
            onChange={(e) => onType(e.currentTarget.value)}
          />
        </label>
        <button type="submit" className="secondary" disabled={busy || wrong || number === line.place}>
          {t("mail.change")}
        </button>
        {line.typed ? (
          <button type="button" className="link" disabled={busy} onClick={() => onPlace(proposed)}>
            {t("order.back", { n: proposed === null ? t("sort.none") : fmtIndex(proposed) })}
          </button>
        ) : null}
        {wrong ? (
          <span id={`${id}-wrong`} className="own-error small">
            {t("sort.ownBadNumber")}
          </span>
        ) : null}
      </form>
    </div>
  );
}
