import { describe, expect, it } from "vitest";
import { stopOf, type Shown } from "./stop";
import { currentStop, startTrail, step, visit } from "./trail";

type Page = "library" | "series";

/** The page shown, with the order chosen for its books beside it, as the library has it. */
function shown(view: Page, query: string, byRelevance: boolean, sort: string): Shown<Page> & { sort: string } {
  return { view, query, filters: { languages: ["en"] }, byRelevance, fromShelf: null, sort };
}

describe("a page kept for back and forward", () => {
  it("keeps the search and the place, never the order chosen", () => {
    const stop = stopOf(shown("library", "star", false, "title"), 1800);
    expect(stop).toEqual({ view: "library", query: "star", filters: { languages: ["en"] }, byRelevance: false, fromShelf: null, scroll: 1800, book: null });
    expect("sort" in stop).toBe(false);
  });

  it("brings back the order of relevance with the words, whatever order was chosen since", () => {
    // words typed, their best answers first; then the series, and an order chosen there
    let trail = startTrail(stopOf(shown("library", "", false, "added"), 0));
    trail = visit(trail, stopOf(shown("library", "star", true, "added"), 900), stopOf(shown("series", "", true, "added"), 0));
    const back = step(trail, stopOf(shown("series", "", false, "title"), 0), -1)!;
    expect(currentStop(back)).toEqual({ view: "library", query: "star", filters: { languages: ["en"] }, byRelevance: true, fromShelf: null, scroll: 900, book: null });
    // and forward again: the series as it was left, still with no order of its own
    const forward = step(back, currentStop(back), 1)!;
    expect(currentStop(forward)).toEqual({ view: "series", query: "", filters: { languages: ["en"] }, byRelevance: false, fromShelf: null, scroll: 0, book: null });
    expect("sort" in currentStop(forward)).toBe(false);
  });

  it("keeps the first book seen at the top of a list, to find the place by it", () => {
    // (session 25: books may come or go before one comes back; the book holds the place, not the pixels)
    const stop = stopOf(shown("library", "", false, "added"), 1800, 42);
    expect(stop.book).toBe(42);
    expect(stop.scroll).toBe(1800);
  });
});
