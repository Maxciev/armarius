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

  it("says an original stayed on an e-reader, or on a disk that only may be one", () => {
    const left = [
      { file: "H:\\Eric.epub", reason: "reader", detail: "" },
      { file: "D:\\Documents\\Mort.epub", reason: "reader", detail: "DATA" },
    ];
    const report = { added: [1, 2], duplicates: [], failed: [], left, ignored: 0 } as unknown as AddReport;
    render(<AddResult report={report} onClose={() => {}} onOrganize={() => {}} />);
    expect(screen.getByText(/Eric\.epub/).textContent).toBe(`${isolated("Eric.epub")}: it is on an e-reader, which keeps its books`);
    const disk = screen.getByText(/Mort\.epub/).textContent;
    expect(disk).toBe(`${isolated("Mort.epub")}: it is on “${isolated("DATA")}”, a disk of this computer that may be an e-reader, so it was left there`);
  });

  it("sets the example of an empty field, and a title in Latin letters, on the page's side", () => {
    const rules = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(rules).toMatch(/\[dir="rtl"\] input\[dir="auto"\]:placeholder-shown \{\s*direction: rtl/);
    expect(rules).toMatch(/:where\(span\[dir="auto"\], h1\[dir="auto"\], bdi,[^{]*\{\s*text-align: -webkit-match-parent/);
  });

  it("does not set the joined letters of Arabic apart, in any title", () => {
    const rules = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const apart = [...rules.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(([, , body]) => /letter-spacing:\s*-?[\d.]*[1-9]/.test(body)).map(([, selector]) => selector.trim().replace(/\s+/g, " "));
    expect(rules).toMatch(/:root\[data-apart="all"\]:lang\(ar\) \* \{\s*letter-spacing: normal !important/);
    // each of the others leaves Arabic out itself, or is a title or a table's head, which one rule
    // puts right for Arabic
    const leavesArabic = (selector: string) => selector.split(",").every((one) => /^:root(?:\[[^\]]*\])*:not\(:lang\(ar\)\) /.test(one.trim()));
    for (const selector of apart.filter((selector) => !leavesArabic(selector))) for (const one of selector.split(",")) expect(/[^\s>]+$/.exec(one.trim())?.[0], selector).toMatch(/^(h1|h2|h3|th)$/);
    expect(rules).toMatch(/:root:lang\(ar\) :is\(h1, h2, h3, th\) \{\s*letter-spacing: normal/);
    // a theme's drawing sets its letters apart through named values alone, each made of one of three it takes back for Arabic
    const blocks = [...rules.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({ selector: selector.trim(), body }));
    const back = blocks.find(({ selector }) => selector.startsWith(":root[data-drawn]:is(:lang(ar)"))!;
    // (but for Neon City, whose day and version are figures drawn apart in every script: its words by the rule above)
    expect(back.selector).toMatch(/:not\(\[data-apart="all"\]\)$/);
    const taken = [...back.body.matchAll(/(--[\w-]+-tracking):\s*0em/g)].map(([, name]) => name);
    expect(taken.sort()).toEqual(["--control-tracking", "--page-tracking", "--title-tracking"]);
    const set = blocks.filter((block) => block !== back).flatMap(({ body }) => [...body.matchAll(/(--[\w-]+-tracking):\s*([^;]+);/g)].map(([, name, value]) => ({ name, value })));
    expect(set.length).toBeGreaterThan(4);
    for (const { name, value } of set) expect(value, name).toMatch(/^(?:var\(--set-[a-z]+\)|var\(--[a-z]+-tracking\)|min\(var\(--(?:title|control)-tracking\), [\d.]+em\))$/);
    for (const { selector, body } of blocks.filter((block) => /^:root\[data-/.test(block.selector) && !leavesArabic(block.selector)))
      for (const [, value] of body.matchAll(/letter-spacing:\s*([^;]+);/g)) expect(value, selector).toMatch(/^(?:normal( !important)?|0|(?:calc\([\d.]+ \* )?var\(--[a-z]+-tracking\)\)?)$/);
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
