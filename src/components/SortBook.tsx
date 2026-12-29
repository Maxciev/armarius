import { AcrossBox } from "./AcrossBox";
import { CoverSharpen } from "./CoverSharpen";
import { NameBox } from "./NameBox";
import { COMMAS } from "../completing";
import { CoverTile, CoverViewer, type ViewCover } from "./CoverViewer";
import { Fragment, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type Ref, type TextareaHTMLAttributes } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { errorMessage, IMAGE_EXTENSIONS } from "../library";
import { onTurned, sayDone, sayWhat } from "../undo";
import { atPageFoot } from "../pageFoot";
import type { BookDetails, OwnCovers, SpareCover } from "../types";
import {
  canTypeOwn,
  chosenCover,
  coverLabel,
  droppedAlerts,
  fieldRows,
  isAssisted,
  LANGUAGE_CODES,
  languageName,
  ownStart,
  ownTextOf,
  parseOwn,
  renderMessage,
  safeSummary,
  sameChoice,
  seriesText,
  type BookChoice,
  type Decision,
  type FieldRow,
  type OwnInput,
  type OwnKey,
  type OwnText,
} from "../sorting";
import { onPhone } from "../phone";

/** The book on the screen, for the gestures of the page that write or accept it with others. */
export interface BookDrawn {
  book: number;
  /** What is chosen and typed here and was not saved; null when it is what the batch keeps. */
  unsaved: BookChoice | null;
  /** A value typed is wrong: what is here cannot be saved. */
  wrong: boolean;
  /** Brings the page and the keyboard to that value, which says what it wants. */
  showWrong: () => void;
}

/** Which value a row of the table keeps: the book's, the proposal's, or one typed by hand. */
type Pick = "current" | "proposed" | "own";

/**
 * A value of one line, in a box that grows with its text: a long title or series is read whole,
 * on as many lines as it needs, never cut ("Imperial Gu…"). Enter adds no line, and a line break
 * pasted becomes a space: the value stays one line.
 */
function GrowingLine({ value, onText, ...rest }: Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "onChange" | "value"> & { value: string; onText: (text: string) => void }) {
  const box = useRef<HTMLTextAreaElement>(null);
  // as tall as its lines (the borders counted): measured once the text is in, and again when the
  // column's width changes
  const fit = useCallback(() => {
    const el = box.current;
    if (!el) return;
    el.style.height = "auto";
    if (el.scrollHeight) el.style.height = `${el.scrollHeight + el.offsetHeight - el.clientHeight}px`;
  }, []);
  useLayoutEffect(fit, [fit, value]);
  useEffect(() => {
    const el = box.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let width = el.clientWidth;
    const watch = new ResizeObserver(() => {
      if (el.clientWidth === width) return;
      width = el.clientWidth;
      fit();
    });
    watch.observe(el);
    return () => watch.disconnect();
  }, [fit]);
  return (
    <textarea
      {...rest}
      ref={box}
      rows={1}
      className={rest.className ? `own-line ${rest.className}` : "own-line"}
      value={value}
      onKeyDown={(e) => {
        // (a name offered is taken by Enter before this: see `NameBox.tsx`)
        if (e.key === "Enter") e.preventDefault();
      }}
      onChange={(e) => onText(e.currentTarget.value.replace(/\s*[\r\n]+\s*/g, " "))}
    />
  );
}

interface Props {
  /** What is on the screen of this book, read when a gesture of the page takes it. */
  ref?: Ref<BookDrawn>;
  decision: Decision;
  choice: BookChoice;
  position: number;
  total: number;
  currentThumb: string | null;
  onSave: (choice: BookChoice, advance: boolean) => void;
  /** How many times the book was decided again on an assistant's words. */
  revision: number;
  /** The choice just sent was refused: what is proposed had changed. */
  refused: boolean;
  /** Undoes what was written into the library for this book. */
  onRevert: () => void;
  /** Validated books of the batch waiting to be written, and the way to write them (when it can be done). */
  toWrite: number;
  onWrite?: () => void;
  writing: boolean;
  /** This book's choices were just saved. */
  saved: boolean;
  /** How long the sources took for this book. */
  timing?: { seconds: number; sources: [string, number][] };
  /** The book in the library, when the batch is about books of the library. */
  bookId?: number;
  /** The book in the library, when its own cover can be changed from here. */
  sharpenId?: number;
  /** The batch the book is looked at in. */
  batchId?: string;
  onCoverChanged?: () => void;
}

