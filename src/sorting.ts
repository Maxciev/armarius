// The "To sort" page: types of the engine's proposals and helpers to show them.
import type { TFunction } from "i18next";
import i18n from "i18next";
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
}

export interface CurrentView {
  title: string;
  authors: string[];
  series: string | null;
  seriesIndex: number | null;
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
  appliedAt?: number | null;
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
  /** What went wrong while the sources were asked: results are missing. */
  warnings?: Message[];
  /** How long asking the sources took, book by book (seconds, in all and source by source). */
  timings?: Record<string, { seconds: number; sources: [string, number][] }>;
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
}

export const EMPTY_CHOICE: BookChoice = { status: "pending", refused: [], cover: null, title: null, reserve: [] };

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
      return String(p.text ?? "");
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
  }
  return t(`sort.msg.${msg.code}`, { ...p, defaultValue: msg.code });
}

export function renderSource(t: TFunction, source: Source | undefined): string {
  return (source ?? []).map((m) => renderMessage(t, m)).join(" + ");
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

function fmtIndex(n: number | null | undefined): string {
  if (n === null || n === undefined) return "";
  return new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 }).format(n);
}

export function seriesText(t: TFunction, name: string | null | undefined, index: number | null | undefined): string {
  if (!name) return "";
  return index === null || index === undefined ? name : t("sort.seriesNumber", { series: name, index: fmtIndex(index) });
}

export type FieldKey = "title" | "authors" | "series" | "cycle" | "pubdate" | "comments" | "tags" | "languages";

export interface FieldRow {
  key: FieldKey;
  current: string;
  proposed: string;
  changed: boolean;
  source: string;
}

const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** The table of changes for one book. */
export function fieldRows(t: TFunction, d: Decision): FieldRow[] {
  const c = d.current;
  const p = d.proposed;
  const src = (...keys: string[]) => renderSource(t, keys.map((k) => d.sources[k]).find((s) => s && s.length));
  const rows: FieldRow[] = [
    { key: "title", current: c.title, proposed: p.title, changed: c.title !== p.title, source: src("title") },
    { key: "authors", current: list(c.authors), proposed: list(p.authors), changed: !same(c.authors, p.authors), source: src("authors") },
    {
      key: "series",
      current: seriesText(t, c.series, c.series ? c.seriesIndex : null),
      proposed: seriesText(t, p.series, p.series ? p.seriesIndex : null),
      changed: (c.series ?? "") !== (p.series ?? "") || (!!p.series && c.seriesIndex !== p.seriesIndex),
      source: src("series", "seriesIndex"),
    },
  ];
  if (p.cycle !== undefined || p.cycleIndex !== undefined) {
    rows.push({ key: "cycle", current: "", proposed: seriesText(t, p.cycle, p.cycleIndex), changed: !!p.cycle, source: src("cycle", "cycleIndex") });
  }
  const pubChanged = (c.pubdate ?? "").slice(0, 10) !== (p.pubdate ?? "").slice(0, 10);
  rows.push({ key: "pubdate", current: fmtPubdate(c.pubdate), proposed: fmtPubdate(p.pubdate), changed: pubChanged, source: src("pubdate") });
  rows.push({
    key: "comments",
    current: c.commentsLen ? t("sort.summaryLen", { count: c.commentsLen }) : "",
    proposed: p.commentsHtml ? t("sort.newSummary", { count: textLength(p.commentsHtml) }) : t("sort.kept"),
    changed: !!p.commentsHtml,
    source: src("comments"),
  });
  if (p.tags) {
    rows.push({ key: "tags", current: c.tags.join(", "), proposed: p.tags.join(", "), changed: !same([...c.tags].sort(), [...p.tags].sort()), source: src("tags") });
  }
  rows.push({
    key: "languages",
    current: list(c.languages.map(languageName)),
    proposed: list(p.languages.map(languageName)),
    changed: !same([...c.languages].sort(), [...p.languages].sort()),
    source: src("languages"),
  });
  return rows;
}

/** Keeps only bare formatting tags (no attributes): the summary comes from a batch folder. */
export function safeSummary(html: string): string {
  return html.replace(/<(?!\/?(?:p|br|b|i|em|strong)>)[^>]*>/gi, "");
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

/** The cover the user has chosen: their pick, else the recommended one, else the current one. */
export function chosenCover(d: Decision, choice: BookChoice): string {
  return choice.cover ?? d.coverRecommended ?? "current";
}

/** Fields that change, in a few words, for the list of books. */
export function changeSummary(t: TFunction, d: Decision): string {
  const keys = fieldRows(t, d)
    .filter((r) => r.changed)
    .map((r) => t(`sort.fields.${r.key}`).toLocaleLowerCase(i18n.language));
  if (d.coverRecommended) keys.push(t("sort.cover").toLocaleLowerCase(i18n.language));
  return keys.length ? list(keys) : t("sort.nothingChanges");
}
