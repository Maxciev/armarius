import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import type { Book, BookDetails, BookEdit, Enhanced, EnhanceProgress, EnhanceStatus, LibraryView, OwnCovers } from "../types";
import { CoverTile, CoverViewer, type ViewCover } from "./CoverViewer";
import { cycleOf, errorMessage, fmtBytes, thumbUrl, type ShelfBy } from "../library";
import { readableFormat } from "../reading";
import { coverLabel, fmtPubdate, languageName, renderMessage, renderSource, safeSummary, seriesText, type CoverSearch } from "../sorting";

/** Languages offered in the edit form (ISO 639-2 codes, as the cards hold them). */
const LANGUAGE_CODES = ["eng", "fra", "deu", "spa", "ita", "por", "nld", "rus", "ukr", "pol", "tur", "jpn", "kor", "zho", "ara", "heb", "swe", "dan", "nor", "fin", "ces", "hun", "ron", "ell", "cat", "lat"];
const IMAGE_EXTENSIONS = ["jpg", "jpeg", "png", "webp"];
/** Card field → the label it has elsewhere in the interface. */
const FIELD_LABELS: Record<string, string> = {
  title: "sort.fields.title",
  authors: "sort.fields.authors",
  series: "sort.fields.series",
  cycle: "sort.fields.cycle",
  published: "sort.fields.pubdate",
  description: "sort.fields.comments",
  tags: "sort.fields.tags",
  languages: "sort.fields.languages",
  cover: "sort.cover",
  publisher: "book.publisher",
  rating: "book.rating",
};

interface Props {
  lib: LibraryView;
  id: number;
  onBack: () => void;
  /** Opens a series, on one of its cycles when one is given. */
  onOpenSeries: (name: string, cycle?: string) => void;
  /** Opens the books of an author, or of a cycle that belongs to no series. */
  onOpenShelf: (by: ShelfBy, name: string) => void;
  onOpenSettings: () => void;
  /** The book changed (or left the library): show the library as it is now. */
  onChanged: () => void;
  onRemoved: (title: string) => void;
  /** Asks the sources about this book ("To sort"). */
  onSort: (book: Book) => void;
  /** Opens the book in Librarian's reader. */
  onRead: (book: Book) => void;
  /** The part already read here, 0 to 1, when the book was begun. */
  readAt?: number;
}

/** The summary as plain text, one paragraph per block, for the edit box. */
export function summaryToText(html: string): string {
  const doc = new DOMParser().parseFromString(html.replace(/<br\s*\/?>/gi, "\n").replace(/<\/(p|div|h[1-6]|li)>/gi, "\n\n"), "text/html");
  return (doc.body.textContent ?? "")
    .split(/\n{2,}/)
    .map((p) => p.trim())
    .filter(Boolean)
    .join("\n\n");
}

/** Plain text typed by the user → simple HTML paragraphs. */
export function textToSummary(text: string): string {
  const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  return text
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => `<p>${escape(p).replace(/\n/g, "<br>")}</p>`)
    .join("");
}

interface Form {
  title: string;
  authors: string;
  series: string;
  seriesIndex: string;
  cycle: string;
  cycleIndex: string;
  tags: string;
  language: string;
  published: string;
  publisher: string;
  rating: number;
  summary: string;
}

function toForm(d: BookDetails): Form {
  const b = d.book;
  const cycle = cycleOf(b);
  const date = b.pubdate?.slice(0, 10) ?? "";
  return {
    title: b.title,
    authors: b.authors.join("\n"),
    series: b.series ?? "",
    seriesIndex: b.series ? String(b.seriesIndex) : "",
    cycle: cycle?.value ?? "",
    cycleIndex: cycle?.index != null ? String(cycle.index) : "",
    tags: b.tags.join(", "),
    language: b.languages[0] ?? "",
    // a date known to the year or the month is shown that way
    published: date.endsWith("-01-01") ? date.slice(0, 4) : date.endsWith("-01") ? date.slice(0, 7) : date,
    publisher: d.publisher ?? "",
    rating: (b.rating ?? 0) / 2,
    summary: d.description ? summaryToText(d.description) : "",
  };
}

