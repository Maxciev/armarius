import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import "./App.css";
import type { Book, ImportProgress, ImportReport, LibraryView } from "./types";
import { SORTS, bookMatches, buildSeries, fmtInt, normalize, sortBooks, type SortKey } from "./library";
import { CoverGrid } from "./components/CoverGrid";
import { SeriesList } from "./components/SeriesList";
import { SeriesPage } from "./components/SeriesPage";

const STARTED = performance.now();

type View = { kind: "library" } | { kind: "series" } | { kind: "serie"; name: string };

const SOON = ["Auteurs", "À ranger", "Livres manquants", "Doublons"];

function fmtDate(seconds: number): string {
  return new Intl.DateTimeFormat("fr-FR", { dateStyle: "long", timeStyle: "short" }).format(new Date(seconds * 1000));
}

function App() {
  const [lib, setLib] = useState<LibraryView | null>(null);
  const [status, setStatus] = useState<"loading" | "ready" | "empty">("loading");
  const [openMs, setOpenMs] = useState<number | null>(null);
  const [progress, setProgress] = useState<ImportProgress | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [view, setView] = useState<View>({ kind: "library" });
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>("added");
  const scrollRef = useRef<HTMLElement>(null);

  useEffect(() => {
    invoke<LibraryView | null>("get_library")
      .then((found) => {
        setLib(found);
        setStatus(found ? "ready" : "empty");
        requestAnimationFrame(() => setOpenMs(Math.round(performance.now() - STARTED)));
      })
      .catch((e) => {
        setError(String(e));
        setStatus("empty");
      });
  }, []);

  const runImport = useCallback(async (path?: string) => {
    let target = path;
    if (!target) {
      const picked = await open({ directory: true, multiple: false, title: "Choisir le dossier de votre bibliothèque calibre" });
      if (!picked || Array.isArray(picked)) return;
      target = picked;
    }
    setError(null);
    setMessage(null);
    setProgress({ step: "base", done: 0, total: 1 });
    const unlisten = await listen<ImportProgress>("import-progress", (e) => setProgress(e.payload));
    try {
      const report = await invoke<ImportReport>("import_calibre", { path: target });
      setLib(report.view);
      setStatus("ready");
      setView({ kind: "library" });
      const failed = report.coversFailed.length;
      setMessage(
        `${fmtInt(report.view.books.length)} livres lus en ${report.seconds.toFixed(1).replace(".", ",")} s` +
          (failed ? ` · ${failed} couverture${failed > 1 ? "s" : ""} illisible${failed > 1 ? "s" : ""}` : ""),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      unlisten();
      setProgress(null);
    }
  }, []);

  const series = useMemo(() => (lib ? buildSeries(lib.books) : []), [lib]);
  const words = useMemo(() => normalize(query).split(" ").filter(Boolean), [query]);
  const shownBooks = useMemo(() => (lib ? sortBooks(lib.books.filter((b) => bookMatches(b, words)), sort) : []), [lib, words, sort]);

  useEffect(() => {
    scrollRef.current?.scrollTo({ top: 0 });
  }, [view, sort, lib]);

  const openBook = useCallback((book: Book) => {
    if (book.series) setView({ kind: "serie", name: book.series });
  }, []);

  const onSearch = (value: string) => {
    setQuery(value);
    if (view.kind === "serie") setView({ kind: "library" });
  };

  const current = view.kind === "serie" ? series.find((s) => s.name === view.name) : undefined;

  return (
    <div className="app">
      <nav className="sidebar" aria-label="Navigation principale">
        <div className="brand">
          <svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M4 19V5a1 1 0 0 1 1-1h3v16H5a1 1 0 0 1-1-1z" />
            <path d="M8 4h4v16H8" />
            <path d="M14.5 5.2l3.2-.8 3.3 14.6-3.2.8z" />
          </svg>
          <span>Librarian</span>
        </div>

        {lib ? (
          <label className="search">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
              <circle cx="11" cy="11" r="7" />
              <path d="M20 20l-3.5-3.5" />
            </svg>
            <span className="sr-only">Rechercher</span>
            <input type="search" placeholder="Titre, auteur, série…" value={query} onChange={(e) => onSearch(e.currentTarget.value)} />
          </label>
        ) : null}

        <ul className="nav">
          <li>
            <button type="button" className={view.kind === "library" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "library" })} disabled={!lib}>
              Bibliothèque <span className="count">{lib ? fmtInt(lib.books.length) : ""}</span>
            </button>
          </li>
          <li>
            <button type="button" className={view.kind !== "library" ? "nav-item active" : "nav-item"} onClick={() => setView({ kind: "series" })} disabled={!lib}>
              Séries <span className="count">{lib ? fmtInt(series.length) : ""}</span>
            </button>
          </li>
          {SOON.map((label) => (
            <li key={label}>
              <button type="button" className="nav-item" disabled title="Bientôt">
                {label}
              </button>
            </li>
          ))}
        </ul>

        {lib ? (
          <div className="sidebar-foot">
            <span className="foot-label">Bibliothèque calibre</span>
            <span className="foot-path" title={lib.calibreLibrary}>
              {lib.calibreLibrary}
            </span>
            <span className="foot-label">Lue le {fmtDate(lib.importedAt)}</span>
            <button type="button" className="secondary" onClick={() => runImport(lib.calibreLibrary)} disabled={!!progress}>
              Relire calibre
            </button>
            <button type="button" className="link small" onClick={() => runImport()} disabled={!!progress}>
              Changer de bibliothèque
            </button>
            {openMs !== null ? <span className="foot-label">Ouvert en {fmtInt(openMs)} ms</span> : null}
          </div>
        ) : null}
      </nav>

      <main className="content" ref={scrollRef}>
        {progress ? <ImportBar progress={progress} /> : null}
        {error ? (
          <p className="banner banner-error" role="alert">
            {error}
          </p>
        ) : null}
        {message ? (
          <p className="banner banner-ok" role="status">
            {message}
          </p>
        ) : null}

        {status === "loading" ? null : !lib ? (
          <>
            <header className="page-head">
              <div>
                <h1>Bibliothèque</h1>
                <p className="muted">Aucune bibliothèque ouverte.</p>
              </div>
            </header>
            <section className="empty">
              <h2>Commencez par votre bibliothèque</h2>
              <p className="muted">
                Librarian copie la base de votre bibliothèque calibre et en fait des vignettes de couvertures. Il n’écrit jamais rien dans la bibliothèque elle-même.
              </p>
              <button type="button" className="primary" onClick={() => runImport()} disabled={!!progress}>
                Ouvrir une bibliothèque calibre
              </button>
            </section>
          </>
        ) : view.kind === "series" ? (
          <SeriesList lib={lib} series={series} query={query} onOpen={(name) => setView({ kind: "serie", name })} />
        ) : view.kind === "serie" && current ? (
          <SeriesPage lib={lib} info={current} onBack={() => setView({ kind: "series" })} />
        ) : (
          <>
            <header className="page-head">
              <div>
                <h1>Bibliothèque</h1>
                <p className="muted">
                  {query
                    ? `${fmtInt(shownBooks.length)} livre${shownBooks.length > 1 ? "s" : ""} pour « ${query} »`
                    : `${fmtInt(lib.books.length)} livres · ${fmtInt(new Set(lib.books.flatMap((b) => b.authors)).size)} auteurs · ${fmtInt(series.length)} séries`}
                </p>
              </div>
              <div className="chips" role="group" aria-label="Trier par">
                {SORTS.map((s) => (
                  <button key={s.key} type="button" className="chip" aria-pressed={sort === s.key} onClick={() => setSort(s.key)}>
                    {s.label}
                  </button>
                ))}
              </div>
            </header>
            {shownBooks.length ? (
              <CoverGrid lib={lib} books={shownBooks} scrollRef={scrollRef} onOpen={openBook} />
            ) : (
              <p className="muted">Aucun livre ne correspond.</p>
            )}
          </>
        )}
      </main>
    </div>
  );
}

function ImportBar({ progress }: { progress: ImportProgress }) {
  const ratio = progress.total ? progress.done / progress.total : 0;
  const label =
    progress.step === "base" ? "Copie de la base calibre…" : `Vignettes des couvertures : ${fmtInt(progress.done)} sur ${fmtInt(progress.total)}`;
  return (
    <div className="import-bar" role="status">
      <span>{label}</span>
      <progress max={1} value={progress.step === "base" ? undefined : ratio} />
    </div>
  );
}

export default App;
