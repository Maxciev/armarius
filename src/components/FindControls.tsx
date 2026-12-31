import { Suspense, lazy, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { NO_LANGUAGE, normalize, type LanguageCount } from "../library";
import { languageName } from "../sorting";
import { readerLabel, type KnownReader } from "../readers";
import { NO_READER, filterCount, tidy, toggled, type Correction, type Count, type Facets, type Filters } from "../finding";
import { askedAs, filterSaid, useFields, withFieldFilter } from "../ownFields";
import { OVER, useDismiss } from "../popover";

// (the parts of the library's own fields: read ahead with the pages, see `readAhead`)
export const loadFieldFilters = () => import("./FieldFilters");
const FieldFilters = lazy(loadFieldFilters);

/** A language as a label: a capital first letter even where language names take none. */
function languageLabel(code: string, t: TFunction, locale: string): string {
  if (code === NO_LANGUAGE) return t("library.noLanguage");
  const text = languageName(code);
  return text.charAt(0).toLocaleUpperCase(locale) + text.slice(1);
}

/** "★★★★ +": this many stars and more. */
function starsLabel(stars: number): string {
  return "★".repeat(stars) + (stars < 5 ? " +" : "");
}

/** The periods offered for "added": the last week, the last month, the last year. */
const ADDED = [7, 30, 365];

/** How many values a long list shows at once (tags, publishers): the rest is found by typing. */
const LIST_SHOWN = 60;

/** The marks of reading the panel offers, in their order. */
const READING = ["unread", "reading", "aside", "read"] as const;

/** How many languages are shown as buttons; more are a list found by typing. */
const LANGUAGES_AS_CHIPS = 8;

/** A list too long for chips (tags, publishers): what is chosen first, the rest found by typing. */
export function PickList({
  label,
  placeholder,
  counts,
  chosen,
  onToggle,
  shown = (value) => value,
  children,
}: {
  label: string;
  placeholder: string;
  counts: Count[];
  chosen: string[];
  onToggle: (value: string) => void;
  /** A value as it is read (a language's name for its code). */
  shown?: (value: string) => string;
  /** Under the list: what else narrows by it. */
  children?: ReactNode;
}) {
  const { i18n } = useTranslation();
  const [typed, setTyped] = useState("");
  const number = new Intl.NumberFormat(i18n.language);
  const wanted = normalize(typed);
  const books = new Map(counts.map((c) => [c.value, c.books]));
  // what is chosen stays in sight, even a value no book carries any more
  const others = counts.filter((c) => !chosen.includes(c.value) && (wanted === "" || normalize(shown(c.value)).includes(wanted)));
  const rows = [
    ...(wanted === "" ? chosen : chosen.filter((value) => normalize(shown(value)).includes(wanted))).map((value) => ({ value, books: books.get(value) ?? 0 })),
    ...others.slice(0, LIST_SHOWN),
  ];
  return (
    <section>
      <h2 dir="auto">{label}</h2>
      {counts.length > 10 ? (
        <input type="search" spellCheck={false} dir="auto" value={typed} placeholder={placeholder} aria-label={placeholder} onChange={(e) => setTyped(e.currentTarget.value)} />
      ) : null}
      <div className="filter-list">
        {rows.map((row) => (
          <label key={row.value} className="filter-row">
            <input type="checkbox" checked={chosen.includes(row.value)} onChange={() => onToggle(row.value)} />
            <bdi>{shown(row.value)}</bdi>
            <span className="muted">{number.format(row.books)}</span>
          </label>
        ))}
      </div>
      {others.length > LIST_SHOWN ? <p className="muted small">…</p> : null}
      {children}
    </section>
  );
}

interface PanelProps {
  facets: Facets | null;
  filters: Filters;
  onChange: (next: Filters) => void;
  readers: KnownReader[];
  /** False for a library whose books cannot be organized (calibre's, only read). */
  organizable: boolean;
  /** The languages of the library's books, the most books first. */
  languages?: LanguageCount[];
  /** At the foot of the panel: what is asked kept as a shelf. */
  foot?: ReactNode;
}

/**
 * The "Filters" button of the library and its panel: read or not, the language, tags, format,
 * rating, year, date added, organized or not, publisher, e-reader. What is chosen adds up; the
 * button says how many are set.
 */
export function FilterPanel({ facets, filters, onChange, readers, organizable, languages = [], foot }: PanelProps) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), box);
  const number = new Intl.NumberFormat(i18n.language);
  const set = (change: Partial<Filters>) => onChange(tidy({ ...filters, ...change }));
  const count = filterCount(filters);
  const own = useFields().length > 0;
  const year = (text: string) => {
    const value = Number.parseInt(text, 10);
    return Number.isFinite(value) ? value : undefined;
  };
  const chip = (key: string, pressed: boolean, label: ReactNode, onClick: () => void, title?: string) => (
    <button key={key} type="button" className="chip chip-small" aria-pressed={pressed} onClick={onClick} title={title} aria-label={title}>
      {label}
    </button>
  );

  return (
    <div className="chips filter-box" ref={box}>
      <button type="button" className="chip" aria-pressed={count > 0} aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        {t("find.filters")}
        {count ? <span className="filter-count">{number.format(count)}</span> : null}
        <span aria-hidden="true">▾</span>
      </button>
      {open && facets ? (
        <div className="filter-panel" {...OVER} role="dialog" aria-label={t("find.filters")}>
          <section>
            <h2>{t("book.readingLabel")}</h2>
            <div className="chips">
              {READING.map((mark) =>
                chip(mark, filters.read === mark, t(mark === "reading" ? "book.reading" : mark === "aside" ? "readingLife.aside" : `library.${mark}`), () =>
                  set({ read: filters.read === mark ? undefined : mark }),
                ),
              )}
            </div>
          </section>
          {languages.length > 1 || filters.languages?.length ? (
            languages.length > LANGUAGES_AS_CHIPS ? (
              <PickList
                label={t("library.language")}
                placeholder={t("library.language")}
                counts={languages.map((l) => ({ value: l.code, books: l.count }))}
                chosen={filters.languages ?? []}
                onToggle={(code) => set({ languages: toggled(filters.languages, code) })}
                shown={(code) => languageLabel(code, t, i18n.language)}
              />
            ) : (
              <section>
                <h2>{t("library.language")}</h2>
                <div className="chips">
                  {languages.map((l) =>
                    chip(
                      l.code,
                      !!filters.languages?.includes(l.code),
                      <>
                        {languageLabel(l.code, t, i18n.language)} <span className="muted">{number.format(l.count)}</span>
                      </>,
                      () => set({ languages: toggled(filters.languages, l.code) }),
                    ),
                  )}
                </div>
              </section>
            )
          ) : null}
          {facets.tags.length || filters.tags?.length ? (
            <PickList label={t("sort.fields.tags")} placeholder={t("find.tagsSearch")} counts={facets.tags} chosen={filters.tags ?? []} onToggle={(tag) => set({ tags: toggled(filters.tags, tag) })} />
          ) : null}
          {facets.formats.length > 1 || filters.formats?.length ? (
            <section>
              <h2>{t("table.formats")}</h2>
              <div className="chips">
                {facets.formats.map((f) =>
                  chip(
                    f.value,
                    !!filters.formats?.includes(f.value),
                    <>
                      {f.value} <span className="muted">{number.format(f.books)}</span>
                    </>,
                    () => set({ formats: toggled(filters.formats, f.value) }),
                  ),
                )}
              </div>
            </section>
          ) : null}
          <section>
            <h2>{t("book.rating")}</h2>
            <div className="chips">
              {[5, 4, 3, 2, 1].map((stars) =>
                chip(
                  String(stars),
                  filters.rating === stars,
                  starsLabel(stars),
                  () => set({ rating: filters.rating === stars ? undefined : stars }),
                  t("find.ratingAtLeast", { n: number.format(stars) }),
                ),
              )}
              {chip("none", filters.rating === 0, t("find.notRated"), () => set({ rating: filters.rating === 0 ? undefined : 0 }))}
            </div>
          </section>
          <section>
            <h2>{t("sort.fields.pubdate")}</h2>
            <div className="filter-years">
              <label>
                <span>{t("find.yearFrom")}</span>
                <input
                  type="number"
                  inputMode="numeric"
                  value={filters.yearFrom ?? ""}
                  placeholder={facets.yearFrom ? String(facets.yearFrom) : ""}
                  onChange={(e) => set({ yearFrom: year(e.currentTarget.value) })}
                />
              </label>
              <label>
                <span>{t("find.yearTo")}</span>
                <input
                  type="number"
                  inputMode="numeric"
                  value={filters.yearTo ?? ""}
                  placeholder={facets.yearTo ? String(facets.yearTo) : ""}
                  onChange={(e) => set({ yearTo: year(e.currentTarget.value) })}
                />
              </label>
            </div>
          </section>
          <section>
            <h2>{t("table.added")}</h2>
            <div className="chips">
              {ADDED.map((days) => chip(String(days), filters.addedDays === days, t(`find.added${days}`), () => set({ addedDays: filters.addedDays === days ? undefined : days })))}
            </div>
          </section>
          {organizable ? (
            <section>
              <h2>{t("find.organization")}</h2>
              <div className="chips">
                {chip("yes", filters.organized === true, t("find.organized"), () => set({ organized: filters.organized === true ? undefined : true }))}
                {chip("no", filters.organized === false, t("nav.toSort"), () => set({ organized: filters.organized === false ? undefined : false }))}
              </div>
            </section>
          ) : null}
          {facets.publishers.length || filters.publishers?.length ? (
            <PickList
              label={t("book.publisher")}
              placeholder={t("find.publisherSearch")}
              counts={facets.publishers}
              chosen={filters.publishers ?? []}
              onToggle={(publisher) => set({ publishers: toggled(filters.publishers, publisher) })}
            />
          ) : null}
          {own ? (
            <Suspense fallback={null}>
              <FieldFilters facets={facets} filters={filters} onChange={(fields) => set({ fields })} />
            </Suspense>
          ) : null}
          {readers.length ? (
            <section>
              <h2>{t("nav.reader")}</h2>
              <div className="chips">
                {readers.map((r) => chip(r.key, filters.reader === r.key, <bdi>{readerLabel(r)}</bdi>, () => set({ reader: filters.reader === r.key ? undefined : r.key })))}
                {chip(NO_READER, filters.reader === NO_READER, t("find.onNoReader"), () => set({ reader: filters.reader === NO_READER ? undefined : NO_READER }))}
              </div>
            </section>
          ) : null}
          {foot}
          <div className="filter-foot">
            <button type="button" className="link" onClick={() => onChange({})} disabled={filterCount(filters) === 0}>
              {t("find.clear")}
            </button>
            <button type="button" className="secondary" onClick={() => setOpen(false)}>
              {t("add.close")}
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

interface ActiveProps {
  filters: Filters;
  /** Absent: the filters are only shown (a shelf's search). */
  onChange?: (next: Filters) => void;
  readers: KnownReader[];
  /** Filters not listed here: they show elsewhere on the page. */
  skip?: (keyof Filters)[];
}

/** The filters that are set, each as a small label that takes it away when clicked. */
export function ActiveFilters({ filters, onChange, readers, skip = [] }: ActiveProps) {
  const { t, i18n } = useTranslation();
  const fields = useFields();
  const set = tidy(filters);
  const items: { key: string; label: string; next: Filters }[] = [];
  const add = (key: keyof Filters, label: string, change: Partial<Filters>, id = "") => {
    if (!skip.includes(key)) items.push({ key: `${key}:${id}`, label, next: tidy({ ...set, ...change }) });
  };
  if (set.read) add("read", t(set.read === "read" ? "library.read" : set.read === "unread" ? "library.unread" : set.read === "aside" ? "readingLife.aside" : "book.reading"), { read: undefined });
  for (const code of set.languages ?? []) add("languages", languageLabel(code, t, i18n.language), { languages: set.languages!.filter((l) => l !== code) }, code);
  for (const tag of set.tags ?? []) add("tags", tag, { tags: set.tags!.filter((x) => x !== tag) }, tag);
  for (const format of set.formats ?? []) add("formats", format, { formats: set.formats!.filter((f) => f !== format) }, format);
  if (set.rating !== undefined) add("rating", set.rating <= 0 ? t("find.notRated") : starsLabel(set.rating), { rating: undefined });
  if (set.yearFrom !== undefined && set.yearTo !== undefined) add("yearFrom", `${set.yearFrom}–${set.yearTo}`, { yearFrom: undefined, yearTo: undefined });
  else if (set.yearFrom !== undefined) add("yearFrom", t("find.since", { year: set.yearFrom }), { yearFrom: undefined });
  else if (set.yearTo !== undefined) add("yearTo", t("find.until", { year: set.yearTo }), { yearTo: undefined });
  if (set.addedDays !== undefined) add("addedDays", ADDED.includes(set.addedDays) ? t(`find.added${set.addedDays}`) : `${t("table.added")} ≤ ${set.addedDays}`, { addedDays: undefined });
  if (set.organized !== undefined) add("organized", t(set.organized ? "find.organized" : "nav.toSort"), { organized: undefined });
  for (const publisher of set.publishers ?? []) add("publishers", publisher, { publishers: set.publishers!.filter((p) => p !== publisher) }, publisher);
  const words = { yes: t("readerBooks.yes"), no: t("readerBooks.no"), language: i18n.language, filled: t("fields.filled"), notFilled: t("fields.notFilled") };
  for (const [id, filter] of Object.entries(set.fields ?? {})) {
    const field = fields.find((f) => f.id === id);
    // (a shelf's search may name a field removed since: said, so that it can be taken away)
    const said = field ? filterSaid(field, filter, words) : [{ said: t("fields.gone"), without: undefined }];
    for (const one of said) add("fields", one.said, { fields: withFieldFilter(set.fields, id, one.without) }, `${id}:${one.said}`);
  }
  if (set.reader) {
    const reader = readers.find((r) => r.key === set.reader);
    add("reader", set.reader === NO_READER ? t("find.onNoReader") : t("find.onReader", { name: reader ? readerLabel(reader) : set.reader }), { reader: undefined });
  }
  if (!items.length) return null;
  return (
    <div className="chips active-filters" role="group" aria-label={t("find.filters")}>
      {items.map((item) =>
        onChange ? (
          <button
            key={item.key}
            type="button"
            className="chip chip-small"
            title={t("find.remove", { filter: item.label })}
            aria-label={t("find.remove", { filter: item.label })}
            onClick={() => onChange(item.next)}
          >
            <bdi>{item.label}</bdi>
            <span aria-hidden="true">✕</span>
          </button>
        ) : (
          <span key={item.key} className="chip chip-small filter-shown">
            <bdi>{item.label}</bdi>
          </span>
        ),
      )}
      {onChange && items.length > 1 ? (
        <button type="button" className="link small" onClick={() => onChange(tidy(Object.fromEntries(Object.entries(set).filter(([key]) => skip.includes(key as keyof Filters)))))}>
          {t("find.clear")}
        </button>
      ) : null}
    </div>
  );
}

/** Says that a word typed was found nowhere, and which words were looked for in its place. */
export function Corrections({ corrected }: { corrected: Correction[] }) {
  const { t, i18n } = useTranslation();
  if (!corrected.length) return null;
  const list = new Intl.ListFormat(i18n.language, { type: "disjunction" });
  return (
    <p className="muted small corrections" role="status">
      {corrected.map((c) => t("find.corrected", { typed: c.typed, used: list.format(c.used) })).join(" ")}
    </p>
  );
}

/** What can be typed in the search box, by example; an example clicked is tried. */
const TIPS: { example: string; key: string }[] = [
  { example: "tag:fantasy", key: "tipField" },
  { example: '"le guin"', key: "tipTogether" },
  { example: "-vampire", key: "tipWithout" },
  { example: "rating:4+ read:no", key: "tipFacts" },
  { example: "year:1980..1999 lang:fr", key: "tipYears" },
];

/** The small "search tips" link under the search box, and the panel it opens. */
export function SearchTips({ onTry }: { onTry: (query: string) => void }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const own = useFields();
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), box);
  return (
    <div className="search-tips" ref={box}>
      <button type="button" className="link small" aria-haspopup="dialog" aria-expanded={open} onClick={() => setOpen((o) => !o)}>
        {t("find.tips")}
      </button>
      {open ? (
        <div className="tips-panel" {...OVER} role="dialog" aria-label={t("find.tips")}>
          <p>{t("find.tipEverywhere")}</p>
          <dl>
            {TIPS.map((tip) => (
              <div key={tip.key}>
                <dt>
                  <button
                    type="button"
                    className="link"
                    dir="ltr"
                    onClick={() => {
                      onTry(tip.example);
                      setOpen(false);
                    }}
                  >
                    <code>{tip.example}</code>
                  </button>
                </dt>
                <dd>{t(`find.${tip.key}`)}</dd>
              </div>
            ))}
          </dl>
          <p className="muted small" dir="ltr">
            title: author: series: tag: publisher: isbn: lang: format: rating: read: year: added: organized:
          </p>
          {own.length ? (
            <p className="muted small">
              {t("fields.tip")}{" "}
              {own.map((field) => (
                <bdi key={field.id}>{askedAs(field)}: </bdi>
              ))}
            </p>
          ) : null}
          <p className="muted small">{t("find.tipSlip")}</p>
        </div>
      ) : null}
    </div>
  );
}
