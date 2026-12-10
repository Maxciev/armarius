import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import {
  NO_LANGUAGE,
  authorName,
  authorNames,
  bookLanguageKeys,
  buildAuthors,
  buildSeries,
  cardSearchText,
  inLanguage,
  languageCounts,
  normalize,
  personOf,
  personsOf,
  searchText,
  shelfBooks,
  splitAuthors,
  wideMatch,
} from "./library";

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

describe("the books of an author or a cycle", () => {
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

  it("does not count spaces", () => {
    const text = cardSearchText(krynn as unknown as Book);
    expect(wideMatch(text, words("Dragonlance"))).toBe(true);
    expect(wideMatch(text, words("dragon lance"))).toBe(true);
    expect(wideMatch(searchText("Dragonlance Chronicles"), words("Dragon Lance"))).toBe(true);
  });

  it("reads the tags and the folder", () => {
    expect(wideMatch(cardSearchText(krynn as unknown as Book), words("age of dreams"))).toBe(true);
    expect(wideMatch(cardSearchText(twins as unknown as Book), words("1828"))).toBe(true);
  });

  it("needs every word", () => {
    expect(wideMatch(cardSearchText(twins as unknown as Book), words("dragonlance"))).toBe(false);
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

describe("one author, their name written in other ways", () => {
  const books = [
    book("Rocannon's World", { authors: ["Ursula K. le Guin"], authorSort: "Guin, Ursula K. le", series: "Hainish", seriesIndex: 1 }),
    book("City of Illusions", { authors: ["Ursula K LeGuin"], authorSort: "LeGuin, Ursula K", series: "Hainish", seriesIndex: 3 }),
    book("Planet of Exile", { authors: ["Ursula K. le Guin"], authorSort: "Guin, Ursula K. le", series: "Hainish", seriesIndex: 2 }),
    book("Good Omens", { authors: ["Terry Pratchett", "Neil Gaiman", "NEIL GAIMAN"], authorSort: "Pratchett, Terry & Gaiman, Neil" }),
    book("Émile", { authors: ["Jean-Jacques  Rousseau"], authorSort: "" }),
    book("Emile", { authors: ["Jean Jacques Rousseau"], authorSort: "" }),
    book("Excession", { authors: ["Iain M. Banks"], authorSort: "" }),
    book("The Crow Road", { authors: ["Iain Banks"], authorSort: "" }),
  ];

  it("is one author, under the name the most of their books give them", () => {
    expect(buildAuthors(books).map((a) => [a.name, a.sort, a.books.map((b) => b.title), a.series])).toEqual([
      ["Ursula K. le Guin", "Guin, Ursula K. le", ["Rocannon's World", "Planet of Exile", "City of Illusions"], 1],
      ["Terry Pratchett", "Pratchett, Terry", ["Good Omens"], 0],
      // (named twice on the book: it is theirs once, under the name written first)
      ["Neil Gaiman", "Gaiman, Neil", ["Good Omens"], 0],
      // (a hyphen, a space more: one author; as many books each way: the first in plain order)
      ["Jean Jacques Rousseau", "Rousseau, Jean Jacques", ["Émile", "Emile"], 0],
      // a letter more is another name
      ["Iain M. Banks", "Banks, Iain M.", ["Excession"], 0],
      ["Iain Banks", "Banks, Iain", ["The Crow Road"], 0],
    ]);
    expect(personsOf(["Neil Gaiman", "Terry Pratchett", "NEIL GAIMAN."])).toEqual([
      ["neilgaiman", "Neil Gaiman"],
      ["terrypratchett", "Terry Pratchett"],
    ]);
  });

  it("is two when two are written in one name with ; or /", () => {
    expect(splitAuthors(["George R. R. Martin;Lisa Tuttle", "Ian Edginton / D'Israeli", " ; "])).toEqual(["George R. R. Martin", "Lisa Tuttle", "Ian Edginton", "D'Israeli"]);
    // (the comma parts a name turned round as well: kept)
    expect(splitAuthors(["Martin, George R. R."])).toEqual(["Martin, George R. R."]);
  });

  it("is the letters of their name, as the index has them", () => {
    // (the same names as `an_author_is_the_letters_of_their_name` in `folder/find.rs`)
    for (const name of ["Ursula K. Le Guin", "Ursula K. le Guin", "Ursula K Le Guin", "Ursula K. LeGuin", "URSULA K. LE GUIN"]) expect(personOf(name)).toBe("ursulakleguin");
    expect(personOf("R.A. Salvatore")).toBe(personOf("R. A. Salvatore"));
    expect(personOf("George R. R. Martin")).toBe(personOf("George R R Martin"));
    expect(personOf("Jean-Jacques Rousseau")).toBe(personOf("Jean Jacques Rousseau"));
    expect(personOf("Stanisław Lem")).toBe(personOf("Stanislaw Lem"));
    expect(personOf("J. R. R. トールキン")).toBe("jrrトールキン");
    expect(personOf("Iain M. Banks")).not.toBe(personOf("Iain Banks"));
    expect(personOf("Martin, George R. R.")).not.toBe(personOf("George R. R. Martin"));
    // the price: a short first name and initials
    expect(personOf("Ed Greenwood")).toBe(personOf("E. D. Greenwood"));
    expect(personOf("…")).toBe("…");
  });

  it("takes the first in plain order of the names as many books write", () => {
    const two = [book("A", { authors: ["jo walton"] }), book("B", { authors: ["Jo Walton"] })];
    expect(buildAuthors(two).map((a) => [a.name, a.books.length])).toEqual([["Jo Walton", 2]]);
    expect([...authorNames(two.reverse())]).toEqual([["jowalton", "Jo Walton"]]);
  });

  it("has one place among a series' authors", () => {
    expect(buildSeries(books).map((s) => [s.name, s.authors])).toEqual([["Hainish", ["Ursula K. le Guin"]]]);
  });

  it("has their books whichever way the name is written, and one name on their page", () => {
    const titles = ["Rocannon's World", "Planet of Exile", "City of Illusions"];
    expect(shelfBooks(books, "author", "Ursula K. Le Guin").map((b) => b.title)).toEqual(titles);
    expect(shelfBooks(books, "author", "Ursula K. le Guin").map((b) => b.title)).toEqual(titles);
    expect(authorName(books, "Ursula K. Le Guin")).toBe("Ursula K. le Guin");
    expect(authorName(books, "Nobody Here")).toBe("Nobody Here");
  });
});
