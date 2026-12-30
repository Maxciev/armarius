// Writes src-tauri/LICENCES.txt: what Armarius ships with, and under what licence. The file goes
// into the installer, the Mac application and the two files for Linux, beside the program (`bundle.resources` in
// tauri.conf.json), and Settings › About opens it.
//
//   node scripts/licences.mjs           writes the file
//   node scripts/licences.mjs --check   writes nothing; ends with the code 1 when the file is not
//                                       the one this script would write (a dependency added,
//                                       removed or updated without it), or when a licence is
//                                       unknown or cannot go with the GPL. Run by the workflow.
//
// What it reads, nothing else (no tool added to the build):
// - the window: the modules Vite puts in the window's files (a build made in memory, written
//   nowhere), each traced to its package in node_modules and that package's package.json and
//   licence files; and what vite.config.ts copies from pdf.js beside them (its fonts, its decoders);
// - the reader's engine, copied in src/vendor/foliate-js, as its README says;
// - the program: the Rust crates `cargo metadata` gives for Windows, the two Macs and Linux, from
//   Cargo.lock, through the dependencies that are compiled into the program (not those used to
//   build it, nor the macros run while compiling), each with its licence files from Cargo's own
//   copy of the crate; and the Rust standard library;
// - the cover engine in src-tauri/engine: the model built into the program and the ncnn library
//   beside it (Windows, macOS, Linux), with their licence files.
//
// A licence is named by its SPDX expression, as the package says it. Where it offers a choice
// ("MIT OR Apache-2.0") the first one of PREFERRED is used and only its texts are given. Each text
// is written once, with the works that share it. A package without a licence file of its own is
// given the usual text of its licence (scripts/licence-texts/) and its authors.
//
// The check, and what it calls compatible: GPL_COMPATIBLE are the licences the Free Software
// Foundation lists as compatible with the GPL, version 3. APART are licences that are not certain
// to be, each allowed for the packages named only, and said at every check: the maintainer has
// read why. Anything else, or a package without a licence, fails.

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
export const OUT = join(ROOT, "src-tauri", "LICENCES.txt");
const SOURCE = "https://github.com/Maxciev/armarius";
const TARGETS = [
  ["x86_64-pc-windows-msvc", "Windows"],
  ["aarch64-apple-darwin", "macOS"],
  ["x86_64-apple-darwin", "macOS"],
  ["x86_64-unknown-linux-gnu", "Linux"],
];
const SYSTEMS = new Set(TARGETS.map(([, system]) => system));

/** Licences the FSF lists as compatible with the GPL, version 3 (and an exception that adds rights). */
export const GPL_COMPATIBLE = new Set([
  "MIT",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "ISC",
  "0BSD",
  "Zlib",
  "Unlicense",
  "CC0-1.0",
  "BSL-1.0",
  "Unicode-3.0",
  "Unicode-DFS-2016",
  "MPL-2.0",
  "LGPL-2.1-or-later",
  "LGPL-3.0-only",
  "LGPL-3.0-or-later",
  "GPL-3.0-only",
  "GPL-3.0-or-later",
]);
const EXCEPTIONS = new Set(["LLVM-exception"]);

/** Of the choices a package offers, the one used: the first of these it names. */
const PREFERRED = ["MIT", "Apache-2.0", "BSD-3-Clause", "BSD-2-Clause", "ISC", "Zlib", "Unlicense", "MPL-2.0", "BSL-1.0", "CC0-1.0"];

/**
 * Licences that are not certain to go with the GPL, allowed for the packages named only, each with
 * why. The check says them at every run; a new package under one of them fails until it is added.
 */
