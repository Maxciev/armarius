// The check of scripts/licences.mjs, as the workflow runs it: what it lets through, what it stops.
import { describe, expect, it } from "vitest";
import { parse, render, settle, verdict } from "./licences.mjs";

describe("a licence's verdict", () => {
  it("takes the first preferred of a choice, in every way a choice is written", () => {
    expect(verdict("MIT OR Apache-2.0").chosen).toEqual(["MIT"]);
    expect(verdict("Apache-2.0 OR MIT").chosen).toEqual(["MIT"]);
    expect(verdict("MIT/Apache-2.0").chosen).toEqual(["MIT"]);
    expect(verdict("Apache-2.0 / MIT").chosen).toEqual(["MIT"]);
    expect(verdict("Zlib OR Apache-2.0 OR MIT").chosen).toEqual(["MIT"]);
    expect(verdict("Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT").chosen).toEqual(["MIT"]);
    // a choice of which one alone can go with the GPL
    expect(verdict("SSPL-1.0 OR MIT").chosen).toEqual(["MIT"]);
  });

  it("asks every part of a conjunction to go with the GPL", () => {
    expect(verdict("(MIT OR Apache-2.0) AND Unicode-3.0").chosen).toEqual(["MIT", "Unicode-3.0"]);
    expect(verdict("Apache-2.0 AND ISC").chosen).toEqual(["Apache-2.0", "ISC"]);
    expect(verdict("MIT AND GPL-2.0-only").problem).toMatch(/GPL-2.0-only/);
    expect(verdict("Apache-2.0 WITH Commons-Clause").problem).toBeDefined();
  });

  it("stops a licence it does not know, and a package that gives none", () => {
    expect(verdict("Made-Up-1.0").problem).toBe("not known to go with the GPL: Made-Up-1.0");
    expect(verdict(undefined).problem).toBe("no licence given");
    expect(verdict("MIT OR").problem).toMatch(/not an SPDX expression/);
    expect(() => parse("(MIT")).toThrow(/bracket/);
  });

  it("lets a licence set apart through for the packages named only", () => {
    expect(verdict("OFL-1.1", "@fontsource/literata")).toEqual({ ok: true, chosen: ["OFL-1.1"], apart: ["OFL-1.1"] });
    expect(verdict("OFL-1.1", "a-new-font").problem).toMatch(/APART/);
    expect(verdict("CDLA-Permissive-2.0", "webpki-roots").ok).toBe(true);
    expect(verdict("CDLA-Permissive-2.0", "another-list").problem).toMatch(/APART/);
  });
});

describe("the list", () => {
  it("fails on a made-up package of an unknown licence, and on one without a licence", () => {
    const groups = [
      {
        title: "The window: the packages in its files",
        entries: [
          { name: "made-up-package", version: "1.0.0", licence: "Made-Up-1.0", authors: [] },
          { name: "nameless-licence", version: "2.0.0", licence: undefined, authors: [] },
          { name: "a-good-one", version: "3.0.0", licence: "MIT OR Apache-2.0", authors: ["Someone <someone@example.com>"] },
        ],
      },
    ];
    const problems = [];
    settle(groups, problems, {});
    expect(problems).toEqual(['made-up-package 1.0.0: not known to go with the GPL: Made-Up-1.0 ("Made-Up-1.0")', "nameless-licence 2.0.0: no licence given"]);
  });

  it("writes each text once, with the works that share it", () => {
    const groups = [
      {
        title: "The program: the Rust crates compiled into it",
        entries: [
          { name: "one", version: "1.0.0", licence: "MIT", authors: ["A <a@example.com>"] },
          { name: "two", version: "2.0.0", licence: "MIT OR Apache-2.0", authors: ["B"] },
        ],
      },
    ];
    const problems = [];
    settle(groups, problems, {});
    expect(problems).toEqual([]);
    const text = render(groups);
    expect(text).toContain("- one 1.0.0: MIT [1]\n");
    expect(text).toContain("- two 2.0.0: MIT OR Apache-2.0 -> MIT [1]\n");
    expect(text).toContain("No licence file of its own. Its authors: A.");
    expect(text.match(/Permission is hereby granted/g)).toHaveLength(1);
    expect(text).toContain("[1] the usual text of MIT, for: one 1.0.0, two 2.0.0");
    expect(text).toContain("GNU GENERAL PUBLIC LICENSE");
  });
});
