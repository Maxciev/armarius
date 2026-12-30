// The "To sort" page: types of the engine's proposals and helpers to show them.
import type { TFunction } from "i18next";
import i18n from "i18next";
import { identifierName } from "./identifiers";
import { isolated } from "./languages";
import { fmtIndex } from "./library";
import { normalizeLanguage } from "./metadata/languages";

export interface Message {
  code: string;
  params?: Record<string, unknown>;
}

export type Source = Message[];

export interface CoverSize {
  w: number;
  h: number;
}

export interface Proposed {
  title: string;
  authors: string[];
  series: string | null;
  seriesIndex: number | null;
  pubdate: string | null;
  commentsHtml: string | null;
  cycle?: string | null;
  cycleIndex?: number | null;
  tags?: string[] | null;
  languages: string[];
  /** The book's summary is another book's, an assistant says, and none takes its place. */
  summaryRemoved?: boolean;
  /** Identifiers of the book that are another book's, an assistant says: by kind, the value taken away. */
  identifiersRemoved?: Record<string, string>;
}

export interface CurrentView {
  title: string;
  authors: string[];
  series: string | null;
  seriesIndex: number | null;
  /** The cycle the book already has (absent from batches kept from earlier versions). */
  cycle?: string | null;
  cycleIndex?: number | null;
  pubdate: string | null;
  commentsLen: number;
  cover: CoverSize | null;
  formats: string[];
  tags: string[];
  languages: string[];
}

export interface Cover {
  key: string;
  w: number;
  h: number;
  kind: "apple" | "ol" | "gbooks" | "hardcover";
  scan: boolean;
  mine: boolean;
  thumb: string;
  full: string;
  store?: string;
  publisher?: string;
  year?: string;
  format?: string;
  sameIsbn: boolean;
}

/** The covers the sources hold for one book (the book page's "Change the cover"). */
export interface CoverSearch {
  covers: Cover[];
  recommended: string | null;
  current: CoverSize | null;
  warnings: Message[];
}

export interface CoverLink {
  w: number;
  h: number;
  label: Message | null;
  url: string;
}

export interface TitleQuestion {
  reason: Message;
  options: { title: string; label: Message }[];
  decided?: boolean;
}

export interface Decision {
  id: number;
  path: string;
  current: CurrentView;
  tagsReplace: boolean;
  kind: string | null;
  wookieepedia: string | null;
  wookLinks: CoverLink[];
  proposed: Proposed;
  sources: Record<string, Source>;
  flags: Message[];
  notes: Message[];
  covers: Cover[];
  coverRecommended: string | null;
  titleQuestion: TitleQuestion | null;
  /** In an order's batch: what each source's list says of the book's place (`SagaOrder.lists`). */
  places?: ListPlace[];
}

/** Which order numbers follow: the books' publication, the story's own time, or a list's. */
export type OrderNumbers = "published" | "story" | "listed";

/** A source's list of the works of a saga; a source may give several (one for each sub-series). */
export interface OrderList {
  source: string;
  /** The name the list has there. */
  name: string;
  /** What its numbers follow, "none" when it numbers nothing. */
  numbers: OrderNumbers | "none";
  /** How many works it lists. */
  works: number;
}

/** A book's place in one of those lists, named by its source and its name there. */
export interface ListPlace {
  source: string;
  name: string;
  /** null: the list has the book and gives it no number. */
  place: number | null;
  /** The part of the list the number counts in, when the list numbers each part by itself. */
  part?: string | null;
}

/** What an order's batch is about: one order for all the library's books of a saga. */
export interface SagaOrder {
  /** The saga's name, as it is written in the cards. */
  name: string;
  /** Where the cards have the saga: its number is that field's (the sub-series is then `series`). */
  field: "cycle" | "series";
  numbers: OrderNumbers;
  /** What the assistant says it read: names and addresses, shown as text, never opened. */
  read: string[];
  lists: OrderList[];
}

/** "applied": the choices are written into the library. */
export type ChoiceStatus = "pending" | "validated" | "skipped" | "applied";

