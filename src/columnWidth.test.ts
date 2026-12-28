// The menu's column keeps its width (28 December 2026). Sharpening a cover from "To organize", in
// Omarchy's theme, moved the whole window: the column, 248 px by its rule, was 273 px wide with two
// shelves of twenty letters in the menu, and 285 px once the work under way had made it scroll. A
// flex item is no narrower than what it holds can be made: a shelf's name was on one line, and the
// scroll bar's 12 px came on top. The window is not laid out here (jsdom has no layout): the rules
// that hold the width are read. Measured in a browser: the journal, at that date.

import { describe, expect, it } from "vitest";
import { rulesOf, stylesheet, type Rule } from "./testing/stylesheet";

const rules = rulesOf(stylesheet());

/** What `selector` is given for `property`, by the last block written for it alone, out of any query. */
function given(selector: string, property: string): string | undefined {
  return rules.filter((rule) => rule.selector === selector && !rule.media && property in rule.decls).pop()?.decls[property];
}

/** The blocks written inside `@supports (scrollbar-gutter: stable)`. */
function withGutter(): Rule[] {
  return rules.filter((rule) => rule.media?.replace(/\s+/g, " ") === "@supports (scrollbar-gutter: stable)");
}

describe("the menu's column keeps its width", () => {
  it("is 248 px wide whatever it holds", () => {
    expect(given(".sidebar", "flex")).toBe("0 0 248px");
    // (without it the column is as wide as its longest name, and its scroll bar is added to that)
    expect(given(".sidebar", "min-width")).toBe("0");
  });

  it("is not made wider by a narrow window's column either", () => {
    // (the column of signs and the column opened over the page are given a width, never a least one)
    for (const rule of rules.filter((r) => /^\.sidebar(\.[\w-]+)*$/.test(r.selector))) expect(rule.decls["min-width"] ?? "0", rule.selector).toBe("0");
  });

  it("keeps the place of its scroll bar, taken from its margin", () => {
    const kept = withGutter().find((rule) => rule.selector === ".sidebar:not(.rail) .sidebar-scroll");
    expect(kept, "no rule keeps the scroll bar's place").toBeDefined();
    expect(kept!.decls["scrollbar-gutter"]).toBe("stable");
    // the margin on the bar's side is the other side's, less the bar: what the column holds is of
    // one width whether it scrolls or not, and stands in the middle as before
    expect(kept!.decls["padding-inline-end"]).toBe("calc(var(--space-8) - var(--scroll-bar))");
    expect(given(".sidebar-scroll", "padding")).toMatch(/^var\(--space-\d+\) var\(--space-8\) /);
  });

  it("knows the scroll bar's width by one name", () => {
    expect(given(":root", "--scroll-bar")).toBe("12px");
    const bar = rules.find((rule) => rule.selector === "::-webkit-scrollbar");
    expect(bar?.decls.width).toBe("var(--scroll-bar)");
    expect(bar?.decls.height).toBe("var(--scroll-bar)");
  });
});

describe("what the column holds gives way to its width", () => {
  it("writes a shelf's long name on two lines, and cuts it after them", () => {
    const name = rules.find((rule) => rule.selector === ".nav-shelf .nav-name")?.decls;
    expect(name, "no rule for a shelf's name in the menu").toBeDefined();
    expect(name!["min-width"]).toBe("0");
    expect(name!.display).toBe("-webkit-box");
    expect(name!["-webkit-line-clamp"]).toBe("2");
    expect(name!.overflow).toBe("hidden");
    expect(name!["overflow-wrap"]).toBe("anywhere");
    // (one line, uncut, was what made the column as wide as the name)
    for (const rule of rules.filter((r) => /\.nav-shelf\b/.test(r.selector))) expect(rule.decls["white-space"], rule.selector).not.toBe("nowrap");
  });

  it("breaks a word longer than the column, in an entry's name and in a work's", () => {
    for (const selector of [".nav-name", ".work-what"]) {
      expect(given(selector, "min-width"), selector).toBe("0");
      expect(given(selector, "overflow-wrap"), selector).toBe("anywhere");
    }
  });
});
