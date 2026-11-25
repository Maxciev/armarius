import { CoverSharpen } from "./CoverSharpen";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  chosenCover,
  coverLabel,
  fieldRows,
  renderMessage,
  safeSummary,
  seriesText,
  type BookChoice,
  type Decision,
} from "../sorting";

interface Props {
  decision: Decision;
  choice: BookChoice;
  position: number;
  total: number;
  currentThumb: string | null;
  onSave: (choice: BookChoice, advance: boolean) => void;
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
  /** The book in the library, when its own cover can be sharpened from here. */
  sharpenId?: number;
  onCoverChanged?: () => void;
}

export function SortBook({ decision: d, choice, position, total, currentThumb, onSave, onRevert, toWrite, onWrite, writing, saved, timing, sharpenId, onCoverChanged }: Props) {
  const { t, i18n } = useTranslation();
  const [draft, setDraft] = useState<BookChoice>(choice);
  const [showSummary, setShowSummary] = useState(false);
  const rows = fieldRows(t, d);
  const cover = chosenCover(d, draft);
  const coverShown = cover === "current" ? currentThumb : (d.covers.find((c) => c.key === cover)?.thumb ?? currentThumb);
  const p = d.proposed;
  const title = draft.title ?? p.title;
  const nf = new Intl.NumberFormat(i18n.language);
  const dims = (w: number, h: number) => `${nf.format(w)} × ${nf.format(h)}`;

  const toggle = (key: string) =>
    setDraft((c) => ({ ...c, refused: c.refused.includes(key) ? c.refused.filter((k) => k !== key) : [...c.refused, key] }));
  // covers liked too: kept next to the book, to be put in use later from the book's page
  const reserve = draft.reserve ?? [];
  const toggleReserve = (key: string) => setDraft((c) => ({ ...c, reserve: (c.reserve ?? []).includes(key) ? (c.reserve ?? []).filter((k) => k !== key) : [...(c.reserve ?? []), key] }));
  const seconds = (n: number) => new Intl.NumberFormat(i18n.language, { style: "unit", unit: "second", unitDisplay: "narrow", maximumFractionDigits: 0 }).format(n);

  const subtitle = [
    p.authors.join(", "),
    seriesText(t, p.series, p.seriesIndex),
    p.cycle ? seriesText(t, p.cycle, p.cycleIndex) : "",
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <main className="sort-book" aria-labelledby="t-book">
      <section className="panel book-head">
        {coverShown ? <img className="book-cover" src={coverShown} alt="" /> : <div className="book-cover book-nocover" aria-hidden="true" />}
        <div className="book-head-text">
          <span className="muted small">{t("sort.bookOf", { n: nf.format(position), total: nf.format(total) })}</span>
          <h2 id="t-book">
            <bdi>{title}</bdi>
          </h2>
          <p>
            <bdi>{subtitle}</bdi>
          </p>
          <div className="pills">
            {d.current.formats.map((f) => (
              <span key={f} className="pill">
                {f}
              </span>
            ))}
            {choice.status === "validated" || choice.status === "applied" ? <span className="pill pill-ok">{t(`sort.status.${choice.status}`)}</span> : null}
          </div>
        </div>
      </section>

      {d.flags.length ? (
        <section className="panel sort-flags" aria-labelledby="t-flags">
          <h3 id="t-flags">{t("sort.alerts")}</h3>
          <ul>
            {d.flags.map((f, i) => (
              <li key={i}>
                <bdi>{renderMessage(t, f)}</bdi>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {d.titleQuestion ? (
        <section className="panel" aria-labelledby="t-titleq">
          <h3 id="t-titleq">{t("sort.titleQuestion")}</h3>
          <p className="muted">
            <bdi>{renderMessage(t, d.titleQuestion.reason)}</bdi>
          </p>
          <div className="title-options" role="radiogroup" aria-labelledby="t-titleq">
            {d.titleQuestion.options.map((o) => (
              <label key={o.title} className="title-option">
                <input type="radio" name={`title-${d.id}`} checked={title === o.title} onChange={() => setDraft((c) => ({ ...c, title: o.title }))} />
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
        <div className="changes-scroll">
          <table className="changes">
            <thead>
              <tr>
                <th scope="col">
                  <span className="sr-only">{t("sort.keep")}</span>
                </th>
                <th scope="col">{t("sort.field")}</th>
                <th scope="col">{t("sort.currentCol")}</th>
                <th scope="col">{t("sort.proposedCol")}</th>
                <th scope="col">{t("sort.source")}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => {
                const id = `f-${d.id}-${r.key}`;
                const kept = !draft.refused.includes(r.key);
                return (
                  <tr key={r.key} className={r.changed ? (kept ? "changed" : "refused") : "same"}>
                    <td>{r.changed ? <input id={id} type="checkbox" checked={kept} onChange={() => toggle(r.key)} /> : null}</td>
                    <th scope="row">
                      <label htmlFor={r.changed ? id : undefined}>{t(`sort.fields.${r.key}`)}</label>
                    </th>
                    <td className="muted">
                      <bdi>{r.current || t("sort.none")}</bdi>
                    </td>
                    <td>
                      <bdi>{r.changed ? r.proposed || t("sort.none") : t("sort.unchanged")}</bdi>
                      {r.key === "comments" && p.commentsHtml ? (
                        <>
                          {" "}
                          <button type="button" className="link small" aria-expanded={showSummary} onClick={() => setShowSummary((s) => !s)}>
                            {showSummary ? t("sort.hideSummary") : t("sort.showSummary")}
                          </button>
                        </>
                      ) : null}
                    </td>
                    <td className="small">
                      <bdi>{r.source}</bdi>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        {showSummary && p.commentsHtml ? (
          // only bare p, br, b, i, em and strong tags are kept (see safeSummary)
          <div className="summary-preview" dir="auto" dangerouslySetInnerHTML={{ __html: safeSummary(p.commentsHtml) }} />
        ) : null}
      </section>

      <section className="panel" aria-labelledby="t-cover">
        <div className="section-head">
          <h3 id="t-cover">{t("sort.cover")}</h3>
          <span className="muted small">
            {d.current.cover ? t("sort.coverCurrentSize", { size: dims(d.current.cover.w, d.current.cover.h) }) : ""}
            {d.covers.length ? ` · ${t("sort.coverFound", { count: d.covers.length, n: nf.format(d.covers.length) })}` : ""}
          </span>
        </div>
        <div className="cover-grid" role="radiogroup" aria-labelledby="t-cover">
          <button type="button" role="radio" aria-checked={cover === "current"} className="cover-choice" onClick={() => setDraft((c) => ({ ...c, cover: "current" }))}>
            {currentThumb ? <img src={currentThumb} alt="" /> : <span className="book-nocover" aria-hidden="true" />}
            <span className="small">
              <strong>{t("sort.coverCurrent")}</strong>
              {d.current.cover ? (
                <>
                  <br />
                  {dims(d.current.cover.w, d.current.cover.h)}
                </>
              ) : null}
            </span>
          </button>
          {d.covers.map((c) => (
            <div key={c.key} className="cover-cell">
              <button type="button" role="radio" aria-checked={cover === c.key} className="cover-choice" onClick={() => setDraft((x) => ({ ...x, cover: c.key }))}>
                <img src={c.thumb} alt="" loading="lazy" referrerPolicy="no-referrer" />
                <span className="small">
                  <strong>{dims(c.w, c.h)}</strong>
                  <br />
                  <span className="muted">{coverLabel(t, c)}</span>
                </span>
                {c.key === d.coverRecommended ? <span className="badge-ok">{t("sort.coverRecommended")}</span> : null}
              </button>
              <label className="cover-reserve small">
                <input type="checkbox" checked={cover !== c.key && reserve.includes(c.key)} disabled={cover === c.key} onChange={() => toggleReserve(c.key)} />
                {t("sort.coverReserve")}
              </label>
            </div>
          ))}
        </div>
        {d.covers.length === 0 ? <p className="muted small">{t("sort.coverNone")}</p> : null}
        {sharpenId !== undefined ? (
          <CoverSharpen
            id={sharpenId}
            candidate={cover === "current" ? null : (d.covers.find((c) => c.key === cover) ?? null)}
            onDone={() => {
              // the cover just made is the book's own now
              setDraft((c) => ({ ...c, cover: "current" }));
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
                <bdi>{renderMessage(t, n)}</bdi>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      {choice.status === "applied" ? (
        <div className="sort-actions">
          <span className="small">{t("sort.written")}</span>
          <div>
            <button type="button" className="secondary" onClick={onRevert}>
              {t("sort.revert")}
            </button>
          </div>
        </div>
      ) : (
      <div className="sort-actions">
        <span className="small" role="status">
          {saved ? t("sort.choiceSaved") : t("sort.safety")}
        </span>
        <div>
          {choice.status === "validated" ? (
            <button type="button" className="secondary" onClick={() => onSave({ ...draft, status: "pending" }, false)}>
              {t("sort.undo")}
            </button>
          ) : (
            <button type="button" className="secondary" onClick={() => onSave({ ...draft, status: "skipped" }, true)}>
              {t("sort.skip")}
            </button>
          )}
          <button type="button" className={choice.status === "validated" && onWrite ? "secondary" : "primary"} onClick={() => onSave({ ...draft, status: "validated" }, true)}>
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