export interface BookChoice {
  status: ChoiceStatus;
  refused: string[];
  cover: string | null;
  title: string | null;
  /** Other covers (their keys) to keep next to the book, in reserve. */
  reserve?: string[];
  /** The user agreed to let the book's own cover go when another replaces it; otherwise it is
   * kept in reserve. */
  dropCurrent?: boolean;
  /** Values typed in place of the proposal's ("My choice"), field by field. */
  own?: OwnValues;
  appliedAt?: number | null;
  /** The entry of the book's `history/` that writing the choices made, which undoing them takes back
   * ("" when none was made). Kept as it came when a choice is sent back. */
  history?: string;
}

/** A series or a cycle typed by hand: an empty name means none. */
export interface OwnSeries {
  name: string;
  index: number | null;
}

/** Values the user typed instead of taking the current or the proposed one. */
export interface OwnValues {
  title?: string;
  authors?: string[];
  series?: OwnSeries;
  cycle?: OwnSeries;
  /** "1987", "1987-11" or "1987-11-12". */
  pubdate?: string;
  /** The book's whole list of tags. */
  tags?: string[];
  /** The summary, as simple HTML paragraphs (see textToSummary). */
  comments?: string;
  /** The book's languages (ISO 639-2 codes, as the cards hold them). */
  languages?: string[];
}

export type OwnKey = keyof OwnValues;

/** The fields a value can be typed for. */
export const OWN_KEYS: readonly OwnKey[] = ["title", "authors", "series", "cycle", "pubdate", "comments", "tags", "languages"];

export function canTypeOwn(key: string): key is OwnKey {
  return (OWN_KEYS as readonly string[]).includes(key);
}

/** Languages offered where one is chosen by hand (ISO 639-2 codes, as the cards hold them). */
export const LANGUAGE_CODES = [
  "eng",
  "fra",
  "deu",
  "spa",
  "ita",
  "por",
  "nld",
  "rus",
  "ukr",
  "pol",
  "tur",
  "jpn",
  "kor",
  "zho",
  "ara",
  "heb",
  "swe",
  "dan",
  "nor",
  "fin",
  "ces",
  "hun",
  "ron",
  "ell",
  "cat",
  "lat",
];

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

/** What is being typed for a field: its text, and the number of a series or a cycle. For the
 * languages, the text is the main language's code; `others` are the book's other languages, kept. */
export interface OwnInput {
  text: string;
  index?: string;
  others?: string[];
}

export type OwnText = Partial<Record<OwnKey, OwnInput>>;

const AUTHORS_SEPARATOR = /\n/;
// commas of every script: Latin, Chinese and Japanese, Arabic
const TAGS_SEPARATOR = /[,\n、，،]/;

function splitList(text: string, separator: RegExp): string[] {
  return text
    .split(separator)
    .map((x) => x.trim())
    .filter(Boolean);
}

/** "1987-01-01" → "1987", "1987-11-01" → "1987-11": a date as it is typed. */
function typedDate(date: string | null | undefined): string {
  const d = (date ?? "").slice(0, 10);
  return d.endsWith("-01-01") ? d.slice(0, 4) : d.endsWith("-01") ? d.slice(0, 7) : d;
}

function typedIndex(index: number | null | undefined): string {
  return index === null || index === undefined ? "" : String(index);
}

/** The values kept with a choice, as they are shown to be edited again. */
export function ownTextOf(own: OwnValues | undefined): OwnText {
  const out: OwnText = {};
  if (!own) return out;
  if (own.title !== undefined) out.title = { text: own.title };
  if (own.authors) out.authors = { text: own.authors.join("\n") };
  if (own.series) out.series = { text: own.series.name, index: typedIndex(own.series.index) };
  if (own.cycle) out.cycle = { text: own.cycle.name, index: typedIndex(own.cycle.index) };
  if (own.pubdate !== undefined) out.pubdate = { text: typedDate(own.pubdate) };
  if (own.tags) out.tags = { text: own.tags.join(", ") };
  if (own.comments !== undefined) out.comments = { text: summaryToText(own.comments) };
  if (own.languages) out.languages = { text: own.languages[0] ?? "", others: own.languages.slice(1) };
  return out;
}

/** The main language and the others, as a list of languages is typed. */
function typedLanguages(languages: string[]): OwnInput {
  return { text: languages[0] ?? "", others: languages.slice(1) };
}

