// @vitest-environment jsdom
// The languages of the interface (session 62): those a speaker has read, said in Settings for the
// others; a name in Latin letters inside a line written from the right.
import "./testing/window";
import { afterEach, describe, expect, it } from "vitest";
import { act, render, screen } from "@testing-library/react";
import i18n from "./i18n";
import { AddResult } from "./components/AddResult";
import { READ_BY_A_SPEAKER, SUPPORTED, isolated } from "./languages";
import { changeSummary, seriesText, type Decision } from "./sorting";
import { FACES, shapeVars } from "./themes";
import { stylesheet } from "./testing/stylesheet";
import type { AddReport } from "./types";

afterEach(async () => {
  await act(() => i18n.changeLanguage("en"));
  localStorage.clear();
});

describe("the languages read by a speaker", () => {
  // The maintainer changes this list, and nobody else: a language goes in it once someone who
  // speaks it has read every string.
  it("are English and French", () => {
    expect(READ_BY_A_SPEAKER).toEqual(["en", "fr"]);
    for (const code of READ_BY_A_SPEAKER) expect(SUPPORTED).toContain(code);
  });
});

describe("a line written from the right", () => {
  it("keeps its order round a series named in Latin letters", async () => {
    expect(seriesText(i18n.t, "Discworld", 4)).toBe("Discworld #4");
    await i18n.changeLanguage("ar");
    expect(seriesText(i18n.t, "Discworld", 4)).toMatch(/^\u200f\u2068Discworld\u2069 رقم /);
    // (a name alone is a name: nothing to keep in order)
    expect(seriesText(i18n.t, "Discworld", null)).toBe("Discworld");
  });

  it("keeps the page's direction for what is said of a file", async () => {
    const report = { added: [], duplicates: [{ file: "C:\\Books\\mort.epub", detail: "Mort" }], failed: [], left: [], ignored: 0 } as unknown as AddReport;
    render(<AddResult report={report} onClose={() => {}} onOrganize={() => {}} />);
    const line = screen.getByText(/mort\.epub/);
    expect(line.tagName).toBe("LI");
    expect(line.textContent).toBe(`${isolated("mort.epub")}: already there as “${isolated("Mort")}”`);
  });

  it("sets the example of an empty field, and a title in Latin letters, on the page's side", () => {
    const rules = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(rules).toMatch(/\[dir="rtl"\] input\[dir="auto"\]:placeholder-shown \{\s*direction: rtl/);
    expect(rules).toMatch(/:where\(span\[dir="auto"\], h1\[dir="auto"\], bdi,[^{]*\{\s*text-align: -webkit-match-parent/);
  });

  it("does not set the joined letters of Arabic apart, in any title", () => {
    const rules = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const apart = [...rules.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(([, , body]) => /letter-spacing:\s*-?[\d.]*[1-9]/.test(body)).map(([, selector]) => selector.trim().replace(/\s+/g, " "));
    // (a theme's dress sets more of them apart, and has one rule of its own that puts all of them right)
    const dressed = (selector: string) => selector.startsWith(':root[data-dress="street"] ');
    expect(rules).toMatch(/:root\[data-dress="street"\]:lang\(ar\) \* \{\s*letter-spacing: normal !important/);
    // each of the others is a title or a table's head, which one rule puts right for Arabic
    for (const selector of apart.filter((one) => !dressed(one))) for (const one of selector.split(",")) expect(/[^\s>]+$/.exec(one.trim())?.[0], selector).toMatch(/^(h1|h3|th)$/);
    expect(rules).toMatch(/:root:lang\(ar\) :is\(h1, h3, th\) \{\s*letter-spacing: normal/);
    // a theme's dress sets its letters apart through a named value, which it takes back for Arabic
    const blocks = [...rules.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
    const named = blocks.flatMap(([, selector, body]) =>
      [...body.matchAll(/(--[\w-]+-tracking):\s*([^;]+);/g)].filter(([, , value]) => value !== "normal").map(([, name]) => ({ name, dress: /\[data-dress="[\w-]+"\]/.exec(selector)?.[0] ?? "" })),
    );
    for (const { name, dress } of named) {
      const back = blocks.some(([, selector, body]) => selector.includes(`${dress}:is(:lang(ar)`) && new RegExp(`${name}:\\s*normal`).test(body));
      expect(back, `${name} ${dress}`).toBe(true);
    }
  });
});

describe("the titles", () => {
  // ("Times New Roman" draws Arabic and Hebrew, and "serif" is SimSun or Yu Mincho: a book's
  // typeface, thin or badly thickened, where the interface's is meant)
  it("take the interface's typeface where theirs has no letters", () => {
    const written = /--font-title: ([^;]+);/.exec(stylesheet())?.[1] ?? "";
    for (const stack of [written, ...FACES.map((titles) => shapeVars({ titles })["--font-title"])]) {
      expect(stack).not.toMatch(/Times|(^|, )serif/);
      expect(stack).toMatch(/system-ui|monospace/);
    }
  });
});

describe("a list of fields", () => {
  it("keeps the capitals of German nouns, and small letters elsewhere", async () => {
    const book = { title: "Mort", authors: [], series: "Discworld", seriesIndex: 4, cycle: null, cycleIndex: null, pubdate: "1987-01-01", comments: "", tags: [], languages: [] };
    const changed = { id: 1, current: book, proposed: { ...book, title: "Mort!" }, coverRecommended: "x", sources: {}, flags: [], notes: [] } as unknown as Decision;
    expect(changeSummary(i18n.t, changed)).toMatch(/^title.*cover$/);
    await i18n.changeLanguage("de");
    expect(changeSummary(i18n.t, changed)).toMatch(/^Titel.*Cover$/);
  });
});