/** The boxes to type one field's own value in: a text, a list, a series and its number, a date,
 * a summary, a language. */
function OwnEditor({ field, label, input, error, onType }: { field: OwnKey; label: string; input: OwnInput; error?: string; onType: (input: Partial<OwnInput>) => void }) {
  const { t } = useTranslation();
  const errorId = `own-${field}-error`;
  const common = { dir: "auto" as const, "aria-label": label, "aria-invalid": error ? true : undefined, "aria-describedby": error ? errorId : undefined };
  return (
    <div className="own-editor" id={`own-${field}-box`}>
      {field === "languages" ? (
        // the book's main language; the others it has are kept after it
        <select {...common} value={input.text} onChange={(e) => onType({ text: e.currentTarget.value })}>
          <option value="">{t("book.formLanguageNone")}</option>
          {[...new Set([...(input.text ? [input.text] : []), ...LANGUAGE_CODES])].map((code) => (
            <option key={code} value={code}>
              {languageName(code)}
            </option>
          ))}
        </select>
      ) : field === "comments" ? (
        <textarea {...common} className="own-summary" rows={6} value={input.text} placeholder={t("book.formSummaryHint")} onChange={(e) => onType({ text: e.currentTarget.value })} />
      ) : field === "authors" ? (
        <NameBox kind="authors" label={label} separator={/\n/} value={input.text} onText={(text) => onType({ text })}>
          {(box, onText) => <textarea {...common} rows={Math.max(2, input.text.split("\n").length)} placeholder={t("book.formAuthorsHint")} {...box} onChange={(e) => onText(e.currentTarget.value)} />}
        </NameBox>
      ) : field === "series" || field === "cycle" ? (
        <div className="own-series">
          <NameBox kind={field === "cycle" ? "cycles" : "series"} label={label} value={input.text} onText={(text) => onType({ text })}>
            {(box, onText) => <GrowingLine {...common} placeholder={t(field === "cycle" ? "sort.ownNoCycle" : "sort.ownNoSeries")} {...box} onText={onText} />}
          </NameBox>
          <input
            type="text"
            inputMode="decimal"
            className="own-index"
            aria-label={`${label} · ${t("book.formNumber")}`}
            aria-invalid={error ? true : undefined}
            placeholder={t("book.formNumber")}
            value={input.index ?? ""}
            onChange={(e) => onType({ index: e.currentTarget.value })}
          />
        </div>
      ) : field === "tags" ? (
        <NameBox kind="tags" label={label} separator={COMMAS} value={input.text} onText={(text) => onType({ text })}>
          {(box, onText) => <GrowingLine {...common} placeholder={t("book.formTagsHint")} {...box} onText={onText} />}
        </NameBox>
      ) : (
        <GrowingLine
          {...common}
          value={input.text}
          placeholder={field === "pubdate" ? "1987-11" : undefined}
          title={field === "pubdate" ? t("book.formPublishedHint") : undefined}
          onText={(text) => onType({ text })}
        />
      )}
      {error ? (
        <span id={errorId} className="own-error small">
          {t(error)}
        </span>
      ) : null}
    </div>
  );
}

