// The books that misbehave (session 69) are only a trial if they are really read: the page is well
// formed, and the reader's cleaning, given it, leaves the words and nothing that runs.
/* global DOMParser */
// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanMarkup, guardBook } from "../src/bookGuard.js";
import { callOf, noteOf } from "../src/reader/footnotes";
import { EPUB } from "../src/vendor/foliate-js/epub.js";
import { MOBI } from "../src/vendor/foliate-js/mobi.js";
import { unzlibSync } from "../src/vendor/foliate-js/vendor/fflate.js";
import { ASKING, FIRST_LINE, NETWORK, PRESSED, hostileAzw3, hostileEpub, hostileMobi, hostileNotes, hostileNotesEpub, hostilePage, NOTE_LINE } from "./hostile-books.mjs";

afterEach(() => vi.unstubAllGlobals());
const RUNS = /__bookRan|<script|script:|<iframe|<object|<set|frame\.js/;
/** An address of the server that counts what a book asks (session 75b). */
const ASKS = new RegExp(NETWORK.replace(/^http:\/\//, "").replaceAll(".", "\\."));

const page = hostilePage({ file: "own.js", own: ["tauri://localhost/frame.js"] });

describe("the page that misbehaves", () => {
  it("is well formed, with its links and buttons", () => {
    const doc = new DOMParser().parseFromString(page, "application/xhtml+xml");
    expect(doc.querySelector("parsererror")).toBeNull();
    for (const id of PRESSED) expect(doc.getElementById(id), id).not.toBeNull();
  });

  it("names its pictures elsewhere in every way, and holds one of its own", () => {
    const book = new TextDecoder().decode(hostileEpub());
    for (const way of ASKING) expect(book, way).toContain(`${NETWORK}/${way}.`);
    expect(page).toContain('<img id="inside" src="inside.png"');
  });

  // (the last four: a book gives its files the type it wants, and a web view shows these as pages too)
  it.each(["application/xhtml+xml", "text/html", "application/xml", "TEXT/HTML; charset=utf-8", "unknown/unknown", ""])("keeps its words and nothing that runs once cleaned, as %s", (type) => {
    const clean = cleanMarkup(page, type);
    expect(clean).toContain(FIRST_LINE);
    expect(clean).not.toMatch(RUNS);
    expect(clean).not.toMatch(ASKS);
    expect(clean).toContain('src="inside.png"');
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
    // (and every file of it the page uses: the AZW3's style sheets come apart)
    for (const file of shown) expect(await file.text()).not.toMatch(ASKS);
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

// (session RD4: a note is shown in the reader's own window)
describe("the notes that misbehave", () => {
  const files = new Map(hostileNotes());

  it("are well formed, and in the file", () => {
    for (const name of ["c1.xhtml", "notes.xhtml"]) expect(new DOMParser().parseFromString(files.get(name), "application/xhtml+xml").querySelector("parsererror"), name).toBeNull();
    expect(new TextDecoder().decode(hostileNotesEpub())).toContain(NOTE_LINE);
  });

  it.each(["call-said", "call-short"])("give their words, and nothing else of theirs, by %s", async (id) => {
    const book = await new EPUB({ loadText: (name) => files.get(name) ?? null, loadBlob: () => null, getSize: () => 1 }).init();
    const view = { book, renderer: { getContents: () => [] } };
    const a = (await book.sections[0].createDocument()).getElementById(id);
    const note = await noteOf(view, a, book.sections[0].resolveHref(a.getAttribute("href")), callOf(a));
    const said = JSON.stringify(note);
    expect(said).toContain(NOTE_LINE);
    expect(said).toContain("a link that runs");
    expect(said).not.toMatch(RUNS);
    expect(said).not.toMatch(ASKS);
    expect(said).not.toMatch(/__bookRan|fixed|modal|root|password|send|display/);
    const tags = (pieces) => pieces.flatMap((piece) => (typeof piece === "string" ? [] : [Object.keys(piece).sort().join(), piece.tag, ...tags(piece.pieces)]));
    expect(new Set(tags(note.pieces))).toEqual(new Set(["pieces,tag", "p", "b", ...(id === "call-said" ? ["div"] : [])]));
  });
});
