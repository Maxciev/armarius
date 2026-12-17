import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { BOOK_EXTENSIONS, type AttachDone, type Book, type BookDetails, type BookEdit, type Gone, type LibraryView, type OwnCovers } from "../types";
import { CoverTile, CoverViewer, type ViewCover } from "./CoverViewer";
import { ConvertPanel } from "./ConvertPanel";
import { CoverSharpen } from "./CoverSharpen";
import { cycleOf, errorMessage, fmtBytes, IMAGE_EXTENSIONS, thumbUrl, type ShelfBy } from "../library";
import { readableFormat } from "../reading";
import { confirmFirst } from "../dialogs";
import { say, sayFailed } from "../messages";
import { onTurned, sayDone, sayWhat } from "../undo";
import { sayWhereItWent } from "../libraryBin";
import { takeDrops } from "../dropOnto";
import type { Shelves } from "../finding";
import { BookShelves } from "./Shelves";
import { coverLabel, fmtPubdate, LANGUAGE_CODES, languageName, renderMessage, renderSource, safeSummary, seriesText, summaryToText, textToSummary, type CoverSearch } from "../sorting";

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
  /** The book changed: its card as it is now (the library shows it, and its cover again). */
  onChanged: (book: Book) => void;
  /** The details typed by hand were saved: the page closes, back where the user came from. */
  onSaved: (title: string) => void;
  onRemoved: (title: string) => void;
  /** Asks the sources about this book ("To sort"). */
  onSort: (book: Book) => void;
  /** Opens the book in Armarius's reader. */
  onRead: (book: Book) => void;
  /** The part already read here, 0 to 1, when the book was begun. */
  readAt?: number;
  /** The library's shelves, where it keeps some: the book is put on them from here. */
  shelves?: Shelves;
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

