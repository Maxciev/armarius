import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, LibraryView } from "../types";
import { errorMessage, normalize, searchText, thumbUrl, wideMatch, type SearchText } from "../library";
import { askIndex } from "../asking";
import type { Filters } from "../finding";
import { seriesText, type ReviewBatch } from "../sorting";
import { sayFailed } from "../messages";
import { BOXES, useTicking } from "../useTicking";

/** Rows shown at once; the search narrows the list. */
const MAX_ROWS = 200;

/** How many books "Organize" proposes at once, ticked: the next never organized. */
export const NEXT = 50;

/** Books looked up before the time left is said: the first ones say how fast the sources answer. */
const BEFORE_SAYING = 3;

/**
 * The time left, said once the first books have been looked up: what they took, for each book
 * still to come (several are asked at once, which the time per book already holds).
 */
function timeLeft(t: TFunction, language: string, started: number, now: number, done: number, total: number): string {
  if (done < Math.min(BEFORE_SAYING, total) || done >= total) return "";
  const minutes = Math.ceil((((now - started) / done) * (total - done)) / 60000);
  if (minutes <= 1) return t("collect.leftSoon");
  return t("collect.left", { duration: new Intl.NumberFormat(language, { style: "unit", unit: "minute", unitDisplay: "long" }).format(minutes) });
}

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
  /** How many books are still to organize (the index's count): none, and every book is offered. */
  toOrganize: number | null;
  /** Books already chosen elsewhere (a book's page, a series), and the batch's name. */
  initial?: { ids: number[]; name: string } | null;
  onDone: (batch: ReviewBatch) => void;
  onBack: () => void;
}

/**
 * Choosing books of the library, then asking the sources about them: the start of a batch. Books
 * chosen elsewhere (the books chosen, a book's page, a series, the books just added) are asked
 * about at once, with the progress and the Stop: the page that chooses books is shown when none
 * was chosen, or when that asking was stopped or failed (the books ticked, to be asked again).
 */
