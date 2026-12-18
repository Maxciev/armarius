// The books that come while a folder is taken in go after those shown (session N3 of the audit).
import { describe, expect, it } from "vitest";
import { grownGroups, grownIds } from "./asking";
import type { Grouped } from "./questions";

describe("the books that come while a folder is taken in", () => {
  it("go after those shown, in the order of the answer; those gone are taken out", () => {
    // the order asked would put 9 and 7 first: they come after
    expect(grownIds([3, 1, 2], [9, 3, 7, 1, 2])).toEqual([3, 1, 2, 9, 7]);
    expect(grownIds([3, 1, 2], [2, 3])).toEqual([3, 2]);
    expect(grownIds([], [5, 4])).toEqual([5, 4]);
  });

  it("on the wall grouped: each group where it was, its new books after its own, new groups last", () => {
    const shown: Grouped = {
      groups: [
        { name: "Lanterns", count: 2 },
        { name: null, count: 1 },
      ],
      ids: [1, 2, 3],
      books: 3,
      ranked: false,
      corrected: [],
    };
    const now: Grouped = {
      groups: [
        { name: "Anchors", count: 1 },
        { name: "Lanterns", count: 3 },
        { name: null, count: 2 },
      ],
      ids: [8, 4, 1, 2, 5, 3],
      books: 6,
      ranked: false,
      corrected: [],
    };
    const grown = grownGroups(shown, now);
    expect(grown.groups).toEqual([
      { name: "Lanterns", count: 3 },
      { name: null, count: 2 },
      { name: "Anchors", count: 1 },
    ]);
    expect(grown.ids).toEqual([1, 2, 4, 3, 5, 8]);
    expect(grown.books).toBe(6);
  });
});
