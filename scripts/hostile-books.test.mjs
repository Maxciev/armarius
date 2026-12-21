// The books that misbehave (session 69) are only a trial if they are really read: the page is well
// formed, and the reader's cleaning, given it, leaves the words and nothing that runs.
/* global DOMParser */
// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanMarkup, guardBook } from "../src/reading";
import { MOBI } from "../src/vendor/foliate-js/mobi.js";
import { unzlibSync } from "../src/vendor/foliate-js/vendor/fflate.js";
import { FIRST_LINE, PRESSED, hostileAzw3, hostileMobi, hostilePage } from "./hostile-books.mjs";

afterEach(() => vi.unstubAllGlobals());
const RUNS = /__bookRan|<script|script:|<iframe|<object|<set|frame\.js/;

const page = hostilePage({ file: "own.js", own: ["tauri://localhost/frame.js"] });

describe("the page that misbehaves", () => {
  it("is well formed, with its links and buttons", () => {
    const doc = new DOMParser().parseFromString(page, "application/xhtml+xml");
    expect(doc.querySelector("parsererror")).toBeNull();
    for (const id of PRESSED) expect(doc.getElementById(id), id).not.toBeNull();
  });

  // (the last four: a book gives its files the type it wants, and a web view shows these as pages too)
  it.each(["application/xhtml+xml", "text/html", "application/xml", "TEXT/HTML; charset=utf-8", "unknown/unknown", ""])("keeps its words and nothing that runs once cleaned, as %s", (type) => {
    const clean = cleanMarkup(page, type);
    expect(clean).toContain(FIRST_LINE);
    expect(clean).not.toMatch(RUNS);
  });

  it("is held whole by the MOBI", () => {
    const bytes = hostileMobi();
    expect(bytes.subarray(60, 68).toString("latin1")).toBe("BOOKMOBI");
    const at = (i) => bytes.readUInt32BE(78 + i * 8);
    expect(bytes.subarray(at(0) + 16, at(0) + 20).toString("latin1")).toBe("MOBI");
    expect(bytes.subarray(at(1)).toString("utf8")).toBe(hostilePage({ file: "own.js" }));
  });

  // until session 69 the pages of these two went to the reader as they were
  it.each([
    ["MOBI", hostileMobi({ own: ["tauri://localhost/frame.js"] })],
    ["AZW3", hostileAzw3()],
  ])("is cleaned out of the %s before the reader shows it", async (_, bytes) => {
    const shown = [];
    vi.stubGlobal("URL", { createObjectURL: (blob) => `blob:${shown.push(blob)}`, revokeObjectURL: () => {} });
    const book = await new MOBI({ unzlib: unzlibSync }).open(new Blob([bytes]));

    guardBook(book);
    await book.sections[0].load();
    const clean = await shown.at(-1).text();
    expect(clean).toContain(FIRST_LINE);
    expect(clean).not.toMatch(RUNS);
  });

  it("loses the sheet that would write it anew, and keeps the one that dresses it", () => {
    const body = `<html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head><body/></html>`;
    const clean = cleanMarkup(`<?xml-stylesheet type="text/xsl" href="made.xsl"?><?xml-stylesheet type="text/css" href="look.css"?>${body}`, "application/xhtml+xml");
    expect(clean).not.toContain("made.xsl");
    expect(clean).toContain("look.css");
  });

  // (the engine hands these over as the book holds them, unread)
  it.each([
    ["application/xml", page, true],
    [undefined, page, true],
    [undefined, "\u0000\u0001 a typeface", false],
    ["image/png", "a picture", false],
  ])("is cleaned in a file the book calls %s", async (type, held, cleaned) => {
    const book = { transformTarget: new EventTarget() };
    guardBook(book);
    const detail = { data: Promise.resolve(new Blob([held])), type };
    book.transformTarget.dispatchEvent(new CustomEvent("data", { detail }));
    const given = await detail.data;
    if (cleaned) expect(given).not.toMatch(RUNS);
    else expect(await given.text()).toBe(held);
  });
});