export function BookPage({ lib, id, onBack, onOpenSeries, onOpenShelf, onChanged, onSaved, onRemoved, onSort, onRead, readAt, shelves }: Props) {
  const { t, i18n } = useTranslation();
  const [details, setDetails] = useState<BookDetails | null>(null);
  const [cover, setCover] = useState<string | null>(null);
  const [form, setForm] = useState<Form | null>(null);
  const [working, setBusy] = useState(false);
  // (while the folder is being taken in, what would write in it waits: session N3 of the audit)
  const busy = working || !!lib.takingIn;
  const [error, setError] = useState<unknown>(null);
  // "Change the cover": what the sources hold, and the one picked
  const [covers, setCovers] = useState<{ searching: boolean; source: string; found: CoverSearch | null; chosen: string | null } | null>(null);
  const coverRun = useRef(0);
  // the cover changed (another one chosen, one of the reserve put in use): "Sharper cover" asks again what it can do
  const [coverStamp, setCoverStamp] = useState(0);
  // files are being dropped on the page: they will be attached to the book
  const page = useRef<HTMLDivElement>(null);
  const [dropOn, setDropOn] = useState(false);

  /** Reads the book again; its details, or null when they cannot be read. */
  const load = useCallback(async (): Promise<BookDetails | null> => {
    try {
      const found = await invoke<BookDetails>("book_details", { id });
      setDetails(found);
      return found;
    } catch (e) {
      setError(e);
      return null;
    }
  }, [id]);
  // a gesture taken back by Ctrl+Z (or done again) that changed this book: shown as it is now
  useEffect(() => onTurned((ids) => void (ids.includes(id) && load())), [id, load]);
  /** Reads the book again and tells the library, which changes this book alone. */
  const reload = useCallback(async () => {
    const found = await load();
    if (found) onChanged(found.book);
  }, [load, onChanged]);

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- another book: what was shown of the one before goes before it is read
    setDetails(null);
    setForm(null);
    setError(null);
    coverRun.current += 1;
    setCovers(null);
    load();
  }, [load]);

  /**
   * Attaches files to the book as new formats (`book_attach`), each one gesture said with "Undo".
   * A format the book has already is replaced only once the user agreed: the earlier file goes to
   * the library's bin.
   */
  const attach = useCallback(
    async (paths: string[]) => {
      const title = details?.book.title ?? "";
      setBusy(true);
      setError(null);
      try {
        for (const path of paths) {
          let done: AttachDone;
          try {
            done = await invoke<AttachDone>("book_attach", { id, path, replace: false });
          } catch (e) {
            if (!(e && typeof e === "object" && "code" in e && e.code === "formatThere")) throw e;
            const format = (path.split(".").pop() ?? "").toUpperCase();
            if (!(await confirmFirst(t("attach.replace", { format, title })))) continue;
            done = await invoke<AttachDone>("book_attach", { id, path, replace: true });
          }
          onChanged(done.book);
          await sayDone(t(done.replaced ? "attach.replaced" : "attach.done", { format: done.format, title }), { about: title });
        }
      } catch (e) {
        // said at the bottom of the window, where it is seen however far the page is scrolled (a
        // picture dropped on the page is refused there: it is not a book's file)
        sayFailed(t("said.fileNotAttached"), e, { about: title });
      } finally {
        await load();
        setBusy(false);
      }
    },
    [details?.book.title, id, load, onChanged, t],
  );
  // a file dropped on the page is attached to the book (`dropOnto.ts`; elsewhere the window adds it to the library)
  const attachLatest = useRef(attach);
  useEffect(() => {
    attachLatest.current = attach;
  }, [attach]);
  useEffect(() => takeDrops({ at: () => page.current?.getBoundingClientRect() ?? null, over: setDropOn, take: (paths) => void attachLatest.current(paths) }), []);

  // the book's own covers: the one in use, with its size, and those kept in reserve
  const [own, setOwn] = useState<OwnCovers | null>(null);
  // the cover looked at in large, when one is
  const [viewing, setViewing] = useState<string | null>(null);
  const loadSpares = useCallback(() => {
    invoke<OwnCovers>("book_own_covers", { id })
      .then(setOwn)
      // (the covers kept in reserve are only offered: without them the page has its cover and its search)
      .catch(() => setOwn(null));
  }, [id]);
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- another book: its own covers are read again
    setOwn(null);
    setViewing(null);
    loadSpares();
  }, [loadSpares]);
  // a cover deleted, then brought back by Ctrl+Z: the reserve is read again
  useEffect(() => onTurned((ids) => void (ids.includes(id) && loadSpares())), [id, loadSpares]);
  const spares = own?.spares ?? [];

  // the covers found open in sight of "Change the cover…", the page brought there, the focus with them
  const coversPanel = useRef<HTMLElement>(null);
  const coversOpen = covers !== null;
  useEffect(() => {
    if (!coversOpen) return;
    const panel = coversPanel.current;
    panel?.scrollIntoView?.({ block: "nearest" });
    panel?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }, [coversOpen]);

  // a search still running when the page is left is stopped
  useEffect(
    () => () => {
      coverRun.current += 1;
      invoke("cancel_book_cover_search").catch((e) => sayFailed(i18n.t("said.coverSearchNotStopped"), e));
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps -- when the page is left, in the language of that moment
    [],
  );

  // The cover at full size, fetched as a file and shown from memory.
  const stamp = details ? `${details.book.id}-${details.history}-${details.book.hasCover}` : "";
  useEffect(() => {
    if (!details?.book.hasCover) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- a book without a cover shows none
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
      .catch((e) => {
        if (cancelled) return;
        setCover(null);
        sayFailed(t("said.coverNotRead"), e, { about: details.book.title });
      });
    return () => {
      cancelled = true;
      if (url) URL.revokeObjectURL(url);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the stamp names the book, its version and its cover: fetched again when one changes
  }, [stamp]);

  /** Runs a change, then shows the book as it is now. */
  const change = async (action: () => Promise<unknown>, done: string | null, gesture = true) => {
    setBusy(true);
    setError(null);
    try {
      await action();
      await reload();
      loadSpares();
      setCoverStamp((n) => n + 1);
      // (a gesture of the journal is said with "Undo"; the book's own undo is not one)
      if (done && gesture) await sayDone(done, { about: details?.book.title });
      else if (done) say(done, { about: details?.book.title });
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
    if (await change(() => invoke("book_update", { id, edit: toEdit(form, details) }), t("book.saved"))) {
      setForm(null);
      onSaved(form.title.trim());
    }
  };

  const pickFiles = async () => {
    const picked = await open({ multiple: true, title: t("attach.dialog"), filters: [{ name: t("add.fileType"), extensions: BOOK_EXTENSIONS }] });
    const paths = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (paths.length) await attach(paths);
  };

  const pickCover = async () => {
    const picked = await open({ multiple: false, title: t("book.coverDialog"), filters: [{ name: t("book.imageType"), extensions: IMAGE_EXTENSIONS }] });
    if (typeof picked !== "string") return;
    if (await change(() => invoke("book_set_cover", { id, path: picked }), t("book.saved"))) closeCovers();
  };

  const closeCovers = () => {
    coverRun.current += 1;
    if (covers?.searching) invoke("cancel_book_cover_search").catch((e) => sayFailed(t("said.coverSearchNotStopped"), e));
    setCovers(null);
    setCoverStamp((n) => n + 1);
  };

  /** Asks the sources for covers of this book; the panel shows them as they are known. */
  const searchCovers = async () => {
    const run = ++coverRun.current;
    setForm(null);
    setError(null);
    setCovers({ searching: true, source: "", found: null, chosen: null });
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
  const takeSpare = async (name: string) => {
    if (await change(() => invoke("book_use_spare", { id, name }), t("book.saved"))) loadSpares();
  };

  /**
   * Deletes the book's cover (`spare` null) or one of its reserve: it goes to the bin, said with
   * "Undo". A book left without a cover takes none from its reserve unless asked.
   */
  const deleteCover = async (spare: string | null) => {
    setViewing(null);
    await change(() => invoke("book_delete_cover", { id, spare }), sayWhat({ kind: "coverDeleted", count: 1, name: b.title }));
  };

  const remove = async () => {
    if (!(await confirmFirst(t("book.removeConfirm", { title: b.title })))) return;
    setBusy(true);
    setError(null);
    try {
      const gone = await invoke<Gone>("book_remove", { id });
      onRemoved(b.title);
      sayWhereItWent(gone, { book: b.title });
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

      <div className="book-page" ref={page} data-dropping={dropOn || undefined}>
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
          <div className="book-cover-actions">
            <button type="button" className="secondary" onClick={searchCovers} disabled={busy || !!covers} aria-controls={covers ? "t-covers-panel" : undefined}>
              {t("book.changeCover")}
            </button>
            {b.hasCover ? (
              <button type="button" className="link small" onClick={() => deleteCover(null)} disabled={busy}>
                {t("book.coverDelete")}
              </button>
            ) : null}
          </div>
          {viewing !== null && viewCovers.length ? (
            <CoverViewer
              covers={viewCovers}
              start={viewing}
              chosen={covers?.chosen}
              onChoose={covers ? (key) => setCovers((c) => (c ? { ...c, chosen: key } : c)) : undefined}
              onClose={() => setViewing(null)}
            />
          ) : null}
          {spares.length ? (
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
                    <button type="button" className="secondary small" onClick={() => takeSpare(spare.name)} disabled={busy}>
                      {t("book.useSpare")}
                    </button>
                    <button
                      type="button"
                      className="link small"
                      onClick={() => deleteCover(spare.name)}
                      disabled={busy}
                      aria-label={`${t("cover.delete")} · ${nf.format(spare.w)} × ${nf.format(spare.h)}`}
                    >
                      {t("cover.delete")}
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
          <div className="book-side-actions">
            <button type="button" className="secondary" onClick={() => onSort(b)} disabled={busy}>
              {t("collect.thisBook")}
            </button>
            {shelves ? <BookShelves shelves={shelves} books={[id]} /> : null}
            <button type="button" className="secondary" onClick={() => revealItemInDir(details.folder).catch(setError)}>
              {t("book.openFolder")}
            </button>
            <button
              type="button"
              className="secondary"
              onClick={() => change(() => invoke("book_set_read", { id, read: b.read !== "read" }), sayWhat({ kind: b.read === "read" ? "unread" : "read", count: 1, name: b.title }))}
              disabled={busy}
            >
              {b.read === "read" ? t("book.markUnread") : t("book.markRead")}
            </button>
            {details.history > 0 ? (
              <button type="button" className="secondary" onClick={() => change(() => invoke("book_undo", { id }), t("book.undone"), false)} disabled={busy}>
                {t("book.undo")}
              </button>
            ) : null}
            <button type="button" className="link small" onClick={remove} disabled={busy}>
              {t("book.remove")}
            </button>
          </div>
          <CoverSharpen
            id={id}
            disabled={busy}
            stamp={coverStamp}
            onDone={() => {
              // the cover as it was is in reserve now
              void reload();
              loadSpares();
            }}
          />
        </aside>

        {covers ? (
          <section className="panel book-covers" id="t-covers-panel" aria-labelledby="t-covers" ref={coversPanel}>
            <div className="section-head">
              <h2 id="t-covers" tabIndex={-1}>
                {t("sort.cover")}
              </h2>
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
              <div className="cover-choices" role="radiogroup" aria-labelledby="t-covers">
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
                  <button key={n} type="button" role="radio" className="chip" aria-checked={Math.round(form.rating) === n} onClick={() => setForm({ ...form, rating: n })}>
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
            <header className="book-heading">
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
              <button type="button" className="primary" onClick={() => setForm(toForm(details))} disabled={busy}>
                {t("book.edit")}
              </button>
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
              <dd className="book-files">
                {details.files.map((f) => (
                  <span key={f.name} className="pill" title={f.converted ? `${f.name} — ${f.converted.engine}` : f.name}>
                    {f.format} · {fmtBytes(f.size)}
                    {f.converted ? ` · ${t("convert.from", { format: f.converted.from })}` : ""}
                  </span>
                ))}
                {/* (a button of its own beside the formats, as "Convert": seen without being told) */}
                <button type="button" className="chip" onClick={pickFiles} disabled={busy}>
                  {t("attach.open")}
                </button>
                <ConvertPanel id={id} title={details.book.title} files={details.files} disabled={busy} onDone={() => void reload()} />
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
              {details.description ? (
                <div className="book-summary" dir="auto" dangerouslySetInnerHTML={{ __html: safeSummary(details.description) }} />
              ) : (
                <p className="muted">{t("book.noSummary")}</p>
              )}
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
