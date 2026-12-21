// The books that misbehave (session 69) are only a trial if they are really read: the page is well
// formed, and the reader's cleaning, given it, leaves the words and nothing that runs.
/* global DOMParser */
// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { cleanMarkup } from "../src/reading";
import { FIRST_LINE, PRESSED, hostileMobi, hostilePage } from "./hostile-books.mjs";

const page = hostilePage({ file: "own.js", own: ["tauri://localhost/frame.js"] });

describe("the page that misbehaves", () => {
  it("is well formed, with its links and buttons", () => {
    const doc = new DOMParser().parseFromString(page, "application/xhtml+xml");
    expect(doc.querySelector("parsererror")).toBeNull();
    for (const id of PRESSED) expect(doc.getElementById(id), id).not.toBeNull();
  });

  it.each(["application/xhtml+xml", "text/html"])("keeps its words and nothing that runs once cleaned, as %s", (type) => {
    const clean = cleanMarkup(page, type);
    expect(clean).toContain(FIRST_LINE);
    expect(clean).not.toMatch(/__bookRan|<script|javascript:|<iframe|<object|frame\.js/);
  });

  it("is held whole by the MOBI", () => {
    const bytes = hostileMobi();
    expect(bytes.subarray(60, 68).toString("latin1")).toBe("BOOKMOBI");
    const at = (i) => bytes.readUInt32BE(78 + i * 8);
    expect(bytes.subarray(at(0) + 16, at(0) + 20).toString("latin1")).toBe("MOBI");
    expect(bytes.subarray(at(1)).toString("utf8")).toBe(hostilePage({ file: "own.js" }));
  });
});
