// The stylesheet as the tests read it: every file of `src/styles/`, in the order `index.css`
// imports them, which is the order the window reads them in.

import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const STYLES = resolve(__dirname, "../styles");

/** The files of the stylesheet, each with its text, in the order they are read. */
export function styleFiles(): { name: string; text: string }[] {
  const index = readFileSync(resolve(STYLES, "index.css"), "utf8");
  const names = [...index.matchAll(/^@import "\.\/([^"]+)";\r?$/gm)].map((match) => match[1]);
  if (!names.length) throw new Error("src/styles/index.css imports nothing");
  return names.map((name) => ({ name, text: readFileSync(resolve(STYLES, name), "utf8") }));
}

/** The whole stylesheet, its files one after the other. */
export function stylesheet(): string {
  return styleFiles()
    .map((file) => file.text)
    .join("\n");
}

// ---------------------------------------------------------------- its blocks

export interface Rule {
  selector: string;
  decls: Record<string, string>;
  line: number;
  /** The media query it sits in, if any. */
  media?: string;
}

/** Every block of a stylesheet with its declarations, those inside a media query included. */
export function rulesOf(text: string): Rule[] {
  const css = text.replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, " "));
  const rules: Rule[] = [];
  const walk = (from: number, to: number, media?: string) => {
    let start = from;
    for (let i = from; i < to; i++) {
      if (css[i] === ";" && css.slice(start, i).trim().startsWith("@")) {
        start = i + 1;
        continue;
      }
      if (css[i] !== "{") continue;
      // the block's end
      let depth = 1;
      let j = i + 1;
      for (; j < to && depth; j++) depth += css[j] === "{" ? 1 : css[j] === "}" ? -1 : 0;
      const head = css.slice(start, i).trim();
      const body = css.slice(i + 1, j - 1);
      const line = css.slice(0, i).split("\n").length;
      if (head.startsWith("@media") || head.startsWith("@supports") || head.startsWith("@container")) walk(i + 1, j - 1, head);
      else if (!head.startsWith("@")) {
        const decls: Record<string, string> = {};
        for (const part of body.split(";")) {
          const colon = part.indexOf(":");
          if (colon > 0) decls[part.slice(0, colon).trim()] = part.slice(colon + 1).trim();
        }
        rules.push({ selector: head.replace(/\s+/g, " "), decls, line, media });
      }
      start = j;
      i = j - 1;
    }
  };
  walk(0, css.length);
  return rules;
}