/** What writing the proposal does to the book's tags: the list it leaves the book, the tags it adds
 * and those it takes away. A list added to the book's own (`tagsReplace` false: the sources') takes
 * none away; one that takes their place (an assistant's) takes away those it leaves out. */
export function tagsChange(d: Decision): { left: string[]; added: string[]; removed: string[] } {
  const own = d.current.tags;
  const proposed = [...new Set(d.proposed.tags ?? [])];
  const added = proposed.filter((tag) => !own.includes(tag));
  const removed = d.tagsReplace ? own.filter((tag) => !proposed.includes(tag)) : [];
  return { left: d.tagsReplace ? proposed : [...own, ...added], added, removed };
}

/** What a field starts from when the user chooses to type it: the value they had picked. The
 * book's summary is not in the batch: it starts from `currentSummary`, when it was fetched. */
export function ownStart(d: Decision, key: OwnKey, fromProposal: boolean, currentSummary?: string | null): OwnInput {
  const c = d.current;
  const p = d.proposed;
  switch (key) {
    case "title":
      return { text: fromProposal ? p.title : c.title };
    case "authors":
      return { text: (fromProposal ? p.authors : c.authors).join("\n") };
    case "series":
      return fromProposal ? { text: p.series ?? "", index: p.series ? typedIndex(p.seriesIndex) : "" } : { text: c.series ?? "", index: c.series ? typedIndex(c.seriesIndex) : "" };
    case "cycle":
      return fromProposal ? { text: p.cycle ?? "", index: p.cycle ? typedIndex(p.cycleIndex) : "" } : { text: c.cycle ?? "", index: c.cycle ? typedIndex(c.cycleIndex) : "" };
    case "pubdate":
      return { text: typedDate(fromProposal ? p.pubdate : c.pubdate) };
    case "tags":
      return { text: (fromProposal ? tagsChange(d).left : c.tags).join(", ") };
    case "comments":
      if (fromProposal && p.summaryRemoved) return { text: "" };
      return { text: fromProposal && p.commentsHtml ? summaryToText(p.commentsHtml) : currentSummary ? summaryToText(currentSummary) : "" };
    case "languages":
      return typedLanguages(fromProposal ? p.languages : c.languages);
  }
}

/** A number typed by hand: "6", "2,5", "2.5"; null when nothing is typed, NaN when it is no number. */
export function typedNumber(text: string | undefined): number | null {
  const s = (text ?? "").trim().replace(",", ".");
  if (!s) return null;
  const n = Number(s);
  return Number.isFinite(n) && n >= 0 ? n : NaN;
}

const DATE = /^\d{4}(-(0[1-9]|1[0-2])(-(0[1-9]|[12]\d|3[01]))?)?$/;

/** The values typed, as they are kept with the choice, and what must be corrected (keys of messages). */
export function parseOwn(text: OwnText): { own: OwnValues; errors: Partial<Record<OwnKey, string>> } {
  const own: OwnValues = {};
  const errors: Partial<Record<OwnKey, string>> = {};
  for (const key of OWN_KEYS) {
    const input = text[key];
    if (!input) continue;
    const value = input.text.trim();
    switch (key) {
      case "title":
        if (value) own.title = value;
        else errors.title = "sort.ownRequired";
        break;
      case "authors": {
        const authors = splitList(input.text, AUTHORS_SEPARATOR);
        if (authors.length) own.authors = authors;
        else errors.authors = "sort.ownRequired";
        break;
      }
      case "series":
      case "cycle": {
        const index = typedNumber(input.index);
        if (Number.isNaN(index)) errors[key] = "sort.ownBadNumber";
        else own[key] = { name: value, index: value ? index : null };
        break;
      }
      case "pubdate":
        if (DATE.test(value) && Number(value.slice(0, 4)) > 0) own.pubdate = value;
        else errors.pubdate = value ? "sort.ownBadDate" : "sort.ownRequired";
        break;
      case "tags":
        own.tags = splitList(input.text, TAGS_SEPARATOR);
        break;
      case "comments":
        if (value) own.comments = textToSummary(input.text);
        else errors.comments = "sort.ownRequired";
        break;
      case "languages":
        if (value) own.languages = [value, ...(input.others ?? []).filter((l) => l !== value)];
        else errors.languages = "sort.ownRequired";
        break;
    }
  }
  return { own, errors };
}

