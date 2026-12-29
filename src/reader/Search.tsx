import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { useLatest } from "../latest";
import { drawFound, keepMarks } from "./marks";
import type { Reader } from "./reader";
import { atOrAfter, byChapter, searchBook, type Answer, type Asked, type Place } from "./searchBook";

interface Search extends Answer {
  asked: Asked;
  state: "running" | "done" | "stopped" | "failed";
  progress: number;
}

/** What is kept once the panel is closed: what was last looked for. */
interface Kept {
  asked: Asked;
  /** The words a book was opened at, that were looked for already (`Reader.start`). */
  start: Reader["start"];
}

const NOTHING: Asked = { words: "", whole: false, capitals: false };

/**
 * The panel "Search": the words, the places found by chapter, one after the other. It stays open
 * beside the page while one goes from a place to the next; closed, it takes the marks off the page.
 */
export default function Search({ reader }: { reader: Reader }) {
  const { t, i18n } = useTranslation();
  const { view, start, open, goTo, keep } = reader;
  const kept = reader.kept.search as Kept | undefined;
  const [asked, setAsked] = useState<Asked>(kept?.asked ?? NOTHING);
  const [search, setSearch] = useState<Search | null>(null);
  const [shown, setShown] = useState<Place | null>(null);
  /** In a narrow window the list goes away once a place is gone to: it would hide the page. */
  const [folded, setFolded] = useState(false);
  const box = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  /** The search under way, or the last one: another one, or the panel closed, stops it. */
  const mine = useRef<{ stopped: boolean }>({ stopped: true });
  const number = useMemo(() => new Intl.NumberFormat(i18n.language), [i18n.language]);

  const go = useCallback(
    (place: Place) => {
      setShown(place);
      setFolded(true);
      void goTo(place.cfi);
    },
    [goTo],
  );

  const run = useCallback(
    (what: Asked, from: Reader["start"] | null = null) => {
      const words = what.words.trim();
      if (!view || !words) return;
      mine.current.stopped = true;
      const now = { stopped: false };
      mine.current = now;
      setShown(null);
      setFolded(false);
      setSearch({ asked: what, state: "running", progress: 0, places: [], more: false });
      const say = (part: Partial<Search>) => mine.current === now && !now.stopped && setSearch((before) => before && { ...before, ...part });
      searchBook(view, { ...what, words }, drawFound, {
        stopped: () => now.stopped,
        onProgress: (answer, progress) => say({ ...answer, progress }),
        lead: from ? { here: view.lastLocation?.cfi, to: go } : undefined,
      }).then(
        (answer) => answer && say({ ...answer, state: "done" }),
        (e) => {
          if (now.stopped) return;
          // (said in the panel; what was found before it stays)
          console.error("the book could not be searched whole", e);
          say({ state: "failed" });
        },
      );
    },
    [view, go],
  );

  // opened by its key or its button, the box takes the focus; opened at words, the keys stay the
  // page's, and the words are looked for
  const latest = useLatest({ asking: start?.find && kept?.start !== start ? start : null, run });
  useEffect(() => {
    if (latest.current.asking) return;
    box.current?.focus({ preventScroll: true });
    box.current?.select();
  }, [latest]);
  useEffect(() => {
    const { asking, run } = latest.current;
    if (!asking || asking !== start) return;
    const what = { ...NOTHING, words: (asking.find ?? "").replace(/\s+/g, " ").trim() };
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the words the book was opened at are written in the box
    setAsked(what);
    keep("search", { asked: what, start: asking } satisfies Kept);
    run(what, asking);
  }, [start, keep, latest]);

  // the panel closed: the search stops, and its marks leave the page
  useEffect(
    () => () => {
      mine.current.stopped = true;
      view?.clearSearch();
    },
    [view],
  );
  const places = useMemo(() => search?.places ?? [], [search?.places]);
  useEffect(
    () =>
      view
        ? keepMarks(
            view,
            places.map((place) => place.cfi),
            shown?.cfi ?? null,
          )
        : undefined,
    [view, places, shown],
  );
  useEffect(() => {
    list.current?.querySelector("[aria-current]")?.scrollIntoView?.({ block: "nearest" });
  }, [shown]);

  const ask = (what: Asked) => {
    setAsked(what);
    keep("search", { asked: what, start } satisfies Kept);
  };
  /** A switch changed looks again, once something was looked for. */
  const turn = (what: Asked) => {
    ask(what);
    if (search) run(what);
  };
  const at = shown ? places.findIndex((place) => place.cfi === shown.cfi) : -1;
  /** The place after the one shown, or before it; with none shown, the nearest to the page. */
  const step = (by: 1 | -1) => {
    if (!places.length) return;
    if (at >= 0) return go(places[(at + by + places.length) % places.length]);
    const next = places.findIndex((place) => atOrAfter(place, view?.lastLocation?.cfi));
    if (by > 0) go(places[next < 0 ? 0 : next]);
    else go(places[(next <= 0 ? places.length : next) - 1]);
  };
  const same = search && search.state !== "failed" && search.asked.words.trim() === asked.words.trim() && search.asked.whole === asked.whole && search.asked.capitals === asked.capitals;
  /** Enter looks for the words; the same words again, it goes to the next place, with Shift to the one before. */
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
    e.preventDefault();
    if (same && (places.length || search.state === "running")) step(e.shiftKey ? -1 : 1);
    else run(asked);
  };
  const stop = () => {
    mine.current.stopped = true;
    setSearch((before) => before && { ...before, state: "stopped" });
    box.current?.focus({ preventScroll: true });
  };

  const said = !search
    ? ""
    : search.state === "running"
      ? t("reader.search.running")
      : search.more
        ? t("reader.search.more", { n: number.format(places.length) })
        : search.state === "stopped"
          ? t("reader.search.stopped", { n: number.format(places.length) })
          : search.state === "failed"
            ? t("reader.search.failed")
            : places.length
              ? t("reader.search.found", { n: number.format(places.length) })
              : t("reader.search.nothing");

  return (
    <div className="reading-search-body" data-folded={folded || undefined}>
      <div className="reading-search-box">
        <label className="search">
          <span className="sr-only">{t("reader.search.words")}</span>
          <input
            ref={box}
            type="search"
            dir="auto"
            autoComplete="off"
            spellCheck={false}
            placeholder={t("reader.search.words")}
            value={asked.words}
            onChange={(e) => ask({ ...asked, words: e.currentTarget.value })}
            onKeyDown={onKey}
          />
        </label>
        <button type="button" className="secondary" disabled={!asked.words.trim()} onClick={() => run(asked)}>
          {t("reader.search.go")}
        </button>
      </div>
      <div className="reading-search-how">
        <button type="button" className="chip" aria-pressed={asked.whole} onClick={() => turn({ ...asked, whole: !asked.whole })}>
          {t("reader.search.whole")}
        </button>
        <button type="button" className="chip" aria-pressed={asked.capitals} onClick={() => turn({ ...asked, capitals: !asked.capitals })}>
          {t("reader.search.capitals")}
        </button>
      </div>
      <div className="reading-search-state">
        <p role="status">{said}</p>
        {search?.state === "running" ? (
          <>
            <progress value={search.progress} max={1} aria-label={t("reader.search.running")} />
            <button type="button" className="secondary" onClick={stop}>
              {t("reader.search.stop")}
            </button>
          </>
        ) : null}
        {places.length ? (
          <>
            <button type="button" className="secondary reading-search-list-again" onClick={() => setFolded(false)}>
              {t("reader.search.list")}
            </button>
            <span className="reading-search-at">{at >= 0 ? t("reader.search.at", { n: number.format(at + 1), total: number.format(places.length) }) : null}</span>
            <button type="button" className="secondary" onClick={() => step(-1)} aria-label={t("reader.search.previous")} title={t("reader.search.previous")}>
              <span aria-hidden="true">↑</span>
            </button>
            <button type="button" className="secondary" onClick={() => step(1)} aria-label={t("reader.search.next")} title={t("reader.search.next")}>
              <span aria-hidden="true">↓</span>
            </button>
          </>
        ) : null}
        <button type="button" className="secondary reading-search-close" onClick={() => open(null)} aria-label={t("reader.search.close")} title={t("reader.search.close")}>
          <span aria-hidden="true">×</span>
        </button>
      </div>
      <div className="reading-search-places" ref={list}>
        {byChapter(places).map((chapter) => (
          <section key={chapter.first}>
            <h3>
              <bdi>{chapter.name || t(reader.fixed ? "reader.search.page" : "reader.search.part", { n: number.format(chapter.index + 1) })}</bdi>
            </h3>
            <ul className="reading-toc">
              {chapter.places.map((place) => (
                <li key={place.cfi}>
                  <button
                    type="button"
                    className="reading-toc-item reading-search-place"
                    dir="auto"
                    aria-current={place === shown || place.cfi === shown?.cfi ? "true" : undefined}
                    onClick={() => go(place)}
                  >
                    {place.pre}
                    <mark>{place.match}</mark>
                    {place.post}
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </div>
  );
}
