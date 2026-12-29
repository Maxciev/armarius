// @vitest-environment node
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { endpointOf, feedOf, ofThisComputer, printOf, settingsOf } from "./served-run.mjs";

describe("the players of the library given to the house", () => {
  it("call this computer, and no other", () => {
    expect(ofThisComputer("http://127.0.0.1:8380/opds")).toBe("http://127.0.0.1:8380");
    for (const other of ["http://192.168.1.20:8380", "https://127.0.0.1:8380", "http://127.0.0.1", "http://127.0.0.1.example.com:80", "http://books.example:8380"])
      expect(() => ofThisComputer(other)).toThrow("not an address of this computer");
  });

  it("know a book by the print KOReader makes of it, as the Rust side does", () => {
    const rust = readFileSync("src-tauri/src/served/kosync.rs", "utf8");
    const published = [...rust.matchAll(/\((\d[\d_]*)(?:usize)?, "([0-9a-f]{32})"\)/g)].map(([, size, print]) => [Number(size.replaceAll("_", "")), print]);
    expect(published).toHaveLength(7);
    for (const [size, print] of published) expect(printOf(Uint8Array.from({ length: size }, (_, i) => (i * 31 + (i >> 8)) % 256))).toBe(print);
  });

  it("read a feed's books apart from its own links", () => {
    const feed = feedOf('<feed><link rel="next" href="/opds/new?page=2"/><entry><title>Salt &amp; Iron</title><link rel="x" href="/file/1/EPUB"/></entry></feed>');
    expect(feed.lines.map((line) => line.title)).toEqual(["Salt & Iron"]);
    expect([feed.links.length, feed.lines[0].links.length]).toEqual([1, 1]);
  });
});

describe("where a Kobo calls", () => {
  const folders = [];
  afterEach(() => folders.splice(0).forEach((folder) => rmSync(folder, { recursive: true })));
  const kobo = (settings) => {
    const folder = mkdtempSync(join(tmpdir(), "served-run-"));
    folders.push(folder);
    mkdirSync(dirname(settingsOf(folder)), { recursive: true });
    writeFileSync(settingsOf(folder), settings);
    return folder;
  };

  it("is the line of the shop's part, whatever the others hold", () => {
    expect(endpointOf(kobo("[Other]\r\napi_endpoint=no\r\n\r\n[OneStoreServices]\r\na=b\r\napi_endpoint=http://127.0.0.1:1/kobo/x\r\n[Reading]\r\napi_endpoint=no\r\n"))).toBe(
      "http://127.0.0.1:1/kobo/x",
    );
    expect(endpointOf(kobo("[Reading]\nreadingFontSize=22\n"))).toBeNull();
  });
});