/** What writing a batch's validated books did. */
export interface BatchOutcome {
  applied: { book: number; fields: string[]; cover: boolean; folder: string }[];
  failed: { book: number; title: string; code: string; detail: string }[];
}

export interface ReviewBatch {
  id: string;
  name: string;
  source: string;
  openedAt: number;
  batch: { minCoverHeight: number; cycleColumn: string | null; books: Decision[] };
  choices: Record<string, BookChoice>;
  /** True for a batch made in the app from books of the library. */
  libraryIds?: boolean;
  /**
   * For such a batch: the number each of its books has in the library now (batch number →
   * library number). The two differ once the index was built again; a book that left the
   * library has none.
   */
  inLibrary?: Record<string, number>;
  /** What went wrong while the sources were asked: results are missing. */
  warnings?: Message[];
  /** How long asking the sources took, book by book (seconds, in all and source by source). */
  timings?: Record<string, { seconds: number; sources: [string, number][] }>;
  /** How many times a book was decided again on an assistant's words (absent when none was). */
  revisions?: Record<string, number>;
  /** "order": the order of a saga, shown as one list (`order` says which). Absent for any other. */
  kind?: "order";
  order?: SagaOrder;
}

/** Which proposal of a book the user has under their eyes: sent with a choice, which the Rust side
 * refuses (`batchChanged`) when the book was decided again since. */
export function revisionOf(batch: ReviewBatch, id: number): number {
  return batch.revisions?.[String(id)] ?? 0;
}

export interface BatchSummary {
  id: string;
  name: string;
  source: string;
  openedAt: number;
  books: number;
  validated: number;
  applied: number;
  flagged: number;
  /** As in `ReviewBatch`. */
  kind?: "order";
}

export const EMPTY_CHOICE: BookChoice = { status: "pending", refused: [], cover: null, title: null, reserve: [], own: {} };

export function choiceOf(batch: ReviewBatch, id: number): BookChoice {
  return { ...EMPTY_CHOICE, ...(batch.choices[String(id)] ?? {}) };
}

function list(items: string[]): string {
  return new Intl.ListFormat(i18n.language, { style: "short", type: "conjunction" }).format(items);
}

export function languageName(code: string): string {
  const iso = normalizeLanguage(code) ?? code;
  try {
    return new Intl.DisplayNames(i18n.language, { type: "language" }).of(iso) ?? code;
  } catch {
    return code;
  }
}

const TAG_SOURCES: Record<string, string> = { apple: "Apple Books", hardcover: "Hardcover", gbooks: "Google Books", ol: "Open Library" };

/** A message from the engine in the user's language. */
export function renderMessage(t: TFunction, msg: Message): string {
  const p: Record<string, unknown> = { ...(msg.params ?? {}) };
  switch (msg.code) {
    case "text":
      // (words of someone's own, in whatever language: apart from the line they are in)
      return i18n.dir() === "rtl" ? isolated(String(p.text ?? "")) : String(p.text ?? "");
    case "tagsVote": {
      const tags = (p.tags as { tag: string; sources: string[] }[]) ?? [];
      p.list = tags.map((x) => `${x.tag} (${list(x.sources.map((s) => TAG_SOURCES[s] ?? t("sort.currentTags")))})`).join("; ");
      break;
    }
    case "tagsUnsure":
      p.tags = list((p.tags as string[]) ?? []);
      break;
    case "languageMismatch":
      p.declared = list(((p.declared as string[]) ?? []).map(languageName));
      p.text = languageName(String(p.text ?? ""));
      break;
    case "wikiDateDiffers":
      p.source = renderSource(t, (p.source as Source) ?? []);
      break;
    case "sagaChronology":
      p.era = p.era ? ` (${p.era})` : "";
      break;
    case "aiPlacement":
      if (!p.note) return t("sort.settledByAssistant");
      if (i18n.dir() === "rtl") p.note = isolated(String(p.note));
      break;
  }
  return t(`sort.msg.${msg.code}`, { ...p, defaultValue: msg.code });
}

