import { convertFileSrc } from "@tauri-apps/api/core";
import type { Book, LibraryView } from "./types";

export const fmtInt = (n: number) => new Intl.NumberFormat("fr-FR").format(n);

/** Minuscules, sans accents ni ponctuation : pour la recherche. */
export function normalize(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, " ")
    .trim();
}

export function year(book: Book): string {
  return book.pubdate ? book.pubdate.slice(0, 4) : "";
}

export function fmtIndex(index: number | null | undefined): string {
  if (index === null || index === undefined) return "";
  return Number.isInteger(index) ? String(index) : String(Number(index.toFixed(2))).replace(".", ",");
}

export function thumbUrl(lib: LibraryView, book: Book): string | null {
  if (!book.hasCover) return null;
  const sep = lib.thumbsDir.includes("\\") ? "\\" : "/";
  return `${convertFileSrc(`${lib.thumbsDir}${sep}${book.id}.jpg`)}?v=${lib.importedAt}`;
}

/** Le premier « cycle » du livre (colonne calibre personnalisée de type série). */
export function cycleOf(book: Book) {
  return book.customSeries[0] ?? null;
}

export interface SeriesInfo {
  name: string;
  books: Book[];
  authors: string[];
  firstYear: string;
  lastYear: string;
}

export function buildSeries(books: Book[]): SeriesInfo[] {
  const map = new Map<string, Book[]>();
  for (const book of books) {
    if (!book.series) continue;
    const list = map.get(book.series);
    if (list) list.push(book);
    else map.set(book.series, [book]);
  }
  const out: SeriesInfo[] = [];
  for (const [name, list] of map) {
    list.sort((a, b) => a.seriesIndex - b.seriesIndex || a.sort.localeCompare(b.sort));
    const counts = new Map<string, number>();
    for (const book of list) for (const a of book.authors) counts.set(a, (counts.get(a) ?? 0) + 1);
    const authors = [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([a]) => a);
    const years = list.map(year).filter(Boolean).sort();
    out.push({ name, books: list, authors, firstYear: years[0] ?? "", lastYear: years[years.length - 1] ?? "" });
  }
  return out;
}

export type SortKey = "added" | "title" | "author" | "pubdate";

export const SORTS: { key: SortKey; label: string }[] = [
  { key: "added", label: "Ajoutés récemment" },
  { key: "title", label: "Titre" },
  { key: "author", label: "Auteur" },
  { key: "pubdate", label: "1re publication" },
];

const collator = new Intl.Collator("fr", { sensitivity: "base", numeric: true });

export function sortBooks(books: Book[], key: SortKey): Book[] {
  const list = [...books];
  switch (key) {
    case "added":
      return list.sort((a, b) => (b.added ?? "").localeCompare(a.added ?? "") || b.id - a.id);
    case "title":
      return list.sort((a, b) => collator.compare(a.sort, b.sort));
    case "author":
      return list.sort(
        (a, b) =>
          collator.compare(a.authorSort, b.authorSort) ||
          collator.compare(a.series ?? "", b.series ?? "") ||
          a.seriesIndex - b.seriesIndex ||
          collator.compare(a.sort, b.sort),
      );
    case "pubdate":
      return list.sort((a, b) => (a.pubdate ?? "9999").localeCompare(b.pubdate ?? "9999") || collator.compare(a.sort, b.sort));
  }
}

export function bookMatches(book: Book, words: string[]): boolean {
  if (words.length === 0) return true;
  const hay = normalize([book.title, ...book.authors, book.series ?? "", ...book.customSeries.map((c) => c.value)].join(" "));
  return words.every((w) => hay.includes(w));
}

/** Couleurs des cycles : nettes en clair comme en sombre, et distinctes aussi par la clarté. */
export const CYCLE_COLORS = ["#2263a0", "#c0661e", "#2f7a47", "#6a4fa3", "#9c3d3d", "#9a7b1c", "#1f7f86", "#a8467a"];
