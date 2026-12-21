// The release's notes (session 64 of the audit): written once, in src/whatIsNew.json, and refused
// by scripts/release.mjs when the version has none. Run as the maintainer runs it, in a child
// process; nothing here builds, signs, publishes or changes a file of the repository.
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, describe, expect, it } from "vitest";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SCRIPT = join(ROOT, "scripts", "release.mjs");
const work = mkdtempSync(join(tmpdir(), "armarius-release-test-"));
afterAll(() => rmSync(work, { recursive: true, force: true }));

/** release.mjs with these arguments: its exit code and what it said. The update key is not given. */
function release(...args) {
  const env = { ...process.env };
  delete env.TAURI_SIGNING_PRIVATE_KEY;
  delete env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  const run = spawnSync(process.execPath, [SCRIPT, ...args], { cwd: ROOT, env, encoding: "utf8" });
  return { code: run.status, said: `${run.stdout}${run.stderr}` };
}

let files = 0;
/** A notes file of its own, for one test. */
function notesFile(notes) {
  const file = join(work, `notes-${++files}.json`);
  writeFileSync(file, typeof notes === "string" ? notes : JSON.stringify(notes));
  return file;
}

const THREE = ["One.", "Two.", "Three."];
const TROIS = ["Un.", "Deux.", "Trois."];

/** The files prepare writes the version into, as they are now. */
function versionFiles() {
  return ["package.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"].map((f) => readFileSync(join(ROOT, f), "utf8"));
}

describe("release.mjs, the notes", () => {
  it("prepare refuses a version with no notes, and changes no file", () => {
    const before = versionFiles();
    const { code, said } = release("prepare", "9.9.9");
    expect(code).toBe(1);
    expect(said).toMatch(/no notes for 9\.9\.9 in src[\\/]whatIsNew\.json/);
    expect(versionFiles()).toEqual(before);
  });

  it("publish refuses a version with no notes before anything else is asked (the key, GitHub)", () => {
    const site = join(work, "site");
    rmSync(site, { recursive: true, force: true });
    mkdirSync(site, { recursive: true });
    writeFileSync(join(site, "build.mjs"), "");
    const { code, said } = release("publish", "9.9.9", "--only", "macos", "--site", site);
    expect(code).toBe(1);
    expect(said).toMatch(/no notes for 9\.9\.9/);
    expect(said).not.toMatch(/password|signing key|gh /);
  });

  it("publishes one system when asked, Linux among them, and no other name", () => {
    const site = join(work, "site");
    mkdirSync(site, { recursive: true });
    writeFileSync(join(site, "build.mjs"), "");
    // (it goes past the system's name, and stops at the notes, before the key and GitHub)
    expect(release("publish", "9.9.9", "--only", "linux", "--site", site).said).toMatch(/no notes for 9\.9\.9/);
    const { code, said } = release("publish", "9.9.9", "--only", "beos", "--site", site);
    expect(code).toBe(1);
    expect(said).toMatch(/--only takes windows or macos or linux/);
  });

  it("refuses --notes: the notes are written once", () => {
    const { code, said } = release("publish", "0.9.0", "--notes", "What changed");
    expect(code).toBe(1);
    expect(said).toMatch(/--notes is gone/);
  });

  it("gives latest.json the English lines, one a line", () => {
    const { code, said } = release("notes", "1.2.3", "--notes-file", notesFile({ "1.2.3": { en: THREE, fr: TROIS } }));
    expect(code).toBe(0);
    expect(said.trim()).toBe("One.\nTwo.\nThree.");
  });

  it("gives 0.9.0 the lines it was published with", () => {
    const { code, said } = release("notes", "0.9.0");
    expect(code).toBe(0);
    const written = JSON.parse(readFileSync(join(ROOT, "src", "whatIsNew.json"), "utf8"))["0.9.0"];
    expect(said.trim()).toBe(written.en.join("\n"));
    expect(said).toMatch(/^Beautiful, and for everyone/);
  });

  it.each([
    ["no French lines", { en: THREE }, /no "fr" lines/],
    ["two lines", { en: THREE.slice(0, 2), fr: TROIS.slice(0, 2) }, /2 English lines: 3 to 8/],
    ["nine lines", { en: [...THREE, ...THREE, ...THREE], fr: [...TROIS, ...TROIS, ...TROIS] }, /9 English lines: 3 to 8/],
    ["fewer lines in a language", { en: THREE, fr: TROIS, de: ["Eins."] }, /"de" has not as many lines/],
    ["an empty line", { en: ["One.", " ", "Three."], fr: TROIS }, /"en" has an empty line/],
  ])("refuses notes with %s", (_, of, why) => {
    const { code, said } = release("notes", "1.2.3", "--notes-file", notesFile({ "1.2.3": of }));
    expect(code).toBe(1);
    expect(said).toMatch(why);
  });

  it("refuses a notes file it cannot read", () => {
    const { code, said } = release("notes", "1.2.3", "--notes-file", notesFile("{ not json"));
    expect(code).toBe(1);
    expect(said).toMatch(/could not be read/);
  });
});
