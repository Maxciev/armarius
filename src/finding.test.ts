import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import { NO_READER, asking, facetsLocally, filterCount, findLocally, pieces, sameSearch, tidy, toggled } from "./finding";

let next = 1;
function book(title: string, more: Partial<Book> = {}): Book {
  return {
    id: next++,
    title,
    sort: title,
    authors: ["Terry Pratchett"],
    authorSort: "Pratchett, Terry",
    series: null,
    seriesIndex: 1,
    customSeries: [],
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
    ...more,
  };
}

const NOW = Date.parse("2026-12-02T12:00:00Z");
const mort = book("Mort", { series: "Discworld", tags: ["Fantasy", "Humour"], pubdate: "1987-11-12", rating: 10, read: "read", organized: true, added: "2026-11-30T10:00:00Z" });
const dispossessed = book("Les Dépossédés", { authors: ["Ursula K. Le Guin"], tags: ["Science Fiction"], languages: ["fra"], pubdate: "1974-05-01", rating: 8, read: "reading", added: "2026-06-01T10:00:00Z" });
const hobbit = book("The Hobbit", { authors: ["J.R.R. Tolkien"], tags: ["Fantasy"], formats: ["EPUB", "PDF"], pubdate: "1937-09-21", added: "2025-01-01T10:00:00Z" });
const heart = book("Le Cœur cousu", { authors: ["Carole Martinez"], languages: [], pubdate: "2007-02-01", rating: 6 });
const books = [mort, dispossessed, hobbit, heart];
const titles = (query: string, filters = {}, readers: Parameters<typeof findLocally>[3] = []) =>
  findLocally(books, query, filters, readers, NOW).map((id) => books.find((b) => b.id === id)!.title);

describe("what is typed", () => {
  it("is cut in words, words kept together, fields and words left out", () => {
    expect(pieces('le guin tag:"science fiction" -vampire rating:4+')).toEqual([
      { negate: false, field: null, value: "le" },
      { negate: false, field: null, value: "guin" },
      { negate: false, field: "tag", value: "science fiction" },
      { negate: true, field: null, value: "vampire" },
      { negate: false, field: "rating", value: "4+" },
    ]);
    expect(pieces("«le guin» -author:tolkien")).toEqual([
      { negate: false, field: null, value: "le guin" },
      { negate: true, field: "author", value: "tolkien" },
    ]);
    expect(pieces("   ")).toEqual([]);
  });
});

describe("the plain search, without the index", () => {
  it("finds words wherever they are, without accents or capitals", () => {
    expect(titles("depossedes")).toEqual(["Les Dépossédés"]);
    expect(titles("pratchett disc")).toEqual(["Mort"]);
    expect(titles("coeur")).toEqual(["Le Cœur cousu"]);
    expect(titles("fantasy")).toEqual(["Mort", "The Hobbit"]);
    expect(titles("pdf")).toEqual(["The Hobbit"]);
    expect(titles("fantasy -tolkien")).toEqual(["Mort"]);
    expect(titles("nothing")).toEqual([]);
  });

  it("finds by field", () => {
    expect(titles("tag:fantasy")).toEqual(["Mort", "The Hobbit"]);
    expect(titles("-tag:fantasy")).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
    expect(titles('author:"le guin"')).toEqual(["Les Dépossédés"]);
    expect(titles("series:disc")).toEqual(["Mort"]);
    expect(titles("format:pdf")).toEqual(["The Hobbit"]);
    expect(titles("lang:fr")).toEqual(["Les Dépossédés"]);
    expect(titles("lang:none")).toEqual(["Le Cœur cousu"]);
    expect(titles("rating:4+")).toEqual(["Mort", "Les Dépossédés"]);
    expect(titles("rating:3")).toEqual(["Le Cœur cousu"]);
    expect(titles("rating:none")).toEqual(["The Hobbit"]);
    expect(titles("read:yes")).toEqual(["Mort"]);
    expect(titles("read:reading")).toEqual(["Les Dépossédés"]);
    expect(titles("read:no")).toEqual(["Les Dépossédés", "The Hobbit", "Le Cœur cousu"]);
    expect(titles("year:1970..1990")).toEqual(["Mort", "Les Dépossédés"]);
    expect(titles("year:<1950")).toEqual(["The Hobbit"]);
    expect(titles("organized:yes")).toEqual(["Mort"]);
    // a field that is not one is words like the others
    expect(titles("mort:x")).toEqual([]);
  });

  it("adds the filters up", () => {
    expect(titles("", { tags: ["Fantasy"] })).toEqual(["Mort", "The Hobbit"]);
    expect(titles("", { tags: ["Fantasy", "Humour"] })).toEqual(["Mort"]);
    expect(titles("", { tags: ["Fantasy"], formats: ["PDF"] })).toEqual(["The Hobbit"]);
    expect(titles("", { read: "unread", rating: 3 })).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
    expect(titles("", { rating: 0 })).toEqual(["The Hobbit"]);
    expect(titles("", { languages: ["fr", "und"] })).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
    expect(titles("", { yearFrom: 1970, yearTo: 1990 })).toEqual(["Mort", "Les Dépossédés"]);
    expect(titles("", { addedDays: 7 })).toEqual(["Mort"]);
    expect(titles("", { organized: false })).toEqual(["Les Dépossédés", "The Hobbit", "Le Cœur cousu"]);
    expect(titles("hobbit", { tags: ["Humour"] })).toEqual([]);
  });

  it("knows what is on which e-reader", () => {
    const readers = [
      { key: "kobo", name: "Kobo", profile: "kobo", seenAt: "", books: [mort.id, hobbit.id] },
      { key: "kindle", name: "Kindle", profile: "kindle", seenAt: "", books: [hobbit.id] },
    ];
    expect(titles("", { reader: "kobo" }, readers)).toEqual(["Mort", "The Hobbit"]);
    expect(titles("", { reader: "kindle" }, readers)).toEqual(["The Hobbit"]);
    expect(titles("", { reader: NO_READER }, readers)).toEqual(["Les Dépossédés", "Le Cœur cousu"]);
  });
});

describe("the filters", () => {
  it("are counted without what is not set", () => {
    expect(tidy({ tags: [], read: undefined, rating: 0, yearFrom: Number.NaN })).toEqual({ rating: 0 });
    expect(filterCount({})).toBe(0);
    expect(filterCount({ tags: ["a", "b"], yearFrom: 1990, yearTo: 1999, organized: false })).toBe(3);
    expect(asking("  ", {})).toBe(false);
    expect(asking("", { rating: 0 })).toBe(true);
    expect(toggled(["a"], "b")).toEqual(["a", "b"]);
    expect(toggled(["a", "b"], "a")).toEqual(["b"]);
  });

  it("make the same search whatever their order", () => {
    expect(sameSearch({ query: " mort ", filters: { tags: ["a"], read: "read" } }, { query: "mort", filters: { read: "read", tags: ["a"], formats: [] } })).toBe(true);
    expect(sameSearch({ query: "mort", filters: {} }, { query: "mort", filters: { rating: 0 } })).toBe(false);
  });

  it("go by what the library holds", () => {
    const facets = facetsLocally(books);
    expect(facets.books).toBe(4);
    expect(facets.tags[0]).toEqual({ value: "Fantasy", books: 2 });
    expect(facets.formats).toEqual([
      { value: "EPUB", books: 4 },
      { value: "PDF", books: 1 },
    ]);
    expect([facets.yearFrom, facets.yearTo, facets.rated, facets.read, facets.reading, facets.organized]).toEqual([1937, 2007, 3, 1, 1, 1]);
  });
});
