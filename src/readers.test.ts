import { describe, expect, it } from "vitest";
import { heldCount, readerRows, removeQuestion, sortedRows, type ReaderBook } from "./readers";

const book = (path: string, id: number | null): ReaderBook => ({ path, title: path, authors: [], book: id, source: "armarius", read: null, outdated: [] });

describe("heldCount", () => {
  it("counts what was read on the reader", () => {
    expect(heldCount([book("a", 1), book("b", null)], [])).toEqual({ all: 2, mine: 1 });
  });
  it("adds the books sent since", () => {
    expect(heldCount([], [1, 2, 3, 4])).toEqual({ all: 4, mine: 4 });
  });
  it("does not count twice a book sent again", () => {
    expect(heldCount([book("a", 1), book("b", null)], [1, 2])).toEqual({ all: 3, mine: 2 });
  });
});

describe("the table of a reader's books", () => {
  const shelf: ReaderBook[] = [
    { ...book("Book 10", 1), series: "Lanterns", seriesIndex: 10, format: "EPUB", size: 300 },
    { ...book("Book 2", null), series: "Lanterns", seriesIndex: 2, format: "PDF", size: 100 },
    { ...book("Book 1", 2), series: null, seriesIndex: 4, format: "", size: null },
  ];
  const rows = readerRows(shelf, (path) => shelf.findIndex((b) => b.path === path) + 1);
  const titles = (column: Parameters<typeof sortedRows>[1], descending = false) => sortedRows(rows, column, descending, "en").map((r) => r.title);

  it("orders words as people do, and puts an empty value last both ways", () => {
    expect(titles("title")).toEqual(["Book 1", "Book 2", "Book 10"]);
    expect(titles("title", true)).toEqual(["Book 10", "Book 2", "Book 1"]);
    expect(titles("series")).toEqual(["Book 2", "Book 10", "Book 1"]);
    expect(titles("series", true)).toEqual(["Book 10", "Book 2", "Book 1"]);
    expect(titles("size")).toEqual(["Book 2", "Book 10", "Book 1"]);
    expect(titles("format", true)).toEqual(["Book 2", "Book 10", "Book 1"]);
    // the books the library does not have first
    expect(titles("library")).toEqual(["Book 2", "Book 1", "Book 10"]);
    // a number without a series is not shown
    expect(rows[2].seriesIndex).toBeNull();
  });

  it("asks before removing, saying how many and which the library does not have", () => {
    const keys = (chosen: typeof rows) => removeQuestion(chosen).map((part) => `${part.key} ${part.count}`);
    expect(keys([rows[1]])).toEqual(["readerBooks.ask 1", "readerBooks.askNoneMine 1", "readerBooks.forGood 1"]);
    expect(keys(rows)).toEqual(["readerBooks.ask 3", "readerBooks.askSomeMine 1", "readerBooks.forGood 3"]);
    expect(keys([rows[0], rows[2]])).toEqual(["readerBooks.ask 2", "readerBooks.askAllMine 2", "readerBooks.forGood 2"]);
  });
});
