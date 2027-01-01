// Says whether what a branch changes has to be read by a reviewer that did not write it, before it
// is merged (CLAUDE.md, "Read by someone else"): what writes, moves or removes the user's books,
// what writes on an e-reader, what the other devices of the house are given, what writes in the
// user's account at another service, what is published and signed.
//
//   node scripts/risk.mjs            the branch, and what is not committed yet, against origin/main
//   node scripts/risk.mjs <commit>   against another commit
//
// It prints the files by zone and ends with the code 0, or with 2 when there is nothing to read.
// The list is here and nowhere else. A new file that writes in the library's folder, on a reader
// or in what is published is added to it by the change that brings it.

import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";

const RUST = "src-tauri/src/";

/** Each zone, and what belongs to it: a file by its path, a folder by its path and a last "/". */
export const ZONES = {
  "the user's books": [
    ...["durable", "migrate", "library", "calibre", "reading", "taking", "commands/reader"].map((name) => `${RUST}${name}.rs`),
    `${RUST}taking/`,
    ...[
      "add",
      "adopt",
      "apply",
      "bin",
      "card",
      "columns",
      "computers",
      "create",
      "duplicates",
      "edit",
      "enhance",
      "fields",
      "found",
      "gather",
      "goals",
      "journal",
      "lock",
      "marks",
      "merge",
      "mod",
      "names",
      "notes",
      "overlap",
      "people",
      "rules",
      "shelves",
      "undo",
      "watch",
    ].map((name) => `${RUST}folder/${name}.rs`),
  ],
  "an e-reader": [`${RUST}device.rs`, `${RUST}device/`, `${RUST}bookfile/embed.rs`],
  // (who is answered, which file is given, and what a caller may write on a card)
  "what the house is given": [`${RUST}served/`, `${RUST}commands/served.rs`],
  "the user's account at another service": [`${RUST}releases/hardcover_shelf.rs`, `${RUST}folder/readings/hardcover.rs`],
  "what is published": [
    "scripts/release.mjs",
    ".github/workflows/release.yml",
    ".github/actions/",
    "src-tauri/tauri.conf.json",
    "src-tauri/tauri.linux.conf.json",
    "src-tauri/capabilities/",
    `${RUST}vault.rs`,
    // the plugin for Claude's directory: once in `main`, anybody installs it from the repository
    "plugins/",
    ".claude-plugin/",
  ],
};

/** The files of `changed` that belong to a zone, by zone; a zone nothing touches is left out. */
export function atRisk(changed) {
  const found = {};
  for (const [zone, paths] of Object.entries(ZONES)) {
    const files = changed.filter((file) => paths.some((path) => (path.endsWith("/") ? file.startsWith(path) : file === path)));
    if (files.length) found[zone] = files;
  }
  return found;
}

const lines = (...args) => execFileSync("git", args, { encoding: "utf8" }).split(/\r?\n/).filter(Boolean);

function main() {
  const base = lines("merge-base", process.argv[2] ?? "origin/main", "HEAD")[0];
  const root = lines("rev-parse", "--show-toplevel")[0];
  // (`--no-renames`: a file that leaves a zone by its name is still said)
  const changed = [...lines("-C", root, "diff", "--no-renames", "--name-only", base), ...lines("-C", root, "ls-files", "--others", "--exclude-standard")];
  const found = atRisk(changed);
  if (!Object.keys(found).length) {
    console.log("Nothing here has to be read by someone else before the merge.");
    process.exit(2);
  }
  console.log(`To be read by the agent "risk-reviewer" before the merge (CLAUDE.md, "Read by someone else"), against ${base.slice(0, 7)}:`);
  for (const [zone, files] of Object.entries(found)) console.log(`\n${zone}\n${files.map((file) => `  ${file}`).join("\n")}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
