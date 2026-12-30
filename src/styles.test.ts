// The stylesheet's files (`src/styles/`): each is read, once, and says at its head what it holds.

import { readdirSync, readFileSync } from "node:fs";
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

  // (session 68: The Grid's light ran 70 % of the window from the start of the title's rule, out of
  // the page, which showed a bar to scroll sideways for the second it lasted)
  it("move nothing by a share of the window: what runs along a line ends with it", () => {
    const text = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const movements = [...text.matchAll(/@keyframes\s+([\w-]+)\s*\{((?:[^{}]*\{[^{}]*\})*)/g)];
    expect(movements.length).toBeGreaterThan(3);
    for (const [, name, body] of movements) expect(body, name).not.toMatch(/(?:translate|transform|inset[\w-]*|left|right)\s*:[^;]*\d(?:vw|vi)\b/);
  });

  // (session 68: a dress's ground for the entry under the pointer was laid over the drop's, and the
  // name of the shelf books were held over was the colour of what was behind it)
  it("leave its own ground and ink to the menu's entry books are held over", () => {
    const text = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const rules = [...text.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, selector, body]) => ({ selector: selector.trim(), body }));
    const painted = rules.filter(
      (rule) => !rule.selector.includes("::") && /:root\[data-column-entries="\w+"\].*\.nav-item(?:\.active|:hover)[^\s]*(?: [^.\s]+)*$/.test(rule.selector) && /background/.test(rule.body),
    );
    expect(painted.length).toBeGreaterThan(2);
    // (one that says its ink with its ground stays readable)
    for (const rule of painted) if (!/(?:^|[\s;])color\s*:/.test(rule.body)) expect(rule.selector).toContain('[data-drop="over"]');
  });

  // (session 68: "3 alerts", amber, on Night City's yellow, the theme since named Neon City)
  it("give the words of the book open in the queue the ink of its ground", () => {
    const text = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    expect(text).toMatch(/\.queue-item\.active \.queue-status\s*\{\s*color:\s*inherit;/);
  });

  // (session 68: The Grid's band was drawn for a panel's 32 px over the dialogs' 24, and "Edit 5 books"
  // had a bar to scroll sideways)
  it("draw The Grid's band no wider than the panel it stands on", () => {
    const sources = readdirSync(resolve(__dirname, "components")).filter((name) => name.endsWith(".tsx") && !name.includes(".test."));
    const worn = new Set(sources.flatMap((name) => [...readFileSync(resolve(__dirname, "components", name), "utf8").matchAll(/className="panel ([\w-]+)"/g)].map((m) => m[1])));
    const text = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const listed = /:root\[data-panels-title="band"\] :is\(([^)]*)\)\s*\{\s*--panel-pad: var\(--space-12\);/.exec(text)?.[1].split(/,\s*/) ?? [];
    const narrow = [...worn].filter((name) => new RegExp(`\\.${name}\\s*\\{[^}]*?padding: var\\(--space-12\\)`).test(text));
    // (the question before a removal draws its own band)
    expect(narrow.filter((name) => name !== "confirming").sort()).toEqual(listed.map((name) => name.slice(1)).sort());
  });

  // (session 68: the browser's own ring is black, and the dark themes' grounds nearly so)
  it("draw the keyboard's place in a colour of the theme wherever the theme is dark", () => {
    const text = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    for (const root of ['\\[data-theme="dark"\\]', ":not\\(\\[data-theme\\]\\)"])
      expect(text).toMatch(new RegExp(`:where\\(:root${root}\\) :focus-visible\\s*\\{\\s*outline: 2px solid var\\(--accent\\)`));
  });

  // (session 69: WebKit draws the system's grey button for a list, whatever its ground is, until it is
  // told not to; WebView2 never reads this block. An empty field's words are every engine's to draw in
  // the theme's colour: their rule is outside it)
  it("draw themselves what WebKit would draw its own way", () => {
    const text = stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
    const block = /@supports \(-webkit-hyphens: none\) \{\s*@media not \(forced-colors: active\) \{([\s\S]*?)\n {2}\}\r?\n\}/.exec(text)?.[1] ?? "";
    const body = (selector: string) => block.split(`${selector} {`)[1]?.split("}")[0] ?? "";
    expect(body("html:root select")).toMatch(/appearance: none;[\s\S]*background-image: ?\s*linear-gradient/);
    expect(block).not.toContain("::placeholder");
    expect(text).toMatch(/\n::placeholder \{\s*color: var\(--muted\)/);
    expect(body("    ::-webkit-search-cancel-button")).toContain("appearance: none");
    expect(body('input:is([type="checkbox"], [type="radio"])')).toContain("appearance: none");
    // before the dark themes' own ring, which weighs the same and must win
    expect(text.indexOf(block)).toBeLessThan(text.indexOf(':where(:root[data-theme="dark"]) :focus-visible'));
  });
});