/** The names of a value's sources, each once: an assistant gives a reason for each field it speaks of. */
export function renderSource(t: TFunction, source: Source | undefined): string {
  return [...new Set((source ?? []).map((m) => renderMessage(t, m)))].join(" + ");
}

/** What an assistant said for a value, in its own words, each reason once. */
export function reasonsOf(sources: Source[]): string[] {
  return [
    ...new Set(
      sources
        .flat()
        .filter((m) => m.code === "assistant")
        .map((m) => String(m.params?.reason ?? "").trim())
        .filter(Boolean),
    ),
  ];
}

/** An assistant spoke of this book: a value proposed is its own, or the engine says so. */
export function isAssisted(d: Decision): boolean {
  return d.flags.some((f) => f.code === "aiPlacement") || Object.values(d.sources).some((s) => s.some((m) => m.code === "assistant"));
}

/** What an alert is about, for those whose words need numbers that are no longer there. */
const ALERT_ABOUT: Record<string, string> = {
  isfdbCycleRank: "sort.fields.cycle",
  hcRank: "sort.fields.series",
  hcSeriesOnly: "sort.fields.series",
  hcSeriesNoNumber: "sort.fields.series",
  pagesRank: "sort.fields.series",
  hcDateDiffers: "sort.fields.pubdate",
  isfdbHcDate: "sort.fields.pubdate",
  wikiDateDiffers: "sort.fields.pubdate",
  languageMismatch: "sort.fields.languages",
  tagsUnsure: "sort.fields.tags",
  noHdBest: "sort.cover",
  noHdSmall: "sort.cover",
  wookHd: "sort.cover",
};

/**
 * The alerts an assistant set aside, in words, from the one alert it cannot (`aiPlacement`). Only
 * their codes are kept: an alert that names values ("ISFDB says 6") is said by what it is about.
 */
export function droppedAlerts(t: TFunction, flag: Message): string[] {
  const codes = flag.code === "aiPlacement" && Array.isArray(flag.params?.dropped) ? (flag.params.dropped as string[]) : [];
  return [...new Set(codes.map((code) => (ALERT_ABOUT[code] ? t("sort.droppedOn", { field: t(ALERT_ABOUT[code]) }) : renderMessage(t, { code }))))];
}

/** "1987-11-01" → "November 1987"; "1987-01-01" (year only) → "1987". */
export function fmtPubdate(date: string | null | undefined): string {
  if (!date) return "";
  const d = date.slice(0, 10);
  if (d.length < 7) return d.slice(0, 4);
  if (d.slice(5, 7) === "01" && d.slice(8, 10) === "01") return d.slice(0, 4);
  const month = new Date(`${d.slice(0, 7)}-01T00:00:00Z`);
  // a date that is not one (a card written by hand, another program) is shown as it is, not refused
  if (Number.isNaN(month.getTime())) return d;
  return new Intl.DateTimeFormat(i18n.language, { year: "numeric", month: "long", timeZone: "UTC" }).format(month);
}

/** A name whose first letter is of a writing read from the right (Hebrew, Arabic, Syriac, Thaana, N'Ko…). */
const FROM_THE_RIGHT = /^[^\p{L}]*[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc]/u;

export function seriesText(t: TFunction, name: string | null | undefined, index: number | null | undefined): string {
  if (!name) return "";
  if (index === null || index === undefined) return name;
  const number = fmtIndex(index);
  if (i18n.dir() !== "rtl") {
    // (the same the other way: a name written from the right would turn the line round, and "n° 1"
    // would stand before it: U+200E, and the name set apart)
    return FROM_THE_RIGHT.test(name) ? `\u200e${t("sort.seriesNumber", { series: isolated(name), index: number })}` : t("sort.seriesNumber", { series: name, index: number });
  }
  // a language written from the right: a name in Latin letters would turn the line round, so the
  // line says its way first (U+200F, drawn as nothing), and the name is set apart in it
  return `\u200f${t("sort.seriesNumber", { series: isolated(name), index: number })}`;
}

export type FieldKey = "title" | "authors" | "series" | "cycle" | "pubdate" | "comments" | "tags" | "languages" | "identifiers";