export function SortCollect({ lib, toOrganize, initial, onDone, onBack }: Props) {
  const { t, i18n } = useTranslation();
  const today = useMemo(() => new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(new Date()), [i18n.language]);
  const [name, setName] = useState(() => initial?.name || t("collect.defaultName", { date: today }));
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<Set<number>>(() => new Set(initial?.ids ?? []));
  const [running, setRunning] = useState<{ done: number; total: number; title: string; left: string } | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<unknown>(null);
  // the books chosen elsewhere are being asked about: the choosing is not shown meanwhile
  const [direct, setDirect] = useState(() => !!initial?.ids.length);
  const startedDirect = useRef(false);

  // by default, only the books never gone through (unless books were chosen before coming here)
  const [todoOnly, setTodoOnly] = useState(() => !initial?.ids.length && (toOrganize ?? 0) > 0);
  const words = useMemo(() => normalize(query).split(" ").filter(Boolean), [query]);
  const trimmed = query.trim();

  // The books offered, asked of the index: every book (or those never gone through), the last
  // added first; and those the words find (the library's own search: title, authors, series,
  // tags). The summaries and the sources widen the search below.
  const filters: Filters = useMemo(() => (todoOnly ? { organized: false } : {}), [todoOnly]);
  const [offered, setOffered] = useState<{ todoOnly: boolean; ids: number[] } | null>(null);
  // "Organize" proposes the next fifty never organized, ticked, when no book was chosen before
  const proposed = useRef(!!initial?.ids.length);
  useEffect(() => {
    let live = true;
    askIndex({ query: "", filters, order: "added", descending: true, relevance: false, language: i18n.language }).then(
      (asked) => {
        if (!live) return;
        setOffered({ todoOnly, ids: asked.ids });
        if (!proposed.current && todoOnly) {
          proposed.current = true;
          setPicked((was) => (was.size ? was : new Set(asked.ids.slice(0, NEXT))));
        }
      },
      (e) => live && setError(e),
    );
    return () => {
      live = false;
    };
  }, [filters, todoOnly, lib, i18n.language]);
  const [found, setFound] = useState<{ query: string; ids: Set<number> } | null>(null);
  useEffect(() => {
    if (!trimmed) return;
    let live = true;
    askIndex({ query: trimmed, filters, order: "added", descending: true, relevance: false, language: i18n.language }).then(
      (asked) => live && setFound({ query: trimmed, ids: new Set(asked.ids) }),
      (e) => live && setError(e),
    );
    return () => {
      live = false;
    };
  }, [trimmed, filters, lib, i18n.language]);

  // what the search reads besides: the summary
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
    const byWords = trimmed && found?.query === trimmed ? found.ids : null;
    const all = offered?.todoOnly === todoOnly ? offered.ids : [];
    const kept = !words.length
      ? all
      : all.filter((id) => {
          if (byWords?.has(id)) return true;
          const source = listed.get(id);
          if (source) {
            why.set(id, source);
            return true;
          }
          const summary = about?.get(id);
          if (summary && wideMatch(summary, words)) {
            why.set(id, "about");
            return true;
          }
          return false;
        });
    // the books chosen before this screen opened come first, so they can be seen and unticked
    const chosen = new Set(initial?.ids ?? []);
    const matching = chosen.size ? [...kept.filter((id) => chosen.has(id)), ...kept.filter((id) => !chosen.has(id))] : kept;
    return { matching, why };
  }, [offered, found, trimmed, words, initial, todoOnly, about, onlineHere]);
  // the rows shown, and their books' lines
  const shownIds = useMemo(() => matching.slice(0, MAX_ROWS), [matching]);
  const [held, setHeld] = useState<{ lib: LibraryView; books: Map<number, Book> } | null>(null);
  // (each line asked once for a library read: asked again when it is read again)
  const asked = useRef<{ lib: LibraryView; ids: Set<number> } | null>(null);
  useEffect(() => {
    if (asked.current?.lib !== lib) asked.current = { lib, ids: new Set() };
    const mine = asked.current;
    const wanted = shownIds.filter((id) => !mine.ids.has(id));
    if (!wanted.length) return;
    for (const id of wanted) mine.ids.add(id);
    invoke<Book[]>("library_lines", { ids: wanted }).then(
      (books) =>
        setHeld((was) => {
          const kept = was?.lib === lib ? was.books : new Map<number, Book>();
          return { lib, books: new Map([...kept, ...books.map((b) => [b.id, b] as const)]) };
        }),
      (e) => setError(e),
    );
  }, [shownIds, lib]);
  const shown = held?.lib === lib ? shownIds.flatMap((id) => held.books.get(id) ?? []) : [];
  const nf = new Intl.NumberFormat(i18n.language);

  // a box ticked alone, or with Shift every row from the last one clicked (the arrows too)
  const ticking = useTicking(picked, setPicked, shownIds);

  const start = async () => {
    if (!picked.size) return;
    setError(null);
    setStopping(false);
    setRunning({ done: 0, total: picked.size, title: "", left: "" });
    const started = Date.now();
    // Several books are asked about at once: the line counts those finished and names the one
    // that last moved ("" when a book has just finished: the name shown stays).
    const unlisten = await listen<[number, number, string]>("sort-collect", (e) => {
      const [done, total, title] = e.payload;
      setRunning((was) => ({ done, total, title: title || was?.title || "", left: timeLeft(t, i18n.language, started, Date.now(), done, total) }));
    });
    try {
      onDone(await invoke<ReviewBatch>("sort_collect", { name: name.trim() || t("collect.defaultName", { date: today }), books: [...picked] }));
    } catch (e) {
      setError(e);
      // stopped or failed: the books stay ticked on the page that chooses them
      setDirect(false);
    } finally {
      unlisten();
      setRunning(null);
    }
  };
  // the books chosen elsewhere: asked about as the page opens (once, the second drawing of a test aside)
  useEffect(() => {
    if (!direct || startedDirect.current) return;
    startedDirect.current = true;
    void start();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, as the page opens
  }, []);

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

  if (direct) {
    const total = running?.total ?? picked.size;
    return (
      <>
        <header className="page-head">
          <div>
            <button type="button" className="link small" onClick={onBack} disabled>
              {t("collect.back")}
            </button>
            <h1>
              <bdi>{name}</bdi>
            </h1>
          </div>
        </header>
        <section className="panel sort-intro collect-direct">
          <progress max={total} value={running?.done ?? 0} aria-label={t("collect.start", { count: total, n: nf.format(total) })} />
          <div className="reader-actions">
            <span className="small muted" role="status">
              {running?.title ? t("collect.running", { done: nf.format(running.done), total: nf.format(running.total), title: running.title }) : ""}
              {running?.left ? ` · ${running.left}` : ""}
            </span>
            <div>
              <button type="button" className="secondary" onClick={stop} disabled={stopping}>
                {stopping ? t("folder.stopping") : t("folder.stop")}
              </button>
            </div>
          </div>
        </section>
      </>
    );
  }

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
        <p className="muted">{t("collect.limits")}</p>
        <label className="book-field reader-family">
          <span>{t("collect.name")}</span>
          <input type="text" dir="auto" value={name} onChange={(e) => setName(e.currentTarget.value)} disabled={!!running} />
        </label>
        {/* the main button in sight as the page opens, above the list of up to 200 rows */}
        <div className="reader-actions collect-actions">
          <span className="small muted" role="status">
            {running && running.title ? t("collect.running", { done: nf.format(running.done), total: nf.format(running.total), title: running.title }) : ""}
            {running?.left ? ` · ${running.left}` : ""}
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
          <button type="button" className="link small" onClick={() => setPicked((current) => new Set([...current, ...shownIds]))} disabled={!!running}>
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
        {offered && matching.length === 0 ? <p className="muted">{t("reader.nothing")}</p> : null}
        <ul className="reader-list" {...{ [BOXES]: "" }}>
          {shown.map((book) => {
            const thumb = thumbUrl(lib, book);
            return (
              <li key={book.id}>
                <label className="reader-row">
                  <input type="checkbox" checked={picked.has(book.id)} disabled={!!running} {...ticking.checkbox(book.id)} />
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
      </section>
    </>
  );
}
