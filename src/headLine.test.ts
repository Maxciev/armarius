// Nothing makes a page scroll sideways in a narrow window (the maintainer's trial of 0.9.0 on
// 2026-12-20, at 900 px): the Library's head goes on two rows when even its line with "Group by"
// folded is too long (a text size of 115 or 130 %, long words), and the home page's rows of covers
// hold what is placed inside their covers.
import { describe, expect, it } from "vitest";
import { headLayout, lineWidth, type HeadMeasure } from "./headLine";
import { stylesheet } from "./testing/stylesheet";

/** The head's controls as measured in a browser at 900 by 600, in French: the view, the order, "Group by", the filters, "Add books…". */
const WHOLE_100 = [182, 181, 160, 82, 153];
const FOLDED_100 = [182, 181, 38, 82, 153];
const FOLDED_130 = [235, 234, 49, 106, 199];
const TABLE_130 = [235, 234, 106, 199];
const GAP = 16;

const measure = (widths: number[], room: number, more: Partial<HeadMeasure> = {}): HeadMeasure => ({
  overflows: lineWidth(widths, GAP) > room + 1,
  wrapped: false,
  widths,
  gap: GAP,
  room,
  group: { at: 2, fold: "away" },
  wide: 0,
  ...more,
});

describe("the Library's head", () => {
  it("stays on one line while it fits", () => {
    expect(headLayout(measure(WHOLE_100, 900))).toEqual({ folded: false, wrapped: false });
  });

  it("folds “Group by” first when the line is too long, still on one row", () => {
    expect(headLayout(measure(WHOLE_100, 723))).toEqual({ folded: true, wrapped: false });
    expect(headLayout(measure(FOLDED_100, 723, { group: { at: 2, fold: "more" }, wide: 160 }))).toEqual({ folded: true, wrapped: false });
  });

  it("goes on two rows when even the line folded is too long, instead of past the page's edge", () => {
    expect(headLayout(measure(FOLDED_130, 519, { group: { at: 2, fold: "more" }, wide: 210 }))).toEqual({ folded: true, wrapped: true });
    // drawn on two rows, it stays so while the line would not fit on one
    expect(headLayout(measure(FOLDED_130, 519, { overflows: false, wrapped: true, group: { at: 2, fold: "more" }, wide: 210 }))).toEqual({ folded: true, wrapped: true });
    // the table has no "Group by": two rows as well when its line is too long
    expect(headLayout(measure(TABLE_130, 519, { group: null }))).toEqual({ folded: false, wrapped: true });
  });

  it("comes back to one row, then unfolds, as the room grows", () => {
    const wrapped = { overflows: false, wrapped: true, group: { at: 2, fold: "more" as const }, wide: 160 };
    expect(headLayout(measure(FOLDED_100, 700, wrapped))).toEqual({ folded: true, wrapped: false });
    expect(headLayout(measure(FOLDED_100, 900, { group: { at: 2, fold: "more" }, wide: 160 }))).toEqual({ folded: false, wrapped: false });
    // on two rows with "Group by" whole (the table left for the wall): it folds first
    expect(headLayout(measure(WHOLE_100, 600, { overflows: false, wrapped: true }))).toEqual({ folded: true, wrapped: false });
  });

  it("changes nothing where nothing is laid out (a line that does not overflow, as in the tests' window)", () => {
    expect(headLayout({ overflows: false, wrapped: false, widths: [1000, 1000, 1000, 1000, 1000], gap: 0, room: 1000, group: { at: 2, fold: "away" }, wide: 0 })).toEqual({
      folded: false,
      wrapped: false,
    });
  });

  it("is let onto two rows by the stylesheet, only when it is told to", () => {
    const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css).toMatch(/\.head-actions\.one-line\s*\{[^}]*flex-wrap:\s*nowrap/);
    expect(css).toMatch(/\.head-actions\.one-line\[data-wrap\]\s*\{[^}]*flex-wrap:\s*wrap/);
  });
});

describe("the home page's rows of covers", () => {
  it("are the box of what is placed inside their covers, so that it does not reach past the page", () => {
    const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css).toMatch(/(?:^|\})\s*\.home-covers\s*\{[^}]*position:\s*relative/);
    expect(css).toMatch(/(?:^|\})\s*\.home-covers\s*\{[^}]*overflow-x:\s*auto/);
  });
});