export function SortBook({
  ref,
  decision: d,
  choice,
  position,
  total,
  currentThumb,
  revision,
  refused,
  onSave,
  onRevert,
  toWrite,
  onWrite,
  writing,
  saved,
  timing,
  bookId,
  sharpenId,
  batchId,
  onCoverChanged,
}: Props) {
  const { t, i18n } = useTranslation();
  const [draft, setDraft] = useState<BookChoice>(choice);
  // what is proposed changes under the user's eyes when an assistant speaks: it is said, and what
  // they chose and typed here stays
  const [seen, setSeen] = useState(revision);
  const send = (next: BookChoice, advance: boolean) => {
    setSeen(revision);
    onSave(next, advance);
  };
  // the summary proposed can be read at once; the one the book has now is fetched when asked for
  const [showSummary, setShowSummary] = useState(true);
  const [showCurrent, setShowCurrent] = useState(false);
  const [currentSummary, setCurrentSummary] = useState<string | null>(null);
  const readCurrent = () => {
    setShowCurrent((shown) => !shown);
    if (currentSummary === null && bookId !== undefined) {
      invoke<BookDetails>("book_details", { id: bookId })
        .then((details) => setCurrentSummary(details.description ?? ""))
        // (the summary kept is only shown beside the one found: without it, the choice is still there)
        .catch(() => setCurrentSummary(""));
    }
  };
  const rows = fieldRows(t, d);
  const cover = chosenCover(d, draft);
  const coverShown = cover === "current" ? currentThumb : (d.covers.find((c) => c.key === cover)?.thumb ?? currentThumb);
  const p = d.proposed;

  // "My choice": values typed in place of the current and the proposed ones, kept as typed
  // until the choice is saved
  const [ownText, setOwnText] = useState<OwnText>(() => ownTextOf(choice.own));
  const typed = parseOwn(ownText);
  const blocked = Object.keys(typed.errors).length > 0;
  const withOwn = (c: BookChoice): BookChoice => ({ ...c, own: typed.own });
  useImperativeHandle(ref, () => ({
    book: d.id,
    unsaved: blocked || !sameChoice(d, withOwn(draft), choice) ? withOwn(draft) : null,
    wrong: blocked,
    showWrong: () => {
      const editor = document.getElementById(`own-${Object.keys(typed.errors)[0]}-box`);
      // (of a series and its number, only the number can be wrong)
      const box = editor?.querySelector<HTMLElement>(".own-index") ?? editor?.querySelector<HTMLElement>("textarea, input, select");
      box?.scrollIntoView?.({ block: "center", inline: "nearest" });
      box?.focus({ preventScroll: true });
    },
  }));
  const pickOf = (r: FieldRow): Pick => (canTypeOwn(r.key) && ownText[r.key] ? "own" : r.changed && !draft.refused.includes(r.key) ? "proposed" : "current");
  const choose = (r: FieldRow, pick: Pick) => {
    const before = pickOf(r);
    setDraft((c) => {
      const refused = c.refused.filter((k) => k !== r.key);
      return { ...c, refused: pick === "current" && r.changed ? [...refused, r.key] : refused };
    });
    if (!canTypeOwn(r.key)) return;
    const key: OwnKey = r.key;
    setOwnText((o) => {
      if (pick !== "own") {
        const { [key]: _, ...rest } = o;
        return rest;
      }
      return o[key] ? o : { ...o, [key]: ownStart(d, key, before === "proposed", currentSummary) };
    });
    // the box to type in, in sight (the table may be wider than the page) and with the focus
    if (pick === "own" && before !== "own")
      requestAnimationFrame(() => {
        const box = document.getElementById(`own-${key}-box`)?.querySelector<HTMLElement>("textarea, input, select");
        box?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
        box?.focus({ preventScroll: true });
      });
    // the summary typed starts from the book's own, fetched when it is not yet
    if (pick === "own" && key === "comments" && before !== "proposed" && currentSummary === null && bookId !== undefined && !ownText.comments) {
      invoke<BookDetails>("book_details", { id: bookId })
        .then((details) => {
          const summary = details.description ?? "";
          setCurrentSummary(summary);
          const start = ownStart(d, "comments", false, summary);
          // (unless something was typed meanwhile)
          setOwnText((o) => (o.comments && !o.comments.text ? { ...o, comments: start } : o));
        })
        .catch(() => setCurrentSummary(""));
    }
  };
  const typeOwn = (key: OwnKey, input: Partial<OwnInput>) => setOwnText((o) => ({ ...o, [key]: { ...(o[key] ?? { text: "" }), ...input } }));

  const title = typed.own.title ?? draft.title ?? p.title;
  const nf = new Intl.NumberFormat(i18n.language);
  const dims = (w: number, h: number) => `${nf.format(w)} × ${nf.format(h)}`;

  // the book's own covers as they are now: the one in use (enlarged here or not), those in reserve
  const [own, setOwn] = useState<OwnCovers | null>(null);
  const loadOwn = useCallback(() => {
    if (bookId === undefined) return;
    invoke<OwnCovers>("book_own_covers", { id: bookId })
      .then(setOwn)
      // (the covers kept in reserve are only offered: without them the book has its cover and the covers found)
      .catch(() => setOwn(null));
  }, [bookId]);
  useEffect(loadOwn, [loadOwn]);
  // changes with the book's cover: what can be done for it is then asked again
  const [coverStamp, setCoverStamp] = useState(0);
  // a cover deleted, then brought back by Ctrl+Z: they are read again
  useEffect(
    () =>
      onTurned((ids) => {
        if (bookId === undefined || !ids.includes(bookId)) return;
        loadOwn();
        setCoverStamp((n) => n + 1);
      }),
    [bookId, loadOwn],
  );
  const [viewing, setViewing] = useState<string | null>(null);
  const [coverError, setCoverError] = useState<unknown>(null);
  // (once they are read, a book whose cover was deleted has no size to say)
  const currentSize = (own ? own.cover : d.current.cover) ?? null;
  const spares = own?.spares ?? [];
  const spareThumb = (s: SpareCover) => `${convertFileSrc(s.thumb)}?v=${s.version}`;
  // every cover of this book that can be looked at in large, in the order they are shown
  const viewCovers: ViewCover[] = [
    ...(currentThumb
      ? [
          {
            key: "current",
            label: t("sort.coverCurrent"),
            w: currentSize?.w,
            h: currentSize?.h,
            thumb: currentThumb,
            full: bookId !== undefined ? () => invoke<ArrayBuffer>("book_cover", { id: bookId }) : currentThumb,
            choosable: true,
          },
        ]
      : []),
    ...spares.map((s) => ({
      key: `spare:${s.name}`,
      label: t("cover.inReserve"),
      w: s.w,
      h: s.h,
      thumb: spareThumb(s),
      full: () => invoke<ArrayBuffer>("book_spare_cover", { id: bookId, name: s.name }),
    })),
    ...d.covers.map((c) => ({ key: c.key, label: coverLabel(t, c), w: c.w, h: c.h, thumb: c.thumb, full: c.full, choosable: true })),
  ];
  /** A cover of the reserve becomes the book's cover; the one it replaces goes into the reserve. */
  const takeSpare = async (name: string) => {
    if (bookId === undefined) return;
    setCoverError(null);
    try {
      await invoke("book_use_spare", { id: bookId, name });
      setDraft((c) => ({ ...c, cover: "current" }));
      setCoverStamp((n) => n + 1);
      loadOwn();
      onCoverChanged?.();
    } catch (e) {
      setCoverError(e);
    }
  };
  /**
   * Deletes the book's cover (`spare` null) or one of its reserve, at once, as from the book's page:
   * it goes to the bin, said with "Undo". What is chosen here stays chosen.
   */
  const [deleting, setDeleting] = useState(false);
  const deleteCover = async (spare: string | null) => {
    if (bookId === undefined) return;
    setCoverError(null);
    setDeleting(true);
    try {
      await invoke("book_delete_cover", { id: bookId, spare });
      setCoverStamp((n) => n + 1);
      loadOwn();
      onCoverChanged?.();
      await sayDone(sayWhat({ kind: "coverDeleted", count: 1, name: d.current.title }));
    } catch (e) {
      setCoverError(e);
    } finally {
      setDeleting(false);
    }
  };
  /** An image of this computer becomes the book's cover, as from the book's page; the one it replaces is kept in reserve. */
  const [pickingFile, setPickingFile] = useState(false);
  const coverFromFile = async () => {
    if (bookId === undefined) return;
    setCoverError(null);
    setPickingFile(true);
    try {
      const picked = await open({ multiple: false, title: t("book.coverDialog"), filters: [{ name: t("book.imageType"), extensions: IMAGE_EXTENSIONS }] });
      if (typeof picked !== "string") return;
      await invoke("book_set_cover", { id: bookId, path: picked });
      setDraft((c) => ({ ...c, cover: "current" }));
      setCoverStamp((n) => n + 1);
      loadOwn();
      onCoverChanged?.();
    } catch (e) {
      setCoverError(e);
    } finally {
      setPickingFile(false);
    }
  };

  // covers liked too: kept next to the book, to be put in use later from the book's page
  const reserve = draft.reserve ?? [];
  const toggleReserve = (key: string) => setDraft((c) => ({ ...c, reserve: (c.reserve ?? []).includes(key) ? (c.reserve ?? []).filter((k) => k !== key) : [...(c.reserve ?? []), key] }));
  const seconds = (n: number) => new Intl.NumberFormat(i18n.language, { style: "unit", unit: "second", unitDisplay: "narrow", maximumFractionDigits: 0 }).format(n);

  const mine = typed.own;
  const series = mine.series ? seriesText(t, mine.series.name, mine.series.index) : seriesText(t, p.series, p.seriesIndex);
  // (a proposal without a cycle leaves the book's own)
  const cycle = mine.cycle ? seriesText(t, mine.cycle.name, mine.cycle.index) : p.cycle ? seriesText(t, p.cycle, p.cycleIndex) : seriesText(t, d.current.cycle, d.current.cycleIndex);
  const subtitle = [(mine.authors ?? p.authors).join(", "), series, cycle].filter(Boolean).join(" · ");

  return (
    <main className="sort-book" aria-labelledby="t-book">
      <section className="panel book-head">
        {coverShown ? (
          <button type="button" className="cover-zoom" onClick={() => setViewing(cover)} aria-label={t("cover.view")} title={t("cover.view")}>
            <img className="book-cover" src={coverShown} alt="" />
          </button>
        ) : (
          <div className="book-cover book-nocover" aria-hidden="true" />
        )}
        <div className="book-head-text">
          <span className="muted small">{t("sort.bookOf", { n: nf.format(position), total: nf.format(total) })}</span>
          <h2 id="t-book">
            <bdi>{title}</bdi>
          </h2>
          <p>{subtitle}</p>
          <div className="pills">
            {d.current.formats.map((f) => (
              <span key={f} className="pill">
                {f}
              </span>
            ))}
            {choice.status === "validated" || choice.status === "applied" ? <span className="pill pill-ok">{t(`sort.status.${choice.status}`)}</span> : null}
            {isAssisted(d) ? <span className="pill">{t("sort.msg.assistant")}</span> : null}
          </div>
        </div>
      </section>

      {d.flags.length ? (
        <section className="panel sort-flags" aria-labelledby="t-flags">
          <h3 id="t-flags">{t("sort.alerts")}</h3>
          <ul>
            {d.flags.map((f, i) => {
              const dropped = droppedAlerts(t, f);
              return (
                <li key={i}>
                  {renderMessage(t, f)}
                  {dropped.length ? (
                    <div className="sort-dropped">
                      {t("sort.dropped")}
                      <ul>
                        {dropped.map((words) => (
                          <li key={words}>{words}</li>
                        ))}
                      </ul>
                    </div>
                  ) : null}
                </li>
              );
            })}
          </ul>
        </section>
      ) : null}

      {d.titleQuestion ? (
        <section className="panel" aria-labelledby="t-titleq">
          <h3 id="t-titleq">{t("sort.titleQuestion")}</h3>
          <p className="muted">{renderMessage(t, d.titleQuestion.reason)}</p>
          <div className="title-options" role="radiogroup" aria-labelledby="t-titleq">
            {d.titleQuestion.options.map((o) => (
              <label key={o.title} className="title-option">
                <input
                  type="radio"
                  name={`title-${d.id}`}
                  checked={title === o.title}
                  onChange={() => {
                    // one of the book's titles is picked: the one typed is let go
                    setDraft((c) => ({ ...c, title: o.title, refused: c.refused.filter((k) => k !== "title") }));
                    setOwnText(({ title: _, ...rest }) => rest);
                  }}
                />
                <span>
                  <strong>
                    <bdi>{o.title}</bdi>
                  </strong>{" "}
                  <span className="muted">{renderMessage(t, o.label)}</span>
                </span>
              </label>
            ))}
          </div>
        </section>
      ) : null}

      <section className="panel" aria-labelledby="t-changes">
        <h3 id="t-changes">{t("sort.changes")}</h3>
        <AcrossBox className="changes-scroll">
          {/* (four columns, the source under the value it gave: the table fits its panel at 1,280 wide in German too) */}
          <table className={Object.keys(ownText).length ? "changes typing" : "changes"}>
            <thead>
              <tr>
                <th scope="col">{t("sort.field")}</th>
                <th scope="col">{t("sort.currentCol")}</th>
                <th scope="col">{t("sort.proposedCol")}</th>
                <th scope="col">{t("sort.ownCol")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => {
                const id = `f-${d.id}-${r.key}`;
                const pick = pickOf(r);
                const typable = canTypeOwn(r.key);
                const field = t(`sort.fields.${r.key}`);
                // a row offers a choice when something changes, or when a value can be typed
                const radio = (value: Pick, label: string) => <input type="radio" name={id} checked={pick === value} onChange={() => choose(r, value)} aria-label={`${field} · ${label}`} />;
                const rowClass = pick === "own" ? (r.changed ? "own" : "own same") : r.changed ? (pick === "proposed" ? "changed" : "refused") : "same";
                return (
                  <Fragment key={r.key}>
                    <tr className={r.reasons.length ? `${rowClass} said-why` : rowClass}>
                      <th scope="row">{field}</th>
                      <td className="col-current">
                        <label className={r.changed || typable ? "keep" : undefined}>
                          {r.changed || typable ? radio("current", t("sort.currentCol")) : null}
                          <bdi>{r.current || t("sort.none")}</bdi>
                        </label>
                        {r.key === "comments" && r.current && bookId !== undefined ? (
                          <>
                            {" "}
                            <button type="button" className="link" aria-expanded={showCurrent} onClick={readCurrent}>
                              {showCurrent ? t("sort.hideSummary") : t("sort.showSummary")}
                            </button>
                          </>
                        ) : null}
                      </td>
                      <td className="col-proposed">
                        <label className={r.changed ? "keep" : undefined}>
                          {r.changed ? radio("proposed", t("sort.proposedCol")) : null}
                          <bdi>{r.changed ? r.proposed || t("sort.none") : t("sort.unchanged")}</bdi>
                        </label>
                        {r.changed && r.added?.length ? <span className="tags-change small">{t("sort.tagsAdded", { tags: r.added.join(", ") })}</span> : null}
                        {r.changed && r.removed?.length ? <span className="tags-change small">{t("sort.tagsRemoved", { tags: r.removed.join(", ") })}</span> : null}
                        {r.source ? (
                          <span className="change-source small">
                            <span className="sr-only">{t("sort.source")} </span>
                            {r.source}
                          </span>
                        ) : null}
                        {r.key === "comments" && p.commentsHtml ? (
                          <>
                            {" "}
                            <button type="button" className="link" aria-expanded={showSummary} onClick={() => setShowSummary((s) => !s)}>
                              {showSummary ? t("sort.hideSummary") : t("sort.showSummary")}
                            </button>
                          </>
                        ) : null}
                      </td>
                      <td className="col-own">
                        {typable ? (
                          <>
                            <label className="keep">
                              {radio("own", t("sort.ownCol"))}
                              {pick === "own" ? null : <span className="muted">{t("sort.ownType")}</span>}
                            </label>
                            {pick === "own" ? (
                              <OwnEditor
                                field={r.key as OwnKey}
                                label={field}
                                input={ownText[r.key as OwnKey]!}
                                error={typed.errors[r.key as OwnKey]}
                                onType={(input) => typeOwn(r.key as OwnKey, input)}
                              />
                            ) : null}
                          </>
                        ) : null}
                      </td>
                    </tr>
                    {r.reasons.length ? (
                      // (the assistant's own words, on the table's width: text, never a link or a tag)
                      <tr className="change-why small">
                        <td>{t("sort.msg.assistant")}</td>
                        <td colSpan={3}>
                          {r.reasons.map((reason) => (
                            <p key={reason} dir="auto">
                              {reason}
                            </p>
                          ))}
                        </td>
                      </tr>
                    ) : null}
                  </Fragment>
                );
              })}
            </tbody>
          </table>
        </AcrossBox>
        {(showCurrent && currentSummary) || (showSummary && p.commentsHtml) ? (
          // the two summaries side by side, each in full; only bare p, br, b, i, em and strong
          // tags are kept (see safeSummary)
          <div className="summary-pair">
            {showCurrent && currentSummary ? (
              <div className="summary-preview">
                <span className="foot-label">
                  {t("sort.fields.comments")} · {t("sort.currentCol")}
                </span>
                <div dir="auto" dangerouslySetInnerHTML={{ __html: safeSummary(currentSummary) }} />
              </div>
            ) : null}
            {showSummary && p.commentsHtml ? (
              <div className="summary-preview">
                <span className="foot-label">
                  {t("sort.fields.comments")} · {t("sort.proposedCol")}
                </span>
                <div dir="auto" dangerouslySetInnerHTML={{ __html: safeSummary(p.commentsHtml) }} />
              </div>
            ) : null}
          </div>
        ) : null}
      </section>

      <section className="panel" aria-labelledby="t-cover">
        <div className="section-head">
          <h3 id="t-cover">{t("sort.cover")}</h3>
          <span className="muted small">
            {currentSize ? t("sort.coverCurrentSize", { size: dims(currentSize.w, currentSize.h) }) : ""}
            {d.covers.length ? ` · ${t("sort.coverFound", { count: d.covers.length, n: nf.format(d.covers.length) })}` : ""}
          </span>
        </div>
        <div className="cover-choices" role="radiogroup" aria-labelledby="t-cover">
          <CoverTile
            thumb={currentThumb}
            checked={cover === "current"}
            onChoose={() => setDraft((c) => ({ ...c, cover: "current" }))}
            onView={() => setViewing("current")}
            after={
              // the book's own cover is kept when another one is chosen, unless the user unticks this
              currentThumb ? (
                <>
                  <label className="cover-reserve small">
                    <input
                      type="checkbox"
                      checked={cover !== "current" && !draft.dropCurrent}
                      disabled={cover === "current"}
                      onChange={() => setDraft((c) => ({ ...c, dropCurrent: !c.dropCurrent }))}
                    />
                    {t("sort.coverReserve")}
                  </label>
                  {sharpenId !== undefined ? (
                    <button type="button" className="secondary danger small" onClick={() => deleteCover(null)} disabled={deleting} aria-label={t("book.coverDelete")}>
                      {t("cover.delete")}
                    </button>
                  ) : null}
                </>
              ) : null
            }
          >
            <span className="small">
              <strong>{t("sort.coverCurrent")}</strong>
              {currentSize ? (
                <>
                  <br />
                  {dims(currentSize.w, currentSize.h)}
                </>
              ) : null}
            </span>
            {own?.cover?.enhancedFrom ? <span className="small cover-made">{t("cover.enhanced", { size: dims(own.cover.enhancedFrom.w, own.cover.enhancedFrom.h) })}</span> : null}
          </CoverTile>
          {spares.map((s) => (
            <CoverTile
              key={s.name}
              thumb={spareThumb(s)}
              onView={() => setViewing(`spare:${s.name}`)}
              after={
                sharpenId !== undefined ? (
                  <>
                    <button type="button" className="secondary small" onClick={() => takeSpare(s.name)} disabled={deleting}>
                      {t("book.useSpare")}
                    </button>
                    <button type="button" className="secondary danger small" onClick={() => deleteCover(s.name)} disabled={deleting} aria-label={`${t("cover.delete")} · ${dims(s.w, s.h)}`}>
                      {t("cover.delete")}
                    </button>
                  </>
                ) : null
              }
            >
              <span className="small">
                <strong>{t("cover.inReserve")}</strong>
                <br />
                {dims(s.w, s.h)}
              </span>
            </CoverTile>
          ))}
          {d.covers.map((c) => (
            <CoverTile
              key={c.key}
              thumb={c.thumb}
              checked={cover === c.key}
              onChoose={() => setDraft((x) => ({ ...x, cover: c.key }))}
              onView={() => setViewing(c.key)}
              after={
                <label className="cover-reserve small">
                  <input type="checkbox" checked={cover !== c.key && reserve.includes(c.key)} disabled={cover === c.key} onChange={() => toggleReserve(c.key)} />
                  {t("sort.coverReserve")}
                </label>
              }
            >
              <span className="small">
                <strong>{dims(c.w, c.h)}</strong>
                <br />
                <span className="muted">{coverLabel(t, c)}</span>
              </span>
              {c.key === d.coverRecommended ? <span className="badge-ok">{t("sort.coverRecommended")}</span> : null}
            </CoverTile>
          ))}
        </div>
        {d.covers.length === 0 ? <p className="muted small">{t("sort.coverNone")}</p> : null}
        {sharpenId !== undefined ? (
          <p>
            <button type="button" className="secondary" onClick={coverFromFile} disabled={pickingFile}>
              {t("book.coverFromFile")}
            </button>
          </p>
        ) : null}
        {coverError ? (
          <p className="banner banner-error" role="alert">
            {errorMessage(coverError)}
          </p>
        ) : null}
        {viewing !== null && viewCovers.length ? (
          <CoverViewer covers={viewCovers} start={viewing} chosen={cover} onChoose={(key) => setDraft((c) => ({ ...c, cover: key }))} onClose={() => setViewing(null)} />
        ) : null}
        {sharpenId !== undefined && !onPhone() ? (
          <CoverSharpen
            id={sharpenId}
            batch={batchId}
            candidate={cover === "current" ? null : (d.covers.find((c) => c.key === cover) ?? null)}
            stamp={coverStamp}
            onDone={() => {
              // the cover just made is the book's own now; the one it was made from is in reserve
              setDraft((c) => ({ ...c, cover: "current" }));
              loadOwn();
              onCoverChanged?.();
            }}
          />
        ) : null}
        {d.wookLinks.length ? (
          <ul className="cover-links">
            {d.wookLinks.map((l) => (
              <li key={l.url}>
                <button type="button" className="link small" onClick={() => openUrl(l.url)}>
                  {t("sort.coverLink", { size: dims(l.w, l.h) })}
                </button>{" "}
                {l.label ? <span className="muted small">{renderMessage(t, l.label)}</span> : null}
              </li>
            ))}
          </ul>
        ) : null}
      </section>

      {timing ? (
        <p className="muted small sort-timing">
          {t("sort.timing", { duration: seconds(timing.seconds) })} {timing.sources.map(([name, n]) => `${name} ${seconds(n)}`).join(" · ")}
        </p>
      ) : null}
      {d.notes.length ? (
        <section className="panel" aria-labelledby="t-notes">
          <h3 id="t-notes">{t("sort.notes")}</h3>
          <ul className="sort-notes">
            {d.notes.map((n, i) => (
              <li key={i} className="muted">
                {renderMessage(t, n)}
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {choice.status === "applied" ? (
        <div className="sort-actions" ref={atPageFoot}>
          <span className="small">{t("sort.written")}</span>
          <div>
            <button type="button" className="secondary" onClick={onRevert}>
              {t("sort.revert")}
            </button>
          </div>
        </div>
      ) : (
        <div className="sort-actions" ref={atPageFoot}>
          <span className={refused || revision > seen ? "small sort-changed" : "small"} role="status">
            {refused ? t("sort.changedRefused") : blocked ? t("sort.ownToFix") : revision > seen ? t("sort.changedNow") : saved ? t("sort.choiceSaved") : t("sort.safety")}
          </span>
          <div>
            {choice.status === "validated" ? (
              <button type="button" className="secondary" onClick={() => send(withOwn({ ...draft, status: "pending" }), false)}>
                {t("sort.undo")}
              </button>
            ) : (
              <button type="button" className="secondary" onClick={() => send(withOwn({ ...draft, status: "skipped" }), true)}>
                {t("sort.skip")}
              </button>
            )}
            <button
              type="button"
              className={choice.status === "validated" && onWrite ? "secondary" : "primary"}
              disabled={blocked}
              onClick={() => send(withOwn({ ...draft, status: "validated" }), true)}
            >
              {choice.status === "validated" ? t("sort.saveChoice") : t("sort.validate")}
            </button>
            {choice.status === "validated" && onWrite ? (
              <button type="button" className="primary" onClick={onWrite} disabled={writing || toWrite === 0}>
                {t("sort.apply", { count: toWrite, n: new Intl.NumberFormat(i18n.language).format(toWrite) })}
              </button>
            ) : null}
          </div>
        </div>
      )}
    </main>
  );
}
