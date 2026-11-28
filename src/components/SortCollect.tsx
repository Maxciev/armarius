import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, LibraryView } from "../types";
import { bookMatches, errorMessage, normalize, sortBooks, thumbUrl } from "../library";
import { seriesText, type ReviewBatch } from "../sorting";

/** Rows shown at once; the search narrows the list. */
const MAX_ROWS = 200;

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
  const matching = useMemo(() => {
    const found = sortBooks(lib.books.filter((b) => bookMatches(b, words) && (!todoOnly || !b.organized)), "added");
    // the books chosen before this screen opened come first, so they can be seen and unticked
    const chosen = new Set(initial?.ids ?? []);
    return chosen.size ? [...found.filter((b) => chosen.has(b.id)), ...found.filter((b) => !chosen.has(b.id))] : found;
  }, [lib, words, initial, todoOnly]);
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
    const unlisten = await listen<[number, number, string]>("sort-collect", (e) =>
      setRunning((was) => ({ done: e.payload[0], total: e.payload[1], title: e.payload[2] || was?.title || "" })),
    );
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
    invoke("cancel_sort_collect").catch(() => {});
  };

  const details = (book: Book) => [book.authors.join(", "), seriesText(t, book.series, book.series ? book.seriesIndex : null)].filter(Boolean).join(" · ");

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
          <input type="search" dir="auto" placeholder={t("reader.search")} value={query} onChange={(e) => setQuery(e.currentTarget.value)} />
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
        {matching.length > shown.length ? (
          <p className="muted small">{t("reader.more", { count: matching.length - shown.length, n: nf.format(matching.length - shown.length) })}</p>
        ) : null}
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
