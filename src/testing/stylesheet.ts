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
