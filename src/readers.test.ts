import { describe, expect, it } from "vitest";
import { heldCount, type ReaderBook } from "./readers";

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
