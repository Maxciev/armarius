// "My reading" (docs/READING-LIFE.md, decision 8): a year of it, month by month, its books in the
// order they were finished, what was read the most, the ratings, and the goals. The charts are the
// stylesheet's: one measure at a time, one colour, and their figures in a table under them.

import { useCallback, useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Book, LibraryView } from "../types";
import type { Point } from "../bookList";
import type { Count } from "../finding";
import { errorMessage, thumbUrl } from "../library";
import { useLibraryEvents, type LibraryEvents } from "../libraryEvents";
import { useLinesOf, type Lines } from "../lines";
import { sayFailed } from "../messages";
import { languageName } from "../sorting";
import { GOALS, NO_GOALS, dayText, readingYear, timeText, useGoals, type Goals, type ReadingMonth, type ReadingYear } from "../readingLife";
import { BookCard } from "./BookCard";
import { GoalLines } from "./GoalLines";

const MEASURES = ["books", "pages", "seconds"] as const;
type Measure = (typeof MEASURES)[number];
const MEASURE_NAMES: Record<Measure, string> = { books: "readingLife.books", pages: "readingLife.pages", seconds: "readingLife.time" };

const NO_IDS: readonly number[] = [];

interface Column {
  label: string;
  /** Its whole name, where `label` is cut short. */
  name: string;
  value: number;
  said: string;
}

/** Upright bars on one line; the tallest says its figure, the others when they are pointed at. */
function Columns({ columns, named, heads }: { columns: Column[]; named: string; heads: [string, string] }) {
  const { t } = useTranslation();
  const most = Math.max(...columns.map((c) => c.value), 0);
  const tallest = columns.findIndex((c) => c.value === most && most > 0);
  return (
    <figure className="year-chart" aria-labelledby={named}>
      <div className="year-columns" aria-hidden="true" style={{ gridTemplateColumns: `repeat(${columns.length}, minmax(0, 1fr))` }}>
        {columns.map((c, i) => (
          <div key={c.name} className="year-column" data-tallest={i === tallest || undefined}>
            <span className="year-bar" style={{ height: most ? `${(c.value / most) * 100}%` : 0 }}>
              <span className="year-said">{c.said}</span>
            </span>
            <span className="year-label">{c.label}</span>
          </div>
        ))}
      </div>
      <details className="year-figures">
        <summary>{t("readingLife.figures")}</summary>
        <table>
          <thead>
            <tr>
              <th scope="col">{heads[0]}</th>
              <th scope="col">{heads[1]}</th>
            </tr>
          </thead>
          <tbody>
            {columns.map((c) => (
              <tr key={c.name}>
                <th scope="row">{c.name}</th>
                <td>{c.said}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </figure>
  );
}

/** The most read of a kind: each its name, its bar and its number. */
function Most({ title, counts, name }: { title: string; counts: Count[]; name?: (value: string) => string }) {
  const { i18n } = useTranslation();
  const id = useId();
  const number = new Intl.NumberFormat(i18n.language);
  if (!counts.length) return null;
  const most = Math.max(...counts.map((c) => c.books));
  return (
    <div className="most-read">
      <h3 id={id}>{title}</h3>
      <ol aria-labelledby={id}>
        {counts.map((c) => (
          <li key={c.value}>
            <bdi className="ellipsis">{name ? name(c.value) : c.value}</bdi>
            <span className="most-read-number">{number.format(c.books)}</span>
            <span className="goal-bar" aria-hidden="true">
              <span style={{ width: `${(c.books / most) * 100}%` }} />
            </span>
          </li>
        ))}
      </ol>
    </div>
  );
}

const typed = (text: string) => {
  const n = Math.floor(Number(text));
  return text.trim() && Number.isFinite(n) && n >= 1 ? Math.min(n, 1_000_000) : null;
};

/** The goals: their lines, and the three boxes that set them. */
function GoalsPart({ stamp }: { stamp: unknown }) {
  const { t } = useTranslation();
  const id = useId();
  const held = useGoals(stamp);
  const [form, setForm] = useState<Record<keyof Goals, string> | null>(null);
  const goals = held?.goals ?? NO_GOALS;
  const some = GOALS.some(({ goal }) => goals[goal]);
  const save = async () => {
    if (!form || !held) return;
    try {
      await held.keep({ booksAYear: typed(form.booksAYear), minutesAWeek: typed(form.minutesAWeek), pagesAWeek: typed(form.pagesAWeek) });
      setForm(null);
    } catch (e) {
      sayFailed(errorMessage(e));
    }
  };
  return (
    <section className="panel reading-goals" aria-labelledby={id}>
      <h2 id={id}>{t("readingLife.goals")}</h2>
      {some ? <GoalLines goals={goals} now={held?.now ?? null} /> : <p className="muted">{t("readingLife.goalsHint")}</p>}
      {form ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void save();
          }}
        >
          {GOALS.map(({ kind, goal }) => (
            <label key={goal} className="goal-box">
              <span>{t(`readingLife.goal${kind}`)}</span>
              <input type="number" min={1} step={1} inputMode="numeric" value={form[goal]} onChange={(e) => setForm({ ...form, [goal]: e.currentTarget.value })} />
            </label>
          ))}
          <div className="goal-end">
            <button type="button" className="secondary" onClick={() => setForm(null)}>
              {t("book.cancel")}
            </button>
            <button type="submit" className="primary">
              {t("book.save")}
            </button>
          </div>
        </form>
      ) : (
        <button
          type="button"
          className="secondary"
          disabled={!held}
          onClick={() => setForm({ booksAYear: String(goals.booksAYear ?? ""), minutesAWeek: String(goals.minutesAWeek ?? ""), pagesAWeek: String(goals.pagesAWeek ?? "") })}
        >
          {t(some ? "readingLife.changeGoals" : "readingLife.setGoal")}
        </button>
      )}
    </section>
  );
}