function number(text: string): number | null {
  const n = Number(text.trim().replace(",", "."));
  return text.trim() && Number.isFinite(n) ? n : null;
}

function toEdit(form: Form, d: BookDetails): BookEdit {
  const initial = toForm(d);
  const lines = (text: string, separator: RegExp) =>
    text
      .split(separator)
      .map((x) => x.trim())
      .filter(Boolean);
  // the other languages of a book in several languages are kept
  const languages = form.language ? [form.language, ...d.book.languages.filter((l) => l !== form.language && l !== d.book.languages[0])] : [];
  return {
    title: form.title,
    authors: lines(form.authors, /\n/),
    series: form.series.trim() ? { name: form.series, index: number(form.seriesIndex) ?? 1 } : null,
    cycle: form.cycle.trim() ? { name: form.cycle, index: number(form.cycleIndex) } : null,
    // commas of every script: Latin, Chinese and Japanese, Arabic
    tags: lines(form.tags, /[,\n、，،]/),
    languages,
    // a date left as it was is sent back as the card holds it (it may know the exact day)
    published: form.published.trim() === initial.published ? (d.book.pubdate?.slice(0, 10) ?? null) : form.published.trim() || null,
    publisher: form.publisher.trim() || null,
    // the summary is sent only when it was edited: the card may hold richer formatting
    description: form.summary.trim() === initial.summary.trim() ? null : textToSummary(form.summary),
    rating: form.rating || null,
  };
}

