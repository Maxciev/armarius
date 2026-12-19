// One name, one thing: a class given two blocks of its own in the stylesheet is two things that met
// by chance (the wall grouped's rows took the look of the Series page's, the cards' titles the book
// page's). Only the blocks at the top are read: the themes (`:root[...] .x`), the media queries and
// what is said of a class inside another are its variations, not a second thing.

import { describe, expect, it } from "vitest";
import { styleFiles } from "./testing/stylesheet";

/** The selectors of the blocks at the top of a stylesheet, with the line each starts on. */
function topBlocks(text: string): { selector: string; line: number }[] {
  // (a comment is blanked, its lines kept, so that the lines told are the file's)
  const css = text.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
  const blocks: { selector: string; line: number }[] = [];
  let depth = 0;
  let from = 0;
  for (let i = 0; i < css.length; i++) {
    const c = css[i];
    if (c === "{") {
      if (depth === 0) blocks.push({ selector: css.slice(from, i).trim(), line: css.slice(0, i).split("\n").length });
      depth++;
    } else if (c === "}") {
      depth--;
      if (depth === 0) from = i + 1;
    } else if (c === ";" && depth === 0) from = i + 1;
  }
  return blocks;
}

/** Each class given more than one block of its own (its selector that class alone), with their lines. */
function twice(text: string): Record<string, number[]> {
  const seen: Record<string, number[]> = {};
  for (const { selector, line } of topBlocks(text)) {
    if (/^\.[a-zA-Z0-9_-]+$/.test(selector)) (seen[selector] ??= []).push(line);
  }
  return Object.fromEntries(Object.entries(seen).filter(([, lines]) => lines.length > 1));
}

/** The same over the stylesheet's files, taken together: each block told as "file:line". */
function twiceIn(files: { name: string; text: string }[]): Record<string, string[]> {
  const seen: Record<string, string[]> = {};
  for (const { name, text } of files) {
    for (const { selector, line } of topBlocks(text)) {
      if (/^\.[a-zA-Z0-9_-]+$/.test(selector)) (seen[selector] ??= []).push(`${name}:${line}`);
    }
  }
  return Object.fromEntries(Object.entries(seen).filter(([, where]) => where.length > 1));
}

/** Classes whose second block is meant, and why. */
const MEANT: Record<string, string> = {
  // the bookcase's measures, written beside the bookcase's rules that use them
  ".content": "the uprights' measures",
  ".cover-grid": "the shelves' measures",
};

describe("one name, one thing", () => {
  it("finds a class given two blocks, and not one varied by a theme or inside another", () => {
    const css = ".a {\n  color: red;\n}\n.b .a {}\n:root[data-x] .a {}\n@media (width > 1px) {\n  .a {}\n}\n.a:hover {}\n.a, .c {}\n/* .a { */\n.a {\n  top: 0;\n}\n";
    expect(twice(css)).toEqual({ ".a": [1, 12] });
  });

  it("finds it across two files of the stylesheet", () => {
    const files = [
      { name: "1.css", text: "/* one */\n.a {\n  color: red;\n}\n" },
      { name: "2.css", text: ".b {}\n.a {\n  top: 0;\n}\n" },
    ];
    expect(twiceIn(files)).toEqual({ ".a": ["1.css:2", "2.css:2"] });
  });

  it("gives each class of the stylesheet one block, but those meant", () => {
    const blocks = twiceIn(styleFiles());
    const found = Object.keys(blocks).filter((name) => !(name in MEANT));
    expect(found, JSON.stringify(blocks)).toEqual([]);
    // (a class meant twice and given one block again leaves the list)
    expect(Object.keys(MEANT).filter((name) => !(name in blocks))).toEqual([]);
  });
});
