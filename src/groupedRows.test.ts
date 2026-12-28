import { describe, expect, it } from "vitest";
import { alongShelves, shelveGroups } from "./groupedRows";

const open = () => false;
/** What stands on each shelf, a group a letter: "a bb" is a book of the first group, then two of the second. */
const drawn = (counts: number[], cols: number, folded: (group: number) => boolean = open) =>
  shelveGroups(counts, cols, folded).shelves.map((shelf) => shelf.runs.map((run) => String.fromCharCode(97 + run.group).repeat(run.count)).join(" "));

describe("the groups of the wall on its shelves", () => {
  it("stands the small groups one after the other, none cut in two", () => {
    expect(drawn([1, 2, 3, 1, 4, 2], 6)).toEqual(["a bb ccc", "d eeee", "ff"]);
  });

  it("gives a group longer than a shelf shelves of its own, and keeps the groups' order", () => {
    expect(drawn([1, 8, 1, 1], 6)).toEqual(["a", "bbbbbb", "bb", "c d"]);
    // (exactly a shelf: small, and alone on it)
    expect(drawn([1, 6, 1], 6)).toEqual(["a", "bbbbbb", "c"]);
  });

  it("folds a long group only: a small one is not hidden by what was folded when the window was narrow", () => {
    expect(drawn([8, 2, 1], 6, () => true)).toEqual(["bb c"]);
    const { rows, heads } = shelveGroups([8, 2, 1], 6, () => true);
    expect(rows.map((row) => row.head)).toEqual([true, true, false]);
    expect(heads).toEqual([0, 1, 1]);
  });

  it("gives a name the room up to the next group's, the last one up to the shelf's end", () => {
    const [head] = shelveGroups([1, 2, 1], 6, open).rows;
    expect(head.runs.map(({ col, span }) => [col, span])).toEqual([
      [0, 1],
      [1, 2],
      [3, 3],
    ]);
  });

  it("says where each book shown is in the answer, a folded group's left out", () => {
    const { shelves } = shelveGroups([1, 8, 2], 6, (group) => group === 1);
    expect(shelves.map((shelf) => [shelf.at, shelf.count, shelf.runs.map((run) => run.from)])).toEqual([
      [0, 1, [0]],
      [1, 2, [9]],
    ]);
  });

  it("holds with one cover to a shelf, and with no group", () => {
    expect(drawn([1, 2, 1], 1)).toEqual(["a", "b", "b", "c"]);
    expect(shelveGroups([], 6, open)).toEqual({ rows: [], shelves: [], heads: [] });
  });
});

describe("the arrows on shelves unevenly full", () => {
  // six, then two, then five: the books 0 to 5, 6 and 7, 8 to 12
  const { shelves } = shelveGroups([6, 2, 5], 6, open);
  const on = (key: string, at: number, more = {}) => alongShelves(key, at, shelves, more);

  it("go to the book just above and just below, or to the shelf's last", () => {
    expect(on("ArrowDown", 1)).toBe(7);
    expect(on("ArrowDown", 4)).toBe(7);
    expect(on("ArrowDown", 7)).toBe(9);
    expect(on("ArrowUp", 12)).toBe(7);
    expect(on("ArrowUp", 6)).toBe(0);
    expect(on("ArrowUp", 3)).toBeNull();
    expect(on("ArrowDown", 9)).toBeNull();
  });

  it("go from one shelf to the next sideways, the other way round right to left", () => {
    expect(on("ArrowRight", 5)).toBe(6);
    expect(on("ArrowLeft", 8)).toBe(7);
    expect(on("ArrowRight", 8, { rtl: true })).toBe(7);
    expect(on("ArrowLeft", 0)).toBeNull();
  });

  it("go to a shelf's ends, to the wall's with Ctrl, and by a page of shelves", () => {
    expect(on("Home", 10)).toBe(8);
    expect(on("End", 6)).toBe(7);
    expect(on("Home", 10, { ctrl: true })).toBe(0);
    expect(on("End", 1, { ctrl: true })).toBe(12);
    expect(on("PageDown", 1, { page: 2 })).toBe(9);
    expect(on("PageDown", 9, { page: 2 })).toBe(12);
    expect(on("PageUp", 12, { page: 2 })).toBe(4);
    expect(on("a", 1)).toBeNull();
  });
});
