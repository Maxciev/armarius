// The stylesheet's files (`src/styles/`): each is read, once, and says at its head what it holds.

import { readdirSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { styleFiles, stylesheet } from "./testing/stylesheet";

describe("the stylesheet's files", () => {
  const files = styleFiles();

  it("are all imported by index.css, each once", () => {
    const onDisk = readdirSync(resolve(__dirname, "styles"))
      .filter((name) => name.endsWith(".css") && name !== "index.css")
      .sort();
    const imported = files.map((file) => file.name);
    expect(new Set(imported).size).toBe(imported.length);
    expect([...imported].sort()).toEqual(onDisk);
  });

  it("each say on their first line what they hold", () => {
    for (const { name, text } of files) expect(text.split(/\r?\n/)[0], name).toMatch(/^\/\* \S.* \*\/$/);
  });

  // (session 60: while the wall scrolled, and 150 ms after, its covers took no pointer, and a
  // click there fell through to the wall behind and did nothing)
  it("let the covers take the pointer while the wall scrolls, only their lift held back", () => {
    const rules = [
      ...stylesheet()
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .matchAll(/([^{}]+)\{([^{}]*)\}/g),
    ].map(([, selector, body]) => ({ selector: selector.trim(), body }));
    const whileScrolling = rules.filter((rule) => rule.selector.includes("[data-scrolling]"));
    expect(whileScrolling.length).toBeGreaterThan(0);
    for (const rule of whileScrolling) expect(rule.body, rule.selector).not.toMatch(/pointer-events\s*:\s*none/);
    expect(whileScrolling.some((rule) => /\.book-card:hover\b.*\.cover$/.test(rule.selector) && /transform\s*:\s*none/.test(rule.body))).toBe(true);
    expect(whileScrolling.some((rule) => /\.book-card:hover\b.*\.pick$/.test(rule.selector) && /opacity\s*:\s*0\b/.test(rule.body))).toBe(true);
  });
});
