import { describe, expect, it } from "vitest";
import type { Book } from "./types";
import { DEFAULT_COLUMNS, LEAVING, MIN_COLUMN, ROOM, TABLE_COLUMNS, columnTemplate, fitting, floorOf, moveEdge, orderOfColumn, sameWidths, type TableColumn } from "./table";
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
  const asked = askLocally(books, [], { query: "", filters: {}, order: orderOfColumn(sort.column), descending: sort.descending, relevance: false, language });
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
    // two columns under their floors, in a window narrower than both: nothing moves, and that is told
    expect(sameWidths(moveEdge([171, 105], 0, 16, [200, 120]), [171, 105])).toBe(true);
    expect(sameWidths(moveEdge([171, 105], 0, -16, [200, 120]), [171, 105])).toBe(true);
    expect(sameWidths(moveEdge([240, 160], 0, 16, [200, 120]), [240, 160])).toBe(false);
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
    // (the title and the author keep their floors, whatever the widths given)
    expect(columnTemplate(["title", "authors", "series"], { title: 400.4 }, fallback, { ...shares, series: 200 })).toBe(`minmax(200px, 400fr) minmax(120px, 190fr) minmax(${MIN_COLUMN}px, 200fr)`);
  });

  it("shares a table narrower than the title's and the author's floors between the two, as their floors are", () => {
    const usual = { title: "minmax(200px, 2fr)", authors: "minmax(120px, 1.5fr)", series: "minmax(0, 1.6fr)" } as Record<TableColumn, string>;
    const shares = { title: 260, authors: 190, series: 200 } as Record<TableColumn, number>;
    // the two alone (a window under some 700): 200 and 120 pixels from 324 of table, their shares of it under
    expect(columnTemplate(["title", "authors"], {}, usual, shares)).toBe("minmax(min(200px, 62%), 2fr) minmax(min(120px, 37%), 1.5fr)");
    expect(columnTemplate(["title", "authors"], { title: 300, authors: 150 }, usual, shares)).toBe("minmax(min(200px, 62%), 300fr) minmax(min(120px, 37%), 150fr)");
    expect(columnTemplate(["title"], {}, usual, shares)).toBe("minmax(min(200px, 100%), 2fr)");
    // with any other column the table has the room of the three (`fitting`): the floors as they were
    expect(columnTemplate(["title", "authors", "series"], {}, usual, shares)).toBe("minmax(200px, 2fr) minmax(120px, 1.5fr) minmax(0, 1.6fr)");
    // a table whose columns do not all have a floor (the e-reader's, which scrolls in its own box)
    const reader = { floors: { title: 200, authors: 120 } as Partial<Record<TableColumn, number>> };
    expect(columnTemplate(["title", "authors", "formats"], {}, { ...usual, formats: "6rem" }, { ...shares, formats: 96 }, reader)).toBe("minmax(200px, 2fr) minmax(120px, 1.5fr) 6rem");
    expect(columnTemplate([], {}, usual, shares)).toBe("");
  });

  it("never narrows the title under 200 pixels nor the author under 120 by dragging an edge", () => {
    const floors = (["title", "authors", "series"] as TableColumn[]).map(floorOf);
    // widening the author: the series gives what it has above its own least
    expect(moveEdge([260, 190, 200], 1, 500, floors)).toEqual([260, 342, MIN_COLUMN]);
    // narrowing the title: it stops at 200
    expect(moveEdge([260, 190, 200], 0, -500, floors)).toEqual([200, 250, 200]);
    // widening the title: the author gives down to 120, then the series
    expect(moveEdge([260, 190, 200], 0, 500, floors)).toEqual([482, 120, MIN_COLUMN]);
  });
});

describe("the columns a narrow table shows (session 55 of the audit)", () => {
  it("shows the columns that fit at four widths, in a fixed order of leaving, and brings them back", () => {
    // the window of 1,280: the table some 930 pixels wide, every usual column
    expect(fitting(DEFAULT_COLUMNS, 930)).toEqual(DEFAULT_COLUMNS);
    // 900 by 600, the menu narrow: some 730
    expect(fitting(DEFAULT_COLUMNS, 730)).toEqual(["title", "authors", "series", "seriesIndex", "published", "formats"]);
    // narrower still: the series stays longest after the title and the author
    expect(fitting(DEFAULT_COLUMNS, 500)).toEqual(["title", "authors", "series"]);
    // too narrow even for them: the title and the author never leave
    expect(fitting(DEFAULT_COLUMNS, 250)).toEqual(["title", "authors"]);
    // every column chosen, at 1,100: the least needed leave first
    expect(fitting(TABLE_COLUMNS, 1100)).toEqual(["title", "authors", "series", "seriesIndex", "cycle", "cycleIndex", "published", "added", "formats"]);
    expect(fitting(TABLE_COLUMNS, 1400)).toEqual(TABLE_COLUMNS);
  });

  it("keeps the user's choice: a column away is still chosen, and the width not known yet shows all", () => {
    const chosen: TableColumn[] = ["title", "authors", "tags", "rating"];
    expect(fitting(chosen, 330)).toEqual(["title", "authors"]);
    expect(chosen).toEqual(["title", "authors", "tags", "rating"]);
    expect(fitting(chosen, 440)).toEqual(["title", "authors", "tags"]);
    expect(fitting(chosen, 0)).toEqual(chosen);
  });

  it("lets every column but the title and the author leave, and never shows them narrower than their floor", () => {
    expect(TABLE_COLUMNS.filter((c) => !LEAVING.includes(c))).toEqual(["title", "authors"]);
    expect(ROOM.title).toBeGreaterThanOrEqual(floorOf("title"));
    expect(ROOM.authors).toBeGreaterThanOrEqual(120);
    expect([floorOf("title"), floorOf("authors"), floorOf("series")]).toEqual([200, 120, MIN_COLUMN]);
  });
});