export const APART = {
  "OFL-1.1": {
    packages: [
      "@fontsource/atkinson-hyperlegible-next",
      "@fontsource/chakra-petch",
      "@fontsource/crimson-pro",
      "@fontsource/eb-garamond",
      "@fontsource/jetbrains-mono",
      "@fontsource/libre-baskerville",
      "@fontsource/libre-caslon-text",
      "@fontsource/literata",
      "@fontsource/michroma",
      "@fontsource/noto-serif-sc",
      "@fontsource/oxanium",
      "@fontsource/source-serif-4",
      "lxgw-wenkai-webfont",
      "pdf.js, Liberation Sans",
    ],
    why: "typefaces, shipped as files of their own beside the program and not mixed with its code; the FSF counts the OFL as free and not compatible with the GPL for code, and recommends it for fonts",
  },
  "CDLA-Permissive-2.0": {
    packages: ["webpki-roots"],
    why: "the list of the Web's root certificates, data compiled into the program; a permissive licence for data that the FSF has not listed",
  },
};

// ---------------------------------------------------------------- SPDX expressions

function tokens(expression) {
  return expression
    .replace(/\s*\/\s*/g, " OR ") // "MIT/Apache-2.0", an old way of writing a choice
    .replace(/([()])/g, " $1 ")
    .trim()
    .split(/\s+/);
}

/** Parses an SPDX expression: OR binds loosest, then AND, then WITH. */
export function parse(expression) {
  const list = tokens(expression);
  let at = 0;
  const peek = () => list[at];
  const take = () => list[at++];
  const or = () => {
    const parts = [and()];
    while (peek() === "OR") {
      take();
      parts.push(and());
    }
    return parts.length === 1 ? parts[0] : { or: parts };
  };
  const and = () => {
    const parts = [unit()];
    while (peek() === "AND") {
      take();
      parts.push(unit());
    }
    return parts.length === 1 ? parts[0] : { and: parts };
  };
  const unit = () => {
    if (peek() === "(") {
      take();
      const inner = or();
      if (take() !== ")") throw new Error(`"${expression}": a bracket is not closed`);
      return inner;
    }
    const id = take();
    if (!id || ["AND", "OR", "WITH", ")"].includes(id)) throw new Error(`"${expression}" is not an SPDX expression`);
    if (peek() === "WITH") {
      take();
      return { id, with: take() };
    }
    return { id };
  };
  const tree = or();
  if (at !== list.length) throw new Error(`"${expression}" is not an SPDX expression`);
  return tree;
}

/**
 * What a licence expression means for Armarius: `ok` when it can go with the GPL (`chosen`: the
 * licences used, a choice made); `apart` when it can only through APART; otherwise `problem`.
 */
export function verdict(expression, name) {
  if (!expression) return { problem: "no licence given" };
  let tree;
  try {
    tree = parse(expression);
  } catch (e) {
    return { problem: e.message };
  }
  const apart = new Set();
  const walk = (node) => {
    if (node.or) {
      const fits = node.or.map(walk).filter(Boolean);
      if (!fits.length) return null;
      const rank = (ids) => Math.max(...ids.map((i) => (PREFERRED.includes(i.split(" ")[0]) ? PREFERRED.indexOf(i.split(" ")[0]) : PREFERRED.length)));
      return fits.sort((a, b) => rank(a) - rank(b))[0];
    }
    if (node.and) {
      const all = node.and.map(walk);
      return all.every(Boolean) ? all.flat() : null;
    }
    if (node.with && !EXCEPTIONS.has(node.with)) return null;
    if (GPL_COMPATIBLE.has(node.id)) return [node.with ? `${node.id} WITH ${node.with}` : node.id];
    if (APART[node.id]?.packages.includes(name)) {
      apart.add(node.id);
      return [node.id];
    }
    return null;
  };
  const chosen = walk(tree);
  if (!chosen) {
    const ids = [...expression.matchAll(/[A-Za-z0-9.+-]+/g)].map((m) => m[0]).filter((w) => !["AND", "OR", "WITH"].includes(w));
    const unknown = ids.filter((i) => !GPL_COMPATIBLE.has(i) && !EXCEPTIONS.has(i));
    const set = unknown.find((i) => APART[i]);
    return { problem: set ? `${set} is allowed for the packages named in APART only` : `not known to go with the GPL: ${unknown.join(", ") || expression}` };
  }
  return { ok: true, chosen: [...new Set(chosen)], apart: [...apart] };
}

// ---------------------------------------------------------------- licence files