export interface FieldRow {
  key: FieldKey;
  current: string;
  proposed: string;
  changed: boolean;
  source: string;
  /** Why, in an assistant's own words, when it proposed the value. */
  reasons: string[];
  /** Tags: those the proposal adds to the book's own, and those it takes away. */
  added?: string[];
  removed?: string[];
}

const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** The table of changes for one book. */
export function fieldRows(t: TFunction, d: Decision): FieldRow[] {
  const c = d.current;
  const p = d.proposed;
  // the first of these fields that has a source says it; an assistant that spoke of another (a
  // series' number alone) is said beside it
  const src = (...keys: string[]) => {
    const all = keys.map((k) => d.sources[k] ?? []);
    const first = all.find((s) => s.length) ?? [];
    const assistant = first.some((m) => m.code === "assistant") ? [] : all.flat().filter((m) => m.code === "assistant");
    return { source: renderSource(t, [...first, ...assistant]), reasons: reasonsOf(all) };
  };
  const rows: FieldRow[] = [
    { key: "title", current: c.title, proposed: p.title, changed: c.title !== p.title, ...src("title") },
    { key: "authors", current: list(c.authors), proposed: list(p.authors), changed: !same(c.authors, p.authors), ...src("authors") },
    {
      key: "series",
      current: seriesText(t, c.series, c.series ? c.seriesIndex : null),
      proposed: seriesText(t, p.series, p.series ? p.seriesIndex : null),
      changed: (c.series ?? "") !== (p.series ?? "") || (!!p.series && c.seriesIndex !== p.seriesIndex),
      ...src("series", "seriesIndex"),
    },
  ];
  // the cycle is always shown, so that one can be typed where the sources say nothing; a proposal
  // without a cycle leaves the book's own alone
  rows.push({
    key: "cycle",
    current: seriesText(t, c.cycle, c.cycle ? c.cycleIndex : null),
    proposed: seriesText(t, p.cycle, p.cycleIndex),
    changed: !!p.cycle && ((c.cycle ?? "") !== p.cycle || (c.cycleIndex ?? null) !== (p.cycleIndex ?? null)),
    ...src("cycle", "cycleIndex"),
  });
  const pubChanged = (c.pubdate ?? "").slice(0, 10) !== (p.pubdate ?? "").slice(0, 10);
  rows.push({ key: "pubdate", current: fmtPubdate(c.pubdate), proposed: fmtPubdate(p.pubdate), changed: pubChanged, ...src("pubdate") });
  rows.push({
    key: "comments",
    current: c.commentsLen ? t("sort.summaryLen", { count: c.commentsLen }) : "",
    proposed: p.commentsHtml ? t("sort.newSummary", { count: textLength(p.commentsHtml) }) : p.summaryRemoved ? "" : t("sort.kept"),
    changed: !!p.commentsHtml || !!p.summaryRemoved,
    ...src("comments"),
  });
  if (p.tags) {
    // the list the book is left with, as it is written: a list that adds nothing and takes nothing
    // away is no change, whatever it holds
    const { left, added, removed } = tagsChange(d);
    rows.push({ key: "tags", current: c.tags.join(", "), proposed: left.join(", "), changed: added.length + removed.length > 0, added, removed, ...src("tags") });
  }
  rows.push({
    key: "languages",
    current: list(c.languages.map(languageName)),
    proposed: list(p.languages.map(languageName)),
    changed: !same([...c.languages].sort(), [...p.languages].sort()),
    ...src("languages"),
  });
  // only those said to be another book's: the others stay, and nothing is said of them
  const wrong = Object.entries(p.identifiersRemoved ?? {});
  if (wrong.length) {
    rows.push({ key: "identifiers", current: wrong.map(([kind, value]) => `${identifierName(kind)} ${value}`).join(", "), proposed: "", changed: true, ...src("identifiers") });
  }
  return rows;
}

/** Keeps only bare formatting tags (no attributes): the summary comes from a batch folder. A line's end may be written `<br/>`. */
export function safeSummary(html: string): string {
  return html.replace(/<(?!\/?(?:p|br|b|i|em|strong)>|br\s*\/\s*>)[^>]*>/gi, "");
}

