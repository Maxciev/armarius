// The check of scripts/run-copy.mjs: what a run removes of its folder, and what it can never name.
import { spawnSync } from "node:child_process";
import { existsSync, linkSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, parse } from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { COPIED, COPIED_FIRST, leaves, refused, runCopy } from "./run-copy.mjs";

let top, from, run;
const put = (...path) => {
  const file = join(...path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, "x");
  return file;
};
/** What a run copies and what it writes beside. */
const copy = () => {
  for (const name of COPIED) put(run, name, "deep", "file");
  for (const name of ["01-wall.png", "run.md", "words.json", "run.log"]) put(run, name);
  put(run, "light-1280x820", "wall.png");
};
const names = (paths) => paths.map((path) => basename(path)).sort();

beforeEach(() => {
  top = mkdtempSync(join(tmpdir(), "run-copy-"));
  from = join(top, "w");
  run = join(top, "work", "pages-1");
  put(from, "1000", "library", "Author", "Title", "book.json");
  mkdirSync(run, { recursive: true });
  for (const say of ["log", "error"]) vi.spyOn(console, say).mockImplementation(() => {});
});
afterEach(() => {
  vi.restoreAllMocks();
  rmSync(top, { recursive: true, force: true });
});

describe("what goes and what stays", () => {
  it("the copy goes; the pictures, the tables and the logs stay", () => {
    copy();
    const { goes, stays } = leaves(run, { copied: COPIED, read: [from] });
    expect(names(goes)).toEqual(["data", "library", "webview"]);
    expect(names(stays)).toEqual(["01-wall.png", "light-1280x820", "run.log", "run.md", "words.json"]);
    for (const path of [...goes, ...stays]) expect(dirname(path)).toBe(run);
  });

  it("the folders `first` makes go, its pictures and its table stay", () => {
    for (const name of COPIED_FIRST) put(run, name, "data", "index.db");
    for (const name of ["calibre-1-welcome.png", "first.md"]) put(run, name);
    const { goes, stays } = leaves(run, { copied: COPIED_FIRST, read: [from] });
    expect(names(goes)).toEqual([...COPIED_FIRST].sort());
    expect(names(stays)).toEqual(["calibre-1-welcome.png", "first.md"]);
  });

  it("a file that has the name of a folder of the copy stays", () => {
    put(run, "data");
    expect(leaves(run, { copied: COPIED, read: [from] }).goes).toEqual([]);
  });
});

describe("what can never be named", () => {
  it("anything in what is only read, or in a folder that holds it", () => {
    const library = join(from, "1000", "library");
    for (const folder of [from, join(from, "1000"), library, join(from, "pages-1"), top, from.toUpperCase()]) {
      expect(refused(folder, [from]), folder).toMatch(/only read/);
      expect(() => leaves(folder, { copied: COPIED, read: [from] }), folder).toThrow(/only read/);
      expect(() => runCopy(folder, { read: [from] }), folder).toThrow(/only read/);
    }
    // (a folder whose name only begins the same is another one)
    expect(refused(`${from}-mine`, [from])).toBeNull();
    expect(refused(run, [from])).toBeNull();
  });

  it("a disk's root", () => {
    expect(refused(parse(top).root, [])).toMatch(/root of a disk/);
    expect(() => leaves(parse(top).root, { copied: COPIED, read: [] })).toThrow(/root of a disk/);
  });

  it("a path in place of a name", () => {
    for (const name of ["", ".", "..", "../w", join(from, "1000"), "D:", "library/deep"]) expect(() => leaves(run, { copied: [name], read: [from] }), name).toThrow(/not the name/);
  });

  it("what a link leads to: the run's folder reached by one is seen where it is", () => {
    const link = join(top, "elsewhere");
    symlinkSync(join(from, "1000"), link, "junction");
    expect(refused(link, [from])).toMatch(/only read/);
    expect(refused(join(link, "pages-1"), [from])).toMatch(/only read/);
  });

  it("the made-up library, linked where the copy should be or inside it", () => {
    symlinkSync(join(from, "1000", "library"), join(run, "library"), "junction");
    put(run, "data", "config.json");
    symlinkSync(from, join(run, "data", "link"), "junction");
    const book = join(from, "1000", "library", "Author", "Title", "book.json");
    linkSync(book, join(run, "data", "book.json"));
    expect(names(leaves(run, { copied: COPIED, read: [from] }).goes)).toEqual(["data"]);
    rmSync(join(run, "library"), { recursive: true });
    const made = runCopy(join(run, "again"), { read: [from] });
    mkdirSync(join(run, "again"));
    symlinkSync(from, join(run, "again", "library"), "junction");
    mkdirSync(join(run, "again", "data"));
    symlinkSync(from, join(run, "again", "data", "link"), "junction");
    linkSync(book, join(run, "again", "data", "book.json"));
    made.ended();
    expect(existsSync(join(run, "again", "data"))).toBe(false);
    expect(readFileSync(book, "utf8")).toBe("x");
  });
});

describe("a run's copy, from its beginning to its end", () => {
  it("is not made where one of its folders is already", () => {
    const theirs = put(run, "data", "someone's.txt");
    expect(() => runCopy(run, { read: [from] })).toThrow(/"data" already/);
    expect(existsSync(theirs)).toBe(true);
  });

  it("is removed when the run ended well", () => {
    const made = runCopy(run, { read: [from] });
    copy();
    made.ended();
    for (const name of COPIED) expect(existsSync(join(run, name)), name).toBe(false);
    for (const name of ["01-wall.png", "run.md", "words.json", "run.log", "light-1280x820/wall.png"]) expect(existsSync(join(run, name)), name).toBe(true);
    expect(existsSync(join(from, "1000", "library", "Author", "Title", "book.json"))).toBe(true);
  });

  it("stays with --keep, and the run says where", () => {
    const made = runCopy(run, { read: [from], keep: true });
    copy();
    made.ended();
    for (const name of COPIED) expect(existsSync(join(run, name, "deep", "file")), name).toBe(true);
    expect(console.log).toHaveBeenCalledWith(expect.stringContaining(run));
  });

  // (in a program of its own: what is said is said as it ends)
  it.each([
    ["an error nobody catches", `throw new Error("a step")`],
    ["process.exit(1)", "process.exit(1)"],
  ])("stays when the run ends by %s, and the run says where", (_, end) => {
    const code = `import { mkdirSync } from "node:fs";
      const { runCopy } = await import(${JSON.stringify(pathToFileURL(join(import.meta.dirname, "run-copy.mjs")).href)});
      runCopy(${JSON.stringify(run)}, { read: [${JSON.stringify(from)}] });
      mkdirSync(${JSON.stringify(join(run, "library"))});
      ${end};`;
    const ended = spawnSync(process.execPath, ["--input-type=module", "-e", code], { encoding: "utf8" });
    expect(ended.status).toBe(1);
    expect(ended.stderr).toContain(`its copy of the library stays in ${run}`);
    expect(existsSync(join(run, "library"))).toBe(true);
  });
});
