// The file of ISFDB's series armarius.app publishes, made up for the runs (sources-stand-in.mjs, organize-set.mjs).

import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

const RUST = new URL("../src-tauri/src/releases/isfdb/file.rs", import.meta.url);
const DAY = "2026-01-01";

/** A name as the file is searched by. */
const key = (name) =>
  name
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/^the /, "")
    .replace(/[^\p{L}\p{N}]/gu, "");

/** One file, packed. */
function zipped(name, content) {
  const [packed, sum, called] = [deflateRawSync(content), crc32(content), Buffer.from(name)];
  // (what the two headers have in common: version, flags, deflated, 1980-01-01, the sum, the sizes, the name's length)
  const common = Buffer.alloc(26);
  for (const [at, value] of [[0, 20], [4, 8], [8, 33], [22, called.length]]) common.writeUInt16LE(value, at); // prettier-ignore
  for (const [at, value] of [[10, sum], [14, packed.length], [18, content.length]]) common.writeUInt32LE(value, at); // prettier-ignore
  const local = Buffer.concat([Buffer.from("PK\x03\x04"), common, called]);
  const central = Buffer.concat([Buffer.from("PK\x01\x02\x14\x00"), common, Buffer.alloc(14), called]);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06");
  end.writeUInt16LE(1, 8);
  end.writeUInt16LE(1, 10);
  end.writeUInt32LE(central.length, 12);
  end.writeUInt32LE(local.length + packed.length, 16);
  return Buffer.concat([local, packed, central, end]);
}

/**
 * What armarius.app answers to `path` when ISFDB has these series (`{ id, name, parent?, place? }`) and works
 * (`{ id, title, author, series?, number?, year }`, or `date`, "1954-07-29"), all novels in English: `{ json }`, `{ bytes }`, or nothing
 * for another path. The tables are those the Rust says (`releases/isfdb/file.rs`).
 */
export async function isfdbFile(path, { series, works }) {
  const rust = readFileSync(RUST, "utf8");
  const [, version] = rust.match(/const VERSION: i64 = (\d+)/);
  const announced = path === `/releases/isfdb/v${version}.json`;
  if (!announced && path !== `/releases/isfdb/series-v${version}-${DAY}.zip`) return undefined;
  const { DatabaseSync } = await import("node:sqlite");
  const folder = mkdtempSync(join(tmpdir(), "isfdb-"));
  try {
    const at = join(folder, "series.db");
    const db = new DatabaseSync(at);
    // (one write on the disk, not one a row: five seconds were not enough on a busy computer)
    db.exec("pragma journal_mode = off; pragma synchronous = off; begin");
    db.exec(rust.match(/const SCHEMA: &str = "([^"]+)"/)[1]);
    // (one transaction: each row written through to the disk on its own took 3 to 5 seconds on GitHub's machines)
    db.exec("begin");
    db.prepare("insert into about values('version', ?), ('date', ?)").run(version, DAY);
    const authors = [...new Set(works.map((work) => work.author))];
    for (const [n, name] of authors.entries()) db.prepare("insert into author values(?, ?, ?, 'en')").run(n + 1, name, key(name));
    for (const { id, name, parent, place } of series) db.prepare("insert into series values(?, ?, ?, ?, ?)").run(id, name, key(name), parent ?? null, place ?? null);
    for (const { id, title, author, series, number, year, date = `${year}-00-00` } of works) {
      db.prepare("insert into title values(?, ?, null, ?, ?, ?, 0, 'en')").run(id, title, series ?? null, number ?? null, Number(date.replaceAll("-", "")));
      db.prepare("insert into wrote values(?, ?)").run(authors.indexOf(author) + 1, id);
    }
    db.exec("commit");
    db.close();
    const bytes = zipped("series.db", readFileSync(at));
    return announced ? { json: { date: DAY, bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") } } : { bytes };
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}
