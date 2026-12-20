// Session 57d: what the stylesheet and the languages must keep of the six things mended after the
// maintainer's trial of the third 0.9.0 built here (the journal, "Six things of the 0.9.0 built
// here"). The window itself is not laid out here (jsdom has no layout): the rules are read.

import { readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { stylesheet } from "./testing/stylesheet";

/** The stylesheet without its comments. */
function css(): string {
  return stylesheet().replace(/\/\*[\s\S]*?\*\//g, "");
}

/** The declarations of the block written for `selector` alone, at the top or inside `within`. */
function block(text: string, selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const found = text.match(new RegExp(`(?:^|[}{;])\\s*${escaped}\\s*\\{([^}]*)\\}`));
  if (!found) throw new Error(`no block for ${selector}`);
  return found[1];
}

/** The text of each at-rule whose prelude matches `prelude`, braces balanced. */
function atRules(text: string, prelude: RegExp): { prelude: string; body: string }[] {
  const found: { prelude: string; body: string }[] = [];
  for (const match of text.matchAll(/@(media|container)([^{]*)\{/g)) {
    if (!prelude.test(`@${match[1]}${match[2]}`)) continue;
    let depth = 1;
    let i = match.index! + match[0].length;
    const start = i;
    for (; i < text.length && depth; i++) {
      if (text[i] === "{") depth++;
      else if (text[i] === "}") depth--;
    }
    found.push({ prelude: `@${match[1]}${match[2]}`.trim(), body: text.slice(start, i - 1) });
  }
  return found;
}

/** A length in px of a declaration's value: `300px`, or a `var(--space-n)` of `01-values.css`. */
function px(value: string, text: string): number {
  const named = value.match(/var\((--[a-z0-9-]+)\)/);
  if (named) return px(block(text, ":root").match(new RegExp(`${named[1]}:\\s*([^;]+);`))![1], text);
  return Number(value.match(/^\s*([\d.]+)px/)![1]);
}

describe("the review of a batch: one column or two, never one over the other", () => {
  it("passes from two columns to one by a single rule, measured on the layout itself", () => {
    const text = css();
    expect(block(text, ".sort-layout")).toMatch(/container-type:\s*inline-size/);
    expect(block(text, ".sort-layout")).toMatch(/flex-wrap:\s*wrap/);
    // the queue keeps its width, the book takes what is left: the line wraps by the queue alone
    const queue = block(text, ".sort-queue");
    expect(queue).toMatch(/flex:\s*0 0 300px/);
    expect(queue).toMatch(/position:\s*sticky/);
    expect(block(text, ".sort-book")).toMatch(/flex:\s*1 1 0;/);
    expect(block(text, ".sort-book")).toMatch(/min-width:\s*0/);
    // no media query speaks of the queue any more (a window's width is not the layout's)
    for (const rule of atRules(text, /^@media/)) expect(rule.body).not.toMatch(/\.sort-queue\b/);
    // one container query: under the queue, the gap and the book's 560 px, one column, and the
    // queue no longer follows the scrolling (it lay over the book while it did)
    const narrow = atRules(text, /^@container/).filter((rule) => /\.sort-queue\b/.test(rule.body));
    expect(narrow).toHaveLength(1);
    const under = Number(narrow[0].prelude.match(/width\s*<\s*([\d.]+)px/)![1]);
    const gap = px(block(text, ".sort-layout").match(/gap:\s*([^;]+);/)![1], text);
    expect(under).toBe(300 + gap + 560);
    const one = block(narrow[0].body, ".sort-queue");
    expect(one).toMatch(/position:\s*static/);
    expect(one).toMatch(/flex-basis:\s*100%/);
  });

  it("its bar at the bottom is a panel of the theme, not the page's ink turned into a ground", () => {
    const text = css();
    const bar = block(text, ".sort-actions");
    expect(bar).toMatch(/position:\s*sticky/);
    expect(bar).toMatch(/background:\s*var\(--surface\)/);
    expect(bar).toMatch(/color:\s*var\(--ink\)/);
    expect(bar).not.toMatch(/background:\s*var\(--ink\)/);
    // and it stays in the flow, at the end of the book's column: what is above it is never under
    // it once scrolled to the end (no fixed place, no negative margin)
    expect(bar).not.toMatch(/position:\s*fixed|margin-top:\s*-/);
  });
});

describe("Shift and a click on the wall", () => {
  it("find no words to select on the covers, the table's rows or the bar of the books chosen", () => {
    // (session 57 at 900 px: the words of four cards, then of the bar, selected by a Shift+click)
    const text = css();
    for (const selector of [".book-card", ".book-table-row", ".selection-bar"]) expect(block(text, selector), selector).toMatch(/user-select:\s*none/);
  });
});

describe("a book's page in a narrow window", () => {
  it("leaves its column the room for “Changer la couverture…” and “Marquer comme non lu” on one line", () => {
    const narrow = atRules(css(), /^@media \(max-width: 1000px\)/).find((rule) => /\.book-page\b/.test(rule.body));
    expect(narrow).toBeTruthy();
    expect(block(narrow!.body, ".book-page")).toMatch(/grid-template-columns:\s*200px minmax\(0, 1fr\)/);
  });
});

describe("two books compared", () => {
  it("say the other fields are the same in words, with no count in brackets, in every language", () => {
    const folder = resolve(__dirname, "locales");
    for (const name of readdirSync(folder).filter((file) => file.endsWith(".json"))) {
      const same = JSON.parse(readFileSync(resolve(folder, name), "utf8")).found.same as string;
      expect(same, name).not.toMatch(/\{\{n\}\}|[(（]/);
    }
  });
});
