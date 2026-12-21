// Puts the ncnn library, which runs the cover engine (src-tauri/src/folder/ncnn.rs), in
// src-tauri/engine/, from Tencent's release page, checked against the SHA-256 written here.
// The model is in the repository; the library (some 20 MB) is not.
//
//   node scripts/fetch-engine.mjs
//
// Run once after cloning, before building for Windows or for Linux; scripts/release.mjs runs it too.
// Without it, Armarius still builds and runs, and offers to download the older separate engine
// instead. macOS: not wired in yet (the downloaded engine is used there).

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const TARGET = join(ROOT, "src-tauri", "engine");

// https://github.com/Tencent/ncnn/releases/tag/20261020
const RELEASES = {
  win32: {
    url: "https://github.com/Tencent/ncnn/releases/download/20261020/ncnn-20261020-windows-vs2022-shared.zip",
    sha256: "7f39107af5ee4c1e657b8fd01e8b3cad6c0ab7fdbb0713532f01937134285b3d",
    inside: "ncnn-20261020-windows-vs2022-shared/x64/bin/ncnn.dll",
    library: "ncnn.dll",
  },
  // built for Ubuntu 22.04, the system Armarius's own files for Linux are built on; it needs
  // the system's libgomp.so.1, which the package names and the AppImage carries
  linux: {
    url: "https://github.com/Tencent/ncnn/releases/download/20261020/ncnn-20261020-ubuntu-2204-shared.zip",
    sha256: "d3152bf1bc0003b41f7cc8f50636df4fa28c87e63afaa21122e5f4bf759f50ca",
    inside: "ncnn-20261020-ubuntu-2204-shared/lib/libncnn.so.1.0.20261020",
    library: "libncnn.so",
  },
};

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

const release = process.arch === "x64" ? RELEASES[process.platform] : undefined;
if (!release) {
  console.log(`fetch-engine: not wired in for ${process.platform} ${process.arch}; nothing to do here.`);
  process.exit(0);
}
const library = join(TARGET, release.library);
// the library already there, taken from this very archive earlier
const known = join(TARGET, `${release.library}.sha256`);
if (existsSync(library) && existsSync(known) && readFileSync(known, "utf8").trim() === sha256(readFileSync(library))) {
  console.log(`fetch-engine: ${release.library} is already there.`);
  process.exit(0);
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
  // Windows 10 and later have bsdtar, which reads zip files (named in full: another tar, such as
  // Git's, may come first in the PATH and does not)
  if (process.platform === "win32") {
    const tar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
    execFileSync(tar, ["-xf", zip, "-C", work, release.inside], { stdio: "inherit" });
  } else execFileSync("unzip", ["-q", zip, release.inside, "-d", work], { stdio: "inherit" });
  mkdirSync(TARGET, { recursive: true });
  copyFileSync(join(work, release.inside), library);
  writeFileSync(known, `${sha256(readFileSync(library))}\n`);
  console.log(`fetch-engine: ${release.library} is in ${TARGET}`);
} catch (e) {
  console.error(`fetch-engine: ${e.message}`);
  process.exitCode = 1;
} finally {
  rmSync(work, { recursive: true, force: true });
}
