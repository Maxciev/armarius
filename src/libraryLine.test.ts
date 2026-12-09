import { describe, expect, it } from "vitest";
import type { LibraryView } from "./types";
import { LibraryLine } from "./libraryLine";

function view(books: number, folder = "D:/Books"): LibraryView {
  return { folder, folderReachable: true, importedAt: 0, thumbsDir: "", books, loadMs: 0 };
}

describe("the library's answers", () => {
  it("never let a late answer replace a newer one (reloading, reading the folder again, adding)", () => {
    const line = new LibraryLine();
    const reload = line.ask();
    const rescan = line.ask();
    // the reading of the folder answers first, with a book added since
    expect(line.answer(rescan, view(2))?.books).toBe(2);
    // the reload, asked before it, comes later: it is dropped
    expect(line.answer(reload, view(1))).toBeNull();
    // a question asked after both is shown
    const added = line.ask();
    expect(line.answer(added, view(3))?.books).toBe(3);
  });

  it("show another library once it is answered", () => {
    const line = new LibraryLine();
    line.answer(line.ask(), view(1));
    const adopt = line.ask();
    expect(line.answer(adopt, view(5, "E:/Other"))?.folder).toBe("E:/Other");
  });
});
