import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, LibraryView } from "../types";
import { cardSearchText, errorMessage, normalize, searchText, sortBooks, thumbUrl, wideMatch, type SearchText } from "../library";
import { seriesText, type ReviewBatch } from "../sorting";
import { sayFailed } from "../messages";

/** Rows shown at once; the search narrows the list. */
const MAX_ROWS = 200;

/** What "Look for it online" found (`find_series_online`). */
interface OnlineFound {
  sources: { source: string; name: string; url: string; listed: number }[];
  matches: { book: number; source: string; title: string }[];
  failed: string[];
}

const SOURCE_NAMES: Record<string, string> = { wikidata: "Wikidata", hardcover: "Hardcover" };
const sourceName = (source: string) => SOURCE_NAMES[source] ?? source;

interface Props {
  lib: LibraryView;
  /** Books already chosen elsewhere (a book's page, a series), and the batch's name. */
  initial?: { ids: number[]; name: string } | null;
  onDone: (batch: ReviewBatch) => void;
  onBack: () => void;
}

/** Choosing books of the library, then asking the sources about them: the start of a batch. */
export function SortCollect({ lib, initial, onDone, onBack }: Props) {
  const { t, i18n } = useTranslation();
  const today = useMemo(() => new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(new Date()), [i18n.language]);
  const [name, setName] = useState(() => initial?.name || t("collect.defaultName", { date: today }));
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<Set<number>>(() => new Set(initial?.ids ?? []));
  const [running, setRunning] = useState<{ done: number; total: number; title: string } | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<unknown>(null);

  // by default, only the books never gone through (unless books were chosen before coming here)
  const [todoOnly, setTodoOnly] = useState(() => !initial?.ids.length && lib.books.some((b) => !b.organized));
  const words = useMemo(() => normalize(query).split(" ").filter(Boolean), [query]);
  const trimmed = query.trim();

  // what the search reads: the card (title, authors, series, tags, folder) and the summary
  const cards = useMemo(() => new Map<number, SearchText>(lib.books.map((b) => [b.id, cardSearchText(b)])), [lib]);
  const [about, setAbout] = useState<Map<number, SearchText> | null>(null);
  const askedAbout = useRef(false);
  useEffect(() => {
    // the summaries are read the first time something is searched
    if (!trimmed || askedAbout.current) return;
    askedAbout.current = true;
    invoke<Record<string, string>>("book_about_texts")
      .then((texts) => setAbout(new Map(Object.entries(texts).map(([id, text]) => [Number(id), searchText(text)]))))
      // (the summaries only widen the search: without them, titles, authors, series and tags are searched)
      .catch(() => setAbout(new Map()));
  }, [trimmed]);

  // the books the sources list under the name searched, found in the library
  const [online, setOnline] = useState<{ name: string; found: OnlineFound } | null>(null);
  const [searching, setSearching] = useState(false);
  const [onlineError, setOnlineError] = useState<unknown>(null);
  const onlineHere = online && normalize(online.name) === normalize(trimmed) ? online.found : null;
  const searchOnline = async () => {
    const asked = trimmed;
    setSearching(true);
    setOnlineError(null);
    try {
      setOnline({ name: asked, found: await invoke<OnlineFound>("find_series_online", { name: asked, language: i18n.language }) });
    } catch (e) {
      setOnlineError(e);
    } finally {
      setSearching(false);
    }
  };

  const { matching, why } = useMemo(() => {
    const listed = new Map((onlineHere?.matches ?? []).map((m) => [m.book, m.source]));
    // why a book is shown when its card does not say it: a source lists it, or its summary names it
    const why = new Map<number, string>();
    const found = sortBooks(
      lib.books.filter((b) => {
        if (todoOnly && b.organized) return false;
        if (wideMatch(cards.get(b.id) ?? searchText(""), words)) return true;
        const source = listed.get(b.id);
        if (source) {
          why.set(b.id, source);
          return true;
        }
        const summary = about?.get(b.id);
        if (summary && wideMatch(summary, words)) {
          why.set(b.id, "about");
          return true;
        }
        return false;
      }),
      "added",
    );
    // the books chosen before this screen opened come first, so they can be seen and unticked
    const chosen = new Set(initial?.ids ?? []);
    const matching = chosen.size ? [...found.filter((b) => chosen.has(b.id)), ...found.filter((b) => !chosen.has(b.id))] : found;
    return { matching, why };
  }, [lib, words, initial, todoOnly, cards, about, onlineHere]);
  const shown = matching.slice(0, MAX_ROWS);
  const nf = new Intl.NumberFormat(i18n.language);

  const toggle = (id: number) =>
    setPicked((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const start = async () => {
    if (!picked.size) return;
    setError(null);
    setStopping(false);
    setRunning({ done: 0, total: picked.size, title: "" });
    // Several books are asked about at once: the line counts those finished and names the one
    // that last moved ("" when a book has just finished: the name shown stays).
    const unlisten = await listen<[number, number, string]>("sort-collect", (e) => setRunning((was) => ({ done: e.payload[0], total: e.payload[1], title: e.payload[2] || was?.title || "" })));
    try {
      onDone(await invoke<ReviewBatch>("sort_collect", { name: name.trim() || t("collect.defaultName", { date: today }), books: [...picked] }));
    } catch (e) {
      setError(e);
    } finally {
      unlisten();
      setRunning(null);
    }
  };

  const stop = () => {
    setStopping(true);
    invoke("cancel_sort_collect").catch((e) => {
      setStopping(false);
      sayFailed(t("said.collectNotStopped"), e);
    });
  };

  const reason = (book: Book) => {
    const found = why.get(book.id);
    if (!found) return "";
    return found === "about" ? t("collect.inSummary") : t("collect.listedBy", { source: sourceName(found) });
  };
  const details = (book: Book) => [book.authors.join(", "), seriesText(t, book.series, book.series ? book.seriesIndex : null), reason(book)].filter(Boolean).join(" · ");

  const onlineSummary = (found: OnlineFound) => {
    const sources = [...new Set(found.sources.map((s) => sourceName(s.source)))].join(", ");
    if (found.matches.length === 0) return t("collect.onlineNone", { name: trimmed });
    return t("collect.onlineFound", { count: found.matches.length, n: nf.format(found.matches.length), name: found.sources[0]?.name ?? trimmed, sources });
  };

  return (
    <>
      <header className="page-head">
        <div>
          <button type="button" className="link small" onClick={onBack} disabled={!!running}>
            {t("collect.back")}
          </button>
          <h1>{t("collect.title")}</h1>
        </div>
      </header>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}
      <section className="panel sort-intro">
        <p>{t("collect.intro")}</p>
        <p className="muted">{t("collect.limits")}</p>
        <p className="muted">{t("collect.duration")}</p>
        <label className="book-field reader-family">
          <span>{t("collect.name")}</span>
          <input type="text" dir="auto" value={name} onChange={(e) => setName(e.currentTarget.value)} disabled={!!running} />
        </label>
      </section>

      <section className="panel reader-pick" aria-labelledby="t-collect-pick">
        <h2 id="t-collect-pick">{t("collect.pick")}</h2>
        <label className="search reader-search">
          <span className="sr-only">{t("search.label")}</span>
          <input type="search" dir="auto" placeholder={t("collect.search")} value={query} onChange={(e) => setQuery(e.currentTarget.value)} />
        </label>
        <div className="folder-actions">
          <button type="button" className="chip" aria-pressed={todoOnly} onClick={() => setTodoOnly((on) => !on)}>
            {t("collect.todoOnly")}
          </button>
          <button type="button" className="link small" onClick={() => setPicked((current) => new Set([...current, ...shown.map((b) => b.id)]))} disabled={!!running}>
            {t("reader.selectShown")}
          </button>
          <button type="button" className="link small" onClick={() => setPicked(new Set())} disabled={picked.size === 0 || !!running}>
            {t("reader.clear")}
          </button>
        </div>
        {trimmed.length >= 3 ? (
          <div className="collect-online">
            {onlineHere ? (
              <p className="small muted" role="status">
                {onlineSummary(onlineHere)}
                {onlineHere.failed.length ? ` ${t("collect.onlineFailed", { sources: onlineHere.failed.map(sourceName).join(", ") })}` : ""}
              </p>
            ) : (
              <>
                <button type="button" className="secondary small" onClick={searchOnline} disabled={searching || !!running}>
                  {searching ? t("collect.onlineSearching") : t("collect.online", { name: trimmed })}
                </button>
                <p className="small muted">{t("collect.onlineHint")}</p>
              </>
            )}
            {onlineError ? (
              <p className="banner banner-error small" role="alert">
                {errorMessage(onlineError)}
              </p>
            ) : null}
          </div>
        ) : null}
        {shown.length === 0 ? <p className="muted">{t("reader.nothing")}</p> : null}
        <ul className="reader-list">
          {shown.map((book) => {
            const thumb = thumbUrl(lib, book);
            return (
              <li key={book.id}>
                <label className="reader-row">
                  <input type="checkbox" checked={picked.has(book.id)} disabled={!!running} onChange={() => toggle(book.id)} />
                  {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span className="queue-noimg" aria-hidden="true" />}
                  <span className="queue-text">
                    <span className="ellipsis queue-title">
                      <bdi>{book.title}</bdi>
                    </span>
                    <span className="ellipsis muted small">
                      <bdi>{details(book)}</bdi>
                    </span>
                  </span>
                </label>
              </li>
            );
          })}
        </ul>
        {matching.length > shown.length ? <p className="muted small">{t("reader.more", { count: matching.length - shown.length, n: nf.format(matching.length - shown.length) })}</p> : null}
        <div className="reader-actions">
          <span className="small muted" role="status">
            {running && running.title ? t("collect.running", { done: nf.format(running.done), total: nf.format(running.total), title: running.title }) : ""}
          </span>
          <div>
            {running ? (
              <button type="button" className="secondary" onClick={stop} disabled={stopping}>
                {stopping ? t("folder.stopping") : t("folder.stop")}
              </button>
            ) : null}
            <button type="button" className="primary" onClick={start} disabled={!!running || picked.size === 0}>
              {t("collect.start", { count: picked.size, n: nf.format(picked.size) })}
            </button>
          </div>
        </div>
      </section>
    </>
  );
}
