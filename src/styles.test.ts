// The stylesheet's files (`src/styles/`): each is read, once, and says at its head what it holds.

import { readdirSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { styleFiles } from "./testing/stylesheet";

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
});