export function BookPage({ lib, id, onBack, onOpenSeries, onOpenShelf, onOpenSettings, onChanged, onRemoved, onSort, onRead, readAt }: Props) {
  const { t, i18n } = useTranslation();
  const [details, setDetails] = useState<BookDetails | null>(null);
  const [cover, setCover] = useState<string | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<unknown>(null);
  // "Change the cover": what the sources hold, and the one picked
  const [covers, setCovers] = useState<{ searching: boolean; source: string; found: CoverSearch | null; chosen: string | null } | null>(null);
  const coverRun = useRef(0);
  // "Sharpen this cover": whether it can be offered for this book, and how far a run is
  const [sharp, setSharp] = useState<EnhanceStatus | null>(null);
  const [sharpening, setSharpening] = useState<EnhanceProgress | { phase: "start" } | null>(null);

  const load = useCallback(async () => {
    try {
      setDetails(await invoke<BookDetails>("book_details", { id }));
    } catch (e) {
      setError(e);
    }
  }, [id]);

  useEffect(() => {
    setDetails(null);
    setForm(null);
    setNote(null);
    setError(null);
    coverRun.current += 1;
    setCovers(null);
    setSharp(null);
    load();
    // "Sharper cover" is offered under the cover itself, not only while other covers are looked for
    const run = coverRun.current;
    invoke<EnhanceStatus>("book_enhance_status", { id })
      .then((status) => {
        if (coverRun.current === run) setSharp(status);
      })
      .catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [load]);

  // the book's own covers: the one in use, with its size, and those kept in reserve
  const [own, setOwn] = useState<OwnCovers | null>(null);
  const loadSpares = useCallback(() => {
    invoke<OwnCovers>("book_own_covers", { id })
      .then(setOwn)
      .catch(() => setOwn(null));
  }, [id]);
  useEffect(() => {
    setOwn(null);
    setViewing(null);
    loadSpares();
  }, [loadSpares]);
  const spares = own?.spares ?? [];
  // the cover looked at in large, when one is
  const [viewing, setViewing] = useState<string | null>(null);

  // a search still running when the page is left is stopped
  useEffect(
    () => () => {
      coverRun.current += 1;
      invoke("cancel_book_cover_search").catch(() => {});
      invoke("cancel_book_enhance").catch(() => {});
    },
    [],
  );

  // The cover at full size, fetched as a file and shown from memory.
  const stamp = details ? `${details.book.id}-${details.history}-${details.book.hasCover}` : "";
  useEffect(() => {
    if (!details?.book.hasCover) {
      setCover(null);
      return;
    }
    let url: string | null = null;
    let cancelled = false;
    invoke<ArrayBuffer>("book_cover", { id })
      .then((bytes) => {
        if (cancelled) return;
        url = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
        setCover(url);
      })
      .catch(() => setCover(null));
    return () => {
      cancelled = true;
      if (url) URL.revokeObjectURL(url);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [stamp]);

  /** Runs a change, then shows the book as it is now. */
  const change = async (action: () => Promise<unknown>, done: string | null) => {
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      await action();
      await load();
      loadSpares();
      onChanged();
      setNote(done);
      return true;
    } catch (e) {
      setError(e);
      return false;
    } finally {
      setBusy(false);
    }
  };

  if (!details) {
    return (
      <>
        <button type="button" className="link small" onClick={onBack}>
          {t("book.back")}
        </button>
        {error ? (
          <p className="banner banner-error" role="alert">
            {errorMessage(error)}
          </p>
        ) : null}
      </>
    );
  }

  const b: Book = details.book;
  const cycle = cycleOf(b);
  const nf = new Intl.NumberFormat(i18n.language);
  const stars = (b.rating ?? 0) / 2;

  const save = async () => {
    if (!form) return;
    if (await change(() => invoke("book_update", { id, edit: toEdit(form, details) }), t("book.saved"))) setForm(null);
  };

  const pickCover = async () => {
    const picked = await open({ multiple: false, title: t("book.coverDialog"), filters: [{ name: t("book.imageType"), extensions: IMAGE_EXTENSIONS }] });
    if (typeof picked !== "string") return;
    if (await change(() => invoke("book_set_cover", { id, path: picked }), t("book.saved"))) closeCovers();
  };

  const closeCovers = () => {
    coverRun.current += 1;
    if (covers?.searching) invoke("cancel_book_cover_search").catch(() => {});
    setCovers(null);
    const run = coverRun.current;
    invoke<EnhanceStatus>("book_enhance_status", { id })
      .then((status) => {
        if (coverRun.current === run) setSharp(status);
      })
      .catch(() => {});
  };

  /** Asks the sources for covers of this book; the panel shows them as they are known. */
  const searchCovers = async () => {
    const run = ++coverRun.current;
    setForm(null);
    setError(null);
    setNote(null);
    setCovers({ searching: true, source: "", found: null, chosen: null });
    setSharp(null);
    invoke<EnhanceStatus>("book_enhance_status", { id })
      .then((status) => {
        if (coverRun.current === run) setSharp(status);
      })
      .catch(() => {});
    const unlisten = await listen<string>("book-cover-search", (e) => {
      if (coverRun.current === run) setCovers((c) => (c ? { ...c, source: e.payload } : c));
    });
    try {
      const found = await invoke<CoverSearch>("book_cover_search", { id });
      if (coverRun.current === run) setCovers({ searching: false, source: "", found, chosen: found.recommended ?? found.covers[0]?.key ?? null });
    } catch (e) {
      if (coverRun.current === run) {
        setCovers((c) => (c ? { ...c, searching: false } : c));
        setError(e);
      }
    } finally {
      unlisten();
    }
  };

  const useCover = async () => {
    const cover = covers?.found?.covers.find((c) => c.key === covers.chosen);
    if (!cover) return;
    if (await change(() => invoke("book_cover_from_web", { id, cover }), t("book.saved"))) setCovers(null);
  };

  /** Keeps the cover chosen in the search next to the book, without changing the book's cover. */
  const reserveCover = async () => {
    const cover = covers?.found?.covers.find((c) => c.key === covers.chosen);
    if (!cover) return;
    setBusy(true);
    setError(null);
    try {
      await invoke("book_cover_reserve", { id, cover });
      loadSpares();
    } catch (e) {
      setError(e);
    } finally {
      setBusy(false);
    }
  };

  /** A cover of the reserve becomes the book's cover; the one it replaces goes into the reserve. */
  const useSpare = async (name: string) => {
    if (await change(() => invoke("book_use_spare", { id, name }), t("book.saved"))) loadSpares();
  };

  /** Enlarges the book's own cover four times and sharpens it, on this computer. */
  const sharpen = async () => {
    if (!sharp?.supported || !sharp.small) return;
    const run = coverRun.current;
    setBusy(true);
    setError(null);
    setNote(null);
    setSharpening({ phase: "start" });
    const unlisten = await listen<EnhanceProgress>("book-enhance", (e) => setSharpening((s) => (s ? e.payload : s)));
    try {
      // the engine is downloaded first when it is not here: the button said so, with its size
      const done = await invoke<Enhanced>("book_enhance_cover", { id, download: !sharp.installed });
      await load();
      // the cover as it was is in reserve now
      loadSpares();
      onChanged();
      closeCovers();
      const size = (s: { w: number; h: number }) => `${nf.format(s.w)} × ${nf.format(s.h)}`;
      setNote(t("book.enhanced", { before: size(done.before), after: size(done.after) }));
    } catch (e) {
      // stopped by the user: nothing to say
      if (!(e && typeof e === "object" && "code" in e && e.code === "cancelled")) setError(e);
      // the engine may be here now, even though the cover was not sharpened
      invoke<EnhanceStatus>("book_enhance_status", { id })
        .then((status) => {
          if (coverRun.current === run) setSharp(status);
        })
        .catch(() => {});
    } finally {
      unlisten();
      setSharpening(null);
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!window.confirm(t("book.removeConfirm", { title: b.title }))) return;
    setBusy(true);
    setError(null);
    try {
      await invoke("book_remove", { id });
      onChanged();
      onRemoved(b.title);
    } catch (e) {
      setError(e);
      setBusy(false);
    }
  };

  const field = (key: keyof Form, label: string, hint?: string, wide?: boolean) => (
    <label className={wide ? "book-field book-field-wide" : "book-field"}>
      <span>{label}</span>
      <input
        type="text"
        dir="auto"
        value={String(form?.[key] ?? "")}
        onChange={(e) => {
          // read now: the event no longer knows its field once the handler has returned
          const value = e.currentTarget.value;
          setForm((f) => (f ? { ...f, [key]: value } : f));
        }}
      />
      {hint ? <span className="muted small">{hint}</span> : null}
    </label>
  );

  const sources = Object.entries(details.sources).filter(([name]) => FIELD_LABELS[name]);
  const added = b.added ? new Date(b.added.replace(" ", "T")) : null;
  const addedOn = added && !Number.isNaN(added.getTime()) ? new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(added) : "";
  const shownCover = cover ?? thumbUrl(lib, b);
  const coverSize = (s: { w: number; h: number }) => `${nf.format(s.w)} × ${nf.format(s.h)}`;
  const spareThumb = (s: OwnCovers["spares"][number]) => `${convertFileSrc(s.thumb)}?v=${s.version}`;
  // every cover of this book that can be looked at in large: its own, then those found online
  const viewCovers: ViewCover[] = [
    ...(shownCover ? [{ key: "current", label: t("sort.coverCurrent"), w: own?.cover?.w, h: own?.cover?.h, thumb: shownCover, full: shownCover }] : []),
    ...spares.map((s) => ({ key: `spare:${s.name}`, label: t("cover.inReserve"), w: s.w, h: s.h, thumb: spareThumb(s), full: () => invoke<ArrayBuffer>("book_spare_cover", { id, name: s.name }) })),
    ...(covers?.found?.covers ?? []).map((c) => ({ key: c.key, label: coverLabel(t, c), w: c.w, h: c.h, thumb: c.thumb, full: c.full, choosable: true })),
  ];
  // how far "Sharpen this cover" is, in words: the engine being downloaded, then at work
  const sharpStep = sharpening?.phase === "start" ? (sharp?.installed ? { phase: "enhance" as const, percent: 0 } : { phase: "download" as const, done: 0, total: sharp?.downloadBytes ?? 0 }) : sharpening;
  const sharpLabel = !sharpStep
    ? ""
    : sharpStep.phase === "download"
      ? t("book.enhanceDownloading", { done: fmtBytes(sharpStep.done), total: fmtBytes(sharpStep.total) })
      : t("book.enhanceWorking", { percent: new Intl.NumberFormat(i18n.language, { style: "percent" }).format(sharpStep.percent / 100) });

  return (
    <>
      <button type="button" className="link small" onClick={onBack}>
        {t("book.back")}
      </button>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      {note ? (
        <p className="banner banner-ok" role="status">
          {note}
        </p>
      ) : null}
      {details.editable ? null : (
        <div className="banner sort-write">
          <span>{t("book.readOnly")}</span>
          <button type="button" className="secondary" onClick={onOpenSettings}>
            {t("folder.bannerAction")}
          </button>
        </div>
      )}

      <div className="book-page">
        <aside className="book-side">
          {shownCover ? (
            <button type="button" className="cover-zoom" onClick={() => setViewing("current")} aria-label={t("cover.view")} title={t("cover.view")}>
              <img className="book-big-cover" src={shownCover} alt="" />
            </button>
          ) : (
            <div className="book-big-cover book-nocover" aria-hidden="true" />
          )}
          {own?.cover ? (
            <p className="muted small book-cover-size">
              {coverSize(own.cover)} px{own.cover.enhancedFrom ? ` · ${t("cover.enhanced", { size: coverSize(own.cover.enhancedFrom) })}` : ""}
            </p>
          ) : null}
          {viewing !== null && viewCovers.length ? (
            <CoverViewer
              covers={viewCovers}
              start={viewing}
              chosen={covers?.chosen}
              onChoose={covers ? (key) => setCovers((c) => (c ? { ...c, chosen: key } : c)) : undefined}
              onClose={() => setViewing(null)}
            />
          ) : null}
          {spares.length && details.editable ? (
            <div className="book-spare-box">
              <h3 className="small">{t("book.spareCovers")}</h3>
              <div className="book-spares">
                {spares.map((spare) => (
                  <div key={spare.name} className="book-spare">
                    <button type="button" className="cover-zoom" onClick={() => setViewing(`spare:${spare.name}`)} aria-label={t("cover.view")} title={t("cover.view")}>
                      <img src={spareThumb(spare)} alt="" />
                    </button>
                    <span className="muted small">
                      {nf.format(spare.w)} × {nf.format(spare.h)}
                    </span>
                    <button type="button" className="secondary small" onClick={() => useSpare(spare.name)} disabled={busy}>
                      {t("book.useSpare")}
                    </button>
                  </div>
                ))}
              </div>
              <p className="muted small">{t("book.spareHint")}</p>
            </div>
          ) : null}
          <div className="book-read">
            <button type="button" className="primary" onClick={() => onRead(b)} disabled={!readableFormat(b)}>
              {readAt && readAt > 0 && readAt < 1 ? t("reading.resume", { percent: new Intl.NumberFormat(i18n.language, { style: "percent" }).format(readAt) }) : t("reading.read")}
            </button>
            {readableFormat(b) ? null : <p className="muted small">{t("reading.cannot", { formats: b.formats.join(", ") })}</p>}
          </div>
          {details.editable ? (
            <div className="book-side-actions">
              <button type="button" className="secondary" onClick={searchCovers} disabled={busy || !!covers}>
                {t("book.changeCover")}
              </button>
              <button type="button" className="secondary" onClick={() => onSort(b)} disabled={busy}>
                {t("collect.thisBook")}
              </button>
              <button type="button" className="secondary" onClick={() => revealItemInDir(details.folder).catch(setError)}>
                {t("book.openFolder")}
              </button>
              <button type="button" className="secondary" onClick={() => change(() => invoke("book_set_read", { id, read: b.read !== "read" }), null)} disabled={busy}>
                {b.read === "read" ? t("book.markUnread") : t("book.markRead")}
              </button>
              {details.history > 0 ? (
                <button type="button" className="secondary" onClick={() => change(() => invoke("book_undo", { id }), t("book.undone"))} disabled={busy}>
                  {t("book.undo")}
                </button>
              ) : null}
              <button type="button" className="link small" onClick={remove} disabled={busy}>
                {t("book.remove")}
              </button>
            </div>
          ) : null}
          {details.editable && sharp?.small && sharp.cover ? (
            <div className="book-enhance">
              <p className="muted small">
                {sharp.supported ? t("book.enhanceOffer", { size: `${nf.format(sharp.cover.w)} × ${nf.format(sharp.cover.h)}` }) : errorMessage({ code: "enhanceUnsupported" })}
                {sharp.supported && !sharp.installed ? ` ${t("book.enhanceNeedsEngine", { size: fmtBytes(sharp.downloadBytes) })}` : ""}
              </p>
              {sharpening ? (
                <div className="book-enhance-run">
                  {sharpening.phase === "download" ? <progress value={sharpening.done} max={sharpening.total} /> : sharpening.phase === "enhance" ? <progress value={sharpening.percent} max={100} /> : <progress />}
                  <span className="small" role="status">
                    {sharpLabel}
                  </span>
                  <button type="button" className="secondary" onClick={() => invoke("cancel_book_enhance").catch(() => {})}>
                    {t("folder.stop")}
                  </button>
                </div>
              ) : (
                <button type="button" className="secondary" onClick={sharpen} disabled={busy || !sharp.supported}>
                  {sharp.installed || !sharp.supported ? t("book.enhance") : t("book.enhanceDownload")}
                </button>
              )}
            </div>
          ) : null}
        </aside>

        {covers ? (
          <section className="panel book-covers" aria-labelledby="t-covers">
            <div className="section-head">
              <h2 id="t-covers">{t("sort.cover")}</h2>
              <span className="muted small" role="status">
                {covers.searching
                  ? `${t("book.coverSearching")} ${covers.source}`
                  : covers.found?.current
                    ? t("sort.coverCurrentSize", { size: `${nf.format(covers.found.current.w)} × ${nf.format(covers.found.current.h)}` })
                    : ""}
              </span>
            </div>
            {covers.searching ? <progress className="book-covers-progress" /> : null}
            {covers.found?.warnings.length ? (
              <div className="banner banner-error" role="alert">
                <ul className="sort-warnings">
                  {covers.found.warnings.map((warning, i) => (
                    <li key={i}>{renderMessage(t, warning)}</li>
                  ))}
                </ul>
              </div>
            ) : null}
            {covers.found?.covers.length ? (
              <div className="cover-grid" role="radiogroup" aria-labelledby="t-covers">
                {covers.found.covers.map((c) => (
                  <CoverTile key={c.key} thumb={c.thumb} checked={covers.chosen === c.key} onChoose={() => setCovers({ ...covers, chosen: c.key })} onView={() => setViewing(c.key)}>
                    <span className="small">
                      <strong>
                        {nf.format(c.w)} × {nf.format(c.h)}
                      </strong>
                      <br />
                      <span className="muted">{coverLabel(t, c)}</span>
                    </span>
                    {c.key === covers.found?.recommended ? <span className="badge-ok">{t("sort.coverRecommended")}</span> : null}
                  </CoverTile>
                ))}
              </div>
            ) : covers.found ? (
              <p className="muted">{t("book.coverNoneOnline")}</p>
            ) : null}
            <div className="book-form-actions">
              <button type="button" className="secondary" onClick={pickCover} disabled={busy}>
                {t("book.coverFromFile")}
              </button>
              <button type="button" className="secondary" onClick={closeCovers} disabled={busy}>
                {t("book.cancel")}
              </button>
              <button type="button" className="secondary" onClick={reserveCover} disabled={busy || !covers.chosen}>
                {t("sort.coverReserve")}
              </button>
              <button type="button" className="primary" onClick={useCover} disabled={busy || !covers.chosen}>
                {t("book.coverUse")}
              </button>
            </div>
          </section>
        ) : form ? (
          <form
            className="panel book-form"
            onSubmit={(e) => {
              e.preventDefault();
              save();
            }}
          >
            {field("title", t("book.formTitle"), undefined, true)}
            <label className="book-field book-field-wide">
              <span>{t("book.formAuthors")}</span>
              <textarea dir="auto" rows={Math.max(2, form.authors.split("\n").length)} value={form.authors} onChange={(e) => setForm({ ...form, authors: e.currentTarget.value })} />
              <span className="muted small">{t("book.formAuthorsHint")}</span>
            </label>
            {field("series", t("book.formSeries"))}
            {field("seriesIndex", t("book.formNumber"))}
            {field("cycle", t("book.formCycle"), t("book.formCycleHint"))}
            {field("cycleIndex", t("book.formNumber"))}
            {field("published", t("book.formPublished"), t("book.formPublishedHint"))}
            {field("publisher", t("book.publisher"))}
            <label className="book-field">
              <span>{t("book.formLanguage")}</span>
              <select value={form.language} onChange={(e) => setForm({ ...form, language: e.currentTarget.value })}>
                <option value="">{t("book.formLanguageNone")}</option>
                {[...new Set([...(form.language ? [form.language] : []), ...LANGUAGE_CODES])].map((code) => (
                  <option key={code} value={code}>
                    {languageName(code)}
                  </option>
                ))}
              </select>
            </label>
            <div className="book-field">
              <span id="t-rating">{t("book.rating")}</span>
              <div className="chips" role="radiogroup" aria-labelledby="t-rating">
                {[0, 1, 2, 3, 4, 5].map((n) => (
                  <button key={n} type="button" role="radio" className="chip" aria-checked={Math.round(form.rating) === n} aria-pressed={Math.round(form.rating) === n} onClick={() => setForm({ ...form, rating: n })}>
                    {n === 0 ? t("book.formRatingNone") : "★".repeat(n)}
                  </button>
                ))}
              </div>
            </div>
            {field("tags", t("book.formTags"), t("book.formTagsHint"), true)}
            <label className="book-field book-field-wide">
              <span>{t("book.formSummary")}</span>
              <textarea dir="auto" rows={10} value={form.summary} onChange={(e) => setForm({ ...form, summary: e.currentTarget.value })} />
              <span className="muted small">{t("book.formSummaryHint")}</span>
            </label>
            <div className="book-form-actions">
              <button type="button" className="secondary" onClick={() => setForm(null)} disabled={busy}>
                {t("book.cancel")}
              </button>
              <button type="submit" className="primary" disabled={busy || !form.title.trim()}>
                {t("book.save")}
              </button>
            </div>
          </form>
        ) : (
          <main className="book-main">
            <header className="book-title">
              <h1>
                <bdi>{b.title}</bdi>
              </h1>
              <p className="book-authors">
                {b.authors.map((author, i) => (
                  <Fragment key={author}>
                    {i ? ", " : ""}
                    <button type="button" className="link" onClick={() => onOpenShelf("author", author)}>
                      <bdi>{author}</bdi>
                    </button>
                  </Fragment>
                ))}
              </p>
              {details.editable ? (
                <button type="button" className="primary" onClick={() => setForm(toForm(details))} disabled={busy}>
                  {t("book.edit")}
                </button>
              ) : null}
            </header>
            <dl className="book-facts">
              {b.series ? (
                <>
                  <dt>{t("sort.fields.series")}</dt>
                  <dd>
                    <button type="button" className="link" onClick={() => onOpenSeries(b.series!)}>
                      <bdi>{seriesText(t, b.series, b.seriesIndex)}</bdi>
                    </button>
                  </dd>
                </>
              ) : null}
              {cycle ? (
                <>
                  <dt>{t("sort.fields.cycle")}</dt>
                  <dd>
                    <button type="button" className="link" onClick={() => (b.series ? onOpenSeries(b.series, cycle.value) : onOpenShelf("cycle", cycle.value))}>
                      <bdi>{seriesText(t, cycle.value, cycle.index)}</bdi>
                    </button>
                  </dd>
                </>
              ) : null}
              {b.pubdate ? (
                <>
                  <dt>{t("sort.fields.pubdate")}</dt>
                  <dd>{fmtPubdate(b.pubdate)}</dd>
                </>
              ) : null}
              {details.publisher ? (
                <>
                  <dt>{t("book.publisher")}</dt>
                  <dd>
                    <bdi>{details.publisher}</bdi>
                  </dd>
                </>
              ) : null}
              {b.languages.length ? (
                <>
                  <dt>{t("sort.fields.languages")}</dt>
                  <dd>{b.languages.map(languageName).join(", ")}</dd>
                </>
              ) : null}
              {stars ? (
                <>
                  <dt>{t("book.rating")}</dt>
                  <dd>
                    <span aria-hidden="true">{"★".repeat(Math.round(stars))}</span> <span className="muted">{t("book.stars", { count: stars, n: nf.format(stars) })}</span>
                  </dd>
                </>
              ) : null}
              {b.read ? (
                <>
                  <dt>{t("book.readingLabel")}</dt>
                  <dd>{b.read === "read" ? `✓ ${t("book.read")}` : t("book.reading")}</dd>
                </>
              ) : null}
              <dt>{t("book.files")}</dt>
              <dd>
                {details.files.map((f) => (
                  <span key={f.name} className="pill" title={f.name}>
                    {f.format} · {fmtBytes(f.size)}
                  </span>
                ))}
              </dd>
              {Object.keys(details.identifiers).length ? (
                <>
                  <dt>{t("book.identifiers")}</dt>
                  <dd dir="ltr" className="book-identifiers">
                    {Object.entries(details.identifiers)
                      .map(([kind, value]) => `${kind}: ${value}`)
                      .join(" · ")}
                  </dd>
                </>
              ) : null}
            </dl>
            {b.tags.length ? (
              <div className="pills">
                {b.tags.map((tag) => (
                  <span key={tag} className="pill">
                    <bdi>{tag}</bdi>
                  </span>
                ))}
              </div>
            ) : null}
            <section className="panel" aria-labelledby="t-summary">
              <h2 id="t-summary">{t("sort.fields.comments")}</h2>
              {details.description ? <div className="book-summary" dir="auto" dangerouslySetInnerHTML={{ __html: safeSummary(details.description) }} /> : <p className="muted">{t("book.noSummary")}</p>}
            </section>
            {sources.length ? (
              <section className="panel" aria-labelledby="t-sources">
                <h2 id="t-sources">{t("book.sources")}</h2>
                <ul className="book-sources">
                  {sources.map(([name, source]) => (
                    <li key={name}>
                      <span>{t(FIELD_LABELS[name])}</span> <span className="muted">— {renderSource(t, source)}</span>
                    </li>
                  ))}
                </ul>
              </section>
            ) : null}
            {addedOn ? <p className="muted small">{t("book.added", { date: addedOn })}</p> : null}
          </main>
        )}
      </div>
    </>
  );
}