interface Props {
  lib: LibraryView;
  lines: Lines;
  events: LibraryEvents;
  onOpen: (book: Book) => void;
  onMenu: (book: Book, at: Point) => void;
}

export function MyReading({ lib, lines, events, onOpen, onMenu }: Props) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const [asked, setAsked] = useState<number | null>(null);
  const [found, setFound] = useState<ReadingYear | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [measure, setMeasure] = useState<Measure>("books");
  // (asked again when the library changes: a book finished, a day given, the index ready)
  const [stamp, setStamp] = useState(0);
  const again = useCallback(() => setStamp((n) => n + 1), []);
  useLibraryEvents(events, again);
  useEffect(() => {
    let gone = false;
    readingYear(asked).then(
      (year) => {
        if (gone) return;
        setFound(year);
        setError(null);
      },
      (e) => !gone && setError(e),
    );
    return () => {
      gone = true;
    };
  }, [asked, stamp]);

  const ids = found ? [...new Set(found.books.map((b) => b.id))] : NO_IDS;
  const books = useLinesOf(lines, ids);
  useEffect(() => {
    if (ids.length) lines.need(ids, "myReading");
  });

  const number = new Intl.NumberFormat(i18n.language);
  const say = (of: Measure, value: number) => (of === "seconds" ? timeText(value, i18n.language) : number.format(value));
  const total = (of: Measure) => (found?.months ?? []).reduce((sum: number, month: ReadingMonth) => sum + month[of], 0);
  const year = found ? new Intl.NumberFormat(i18n.language, { useGrouping: false }).format(found.year) : "";
  const month = (n: number, style: "long" | "narrow") => new Intl.DateTimeFormat(i18n.language, { month: style }).format(new Date(2026, n, 1));
  const years = found ? [...new Set([...found.years, new Date().getFullYear(), found.year])].sort((a, b) => b - a) : [];
  const empty = !!found && MEASURES.every((of) => total(of) === 0);
  const rated = found?.ratings.some((n) => n > 0);

  return (
    <div className="my-reading">
      <header className="page-head">
        <div>
          <h1>{t("readingLife.title")}</h1>
        </div>
        {years.length > 1 ? (
          <div className="head-actions">
            <label className="language my-reading-year">
              <span>{t("readingLife.year")}</span>
              <select value={found!.year} onChange={(e) => setAsked(Number(e.currentTarget.value))}>
                {years.map((one) => (
                  <option key={one} value={one}>
                    {one}
                  </option>
                ))}
              </select>
            </label>
          </div>
        ) : null}
      </header>
      {error ? (
        <p className="banner banner-error" role="alert">
          {t("readingLife.notRead")} {errorMessage(error)}
        </p>
      ) : null}
      {found ? (
        <>
          {empty ? (
            <p className="muted">{t("readingLife.nothing", { year })}</p>
          ) : (
            <section className="panel" aria-labelledby={`${id}-months`}>
              <h2 id={`${id}-months`} className="sr-only">
                {t("readingLife.measure")}
              </h2>
              <div className="year-measures" role="radiogroup" aria-labelledby={`${id}-months`}>
                {MEASURES.map((of) => (
                  <button key={of} type="button" role="radio" className="year-measure" aria-checked={measure === of} onClick={() => setMeasure(of)}>
                    <span className="year-measure-name">{t(MEASURE_NAMES[of])}</span>
                    <span className="year-measure-total">{say(of, total(of))}</span>
                  </button>
                ))}
              </div>
              <Columns
                named={`${id}-months`}
                heads={[t("readingLife.month"), t(MEASURE_NAMES[measure])]}
                columns={found.months.map((m, n) => ({ label: month(n, "narrow"), name: month(n, "long"), value: m[measure], said: say(measure, m[measure]) }))}
              />
            </section>
          )}
          <GoalsPart stamp={stamp} />
          {found.books.length ? (
            <section aria-labelledby={`${id}-books`}>
              <h2 id={`${id}-books`}>{t("readingLife.booksOf", { year })}</h2>
              <p className="muted small">{t("readingLife.booksHint")}</p>
              <div className="year-books">
                {found.books.map(({ id: one, on }, i) => {
                  const book = books.get(one);
                  return book ? (
                    <BookCard key={`${one}-${i}`} src={thumbUrl(lib, book)} book={book} subtitle={dayText(on, i18n.language, "short")} onOpen={onOpen} onMenu={onMenu} />
                  ) : (
                    <span key={`${one}-${i}`} className="book-place" aria-hidden="true">
                      <span className="cover" />
                      <span className="book-place-line" />
                    </span>
                  );
                })}
              </div>
            </section>
          ) : null}
          {found.undated ? <p className="muted small">{t("readingLife.undated", { n: number.format(found.undated) })}</p> : null}
          {found.authors.length || found.tags.length || found.languages.length ? (
            <section aria-labelledby={`${id}-most`}>
              <h2 id={`${id}-most`}>{t("readingLife.mostRead")}</h2>
              <div className="most-read-lists">
                <Most title={t("nav.authors")} counts={found.authors} />
                <Most title={t("nav.tags")} counts={found.tags} />
                <Most title={t("sort.fields.languages")} counts={found.languages} name={languageName} />
              </div>
            </section>
          ) : null}
          {rated ? (
            <section className="panel" aria-labelledby={`${id}-ratings`}>
              <h2 id={`${id}-ratings`}>{t("readingLife.ratings")}</h2>
              <Columns
                named={`${id}-ratings`}
                heads={[t("book.rating"), t("readingLife.books")]}
                columns={found.ratings.map((n, i) => ({
                  label: number.format((i + 1) / 2),
                  name: t("book.stars", { count: (i + 1) / 2, n: number.format((i + 1) / 2) }),
                  value: n,
                  said: number.format(n),
                }))}
              />
            </section>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
