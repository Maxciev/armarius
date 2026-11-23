import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Book, LibraryView, ReaderDevice, ReaderProfile, SendReport } from "../types";
import { bookMatches, errorMessage, fmtBytes, normalize, sortBooks, thumbUrl } from "../library";
import { seriesText } from "../sorting";

/** Rows shown at once; the search narrows the list. */
const MAX_ROWS = 200;

interface Props {
  lib: LibraryView | null;
  onOpenSettings: () => void;
}

export function ReaderPage({ lib, onOpenSettings }: Props) {
  const { t, i18n } = useTranslation();
  const [devices, setDevices] = useState<ReaderDevice[] | null>(null);
  const [profiles, setProfiles] = useState<ReaderProfile[]>([]);
  const [chosen, setChosen] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [showAll, setShowAll] = useState(false);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [sending, setSending] = useState<{ done: number; total: number; title: string } | null>(null);
  const [report, setReport] = useState<SendReport | null>(null);
  const [error, setError] = useState<unknown>(null);
  const canSend = lib?.kind === "folder";

  const refresh = useCallback(async () => {
    try {
      setDevices(await invoke<ReaderDevice[]>("devices"));
    } catch (e) {
      setError(e);
      setDevices([]);
    }
  }, []);

  // Look for a reader when the page opens, then every few seconds: plugging one in is enough.
  useEffect(() => {
    if (!canSend) return;
    refresh();
    const timer = window.setInterval(() => {
      if (!document.hidden) refresh();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [canSend, refresh]);

  useEffect(() => {
    invoke<ReaderProfile[]>("device_profiles")
      .then(setProfiles)
      .catch(() => {});
  }, []);

  const device = devices?.find((d) => d.root === chosen) ?? devices?.[0] ?? null;
  /** Whether this reader opens one of the book's formats. */
  const readable = (book: Book) => !!device && book.formats.some((f) => device.formats.includes(f));
  /** Says which brand a disk is; Librarian remembers it for that disk. */
  const setFamily = async (family: string) => {
    if (!device) return;
    try {
      await invoke("device_set_profile", { key: device.key, profile: family === "generic" ? "" : family });
      await refresh();
    } catch (e) {
      setError(e);
    }
  };
  const onReader = useMemo(() => new Set(device?.onDevice ?? []), [device]);
  const words = useMemo(() => normalize(query).split(" ").filter(Boolean), [query]);
  const matching = useMemo(() => {
    if (!lib) return [];
    return sortBooks(
      lib.books.filter((b) => (showAll || !onReader.has(b.id)) && bookMatches(b, words)),
      "added",
    );
    // the language changes nothing here: the order is by date added
  }, [lib, showAll, onReader, words]);
  const shown = matching.slice(0, MAX_ROWS);
  const nf = new Intl.NumberFormat(i18n.language);

  const toggle = (id: number) =>
    setPicked((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const send = async () => {
    if (!device || picked.size === 0) return;
    setError(null);
    setReport(null);
    setSending({ done: 0, total: picked.size, title: "" });
    const unlisten = await listen<[number, number, string]>("device-send", (e) => setSending({ done: e.payload[0], total: e.payload[1], title: e.payload[2] }));
    try {
      const result = await invoke<SendReport>("device_send", { root: device.root, books: [...picked] });
      setReport(result);
      setPicked((current) => new Set([...current].filter((id) => !result.sent.includes(id))));
    } catch (e) {
      setError(e);
    } finally {
      unlisten();
      setSending(null);
      refresh();
    }
  };

  const titleOf = (book: Book) => [book.authors.join(", "), seriesText(t, book.series, book.series ? book.seriesIndex : null)].filter(Boolean).join(" · ");

  if (!canSend) {
    return (
      <>
        <header className="page-head">
          <h1>{t("reader.title")}</h1>
        </header>
        <div className="banner sort-write">
          <span>{t("reader.needLibrary")}</span>
          <button type="button" className="secondary" onClick={onOpenSettings}>
            {t("folder.bannerAction")}
          </button>
        </div>
      </>
    );
  }

  return (
    <>
      <header className="page-head">
        <h1>{t("reader.title")}</h1>
      </header>
      {error ? (
        <p className="banner banner-error" role="alert">
          {errorMessage(error)}
        </p>
      ) : null}

      <section className="panel settings" aria-live="polite">
        {device ? (
          <>
            {devices && devices.length > 1 ? (
              <div className="chips" role="radiogroup" aria-label={t("reader.which")}>
                {devices.map((d) => (
                  <button key={d.root} type="button" role="radio" className="chip" aria-checked={d.root === device.root} aria-pressed={d.root === device.root} onClick={() => setChosen(d.root)} disabled={!!sending}>
                    <bdi>{d.name || d.root}</bdi>
                  </button>
                ))}
              </div>
            ) : null}
            <h2>
              <bdi>{device.name || t("reader.familyOther")}</bdi>
            </h2>
            <p className="muted">
              <span dir="ltr">{device.root}</span>
              {device.freeBytes !== null && device.totalBytes !== null ? ` · ${t("reader.free", { free: fmtBytes(device.freeBytes), total: fmtBytes(device.totalBytes) })}` : ""}
            </p>
            {device.recognised === "auto" ? null : (
              <label className="book-field reader-family">
                <span>{t("reader.family")}</span>
                <select value={device.profile} onChange={(e) => setFamily(e.currentTarget.value)} disabled={!!sending}>
                  {profiles.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name || t("reader.familyOther")}
                    </option>
                  ))}
                </select>
                <span className="muted small">{device.recognised === "chosen" ? t("reader.chosenHint") : t("reader.unknownHint")}</span>
              </label>
            )}
            <p className="muted">
              {t("reader.booksFolder", { folder: [device.booksFolder, "Librarian"].filter(Boolean).join("/") })} <span dir="ltr">{device.formats.join(", ")}</span>
            </p>
            <p>{t("reader.onReaderCount", { count: device.onDevice.length, n: nf.format(device.onDevice.length) })}</p>
          </>
        ) : (
          <>
            <h2>{devices === null ? t("reader.searchAgain") : t("reader.none")}</h2>
            <p>{t("reader.howTo")}</p>
            <p className="muted">{t("reader.kinds")}</p>
            <p className="muted">{t("reader.notADisk")}</p>
            <div>
              <button type="button" className="secondary" onClick={refresh}>
                {t("reader.searchAgain")}
              </button>
            </div>
          </>
        )}
      </section>

      {report ? (
        <div className={`banner add-result ${report.failed.length ? "banner-error" : "banner-ok"}`} role="status">
          {report.sent.length ? <p>{t("reader.sent", { count: report.sent.length, n: nf.format(report.sent.length), size: fmtBytes(report.bytes) })}</p> : null}
          {report.cancelled ? <p>{t("reader.cancelled")}</p> : null}
          {report.sent.length ? <p>{t("reader.sentNote")}</p> : null}
          {report.failed.length ? (
            <>
              <p>{t("reader.failed", { count: report.failed.length, n: nf.format(report.failed.length) })}</p>
              <ul>
                {report.failed.map((f) => (
                  <li key={f.book}>
                    <bdi>{f.title}</bdi> — {errorMessage(f)}
                  </li>
                ))}
              </ul>
            </>
          ) : null}
          {report.noFormat.length ? (
            <>
              <p>{t("reader.noFormatList", { count: report.noFormat.length, n: nf.format(report.noFormat.length) })}</p>
              <ul>
                {report.noFormat.map((f) => (
                  <li key={f.book}>
                    <bdi>{f.title}</bdi> ({f.detail})
                  </li>
                ))}
              </ul>
            </>
          ) : null}
        </div>
      ) : null}

      {device ? (
        <section className="panel reader-pick" aria-labelledby="t-pick">
          <div className="section-head">
            <h2 id="t-pick">{t("reader.pick")}</h2>
            <div className="chips" role="radiogroup" aria-label={t("sort.filterLabel")}>
              <button type="button" role="radio" className="chip" aria-checked={!showAll} aria-pressed={!showAll} onClick={() => setShowAll(false)}>
                {t("reader.filterMissing")}
              </button>
              <button type="button" role="radio" className="chip" aria-checked={showAll} aria-pressed={showAll} onClick={() => setShowAll(true)}>
                {t("reader.filterAll")}
              </button>
            </div>
          </div>
          <label className="search reader-search">
            <span className="sr-only">{t("search.label")}</span>
            <input type="search" dir="auto" placeholder={t("reader.search")} value={query} onChange={(e) => setQuery(e.currentTarget.value)} />
          </label>
          <div className="folder-actions">
            <button type="button" className="link small" onClick={() => setPicked((current) => new Set([...current, ...shown.filter(readable).map((b) => b.id)]))}>
              {t("reader.selectShown")}
            </button>
            <button type="button" className="link small" onClick={() => setPicked(new Set())} disabled={picked.size === 0}>
              {t("reader.clear")}
            </button>
          </div>
          {shown.length === 0 ? <p className="muted">{t("reader.nothing")}</p> : null}
          <ul className="reader-list">
            {shown.map((book) => {
              const ok = readable(book);
              const thumb = lib ? thumbUrl(lib, book) : null;
              return (
                <li key={book.id}>
                  <label className={ok ? "reader-row" : "reader-row reader-row-off"}>
                    <input type="checkbox" checked={picked.has(book.id)} disabled={!ok || !!sending} onChange={() => toggle(book.id)} />
                    {thumb ? <img src={thumb} alt="" loading="lazy" /> : <span className="queue-noimg" aria-hidden="true" />}
                    <span className="queue-text">
                      <span className="ellipsis queue-title">
                        <bdi>{book.title}</bdi>
                      </span>
                      <span className="ellipsis muted small">
                        <bdi>{ok ? titleOf(book) : t("reader.noFormat", { formats: book.formats.join(", ") })}</bdi>
                      </span>
                    </span>
                    {onReader.has(book.id) ? <span className="pill pill-ok">{t("reader.onReader")}</span> : null}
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
              {sending && sending.title ? t("reader.sending", { done: nf.format(sending.done + 1), total: nf.format(sending.total), title: sending.title }) : t("reader.replaceNote")}
            </span>
            <div>
              {sending ? (
                <button type="button" className="secondary" onClick={() => invoke("cancel_device_send")}>
                  {t("reader.stop")}
                </button>
              ) : null}
              <button type="button" className="primary" onClick={send} disabled={!!sending || picked.size === 0}>
                {t("reader.send", { count: picked.size, n: nf.format(picked.size) })}
              </button>
            </div>
          </div>
        </section>
      ) : null}
    </>
  );
}
