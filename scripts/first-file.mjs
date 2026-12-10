// The size of the window's first file: the script `index.html` loads, after a build.
//
//   node scripts/first-file.mjs [--ceiling <kB>]
//
// Reads `dist/index.html` (made by `pnpm build`, or `pnpm exec vite build` alone), finds the
// script it loads and the files it reads ahead with it (`modulepreload`: the parts the first file
// shares with the pages loaded later), and prints the size of each, in kB of 1,000 bytes as Vite
// gives them. With `--ceiling`, it ends with the code 1 when the first file is larger than that
// many kB: the workflow's use (`.github/workflows/ci.yml`, where the ceiling is written and why).
//
// The size of a build is the same from one run to the next on the same commit: a ceiling a little
// above it fails on the change that makes the first file grow, and on that change alone.

import { readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const DIST = "dist";

function usage() {
  console.error("usage: node scripts/first-file.mjs [--ceiling <kB>]");
  process.exit(2);
}

const args = process.argv.slice(2);
let ceiling = null;
for (let i = 0; i < args.length; i += 2) {
  if (args[i] !== "--ceiling" || args[i + 1] === undefined) usage();
  ceiling = Number(args[i + 1]);
  if (!Number.isFinite(ceiling) || ceiling <= 0) usage();
}

let page;
try {
  page = readFileSync(join(DIST, "index.html"), "utf8");
} catch {
  console.error(`${DIST}/index.html is not there: build the window first (pnpm build).`);
  process.exit(2);
}

// the paths `index.html` names, as Vite writes them: "/assets/index-<hash>.js"
const named = (pattern) => [...page.matchAll(pattern)].map((m) => m[1]);
const scripts = named(/<script\b[^>]*\btype="module"[^>]*\bsrc="([^"]+)"/g);
const ahead = named(/<link\b[^>]*\brel="modulepreload"[^>]*\bhref="([^"]+)"/g);
if (scripts.length !== 1) {
  console.error(`${DIST}/index.html loads ${scripts.length} scripts of its own, where one was expected.`);
  process.exit(2);
}

const kB = (path) => statSync(join(DIST, path.replace(/^\//, ""))).size / 1000;
const shown = (size) => `${size.toFixed(2)} kB`;
const first = kB(scripts[0]);
const aheadSizes = ahead.map((path) => [path, kB(path)]);
const atStart = aheadSizes.reduce((sum, [, size]) => sum + size, first);

console.log(`First file: ${scripts[0]}, ${shown(first)}`);
for (const [path, size] of aheadSizes) console.log(`  read with it: ${path}, ${shown(size)}`);
console.log(`At the start, in all: ${shown(atStart)} (${aheadSizes.length + 1} files)`);

if (ceiling !== null) {
  const holds = first <= ceiling;
  console.log(`Ceiling first-file: ${shown(first)}, at most ${shown(ceiling)}: ${holds ? "holds" : "ABOVE"}`);
  if (!holds) process.exit(1);
}