const LICENCE_FILE = /^(licen[cs]e|copying|copyright|notice|unlicense)/i;
const GENERIC = /^(licen[cs]e|copying|copyright|notice)(\.(md|txt|markdown))?$/i;
const MARKS = {
  MIT: /mit/i,
  "Apache-2.0": /apache/i,
  Zlib: /zlib/i,
  Unlicense: /unlicense/i,
  ISC: /isc/i,
  "BSD-3-Clause": /bsd/i,
  "BSD-2-Clause": /bsd/i,
  "MPL-2.0": /mpl/i,
  "BSL-1.0": /bsl|boost/i,
  "CC0-1.0": /cc0/i,
  "Unicode-3.0": /unicode/i,
};

/**
 * The text of a licence file, laid out the same on every computer. A package that bundles other
 * packages in its own tools (Vite) lists their licences after its own: they are not in what ships.
 */
const clean = (text) =>
  text
    .replace(/^\uFEFF/, "")
    .split(/^#+ Licenses of bundled dependencies/m)[0]
    .replace(/\r\n?/g, "\n")
    .replace(/[ \t]+$/gm, "")
    .replace(/^\n+|\n+$/g, "");

/** A package's licence files: those of the licences used when it offers a choice, else all. */
export function licenceFiles(dir, chosen) {
  const all = readdirSync(dir)
    .filter((f) => LICENCE_FILE.test(f) && statSync(join(dir, f)).isFile())
    .sort();
  const named = all.filter((f) => !GENERIC.test(f));
  const marks = chosen.map((c) => MARKS[c.split(" ")[0]]).filter(Boolean);
  const kept = all.filter((f) => GENERIC.test(f) || marks.some((m) => m.test(f)));
  const files = named.some((f) => kept.includes(f)) ? kept : all;
  return files.map((f) => ({ name: f, text: clean(readFileSync(join(dir, f), "utf8")) }));
}

const usual = (id) => {
  const file = join(ROOT, "scripts", "licence-texts", `${id.split(" ")[0]}.txt`);
  return existsSync(file) ? { name: `the usual text of ${id}`, text: clean(readFileSync(file, "utf8")) } : null;
};

// ---------------------------------------------------------------- what ships

/**
 * A package whose own licence (MIT) is that of its style sheets, which are not used: what ships is the typeface it
 * carries, under the licence it names in a file of its own, without the authors' notice, which is in the font's files.
 */
const CARRIED = {
  "lxgw-wenkai-webfont": {
    licence: "OFL-1.1",
    address: "https://github.com/lxgw/LxgwWenKai",
    file: "OFL.txt",
    notice: "Copyright 2021-2023 LXGW (https://github.com/lxgw/LxgwWenKai)\nCopyright 2020 The Klee Project Authors (https://github.com/fontworks-fonts/Klee)",
  },
};

/** The packages of node_modules whose code or files are in the window's build. */
async function windowPackages() {
  const { build } = await import("vite");
  const ids = new Set();
  await build({
    root: ROOT,
    configFile: join(ROOT, "vite.config.ts"),
    logLevel: "silent",
    build: { write: false, emptyOutDir: false },
    plugins: [
      {
        name: "licences-modules",
        generateBundle() {
          for (const id of this.getModuleIds()) ids.add(id);
        },
      },
    ],
  });
  const dirs = new Map();
  for (const raw of ids) {
    let id = raw.replace(/^\0/, "").split("?")[0];
    if (/^(vite|rolldown)\//.test(id)) id = join(ROOT, "node_modules", id.split("/")[0], "package.json");
    const at = id.replace(/\\/g, "/").lastIndexOf("/node_modules/");
    if (at < 0) continue;
    const rest = id
      .replace(/\\/g, "/")
      .slice(at + "/node_modules/".length)
      .split("/");
    const name = rest[0].startsWith("@") ? `${rest[0]}/${rest[1]}` : rest[0];
    const dir = join(id.replace(/\\/g, "/").slice(0, at), "node_modules", ...name.split("/"));
    dirs.set(name, dir);
  }
  return [...dirs].map(([name, dir]) => {
    const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    const author = typeof pkg.author === "string" ? pkg.author : pkg.author?.name;
    const repo = typeof pkg.repository === "string" ? pkg.repository : pkg.repository?.url;
    const carried = CARRIED[name];
    if (carried) {
      const { licence, address, file, notice } = carried;
      return { name, version: pkg.version, licence, address, authors: [], files: [{ name: file, text: `${notice}\n\n${clean(readFileSync(join(dir, file), "utf8"))}` }] };
    }
    return {
      name,
      version: pkg.version,
      licence: pkg.license ?? (typeof pkg.licenses?.[0] === "object" ? pkg.licenses[0].type : undefined),
      address: (pkg.homepage ?? repo ?? "").replace(/^git\+/, "").replace(/\.git$/, ""),
      authors: author ? [author] : [],
      dir,
    };
  });
}

/** What vite.config.ts copies from pdf.js beside the window's files, each part with its licence. */
const PDFJS_PARTS = {
  "cmaps/LICENSE": ["pdf.js, Adobe's character maps", "BSD-3-Clause"],
  "standard_fonts/LICENSE_FOXIT": ["pdf.js, the Foxit fonts", "BSD-3-Clause"],
  "standard_fonts/LICENSE_LIBERATION": ["pdf.js, Liberation Sans", "OFL-1.1"],
  "wasm/LICENSE_JBIG2": ["pdf.js, PDFium's JBIG2 decoder", "BSD-3-Clause AND Apache-2.0"],
  "wasm/LICENSE_PDFJS_JBIG2": ["pdf.js, its JBIG2 decoder", "Apache-2.0"],
  "wasm/LICENSE_OPENJPEG": ["pdf.js, OpenJPEG", "BSD-2-Clause"],
  "wasm/LICENSE_PDFJS_OPENJPEG": ["pdf.js, its OpenJPEG decoder", "BSD-2-Clause"],
  "wasm/LICENSE_QCMS": ["pdf.js, qcms", "MIT"],
  "wasm/LICENSE_PDFJS_QCMS": ["pdf.js, its qcms decoder", "BSD-2-Clause"],
};
const PDFJS_DIRS = ["cmaps", "standard_fonts", "wasm"]; // as vite.config.ts's PDFJS_PARTS

function pdfjsParts(problems) {
  const dir = join(ROOT, "node_modules", "pdfjs-dist");
  const version = JSON.parse(readFileSync(join(dir, "package.json"), "utf8")).version;
  for (const part of PDFJS_DIRS) {
    for (const f of readdirSync(join(dir, part)).filter((f) => LICENCE_FILE.test(f))) {
      if (!PDFJS_PARTS[`${part}/${f}`]) problems.push(`pdfjs-dist/${part}/${f}: a licence file this script does not name (PDFJS_PARTS)`);
    }
  }
  return Object.entries(PDFJS_PARTS).map(([file, [name, licence]]) => ({
    name,
    version: `(pdfjs-dist ${version})`,
    licence,
    address: "https://github.com/mozilla/pdf.js",
    authors: [],
    files: existsSync(join(dir, file)) ? [{ name: file, text: clean(readFileSync(join(dir, file), "utf8")) }] : (problems.push(`pdfjs-dist/${file} is gone: PDFJS_PARTS is out of date`), []),
  }));
}

/** The reader's engine and what it carries, copied in src/vendor/foliate-js (see its README). */
function vendored() {
  const dir = join(ROOT, "src", "vendor", "foliate-js");
  const readme = readFileSync(join(dir, "README.md"), "utf8");
  const commit = readme.match(/Commit: `([0-9a-f]{7})/)?.[1] ?? "";
  return [
    {
      name: "foliate-js",
      version: `commit ${commit}`,
      licence: "MIT",
      address: "https://github.com/johnfactotum/foliate-js",
      authors: [],
      files: [{ name: "LICENSE", text: clean(readFileSync(join(dir, "LICENSE"), "utf8")) }],
    },
    { name: "zip.js (in foliate-js)", version: "", licence: "BSD-3-Clause", address: "https://github.com/gildas-lormeau/zip.js", authors: ["Gildas Lormeau"] },
    { name: "fflate (in foliate-js)", version: "", licence: "MIT", address: "https://github.com/101arrowz/fflate", authors: ["Arjun Barrett"] },
    {
      name: "pdf.js's two style sheets (in foliate-js)",
      version: "v5.5.207",
      licence: "Apache-2.0",
      address: "https://github.com/mozilla/pdf.js",
      authors: ["Mozilla"],
      dir: join(ROOT, "node_modules", "pdfjs-dist"),
    },
  ];
}

/** The crates compiled into the program, for each system it is built for. */
function crates() {
  const reached = new Map(); // id -> { package, systems }
  for (const [target, system] of TARGETS) {
    const out = execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", target], { cwd: join(ROOT, "src-tauri"), maxBuffer: 1 << 28, encoding: "utf8" });
    const meta = JSON.parse(out);
    const packages = new Map(meta.packages.map((p) => [p.id, p]));
    const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
    const root = meta.resolve.root;
    const stack = [root];
    const seen = new Set();
    while (stack.length) {
      const id = stack.pop();
      if (seen.has(id)) continue;
      seen.add(id);
      const p = packages.get(id);
      // a macro runs while compiling: neither it nor what it uses is in the program
      if (id !== root && p.targets.some((t) => t.kind.includes("proc-macro"))) continue;
      if (id !== root) {
        const known = reached.get(id) ?? { p, systems: new Set() };
        known.systems.add(system);
        reached.set(id, known);
      }
      // only what is compiled into it: not the build scripts' dependencies, nor the tests'
      for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null)) stack.push(d.pkg);
    }
  }
  return [...reached.values()].map(({ p, systems }) => ({
    name: p.name,
    version: p.version,
    licence: p.license ?? undefined,
    address: p.repository ?? p.homepage ?? "",
    authors: p.authors ?? [],
    dir: dirname(p.manifest_path),
    systems: systems.size === SYSTEMS.size ? "" : [...systems].join(" and "),
    note: p.name === "libsqlite3-sys" ? "with SQLite, which is in the public domain" : p.name === "libmimalloc-sys" ? "with mimalloc, by Microsoft (MIT)" : "",
  }));
}

/** What hayro's crates (the pages of a PDF drawn) carry in their `assets`, each with its licence. */
const HAYRO_PARTS = {
  "hayro-cmap/LICENSE.txt": ["hayro, Adobe's character maps", "BSD-3-Clause"],
  "hayro-font/LICENSE_FOXIT": ["hayro, the Foxit fonts", "BSD-3-Clause"],
  "hayro-interpret/CGATS_LICENSE.txt": ["hayro, the CMYK colour profile", "CC0-1.0"],
  "hayro-jpeg2000/LICENSE.txt": ["hayro, the colour profiles of its JPEG 2000 decoder", "CC0-1.0"],
};

function hayroParts(crates, problems) {
  const found = crates
    .filter((c) => c.name.startsWith("hayro") && existsSync(join(c.dir, "assets")))
    .flatMap((c) =>
      readdirSync(join(c.dir, "assets"))
        .filter((f) => /licen[cs]e/i.test(f))
        .map((f) => ({ c, f, key: `${c.name}/${f}` })),
    );
  for (const { key } of found) if (!HAYRO_PARTS[key]) problems.push(`${key}: a licence file this script does not name (HAYRO_PARTS)`);
  for (const key of Object.keys(HAYRO_PARTS)) if (!found.some((part) => part.key === key)) problems.push(`${key} is gone: HAYRO_PARTS is out of date`);
  return found
    .filter(({ key }) => HAYRO_PARTS[key])
    .map(({ c, f, key }) => ({
      name: HAYRO_PARTS[key][0],
      version: `(${c.name} ${c.version})`,
      licence: HAYRO_PARTS[key][1],
      address: c.address,
      authors: [],
      files: [{ name: f, text: clean(readFileSync(join(c.dir, "assets", f), "utf8")) }],
    }));
}

function engine() {
  const dir = join(ROOT, "src-tauri", "engine");
  const file = (f) => [{ name: f, text: clean(readFileSync(join(dir, f), "utf8")) }];
  return [
    {
      name: "Real-ESRGAN's model realesr-animevideov3, built into the program",
      version: "",
      licence: "BSD-3-Clause",
      address: "https://github.com/xinntao/Real-ESRGAN",
      authors: ["Xintao Wang"],
      files: file("Real-ESRGAN-LICENSE.txt"),
    },
    {
      name: "ncnn, the library that runs it (engine/ncnn.dll, Frameworks/libncnn.dylib, engine/libncnn.so)",
      version: "20261020",
      licence: "BSD-3-Clause",
      address: "https://github.com/Tencent/ncnn",
      authors: ["Tencent"],
      files: file("ncnn-LICENSE.txt"),
    },
    {
      name: "LLVM's OpenMP runtime, in ncnn's library",
      version: "18.1.2",
      licence: "Apache-2.0 WITH LLVM-exception",
      address: "https://github.com/llvm/llvm-project",
      authors: ["The LLVM Project"],
      files: file("openmp-LICENSE.txt"),
      systems: "macOS",
    },
  ];
}

const RUST_STD = { name: "The Rust standard library", version: "", licence: "MIT OR Apache-2.0", address: "https://github.com/rust-lang/rust", authors: ["The Rust Project Developers"] };

// ---------------------------------------------------------------- the file

/** Gives each entry its verdict and its texts; adds what goes wrong to `problems`. */
export function settle(groups, problems, apartSeen) {
  for (const group of groups) {
    for (const e of group.entries) {
      const v = verdict(e.licence, e.name);
      if (!v.ok) {
        problems.push(`${e.name}${e.version ? ` ${e.version}` : ""}: ${v.problem}${e.licence ? ` ("${e.licence}")` : ""}`);
        e.chosen = [];
        continue;
      }
      e.chosen = v.chosen;
      for (const a of v.apart) (apartSeen[a] ??= new Set()).add(e.name);
      if (!e.files) e.files = e.dir ? licenceFiles(e.dir, v.chosen) : [];
      if (!e.files.length) {
        e.files = v.chosen.map(usual).filter(Boolean);
        e.usual = true;
        if (e.files.length < v.chosen.length) problems.push(`${e.name} ${e.version}: no licence file in the package, and no usual text of ${v.chosen.join(", ")} in scripts/licence-texts/`);
      }
    }
  }
}

/** The whole file, from the entries settled. */
export function render(groups) {
  // in the order they are written, whatever order they were found in (a build's modules come in
  // no set order): the texts' numbers follow it
  const byName = (a, b) => a.name.localeCompare(b.name, "en") || String(a.version).localeCompare(String(b.version), "en");
  for (const group of groups) group.entries.sort(byName);
  const texts = new Map(); // hash -> { n, text, users }
  for (const group of groups) {
    for (const e of group.entries) {
      e.refs = [];
      for (const f of e.files ?? []) {
        const key = createHash("sha256").update(f.text.replace(/\s+/g, " ")).digest("hex");
        if (!texts.has(key)) texts.set(key, { n: texts.size + 1, text: f.text, name: f.name, users: [] });
        const t = texts.get(key);
        if (t.name.startsWith("the usual text") && !e.usual) t.name = f.name; // a package's own file named it
        t.users.push(e.name + (e.version && !e.version.startsWith("commit") ? ` ${e.version}` : ""));
        e.refs.push(t.n);
      }
    }
  }
  const out = [];
  const line = (s = "") => out.push(s);
  line("Armarius: licences and notices");
  line("==============================");
  line();
  line("Armarius is free software, under the GNU General Public License, version 3 or (at your");
  line("choice) any later version (GPL-3.0-or-later). Its source is at");
  line(SOURCE);
  line("The text of that licence is at the end of this file.");
  line();
  line("Armarius ships with the works listed below, each under its own licence. Where a work offers");
  line("a choice of licences, the one Armarius uses is named after an arrow, and its text is given.");
  line("The numbers in brackets are those of the texts, in part 2; each text is written once.");
  line();
  // (what the AppImage takes from the computer that builds it is not in the lockfiles)
  line("The AppImage for Linux also carries libraries of the system it was built on, Ubuntu 22.04");
  line("(WebKitGTK, GTK and what they need, most under the LGPL; GCC's libgomp under the GPL with");
  line("GCC's exception), as Ubuntu publishes them. Their notices are in it, in usr/share/doc: the");
  line("file unpacks itself when started with --appimage-extract. Their source is Ubuntu's:");
  line("https://packages.ubuntu.com/jammy/");
  line();
  line("This file is written by scripts/licences.mjs: do not edit it by hand.");
  line();
  line();
  line("1. What Armarius ships with");
  line("---------------------------");
  for (const group of groups) {
    line();
    line(group.title);
    line();
    for (const e of group.entries) {
      const choice = e.chosen.join(" AND ") !== e.licence ? ` -> ${e.chosen.join(" AND ")}` : "";
      const head = [e.name, e.version].filter(Boolean).join(" ");
      line(`- ${head}: ${e.licence}${choice} [${e.refs.join(", ")}]${e.systems ? ` (${e.systems} only)` : ""}`);
      if (e.address) line(`  ${e.address}`);
      if (e.usual && e.authors.length) line(`  No licence file of its own. Its authors: ${e.authors.map((a) => a.replace(/\s*<[^>]*>/, "")).join(", ")}.`);
      if (e.note) line(`  ${e.note[0].toUpperCase()}${e.note.slice(1)}.`);
    }
  }
  line();
  line();
  line("2. The licences' texts");
  line("----------------------");
  for (const t of texts.values()) {
    line();
    line(`[${t.n}] ${t.name}, for: ${t.users.join(", ")}`);
    line();
    line(t.text);
  }
  line();
  line();
  line("3. Armarius's licence");
  line("---------------------");
  line();
  line(clean(readFileSync(join(ROOT, "LICENSE"), "utf8")));
  return `${out.join("\n")}\n`;
}

async function main() {
  const check = process.argv.includes("--check");
  const problems = [];
  const compiled = crates();
  const groups = [
    { title: "The reader's engine (src/vendor/foliate-js)", entries: vendored() },
    { title: "The window: the packages in its files", entries: [...(await windowPackages()), ...pdfjsParts(problems)] },
    { title: "The program: the Rust crates compiled into it", entries: [RUST_STD, ...compiled, ...hayroParts(compiled, problems)] },
    { title: "The cover engine (src-tauri/engine)", entries: engine() },
  ];
  const apartSeen = {};
  settle(groups, problems, apartSeen);
  const text = render(groups);
  const count = groups.reduce((n, g) => n + g.entries.length, 0);
  console.log(`licences: ${count} works (${groups.map((g) => `${g.entries.length} ${g.title.split(":")[0].toLowerCase()}`).join(", ")}), ${(Buffer.byteLength(text) / 1024).toFixed(0)} kB`);
  for (const [id, names] of Object.entries(apartSeen)) console.log(`licences: set apart, ${id} (${APART[id].why}): ${[...names].join(", ")}`);
  if (check) {
    const current = existsSync(OUT) ? readFileSync(OUT, "utf8").replace(/\r\n/g, "\n") : "";
    if (current !== text) {
      const [was, now] = [current.split("\n"), text.split("\n")];
      const at = now.findIndex((l, i) => l !== was[i]);
      problems.push(
        `${relative(ROOT, OUT).split(sep).join("/")} is not the one this script writes: a dependency changed. Run node scripts/licences.mjs and commit the file. First line that differs, ${at + 1}: "${was[at] ?? ""}" in the file, "${now[at] ?? ""}" now.`,
      );
    }
  } else if (!problems.length) {
    writeFileSync(OUT, text);
    console.log(`licences: written to ${relative(ROOT, OUT)}`);
  }
  for (const p of problems) console.error(`licences: ${p}`);
  if (problems.length) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) await main();
