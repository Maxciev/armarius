import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { inflateRawSync } from "node:zlib";
import { expect, test } from "vitest";
import { sourcesStandIn } from "./sources-stand-in.mjs";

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
    const file = join(folder, "series.db");
    writeFileSync(file, inflateRawSync(bytes.subarray(30 + "series.db".length, 30 + "series.db".length + bytes.readUInt32LE(18))));
    const db = new DatabaseSync(file, { readOnly: true });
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
