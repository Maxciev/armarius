import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import { MIN_COLUMN, TABLE_ORDERS, columnTemplate, moveEdge, type TableColumn } from "./table";
import { askLocally } from "./questions";

let next = 1;
function book(title: string, more: Partial<Book> & { cycle?: [string, number | null] } = {}): Book {
  const { cycle, ...rest } = more;
  return {
    id: next++,
    title,
    sort: title,
    authors: ["Brandon Sanderson"],
    authorSort: "Sanderson, Brandon",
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

const titles = (books: Book[]) => books.map((b) => b.title);

/** The books in a column's order, as the index answers the table (sessions 25 and 26: the table orders nothing itself). */
function sortForTable(books: Book[], sort: { column: TableColumn; descending: boolean }, language: string): Book[] {
  const asked = askLocally(books, [], { query: "", filters: {}, order: TABLE_ORDERS[sort.column], descending: sort.descending, relevance: false, language });
  return asked.ids.map((id) => books.find((b) => b.id === id)!);
}

describe("table sorting, by the index's orders", () => {
  const books = [
    book("Words of Radiance", { series: "Cosmere", seriesIndex: 12, cycle: ["Stormlight", 2] }),
    book("The Final Empire", { series: "Cosmere", seriesIndex: 3, cycle: ["Mistborn", 1] }),
    book("Elantris", { series: "Cosmere", seriesIndex: 1 }),
    book("The Way of Kings", { series: "Cosmere", seriesIndex: 9, cycle: ["Stormlight", 1] }),
    book("Steelheart", { series: "Reckoners", seriesIndex: 1 }),
    book("Tress of the Emerald Sea"),
    book("The Well of Ascension", { series: "Cosmere", seriesIndex: 4, cycle: ["Mistborn", 2] }),
  ];

  it("orders by cycle name, then by number inside each cycle", () => {
    expect(titles(sortForTable(books, { column: "cycle", descending: false }, "en"))).toEqual([
      "The Final Empire",
      "The Well of Ascension",
      "The Way of Kings",
      "Words of Radiance",
      // books outside any cycle come last, by their number in a series (a book in none first, as
      // the index has ordered this column since session 25), then by title
      "Tress of the Emerald Sea",
      "Elantris",
      "Steelheart",
    ]);
    // the other way round: the cycles from Z to A, each still in reading order, and the rest still last
    expect(titles(sortForTable(books, { column: "cycle", descending: true }, "en")).slice(0, 5)).toEqual([
      "The Way of Kings",
      "Words of Radiance",
      "The Final Empire",
      "The Well of Ascension",
      "Tress of the Emerald Sea",
    ]);
  });

  it("orders by series name, then by number", () => {
    expect(titles(sortForTable(books, { column: "series", descending: false }, "en"))).toEqual([
      "Elantris",
      "The Final Empire",
      "The Well of Ascension",
      "The Way of Kings",
      "Words of Radiance",
      "Steelheart",
      "Tress of the Emerald Sea",
    ]);
  });

  it("sorts numbers as numbers and leaves books without one last", () => {
    expect(titles(sortForTable(books, { column: "cycleIndex", descending: false }, "en")).slice(0, 4)).toEqual(["The Final Empire", "The Way of Kings", "The Well of Ascension", "Words of Radiance"]);
    expect(titles(sortForTable(books, { column: "seriesIndex", descending: true }, "en"))[0]).toBe("Words of Radiance");
    expect(titles(sortForTable(books, { column: "seriesIndex", descending: true }, "en")).slice(-1)).toEqual(["Tress of the Emerald Sea"]);
    // 12 after 9, not before it as text would have it
    const numbers = sortForTable(books, { column: "seriesIndex", descending: false }, "en").map((b) => b.seriesIndex);
    expect(numbers.slice(0, 6)).toEqual([1, 1, 3, 4, 9, 12]);
  });

  it("compares text in the user's language", () => {
    const french = [book("Zadig"), book("Émile"), book("emma"), book("Candide")];
    expect(titles(sortForTable(french, { column: "title", descending: false }, "fr"))).toEqual(["Candide", "Émile", "emma", "Zadig"]);
    expect(titles(sortForTable(french, { column: "title", descending: true }, "fr"))[0]).toBe("Zadig");
  });
});

describe("column widths", () => {
  it("moves the edge between two columns without changing the table's width", () => {
    expect(moveEdge([200, 100, 80], 0, 40)).toEqual([240, 60, 80]);
    expect(moveEdge([200, 100, 80], 1, -30)).toEqual([200, 70, 110]);
  });

  it("keeps both columns at least as wide as the narrowest allowed", () => {
    expect(moveEdge([200, 100], 0, 500)).toEqual([300 - MIN_COLUMN, MIN_COLUMN]);
    expect(moveEdge([200, 100], 0, -500)).toEqual([MIN_COLUMN, 300 - MIN_COLUMN]);
  });

  it("takes the room from the following columns once the next one is as narrow as it can be", () => {
    expect(moveEdge([100, 60, 100, 80], 0, 80)).toEqual([180, MIN_COLUMN, MIN_COLUMN, 64]);
    // narrowing: the columns before the edge narrow in turn, the next column gains it all
    expect(moveEdge([60, 100, 80], 1, -100)).toEqual([MIN_COLUMN, MIN_COLUMN, 144]);
    // no more room: the edge stops
    expect(moveEdge([60, 60], 0, 500)).toEqual([72, MIN_COLUMN]);
  });

  it("has no edge after the last column", () => {
    expect(moveEdge([200, 100], 1, 40)).toEqual([200, 100]);
  });

  it("uses the usual widths until a column is resized, then shares", () => {
    const fallback = { title: "2fr", authors: "1fr" } as Record<TableColumn, string>;
    const shares = { title: 260, authors: 190 } as Record<TableColumn, number>;
    expect(columnTemplate(["title", "authors"], {}, fallback, shares)).toBe("2fr 1fr");
    expect(columnTemplate(["title", "authors"], { title: 400.4 }, fallback, shares)).toBe(`minmax(${MIN_COLUMN}px, 400fr) minmax(${MIN_COLUMN}px, 190fr)`);
  });
});
