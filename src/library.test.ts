import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import { NO_LANGUAGE, bookLanguageKeys, inLanguage, languageCounts, normalize, searchText, wideMatch } from "./library";
import { askLocally } from "./questions";
import type { Filters } from "./finding";

let next = 1;
function book(title: string, more: Partial<Book> & { cycle?: [string, number | null] } = {}): Book {
  const { cycle, ...rest } = more;
  return {
    id: next++,
    title,
    sort: title,
    authors: ["R.A. Salvatore"],
    authorSort: "Salvatore, R.A.",
    series: null,
    seriesIndex: 1,
    customSeries: cycle ? [{ label: "cycle", name: "Cycle", value: cycle[0], index: cycle[1] }] : [],
    tags: [],
    languages: ["eng"],
    formats: ["EPUB"],
    pubdate: null,
    added: null,
    rating: null,
    hasCover: true,
    hasComments: false,
    path: "",
    uuid: null,
    ...rest,
  };
}

describe("the books of an author or a cycle, as the index answers them", () => {
  const books = [
    book("The Highwayman", { pubdate: "2004-01-01" }),
    book("Exile", { series: "Forgotten Realms", seriesIndex: 2, cycle: ["Dark Elf Trilogy", 2] }),
    book("Echoes of the Fourth Magic", { pubdate: "1990-01-01" }),
    book("Canticle", { series: "Forgotten Realms", seriesIndex: 9, cycle: ["Cleric Quintet", 1] }),
    book("Homeland", { series: "Forgotten Realms", seriesIndex: 1, cycle: ["Dark Elf Trilogy", 1] }),
    book("The Demon Awakens", { series: "Corona", seriesIndex: 1 }),
    book("Elminster", { authors: ["Ed Greenwood"], series: "Forgotten Realms", seriesIndex: 3 }),
    book("Stone of Tymora", { authors: ["R.A. Salvatore", "Geno Salvatore"], pubdate: "2008-01-01" }),
  ];
  // (an author's shelf asks the reading order, a cycle's the order of its numbers: `App.tsx`)
  const shelfBooks = (all: Book[], by: "author" | "cycle", name: string) => {
    const filters: Filters = by === "author" ? { author: name } : { cycle: name };
    const asked = askLocally(all, [], { query: "", filters, order: by === "author" ? "reading" : "cycleIndex", descending: false, relevance: false });
    return asked.ids.map((id) => all.find((b) => b.id === id)!);
  };

  it("lists an author's series in order, then the books on their own, oldest first", () => {
    expect(shelfBooks(books, "author", "R.A. Salvatore").map((b) => b.title)).toEqual([
      "The Demon Awakens",
      "Homeland",
      "Exile",
      "Canticle",
      "Echoes of the Fourth Magic",
      "The Highwayman",
      "Stone of Tymora",
    ]);
  });

  it("takes the author's name as it is written, co-authored books included", () => {
    expect(shelfBooks(books, "author", "Geno Salvatore").map((b) => b.title)).toEqual(["Stone of Tymora"]);
    expect(shelfBooks(books, "author", "Salvatore")).toEqual([]);
  });

  it("lists a cycle in its own order", () => {
    expect(shelfBooks(books, "cycle", "Dark Elf Trilogy").map((b) => b.title)).toEqual(["Homeland", "Exile"]);
  });
});

describe('the wide search of "To organize"', () => {
  const words = (q: string) => normalize(q).split(" ").filter(Boolean);
  const krynn = {
    title: "The History of Krynn: Vol III",
    authors: ["Dragon Lance"],
    series: null,
    customSeries: [],
    tags: ["Age of Dreams"],
    path: "Dragon Lance/The History of Krynn_ Vol III (1839)",
  };
  const twins = { title: "Time of the Twins", authors: ["Margaret Weis"], series: null, customSeries: [], tags: [], path: "Margaret Weis/Time of the Twins (1828)" };

  // (since session 26 the cards are searched by the index; the summaries, the palette's names
  // and the sources' answers still by this wide search)
  it("does not count spaces", () => {
    const text = searchText([krynn.title, ...krynn.authors].join(" "));
    expect(wideMatch(text, words("Dragonlance"))).toBe(true);
    expect(wideMatch(text, words("dragon lance"))).toBe(true);
    expect(wideMatch(searchText("Dragonlance Chronicles"), words("Dragon Lance"))).toBe(true);
  });

  it("needs every word", () => {
    expect(wideMatch(searchText([twins.title, ...twins.authors].join(" ")), words("dragonlance"))).toBe(false);
    expect(wideMatch(searchText("The dragons of Krynn"), words("krynn twins"))).toBe(false);
  });
});

describe("the languages of the library", () => {
  it("brings the codes of calibre and of the files together", () => {
    expect(bookLanguageKeys(book("A", { languages: ["fre", "fra", "FR"] }))).toEqual(["fr"]);
    expect(bookLanguageKeys(book("B", { languages: ["eng", "fr-CA"] }))).toEqual(["en", "fr"]);
  });

  it("puts a book with no language in its own group", () => {
    expect(bookLanguageKeys(book("C", { languages: [] }))).toEqual([NO_LANGUAGE]);
    expect(bookLanguageKeys(book("D", { languages: ["und", ""] }))).toEqual([NO_LANGUAGE]);
  });

  it("keeps a code it does not know as its own language", () => {
    expect(bookLanguageKeys(book("E", { languages: ["tlh"] }))).toEqual(["tlh"]);
  });

  it("counts the most common language first, the unknown one last", () => {
    const books = [
      book("1", { languages: [] }),
      book("2", { languages: [] }),
      book("3", { languages: [] }),
      book("4", { languages: ["fre"] }),
      book("5", { languages: ["eng"] }),
      book("6", { languages: ["eng", "fre"] }),
      book("7", { languages: ["eng"] }),
    ];
    expect(languageCounts(books)).toEqual([
      { code: "en", count: 3 },
      { code: "fr", count: 2 },
      { code: NO_LANGUAGE, count: 3 },
    ]);
  });

  it("shows a book in two languages under both", () => {
    const both = book("Bilingue", { languages: ["eng", "fre"] });
    expect(inLanguage(both, "fr")).toBe(true);
    expect(inLanguage(both, "en")).toBe(true);
    expect(inLanguage(both, "de")).toBe(false);
    expect(inLanguage(both, null)).toBe(true);
  });
});
