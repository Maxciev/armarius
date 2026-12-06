import { describe, expect, it } from "vitest";
import type { Book, LibraryView } from "./types";
import { LibraryLine } from "./libraryLine";

function book(id: number, title: string, more: Partial<Book> = {}): Book {
  return {
    id,
    title,
    sort: title,
    authors: [],
    authorSort: "",
    series: null,
    seriesIndex: 1,
    customSeries: [],
    tags: [],
    languages: [],
    formats: [],
    pubdate: null,
    added: null,
    rating: null,
    hasCover: false,
    hasComments: false,
    path: "",
    uuid: null,
    ...more,
  };
}

function view(books: Book[], folder = "D:/Books"): LibraryView {
  return { folder, folderReachable: true, importedAt: 0, thumbsDir: "", books, loadMs: 0 };
}

const titles = (shown: LibraryView | null) => shown?.books.map((b) => `${b.title}${b.read ? ` (${b.read})` : ""}`);

describe("the library's answers", () => {
  it("never let a late answer replace a newer one (reloading, reading the folder again, adding)", () => {
    const line = new LibraryLine();
    const reload = line.ask();
    const rescan = line.ask();
    // the reading of the folder answers first, with a book added since
    expect(titles(line.answer(rescan, view([book(1, "Mort"), book(2, "Eric")])))).toEqual(["Mort", "Eric"]);
    // the reload, asked before it, comes later: it is dropped
    expect(line.answer(reload, view([book(1, "Mort")]))).toBeNull();
    // a question asked after both is shown
    const added = line.ask();
    expect(titles(line.answer(added, view([book(1, "Mort"), book(2, "Eric"), book(3, "Guards! Guards!")])))).toEqual(["Mort", "Eric", "Guards! Guards!"]);
  });

  it("change one book alone, and keep that change over an answer asked before it", () => {
    const line = new LibraryLine();
    const first = line.answer(line.ask(), view([book(1, "Mort"), book(2, "Eric")]))!;
    const other = first.books[1];
    const reload = line.ask();
    const marked = line.change(first, [book(1, "Mort", { read: "read" })])!;
    expect(titles(marked)).toEqual(["Mort (read)", "Eric"]);
    // the other books are the same objects: nothing else is drawn again
    expect(marked.books[1]).toBe(other);
    // the reload asked before the mark comes back without it: the mark is put back on top
    expect(titles(line.answer(reload, view([book(1, "Mort"), book(2, "Eric")])))).toEqual(["Mort (read)", "Eric"]);
    // an answer asked after the mark holds it already
    expect(titles(line.answer(line.ask(), view([book(1, "Mort", { read: "read" }), book(2, "Eric")])))).toEqual(["Mort (read)", "Eric"]);
  });

  it("take out a book removed, even from an answer asked before it left", () => {
    const line = new LibraryLine();
    const first = line.answer(line.ask(), view([book(1, "Mort"), book(2, "Eric")]))!;
    const rescan = line.ask();
    expect(titles(line.drop(first, [2]))).toEqual(["Mort"]);
    expect(titles(line.answer(rescan, view([book(1, "Mort"), book(2, "Eric")])))).toEqual(["Mort"]);
  });

  it("forget the changes of another library", () => {
    const line = new LibraryLine();
    const first = line.answer(line.ask(), view([book(1, "Mort")]))!;
    const adopt = line.ask();
    line.drop(first, [1]);
    expect(titles(line.answer(adopt, view([book(1, "Dune")], "E:/Other"), true))).toEqual(["Dune"]);
  });

  it("take in a book that came from outside, and keep it over an answer asked before it came", () => {
    const line = new LibraryLine();
    const first = line.answer(line.ask(), view([book(1, "Mort"), book(2, "Eric")]))!;
    const reload = line.ask();
    // put back from the recycle bin while the library was being asked again
    const back = line.change(first, [book(3, "Sourcery")])!;
    expect(titles(back)).toEqual(["Mort", "Eric", "Sourcery"]);
    expect(back.books[0]).toBe(first.books[0]);
    expect(titles(line.answer(reload, view([book(1, "Mort"), book(2, "Eric")])))).toEqual(["Mort", "Eric", "Sourcery"]);
    // and an answer that has it already does not hold it twice
    expect(titles(line.answer(line.ask(), view([book(1, "Mort"), book(2, "Eric"), book(3, "Sourcery")])))).toEqual(["Mort", "Eric", "Sourcery"]);
  });
});
