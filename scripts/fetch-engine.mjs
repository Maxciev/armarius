// Puts the ncnn library, which runs the cover engine (src-tauri/src/folder/ncnn.rs), in
// src-tauri/engine/, from Tencent's release page, checked against the SHA-256 written here.
// The model is in the repository; the library (19 MB, 24 on a Mac) is not.
//
// On Windows the library is taken as it is. For a Mac, Tencent publishes it only to be linked into
// a program (a static library, for Apple silicon and Intel at once, with LLVM's OpenMP beside
// it): it is made here into one that can be loaded, by the compiler of Apple's command line tools,
// with nothing changed in it. Its functions are hidden there from whoever loads it: each one that
// ncnn.rs calls is given a second name that is not ("armarius_ncnn_net_create"), which only goes
// to the first. It has no Vulkan: the graphics card would need MoltenVK beside it, another library,
// and the processor makes a cover of 400 × 600 sharp in two or three seconds on GitHub's Macs
// (docs/JOURNAL.md, "The Mac, measured and whole").
//
//   node scripts/fetch-engine.mjs
//
// Run once after cloning, before building for Windows or a Mac; scripts/release.mjs runs it too.
// Without it, Armarius still builds and runs, and offers to download the older separate engine
// instead. Other systems: not wired in yet (the downloaded engine is used there).

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TARGET = join(ROOT, "src-tauri", "engine");

// https://github.com/Tencent/ncnn/releases/tag/20261020
const WINDOWS = {
  url: "https://github.com/Tencent/ncnn/releases/download/20261020/ncnn-20261020-windows-vs2022-shared.zip",
  sha256: "7f39107af5ee4c1e657b8fd01e8b3cad6c0ab7fdbb0713532f01937134285b3d",
  inside: "ncnn-20261020-windows-vs2022-shared/x64/bin/ncnn.dll",
  library: "ncnn.dll",
};
const MACOS = {
  url: "https://github.com/Tencent/ncnn/releases/download/20261020/ncnn-20261020-macos.zip",
  sha256: "e33de27e608da9f71c7c47b61cc2c443f08371f1df47a8222ea493ccd93e3f2d",
  inside: "ncnn.framework/Versions/A/ncnn",
  beside: "openmp.framework/Versions/A/openmp",
  library: "libncnn.dylib",
  // the oldest macOS Tencent's library is built for
  system: "11.0",
};

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

const release = { win32: WINDOWS, darwin: MACOS }[process.platform];
if (!release) {
  console.log("fetch-engine: only Windows and macOS are wired in yet; nothing to do here.");
  process.exit(0);
}
const library = join(TARGET, release.library);
// the library already there, taken from this very archive earlier
const known = join(TARGET, `${release.library}.sha256`);
if (existsSync(library) && existsSync(known) && readFileSync(known, "utf8").trim() === sha256(readFileSync(library))) {
  console.log(`fetch-engine: ${release.library} is already there.`);
  process.exit(0);
}

/** Windows: the library, out of the archive. */
function unpackWindows(zip, work) {
  // Windows 10 and later have bsdtar, which reads zip files (named in full: another tar, such as
  // Git's, may come first in the PATH and does not)
  const tar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
  execFileSync(tar, ["-xf", zip, "-C", work, release.inside], { stdio: "inherit" });
  copyFileSync(join(work, release.inside), library);
}
/** A Mac: the library made from the two of the archive, for both kinds of Mac. */
function linkMac(zip, work) {
  execFileSync("/usr/bin/tar", ["-xf", zip, "-C", work, release.inside, release.beside], { stdio: "inherit" });
  const called = [...readFileSync(join(ROOT, "src-tauri", "src", "folder", "ncnn.rs"), "utf8").matchAll(/get!\("(ncnn_\w+)"\)/g)].map(([, name]) => name);
  if (!called.length) throw new Error("no function of ncnn found in ncnn.rs");
  const doors = join(work, "doors.S");
  const goTo = "#if defined(__arm64__)\n#define GO b\n#else\n#define GO jmp\n#endif\n.text\n.p2align 2\n";
  writeFileSync(doors, goTo + called.map((name) => `.globl _armarius_${name}\n_armarius_${name}:\n  GO _${name}\n`).join(""));
  execFileSync(
    "/usr/bin/clang++",
    [
      "-dynamiclib",
      doors,
      ...["-arch", "arm64", "-arch", "x86_64", `-mmacosx-version-min=${release.system}`],
      ...["-install_name", `@rpath/${release.library}`, "-o", library],
      // the whole of ncnn, then only what is reached from those names
      `-Wl,-force_load,${join(work, release.inside)}`,
      join(work, release.beside),
      ...["-Wl,-exported_symbol,_armarius_ncnn_*", "-Wl,-dead_strip", "-Wl,-x"],
    ],
    { stdio: "inherit" },
  );
}

const work = join(tmpdir(), `armarius-ncnn-${process.pid}`);
rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });
try {
  console.log(`fetch-engine: downloading ${release.url}`);
  const response = await fetch(release.url);
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const archive = Buffer.from(await response.arrayBuffer());
  if (sha256(archive) !== release.sha256) throw new Error("the archive is not the one expected (SHA-256)");
  const zip = join(work, "ncnn.zip");
  writeFileSync(zip, archive);
  mkdirSync(TARGET, { recursive: true });
  if (process.platform === "darwin") linkMac(zip, work);
  else unpackWindows(zip, work);
  writeFileSync(known, `${sha256(readFileSync(library))}\n`);
  console.log(`fetch-engine: ${release.library} is in ${TARGET}`);
} catch (e) {
  console.error(`fetch-engine: ${e.message}`);
  process.exitCode = 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
