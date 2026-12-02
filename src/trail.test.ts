import { describe, expect, it } from "vitest";
import { TRAIL_LIMIT, amend, currentStop, previousStop, startTrail, step, visit } from "./trail";

describe("back and forward", () => {
  it("goes back to the page left, as it was left", () => {
    let trail = startTrail("library");
    trail = visit(trail, "library, scrolled", "series");
    expect(currentStop(trail)).toBe("series");
    const back = step(trail, "series", -1)!;
    expect(currentStop(back)).toBe("library, scrolled");
    expect(currentStop(step(back, "library, scrolled", 1)!)).toBe("series");
  });

  it("keeps the page as it is when one goes back from it", () => {
    const trail = visit(startTrail("library"), "library", "series");
    const back = step(trail, "series, by name", -1)!;
    expect(currentStop(step(back, "library", 1)!)).toBe("series, by name");
  });

  it("has nowhere to go at either end", () => {
    const trail = visit(startTrail("a"), "a", "b");
    expect(step(trail, "b", 1)).toBeNull();
    expect(step(step(trail, "b", -1)!, "a", -1)).toBeNull();
  });

  it("forgets the pages gone back from once another is opened", () => {
    let trail = visit(visit(startTrail("a"), "a", "b"), "b", "c");
    trail = step(step(trail, "c", -1)!, "b", -1)!;
    trail = visit(trail, "a", "d");
    expect(trail.stops).toEqual(["a", "d"]);
    expect(step(trail, "d", 1)).toBeNull();
  });

  it("passes over a page that is no longer there", () => {
    const trail = visit(visit(startTrail("a"), "a", "book removed"), "book removed", "c");
    const back = step(trail, "c", -1, (stop) => stop !== "book removed")!;
    expect(currentStop(back)).toBe("a");
    expect(step(visit(startTrail("gone"), "gone", "b"), "b", -1, (stop) => stop !== "gone")).toBeNull();
  });

  it("changes the page shown without adding a stop", () => {
    const trail = amend(visit(startTrail("a"), "a", "b"), "b, searched");
    expect(trail.stops).toEqual(["a", "b, searched"]);
    expect(previousStop(trail)).toBe("a");
    expect(previousStop(startTrail("a"))).toBeUndefined();
  });

  it("keeps a bounded number of pages", () => {
    let trail = startTrail(0);
    for (let n = 1; n <= TRAIL_LIMIT + 20; n++) trail = visit(trail, n - 1, n);
    expect(trail.stops).toHaveLength(TRAIL_LIMIT);
    expect(currentStop(trail)).toBe(TRAIL_LIMIT + 20);
    expect(trail.stops[0]).toBe(21);
  });
});
