import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

/** Every `<input type="search">` written under `folder`: the file, and the tag as it is written. */
function searchFields(folder: string): { file: string; tag: string }[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) return searchFields(path);
    if (!entry.name.endsWith(".tsx") || entry.name.endsWith(".test.tsx")) return [];
    // (to the end of the tag: an arrow of a handler, "=>", is not it)
    return [...readFileSync(path, "utf8").matchAll(/<input\b(?:=>|[^>])*?type="search"(?:=>|[^>])*>/g)].map((m) => ({ file: entry.name, tag: m[0] }));
  });
}

describe("a search field", () => {
  // A name of an author typed in the menu's search was underlined in red by the system (seen in the
  // window, 2026-12-31): four fields of six let it. The specimen of a theme cannot be typed in.
  it("is not read by the system's spelling checker", () => {
    const fields = searchFields("src").filter(({ file }) => file !== "Specimen.tsx");
    expect(fields.length).toBeGreaterThanOrEqual(6);
    expect(fields.filter(({ tag }) => !tag.includes("spellCheck={false}")).map(({ file }) => file)).toEqual([]);
  });
});
