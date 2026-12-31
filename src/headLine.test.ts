// How the Library's head is laid out by what it has room for (`headLine.ts`), and what the home page's
// rows of covers hold. Nothing makes a page scroll sideways in a narrow window (the maintainer's
// trial of 0.9.0 on 2026-12-20, at 900 px), and a low window keeps the head on one row (lot D of
// `docs/DESIGN-AUDIT.md`).
import { describe, expect, it } from "vitest";
import { headLayout, lineWidth, settledRoom, WHOLE, type HeadMeasure } from "./headLine";
import { stylesheet } from "./testing/stylesheet";

/** The head's parts as measured in a browser, in French. */
const PARTS = { title: 215, view: 188, order: 177, group: 121, filters: 82, add: 153, more: 38, plus: 38 };
/** A window of 1,280 by 820, and one of 900 by 600, whose title is smaller and whose parts are closer. */
const tall = (room: number, more: Partial<HeadMeasure> = {}): HeadMeasure => ({ low: false, room, gap: 16, between: 16, ...PARTS, ...more });
const low = (room: number, more: Partial<HeadMeasure> = {}): HeadMeasure => ({ low: true, room, gap: 8, between: 8, ...PARTS, title: 152, ...more });

describe("the Library's head", () => {
  it("is one row while everything fits beside the title", () => {
    expect(headLayout(tall(1090))).toEqual(WHOLE);
    expect(headLayout(low(1000))).toEqual(WHOLE);
  });

  it("puts its controls on a row of their own, whole, in a window that has the height", () => {
    expect(headLayout(tall(930))).toEqual({ rows: 2, fold: 0, plus: false, wrapped: false });
    // folded only where even that row is too short
    expect(headLayout(tall(600))).toEqual({ rows: 2, fold: 1, plus: false, wrapped: false });
    expect(headLayout(tall(400))).toEqual({ rows: 2, fold: 2, plus: false, wrapped: false });
  });

  it("keeps one row in a low window: “Group by” folds, then “Add books…” is a “+”, then the order folds", () => {
    expect(headLayout(low(850))).toEqual({ rows: 1, fold: 1, plus: false, wrapped: false });
    expect(headLayout(low(748))).toEqual({ rows: 1, fold: 1, plus: true, wrapped: false });
    expect(headLayout(low(550))).toEqual({ rows: 1, fold: 2, plus: true, wrapped: false });
    // a window 400 wide: the title and “+”, the controls under them
    expect(headLayout(low(348, { title: 152 }))).toEqual({ rows: 2, fold: 2, plus: true, wrapped: false });
  });

  it("folds the view too, last, rather than put the filters on a second row (400 by 600, the interface at 130 %)", () => {
    expect(headLayout(low(268))).toEqual({ rows: 2, fold: 3, plus: true, wrapped: false });
    expect(headLayout(tall(268))).toEqual({ rows: 2, fold: 3, plus: true, wrapped: false });
  });

  it("goes on several rows when even the line folded is too long, instead of past the page's edge", () => {
    expect(headLayout(low(268, { filters: 260 }))).toEqual({ rows: 2, fold: 3, plus: true, wrapped: true });
  });

  it("does not go back and forth with the scroll bar its own height brings and takes away", () => {
    // (Ukrainian, 400 by 600: folded for 348 the head is shorter, the bar goes, there are 360)
    expect(settledRoom(360, 348)).toBe(348);
    expect(settledRoom(348, 360)).toBe(348);
    expect(settledRoom(400, 348)).toBe(400);
    expect(settledRoom(360, null)).toBe(360);
  });

  it("never asks for more room than there is", () => {
    for (const low of [true, false])
      for (let room = 270; room < 1200; room += 7) {
        const m = { ...tall(room), low };
        const { rows, fold, plus, wrapped } = headLayout(m);
        expect(wrapped, `${room}`).toBe(false);
        const controls = lineWidth([...(fold < 3 ? [m.view] : []), ...(fold < 2 ? [m.order] : []), fold ? m.more : m.group, m.filters], m.between);
        const add = plus ? m.plus : m.add;
        expect(rows === 1 ? lineWidth([m.title, controls, add], m.gap) : Math.max(controls, lineWidth([m.title, add], m.gap)), `${room}`).toBeLessThanOrEqual(room + 1);
      }
  });

  it("changes nothing where nothing is laid out (as in the tests' window)", () => {
    expect(headLayout({ low: false, room: 1000, gap: 0, between: 0, title: 1000, view: 1000, order: 1000, group: 1000, filters: 1000, add: 1000, more: 44, plus: 44 })).toEqual(WHOLE);
  });

  it("is let onto several rows by the stylesheet, only when it is told to", () => {
    const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css).toMatch(/\.library-head > \.head-actions\s*\{[^}]*flex-wrap:\s*nowrap/);
    expect(css).toMatch(/\.library-head > \.head-actions\[data-wrap\]\s*\{[^}]*flex-wrap:\s*wrap/);
  });
});

describe("the home page's rows of covers", () => {
  it("are the box of what is placed inside their covers, so that it does not reach past the page", () => {
    const css = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(css).toMatch(/(?:^|\})\s*\.home-covers\s*\{[^}]*position:\s*relative/);
    expect(css).toMatch(/(?:^|\})\s*\.home-covers\s*\{[^}]*overflow-x:\s*auto/);
  });
});
