import { describe, expect, it } from "vitest";
import { NO_RUN, NOTHING, allOf, among, ranged, targets, ticked, toggled } from "./selection";

const ORDER = [10, 20, 30, 40, 50];
const chosen = (ids: Iterable<number>) => [...ids].sort((a, b) => a - b);

describe("choosing several books", () => {
  it("adds and removes a book with Ctrl and a click", () => {
    const one = toggled(NOTHING, 20);
    expect(chosen(one.ids)).toEqual([20]);
    const two = toggled(one, 40);
    expect(chosen(two.ids)).toEqual([20, 40]);
    expect(chosen(toggled(two, 20).ids)).toEqual([40]);
  });

  it("takes a range from the book last chosen, in the order shown", () => {
    const range = ranged(toggled(NOTHING, 20), ORDER, 40);
    expect(chosen(range.ids)).toEqual([20, 30, 40]);
    // the range starts at the same book when another end is clicked, backwards too
    expect(chosen(ranged(range, ORDER, 10).ids)).toEqual([10, 20]);
  });

  it("starts a range where the keyboard is when no book was chosen", () => {
    expect(chosen(ranged(NOTHING, ORDER, 50, { from: 30 }).ids)).toEqual([30, 40, 50]);
    expect(chosen(ranged(NOTHING, ORDER, 30).ids)).toEqual([30]);
  });

  it("adds a range to what was chosen with Ctrl held too", () => {
    const start = toggled(toggled(NOTHING, 10), 40);
    expect(chosen(ranged(start, ORDER, 50, { keep: true }).ids)).toEqual([10, 40, 50]);
    expect(chosen(ranged(start, ORDER, 50).ids)).toEqual([40, 50]);
  });

  it("forgets a start that is no longer shown", () => {
    const start = toggled(NOTHING, 99);
    expect(chosen(ranged(start, ORDER, 30).ids)).toEqual([30]);
  });

  it("chooses every book shown", () => {
    expect(chosen(allOf(ORDER).ids)).toEqual(ORDER);
  });

  it("drops the books that left the page", () => {
    const start = ranged(toggled(NOTHING, 20), ORDER, 40);
    const left = among(start, new Set([10, 20, 50]));
    expect(chosen(left.ids)).toEqual([20]);
    expect(left.anchor).toBe(20);
    // nothing left the page: the same selection, not a copy
    expect(among(start, new Set(ORDER))).toBe(start);
  });

  it("acts on all the books chosen, or on the one pointed at when it is not among them", () => {
    const start = ranged(toggled(NOTHING, 20), ORDER, 40);
    expect(chosen(targets(start, 30))).toEqual([20, 30, 40]);
    expect(targets(start, 50)).toEqual([50]);
  });
});

describe("boxes ticked by runs", () => {
  const ORDERED = [1, 2, 3, 4, 5, 6, 7, 8];
  const all = () => true;

  it("ticks a box alone, then a run from it, passing over what cannot be ticked", () => {
    const one = ticked(new Set(), NO_RUN, ORDERED, 2);
    expect(chosen(one.ids)).toEqual([2]);
    const run = ticked(one.ids, one.run, ORDERED, 6, { run: true, can: (id) => id !== 4 });
    expect(chosen(run.ids)).toEqual([2, 3, 5, 6]);
  });

  it("redraws the run from what was ticked before it: it grows and shrinks, upwards too", () => {
    const before = ticked(new Set([8]), NO_RUN, ORDERED, 5);
    const down = ticked(before.ids, before.run, ORDERED, 7, { run: true, can: all });
    expect(chosen(down.ids)).toEqual([5, 6, 7, 8]);
    const up = ticked(down.ids, down.run, ORDERED, 3, { run: true, can: all });
    expect(chosen(up.ids)).toEqual([3, 4, 5, 8]);
  });

  it("takes the run out when the line clicked was ticked", () => {
    const one = ticked(new Set([1, 2, 3, 4, 5, 6]), NO_RUN, ORDERED, 2);
    expect(chosen(one.ids)).toEqual([1, 3, 4, 5, 6]);
    expect(chosen(ticked(one.ids, one.run, ORDERED, 5, { run: true }).ids)).toEqual([1, 6]);
  });

  it("with the arrows, does to the run what was done to its first line", () => {
    const none = ticked(new Set(), NO_RUN, ORDERED, 4, { run: true, keys: true, from: 3 });
    expect(chosen(none.ids)).toEqual([3, 4]);
    const more = ticked(none.ids, none.run, ORDERED, 5, { run: true, keys: true, from: 4 });
    expect(chosen(more.ids)).toEqual([3, 4, 5]);
  });

  it("starts again from what is ticked once it was changed otherwise", () => {
    const one = ticked(new Set(), NO_RUN, ORDERED, 1);
    const run = ticked(one.ids, one.run, ORDERED, 3, { run: true });
    // (the books sent leave the list ticked: a new set)
    const after = ticked(new Set([7]), run.run, ORDERED, 2, { run: true });
    expect(chosen(after.ids)).toEqual([1, 2, 7]);
  });
});
