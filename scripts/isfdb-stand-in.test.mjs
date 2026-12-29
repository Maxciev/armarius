import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { inflateRawSync } from "node:zlib";
import { expect, test } from "vitest";
import { organizeSet, sourcesOf } from "./organize-set.mjs";
import { sourcesStandIn } from "./sources-stand-in.mjs";

/** The database in the packed file, open. */
function unpacked(bytes, folder) {
  const file = join(folder, "series.db");
  const from = 30 + "series.db".length;
  writeFileSync(file, inflateRawSync(bytes.subarray(from, from + bytes.readUInt32LE(18))));
  return new DatabaseSync(file, { readOnly: true });
}

test("the sub-series of the bench's saga keep the order they came out in", async () => {
  const folder = mkdtempSync(join(tmpdir(), "isfdb-test-"));
  try {
    const set = organizeSet(20);
    const { bytes } = await sourcesOf(set)("armarius.app", "/releases/isfdb/series-v1-2026-01-01.zip", new URL("http://stand-in/"));
    const db = unpacked(bytes, folder);
    const parts = db.prepare("select name from series where parent is not null order by place, name").all();
    db.close();
    expect(parts.map((part) => part.name)).toEqual([...new Set(set.saga.books.map((book) => book.part))]);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});

test("the file of ISFDB's series, as armarius.app gives it", async () => {
  const sources = await sourcesStandIn();
  const folder = mkdtempSync(join(tmpdir(), "isfdb-test-"));
  try {
    const at = `${sources.url}/armarius.app/releases/isfdb`;
    expect((await fetch(`${at}/v1.json`)).status).toBe(404);
    sources.saga = { name: "The Estuary", author: "Ada Lune", works: [{ title: "Lantern", isfdb: 2, wikidata: 1, year: 1950 }] };
    const said = await (await fetch(`${at}/v1.json`)).json();
    const bytes = Buffer.from(await (await fetch(`${at}/series-v1-${said.date}.zip`)).arrayBuffer());
    expect([bytes.length, createHash("sha256").update(bytes).digest("hex")]).toEqual([said.bytes, said.sha256]);
    const db = unpacked(bytes, folder);
    const found = db
      .prepare("select s.key, t.name, t.number, t.date, a.name author from title t join series s on s.id = t.series join wrote w on w.title = t.id join author a on a.id = w.author")
      .all();
    db.close();
    expect(found.map((row) => ({ ...row }))).toEqual([{ key: "estuary", name: "Lantern", number: 2, date: 19500000, author: "Ada Lune" }]);
    // (a zip any program opens)
    writeFileSync(join(folder, "f.zip"), bytes);
    const tar = spawnSync("tar", ["-tf", "f.zip"], { cwd: folder, encoding: "utf8" });
    if (process.platform === "win32" && !tar.error && !/gnu/i.test(spawnSync("tar", ["--version"], { encoding: "utf8" }).stdout)) expect(tar.stdout.trim()).toBe("series.db");
  } finally {
    sources.close();
    rmSync(folder, { recursive: true, force: true });
  }
});