export function textLength(html: string): number {
  return html.replace(/<[^>]+>/g, "").length;
}

/** A cover's label: where it comes from and which edition. */
export function coverLabel(t: TFunction, c: Cover): string {
  const parts: string[] = [];
  switch (c.kind) {
    case "apple":
      parts.push(`Apple Books ${c.store ?? ""}`.trim());
      if (c.mine) parts.push(t("sort.yourEdition"));
      break;
    case "ol":
      parts.push("Open Library");
      if (c.publisher || c.year) parts.push([c.publisher, c.year].filter(Boolean).join(" "));
      if (c.scan) parts.push(t("sort.scan"));
      break;
    case "gbooks":
      parts.push("Google Books");
      if (c.publisher) parts.push(c.publisher);
      break;
    case "hardcover":
      // (the edition's format is left out: "Hardcover · Hardcover" reads as a repetition)
      parts.push("Hardcover");
      if (c.publisher || c.year) parts.push([c.publisher, c.year].filter(Boolean).join(" "));
      if (c.sameIsbn) parts.push(t("sort.sameIsbn"));
      break;
  }
  return parts.join(" · ");
}

/** Whether two choices of a book come to the same: the values kept, typed and refused, and the covers. */
export function sameChoice(d: Decision, a: BookChoice, b: BookChoice): boolean {
  // (the values typed are compared as the boxes give them back: a summary kept goes through its box)
  const said = (c: BookChoice) => JSON.stringify([[...c.refused].sort(), chosenCover(d, c), c.title, [...(c.reserve ?? [])].sort(), !!c.dropCurrent, parseOwn(ownTextOf(c.own)).own]);
  return said(a) === said(b);
}

/** The cover the user has chosen: their pick, else the recommended one, else the current one. */
export function chosenCover(d: Decision, choice: BookChoice): string {
  return choice.cover ?? d.coverRecommended ?? "current";
}

/**
 * The engine's alerts that only say what the sources did not have (no summary, no better cover):
 * the book is left as it is there, and nothing in what is proposed is in doubt. Every other alert
 * ("please check", "choose it yourself", and any the engine adds later) makes a book doubtful.
 */
export const SAID_ONLY: readonly string[] = ["noSummary", "noSummaryInLanguage", "noBetterCover", "noHdBest", "noHdSmall", "wookCoversOnly", "wookHd"];

/**
 * A book of a batch is certain, and accepted with the others in one gesture ("Accept the 41
 * certain"), when it is still to check, no question of its title is left open, and every alert
 * the engine raised about it only says what the sources did not have (`SAID_ONLY`). What the
 * user chose for it already (a cover, a value typed) is kept. A book whose number in the library
 * is lost (`placed`) is never certain: it cannot be written.
 */
export function isCertain(batch: ReviewBatch, d: Decision): boolean {
  if (choiceOf(batch, d.id).status !== "pending") return false;
  if (batch.inLibrary && batch.inLibrary[String(d.id)] === undefined) return false;
  if (d.titleQuestion && !d.titleQuestion.decided) return false;
  return d.flags.every((f) => SAID_ONLY.includes(f.code));
}

/**
 * A book whose only doubt is that an assistant settled it: accepted with the others like it by a
 * gesture of their own ("Accept the 12 the assistant settled"), never with the certain ones.
 */
export function isSettled(batch: ReviewBatch, d: Decision): boolean {
  return d.flags.some((f) => f.code === "aiPlacement") && isCertain(batch, { ...d, flags: d.flags.filter((f) => f.code !== "aiPlacement") });
}

/** Fields that change, in a few words, for the list of books. */
export function changeSummary(t: TFunction, d: Decision): string {
  // (inside a list, a small letter; German keeps its nouns capital)
  const within = (name: string) => (i18n.language === "de" ? name : name.toLocaleLowerCase(i18n.language));
  const keys = fieldRows(t, d)
    .filter((r) => r.changed)
    .map((r) => within(t(`sort.fields.${r.key}`)));
  if (d.coverRecommended) keys.push(within(t("sort.cover")));
  return keys.length ? list(keys) : t("sort.nothingChanges");
}
