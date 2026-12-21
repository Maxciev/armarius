// Releases of Armarius for Windows, macOS and Linux, laid out for armarius.app.
//
// All are built on GitHub, the first two code-signed there in the name of Alder'Hand: the Windows installer
// with Azure Artifact Signing (so that Windows shows a known publisher), the Mac application with
// the Developer ID certificate, then notarized by Apple (so that macOS opens it without a
// warning). Linux asks for no such signature. The update signature is made here, with the
// maintainer's key.
//
// The release's notes are written once, in src/whatIsNew.json: three to eight lines a version, in
// English, and in each other language someone wrote them in (French at least, as many lines). The
// application shows them once after the update ("What is new", src/whatIsNew.ts) and in
// Settings › About; publish sends the English lines to latest.json, which the banner offering the
// update shows. A version with no notes there is refused by prepare, publish and the former way.
//
//   node scripts/release.mjs prepare <version>
//       Checks that src/whatIsNew.json has the notes of <version>, then sets <version> in
//       package.json, src-tauri/tauri.conf.json, src-tauri/Cargo.toml and src-tauri/Cargo.lock,
//       and says how to commit, tag and push: pushing the tag vX.Y.Z starts
//       .github/workflows/release.yml, which builds and signs the installer.
//
//   node scripts/release.mjs notes <version>
//       Writes the notes of <version> as latest.json will hold them, to read them before
//       publishing. Changes nothing.
//
//   node scripts/release.mjs publish <version> [--site <path>] [--only windows|macos|linux] [--run <id>]
//       Downloads what the workflow kept for the tag v<version> (with the GitHub CLI, gh): the
//       signed Windows installer, whose code signature is checked here, and the notarized Mac
//       application when the run built one (its signature was checked on the Mac that built it).
//       Signs each for the updater and copies them into <site>/releases/<version>/, with
//       releases/latest.json (what the application asks at start) and releases/downloads.json
//       (what the website's download box shows).
//       --only publishes one system: the other one's lines in the two files are kept when they
//       are of this version, so a Mac build made later joins a release already laid out.
//       Linux (an AppImage and a Debian package) is laid out with --only linux alone: it is a
//       trial, published with version 0.9.2 at the earliest (docs/AUDIT.md, session 72).
//       A system this release does not bring keeps, on the website, the download of the release
//       before (downloads.json, with its own version); the updater is told nothing for it.
//       --run takes the files from that run of the workflow instead of the tag's (a build
//       started by hand on main, of the same version).
//
//   node scripts/release.mjs build
//       Builds the version in tauri.conf.json, without the update signature: what the workflow
//       runs. On Windows, the installer; on a Mac, the application for Apple silicon and Intel
//       at once and its disk image. On Linux, the AppImage and the Debian package.
//
//   node scripts/release.mjs pack
//       On a Mac, after `build` and after Apple's ticket is attached to the application: packs
//       the application into the archive the updater downloads.
//
//   node scripts/release.mjs <version> [--site <path>]
//       The former way, without code signing: sets the version, builds here, signs for the
//       updater and lays the release out. Windows warns about such an installer.
//
// The update key is read from TAURI_SIGNING_PRIVATE_KEY (the key itself or the path to its
// file), by default ~/.tauri/armarius.key; its password from TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
// Then build the site (node build.mjs in armarius-site) and upload dist/ as usual. Nothing is
// uploaded, committed or pushed by this script.

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SITE_URL = "https://armarius.app";
const WORKFLOW = "release.yml";
const SIGNED_ARTIFACT = "Armarius-signed";
/** What the workflow keeps of a Mac build signed with the Developer ID and notarized. */
const MAC_ARTIFACT = "Armarius-macos";
/** What it keeps for Linux: the AppImage and the Debian package. */
const LINUX_ARTIFACT = "Armarius-linux";
const SYSTEMS = ["windows", "macos", "linux"];
/** Published without being asked for by name. Linux is not: it is a trial until version 0.9.2. */
const USUAL = ["windows", "macos"];
/** The publisher written in Armarius's code signing certificates (Azure Artifact Signing). */
const SIGNER = "CN=Alder'Hand";
const BUNDLE_DIR = join(ROOT, "src-tauri/target/release/bundle/nsis");
/** One application for Apple silicon and Intel. */
const MAC_TARGET = "universal-apple-darwin";
const MAC_BUNDLE_DIR = join(ROOT, "src-tauri/target", MAC_TARGET, "release/bundle");
const LINUX_BUNDLE_DIR = join(ROOT, "src-tauri/target/release/bundle");
const shell = process.platform === "win32";

function fail(message) {
  console.error(`release: ${message}`);
  process.exit(1);
}

// ---------- arguments ----------
const positional = [];
const options = {};
for (let i = 2; i < process.argv.length; i++) {
  const a = process.argv[i];
  if (a.startsWith("--")) options[a] = process.argv[++i];
  else positional.push(a);
}
const COMMANDS = ["prepare", "notes", "publish", "build", "pack"];
const command = COMMANDS.includes(positional[0]) ? positional[0] : "local";
const version = command === "local" ? positional[0] : positional[1];
const site = resolve(options["--site"] ?? join(ROOT, "..", "armarius-site"));
const configOverride = options["--config"]; // for tests only: a JSON merged into tauri.conf.json at build time
const notesFile = resolve(options["--notes-file"] ?? join(ROOT, "src", "whatIsNew.json")); // another file: for tests only
const only = options["--only"];
const runId = options["--run"];
if ("--notes" in options) fail("--notes is gone: the notes are written once, in src/whatIsNew.json (node scripts/release.mjs notes <version> shows them)");
if (only !== undefined && !SYSTEMS.includes(only)) fail(`--only takes ${SYSTEMS.join(" or ")}`);
if (runId !== undefined && !/^\d+$/.test(runId)) fail("--run takes the number of a run of the workflow (see gh run list --workflow release.yml)");

const installerName = (v) => `Armarius_${v}_x64-setup.exe`;
const macImageName = (v) => `Armarius_${v}_universal.dmg`;
/** The application alone, packed: what the updater downloads on a Mac. */
const macUpdateName = (v) => `Armarius_${v}_universal.app.tar.gz`;
/** For Linux: the file that runs as it is, which the updater replaces, and the Debian package. */
const appImageName = (v) => `Armarius_${v}_amd64.AppImage`;
const debName = (v) => `Armarius_${v}_amd64.deb`;
const readConf = () => JSON.parse(readFileSync(join(ROOT, "src-tauri/tauri.conf.json"), "utf8"));

function needVersion() {
  if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
    fail(`give the version, e.g. node scripts/release.mjs ${command === "local" ? "" : `${command} `}0.2.1`);
  }
}
function needSite() {
  if (!existsSync(join(site, "build.mjs"))) fail(`no website found at ${site} (use --site <path>)`);
}

// ---------- the release's notes ----------
/** The languages a version's notes must be in, besides any other someone wrote. */
const NOTES_LANGUAGES = ["en", "fr"];
const NOTES_LINES = [3, 8];
/**
 * The notes of version `v`, by language, from src/whatIsNew.json; fails when they are not there,
 * or not three to eight lines in English and as many in each other language.
 */
function notesOf(v) {
  const name = notesFile.slice(ROOT.length + 1) || notesFile;
  let all;
  try {
    all = JSON.parse(readFileSync(notesFile, "utf8"));
  } catch (e) {
    fail(`${name} could not be read: ${e.message}`);
  }
  const of = all?.[v];
  if (!of || typeof of !== "object") fail(`no notes for ${v} in ${name}: write its lines there first (in English and French, ${NOTES_LINES.join(" to ")} lines)`);
  for (const language of NOTES_LANGUAGES) if (!Array.isArray(of[language])) fail(`the notes of ${v} in ${name} have no "${language}" lines`);
  const [fewest, most] = NOTES_LINES;
  if (of.en.length < fewest || of.en.length > most) fail(`the notes of ${v} in ${name} have ${of.en.length} English lines: ${fewest} to ${most}`);
  for (const [language, lines] of Object.entries(of)) {
    if (!Array.isArray(lines) || lines.length !== of.en.length) fail(`the notes of ${v} in ${name}: "${language}" has not as many lines as "en" (${of.en.length})`);
    if (lines.some((line) => typeof line !== "string" || !line.trim())) fail(`the notes of ${v} in ${name}: "${language}" has an empty line`);
  }
  return of;
}
/** What latest.json says of the version: its English lines, one a line (as 0.9.0 published them). */
const updateNotes = (v) => notesOf(v).en.join("\n");

// ---------- the version, in the places that hold it ----------
function setVersion(file, pattern, replacement) {
  const path = join(ROOT, file);
  const text = readFileSync(path, "utf8");
  if (!pattern.test(text)) fail(`no version found in ${file}`);
  writeFileSync(path, text.replace(pattern, replacement));
}
function setVersions() {
  setVersion("package.json", /"version":\s*"[^"]+"/, `"version": "${version}"`);
  setVersion("src-tauri/tauri.conf.json", /"version":\s*"[^"]+"/, `"version": "${version}"`);
  setVersion("src-tauri/Cargo.toml", /^version\s*=\s*"[^"]+"/m, `version = "${version}"`);
  setVersion("src-tauri/Cargo.lock", /(\[\[package\]\]\r?\nname = "armarius"\r?\nversion = )"[^"]+"/, `$1"${version}"`);
}

// ---------- the update key ----------
function updateKeyEnv() {
  const env = { ...process.env };
  if (!env.TAURI_SIGNING_PRIVATE_KEY) {
    const keyFile = join(homedir(), ".tauri", "armarius.key");
    if (!existsSync(keyFile)) fail(`no signing key: set TAURI_SIGNING_PRIVATE_KEY or create ${keyFile} (pnpm tauri signer generate -w "${keyFile}")`);
    env.TAURI_SIGNING_PRIVATE_KEY = readFileSync(keyFile, "utf8").trim();
  } else if (existsSync(env.TAURI_SIGNING_PRIVATE_KEY)) {
    env.TAURI_SIGNING_PRIVATE_KEY = readFileSync(env.TAURI_SIGNING_PRIVATE_KEY, "utf8").trim();
  }
  if (env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD === undefined) {
    fail('set the key\'s password for this terminal first: $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "…"');
  }
  // The password is checked now, on a scratch file, rather than after minutes of work.
  const probe = join(tmpdir(), `armarius-key-check-${process.pid}.txt`);
  writeFileSync(probe, "Armarius\n");
  let problem = null;
  try {
    updateSign(probe, env);
  } catch (e) {
    const said = `${e.stderr ?? ""}${e.stdout ?? ""}`;
    problem = /password/i.test(said) ? "wrong password for the signing key: nothing was done" : `the signing key could not be used: ${said.trim()}`;
  }
  rmSync(probe, { force: true });
  rmSync(`${probe}.sig`, { force: true });
  if (problem) fail(problem);
  if (!readConf().plugins?.updater?.pubkey && !configOverride) {
    fail("plugins.updater.pubkey is empty in tauri.conf.json: put the public key there first, or the application will refuse its own updates");
  }
  return env;
}
/** Writes <file>.sig, the signature the updater checks. */
function updateSign(file, env) {
  execFileSync("pnpm", ["tauri", "signer", "sign", `"${file}"`], { cwd: ROOT, env, stdio: "pipe", shell });
}

// ---------- build ----------
/**
 * The cover engine's library, fetched, and what goes with it into the installer or the package,
 * beside the program (folder/ncnn.rs): the licences of the library and of the model built into
 * Armarius.
 */
function engineResources(library) {
  execFileSync(process.execPath, [join(ROOT, "scripts", "fetch-engine.mjs")], { cwd: ROOT, stdio: "inherit" });
  return Object.fromEntries([library, "ncnn-LICENSE.txt", "Real-ESRGAN-LICENSE.txt"].map((f) => [`engine/${f}`, `engine/${f}`]));
}

function buildInstaller(v, { env = process.env, updaterArtifacts = false } = {}) {
  // A signature left by an earlier build must never be taken for this one's.
  rmSync(join(BUNDLE_DIR, `${installerName(v)}.sig`), { force: true });
  const engine = engineResources("ncnn.dll");
  const extra = configOverride ? JSON.parse(configOverride) : {};
  const buildConfig = {
    ...extra,
    bundle: { ...(extra.bundle ?? {}), resources: { ...engine, ...(extra.bundle?.resources ?? {}) }, createUpdaterArtifacts: updaterArtifacts },
  };
  // Passed as a file: on Windows the shell would strip the quotes of inline JSON.
  const buildConfigFile = join(tmpdir(), `armarius-release-${process.pid}.json`);
  writeFileSync(buildConfigFile, JSON.stringify(buildConfig));
  console.log(`Building Armarius ${v}…`);
  try {
    execFileSync("pnpm", ["tauri", "build", "--bundles", "nsis", "--config", `"${buildConfigFile}"`], { cwd: ROOT, env, stdio: "inherit", shell });
  } finally {
    rmSync(buildConfigFile, { force: true });
  }
  const installer = join(BUNDLE_DIR, installerName(v));
  if (!existsSync(installer)) fail(`installer not found in ${BUNDLE_DIR}`);
  return installer;
}

/** On a Mac: the application and its disk image. */
function buildMac(v) {
  // The cover engine's library goes among the application's own (Contents/Frameworks), where the
  // build signs it with the application, as Apple asks; the licences go in its resources.
  execFileSync(process.execPath, [join(ROOT, "scripts", "fetch-engine.mjs")], { cwd: ROOT, stdio: "inherit" });
  const resources = Object.fromEntries(["ncnn-LICENSE.txt", "openmp-LICENSE.txt", "Real-ESRGAN-LICENSE.txt"].map((f) => [`engine/${f}`, `engine/${f}`]));
  const macOS = {
    frameworks: [join(ROOT, "src-tauri", "engine", "libncnn.dylib")],
    // Signed by no one ("-", a build for trying), the application may load no library but the
    // system's under Apple's hardened runtime, which asks for the same signer; a release has both.
    hardenedRuntime: process.env.APPLE_SIGNING_IDENTITY !== "-",
  };
  const buildConfigFile = join(tmpdir(), `armarius-release-${process.pid}.json`);
  writeFileSync(buildConfigFile, JSON.stringify({ bundle: { createUpdaterArtifacts: false, resources, macOS } }));
  console.log(`Building Armarius ${v} for macOS…`);
  try {
    execFileSync("pnpm", ["tauri", "build", "--target", MAC_TARGET, "--bundles", "app,dmg", "--config", buildConfigFile], { cwd: ROOT, stdio: "inherit" });
  } finally {
    rmSync(buildConfigFile, { force: true });
  }
  const image = join(MAC_BUNDLE_DIR, "dmg", macImageName(v));
  if (!existsSync(image)) fail(`disk image not found in ${join(MAC_BUNDLE_DIR, "dmg")}`);
  return image;
}
/**
 * On Linux: the AppImage and the package for Debian and Ubuntu. What is Linux's alone in them (the
 * formats Armarius opens, what the package asks for) is in src-tauri/tauri.linux.conf.json, which
 * Tauri reads there by itself. (`--config`: another version, another updater, for the trial of an
 * update: scripts/linux-updated.sh.)
 */
function buildLinux(v) {
  const extra = configOverride ? JSON.parse(configOverride) : {};
  const built = extra.version ?? v;
  const buildConfig = { ...extra, bundle: { ...(extra.bundle ?? {}), resources: engineResources("libncnn.so"), createUpdaterArtifacts: false } };
  const buildConfigFile = join(tmpdir(), `armarius-release-${process.pid}.json`);
  writeFileSync(buildConfigFile, JSON.stringify(buildConfig));
  console.log(`Building Armarius ${built} for Linux…`);
  try {
    execFileSync("pnpm", ["tauri", "build", "--bundles", "appimage,deb", "--config", buildConfigFile], { cwd: ROOT, stdio: "inherit" });
  } finally {
    rmSync(buildConfigFile, { force: true });
  }
  const files = [join(LINUX_BUNDLE_DIR, "appimage", appImageName(built)), join(LINUX_BUNDLE_DIR, "deb", debName(built))];
  for (const file of files) if (!existsSync(file)) fail(`not built: ${file}`);
  return files;
}
/**
 * On a Mac: the archive of the application that the updater downloads, which installs the
 * application as it is in it. Made once the application is signed and, for a release, once
 * Apple's ticket is attached to it. It goes beside the disk image, so that the workflow keeps
 * the two files side by side. (COPYFILE_DISABLE: no "._" files of macOS's own beside the real
 * ones.)
 */
function packMac(v) {
  const application = join(MAC_BUNDLE_DIR, "macos", "Armarius.app");
  if (!existsSync(application)) fail(`no application in ${join(MAC_BUNDLE_DIR, "macos")}: run node scripts/release.mjs build first`);
  const update = join(MAC_BUNDLE_DIR, "dmg", macUpdateName(v));
  rmSync(update, { force: true });
  execFileSync("tar", ["-czf", update, "-C", join(MAC_BUNDLE_DIR, "macos"), "Armarius.app"], { env: { ...process.env, COPYFILE_DISABLE: "1" }, stdio: "inherit" });
  console.log(`Packed for the updater: ${update}`);
  return update;
}

// ---------- code signature ----------
/** The Authenticode signature of a file, as Windows reads it. */
function codeSignature(file) {
  const script =
    "$s = Get-AuthenticodeSignature -LiteralPath $env:ARMARIUS_FILE; " +
    "[pscustomobject]@{ status = [string]$s.Status; message = $s.StatusMessage; subject = $s.SignerCertificate.Subject } | ConvertTo-Json -Compress";
  // Without PSModulePath: started from PowerShell 7, Node hands its module folders down to Windows
  // PowerShell, which then finds PowerShell 7's Security module and cannot load it.
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => name.toLowerCase() !== "psmodulepath"));
  const out = execFileSync("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], {
    env: { ...env, ARMARIUS_FILE: file },
    encoding: "utf8",
  });
  return JSON.parse(out);
}

// ---------- the signed installer, from GitHub ----------
function gh(args) {
  try {
    return execFileSync("gh", args, { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  } catch (e) {
    if (e.code === "ENOENT") fail("the GitHub CLI (gh) is needed: https://cli.github.com, then gh auth login");
    fail(`gh ${args.join(" ")}: ${`${e.stderr ?? ""}`.trim() || e.message}`);
  }
}
/** The run of the workflow the files come from: the tag's, or the one named with --run. */
function releaseRun(v) {
  let id = runId;
  if (!id) {
    const tag = `v${v}`;
    const runs = JSON.parse(gh(["run", "list", "--workflow", WORKFLOW, "--branch", tag, "--limit", "1", "--json", "databaseId"]));
    if (!runs.length) fail(`no run of ${WORKFLOW} for the tag ${tag}: push it first (git push origin ${tag})`);
    id = String(runs[0].databaseId);
  }
  const run = JSON.parse(gh(["run", "view", id, "--json", "databaseId,status,url,workflowName,jobs"]));
  if (run.workflowName !== "Release") fail(`run ${id} is a run of "${run.workflowName}", not of the release workflow: ${run.url}`);
  if (run.status !== "completed") fail(`the build is not finished (${run.status}): ${run.url}`);
  const kept = gh(["api", `repos/{owner}/{repo}/actions/runs/${id}/artifacts`, "--jq", ".artifacts[].name"])
    .split(/\r?\n/)
    .filter(Boolean);
  return { ...run, kept };
}
/** Why a system's files cannot be taken from this run, or null when they can. */
function unavailable(run, system) {
  const job = run.jobs.find((j) => j.name === system);
  if (!job) return `this run built nothing for ${system}`;
  if (job.conclusion !== "success") return `the ${system} build did not succeed (${job.conclusion})`;
  const artifact = { windows: SIGNED_ARTIFACT, macos: MAC_ARTIFACT, linux: LINUX_ARTIFACT }[system];
  if (!run.kept.includes(artifact)) {
    if (system === "linux") return "the run kept nothing for Linux";
    return system === "macos" ? "the Mac build of this run is not signed with the Developer ID (a build for trying only)" : "the run kept no signed installer (did the signing step run?)";
  }
  return null;
}
function downloadSigned(v, run, into) {
  gh(["run", "download", String(run.databaseId), "--name", SIGNED_ARTIFACT, "--dir", into]);
  const installer = join(into, installerName(v));
  if (!existsSync(installer)) fail(`the run kept no installer of version ${v} (is it a build of another version?): ${run.url}`);
  return installer;
}
function downloadMac(v, run, into) {
  gh(["run", "download", String(run.databaseId), "--name", MAC_ARTIFACT, "--dir", into]);
  const image = join(into, macImageName(v));
  const update = join(into, macUpdateName(v));
  if (!existsSync(image) || !existsSync(update)) fail(`the run kept no Mac application of version ${v} (is it a build of another version?): ${run.url}`);
  return { image, update };
}

/** The AppImage and the package: the workflow keeps each in the folder it was built in. */
function downloadLinux(v, run, into) {
  gh(["run", "download", String(run.databaseId), "--name", LINUX_ARTIFACT, "--dir", into]);
  const appImage = join(into, "appimage", appImageName(v));
  const deb = join(into, "deb", debName(v));
  if (!existsSync(appImage) || !existsSync(deb)) fail(`the run kept no files for Linux of version ${v} (is it a build of another version?): ${run.url}`);
  return { appImage, deb };
}

// ---------- lay out the release ----------
/** What a file of the release says today, when it is of this version; a new one otherwise. */
function sameVersion(file, v, fresh) {
  if (existsSync(file)) {
    try {
      const said = JSON.parse(readFileSync(file, "utf8"));
      if (said.version === v) return said;
    } catch {
      // unreadable: written again
    }
  }
  return fresh;
}
/**
 * The downloads of the release before, for the systems this one does not bring: each keeps its
 * file, marked with its own version and date, so that the website still offers it (a release for
 * Windows alone leaves the Mac application of the release before in its place). A file that is no
 * longer in the site is not kept.
 */
function downloadsBefore(file, v, pieces) {
  let before;
  try {
    before = JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return {};
  }
  if (!before?.version || before.version === v) return {};
  const kept = {};
  for (const [system, download] of Object.entries(before.files ?? {})) {
    if (pieces[system] || !download?.url) continue;
    if (!existsSync(join(site, download.url))) {
      console.log(`The ${system} download of ${before.version} is no longer in ${site}: the website will not offer it.`);
      continue;
    }
    // its own version, when it was already kept from an earlier release
    kept[system] = { version: before.version, date: before.date, ...download };
  }
  return kept;
}

/**
 * `pieces`: per system, the files to publish. Windows: { installer, signature }. macOS: { image,
 * update, signature } (the disk image a person downloads, the archive the updater downloads and
 * its signature). Linux: { appImage, appImageSignature, deb, debSignature } (each is what a person
 * downloads and what the updater does). A system that is not in `pieces` keeps its lines when the files are already of
 * this version. When they are of the release before, the website keeps that system's download
 * (downloads.json), and the updater is told nothing for it (latest.json): that file has one
 * version for every system, and an application told of this version with the files of the one
 * before would install itself again at each start. `signedBy`: who signed the code, written in
 * downloads.json for the website.
 */
function layOut(v, pieces, notes, signedBy = null) {
  const out = join(site, "releases");
  const versionDir = join(out, v);
  mkdirSync(versionDir, { recursive: true });
  const now = new Date();
  const latest = sameVersion(join(out, "latest.json"), v, { version: v, notes: "", pub_date: now.toISOString().replace(/\.\d{3}Z$/, "Z"), platforms: {} });
  const before = downloadsBefore(join(out, "downloads.json"), v, pieces);
  const downloads = sameVersion(join(out, "downloads.json"), v, { version: v, date: now.toISOString().slice(0, 10), files: before });
  latest.notes = notes;
  const path = (name) => `/releases/${v}/${name}`;
  const keep = (file, name) => copyFileSync(file, join(versionDir, name));
  const size = (name) => statSync(join(versionDir, name)).size;

  if (pieces.windows) {
    const name = installerName(v);
    keep(pieces.windows.installer, name);
    keep(pieces.windows.signature, `${name}.sig`);
    latest.platforms["windows-x86_64"] = { signature: readFileSync(pieces.windows.signature, "utf8").trim(), url: `${SITE_URL}${path(name)}` };
    downloads.files.windows = { url: path(name), size: size(name) };
  }
  if (pieces.macos) {
    const image = macImageName(v);
    const update = macUpdateName(v);
    keep(pieces.macos.image, image);
    keep(pieces.macos.update, update);
    keep(pieces.macos.signature, `${update}.sig`);
    // one application for both kinds of Mac
    const entry = { signature: readFileSync(pieces.macos.signature, "utf8").trim(), url: `${SITE_URL}${path(update)}` };
    latest.platforms["darwin-aarch64"] = entry;
    latest.platforms["darwin-x86_64"] = entry;
    downloads.files.macos = { url: path(image), size: size(image) };
  }
  if (pieces.linux) {
    const { appImage, appImageSignature, deb, debSignature } = pieces.linux;
    const entry = (file, signature, name) => {
      keep(file, name);
      keep(signature, `${name}.sig`);
      return { signature: readFileSync(signature, "utf8").trim(), url: `${SITE_URL}${path(name)}` };
    };
    // The updater asks for the kind it was installed as, then for the system alone.
    latest.platforms["linux-x86_64-appimage"] = entry(appImage, appImageSignature, appImageName(v));
    latest.platforms["linux-x86_64-deb"] = entry(deb, debSignature, debName(v));
    latest.platforms["linux-x86_64"] = latest.platforms["linux-x86_64-appimage"];
    downloads.files.linux = { url: path(appImageName(v)), size: size(appImageName(v)), deb: { url: path(debName(v)), size: size(debName(v)) } };
  }
  // (Linux's files carry no publisher's signature: alone, they are signed by no one)
  if (signedBy && (pieces.windows || pieces.macos)) downloads.signedBy = signedBy;

  writeFileSync(join(out, "latest.json"), JSON.stringify(latest, null, 2) + "\n");
  writeFileSync(join(out, "downloads.json"), JSON.stringify(downloads, null, 2) + "\n");

  console.log(`
Armarius ${v} is ready in ${versionDir} (${Object.keys(downloads.files)
    .map((system) => (downloads.files[system].version ? `${system} stays at ${downloads.files[system].version}` : system))
    .join(", ")})
  latest.json and downloads.json written in ${out}
Next, in ${site}: node build.mjs, and upload dist/ with FileZilla.`);
}

// ---------- commands ----------
if (command === "prepare") {
  needVersion();
  notesOf(version);
  setVersions();
  console.log(`
Version ${version} set in package.json, tauri.conf.json, Cargo.toml and Cargo.lock.
Next:
  git commit -am "Release ${version}"
  git tag v${version}
  git push origin main v${version}
GitHub then builds the installer and signs it (Actions → Release). When the build is green:
  node scripts/release.mjs publish ${version}
Its notes, from src/whatIsNew.json: node scripts/release.mjs notes ${version}`);
} else if (command === "notes") {
  needVersion();
  console.log(updateNotes(version));
} else if (command === "build") {
  if (process.platform === "darwin") buildMac(readConf().version);
  else if (process.platform === "linux") buildLinux(readConf().version);
  else buildInstaller(readConf().version);
} else if (command === "pack") {
  if (process.platform !== "darwin") fail("pack is for the Mac application: run it on a Mac");
  packMac(readConf().version);
} else if (command === "publish") {
  needVersion();
  needSite();
  const wanted = only ? [only] : USUAL;
  if (wanted.includes("windows") && process.platform !== "win32") fail("publish checks the installer's code signature with Windows: run it on Windows");
  const notes = updateNotes(version);
  const env = updateKeyEnv();
  const run = releaseRun(version);
  // Without --only, Windows must be there and the Mac joins when the run built it.
  const pieces = {};
  for (const system of wanted) {
    const why = unavailable(run, system);
    if (!why) pieces[system] = true;
    else if (only || system === "windows") fail(`${why}: ${run.url}`);
    else console.log(`No Mac application in this release: ${why}. It can join later: node scripts/release.mjs publish ${version} --only macos --run <id>`);
  }
  const work = join(tmpdir(), `armarius-publish-${process.pid}`);
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true });
  try {
    if (pieces.windows) {
      console.log(`Downloading the signed installer of ${version}…`);
      const installer = downloadSigned(version, run, work);
      const signature = codeSignature(installer);
      if (signature.status !== "Valid") fail(`the installer's code signature is not valid: ${signature.status} (${signature.message})`);
      if (!`${signature.subject}`.includes(SIGNER)) fail(`the installer is signed by ${signature.subject}, not by ${SIGNER}`);
      console.log(`Code signature valid: ${signature.subject}`);
      // after the code signature, which changes the file: the updater checks the file as served
      updateSign(installer, env);
      pieces.windows = { installer, signature: `${installer}.sig` };
    }
    if (pieces.macos) {
      console.log(`Downloading the Mac application of ${version}…`);
      const { image, update } = downloadMac(version, run, work);
      // Its Developer ID signature and Apple's notarization were checked by the Mac that built
      // it, the only kind of computer that can: the workflow keeps it under this name only then.
      updateSign(update, env);
      pieces.macos = { image, update, signature: `${update}.sig` };
    }
    if (pieces.linux) {
      console.log(`Downloading the files for Linux of ${version}…`);
      const { appImage, deb } = downloadLinux(version, run, work);
      updateSign(appImage, env);
      updateSign(deb, env);
      pieces.linux = { appImage, appImageSignature: `${appImage}.sig`, deb, debSignature: `${deb}.sig` };
    }
    layOut(version, pieces, notes, "Alder'Hand");
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
} else {
  needVersion();
  needSite();
  const notes = updateNotes(version);
  const env = updateKeyEnv();
  setVersions();
  const installer = buildInstaller(version, { env, updaterArtifacts: true });
  const signatureFile = `${installer}.sig`;
  if (!existsSync(signatureFile)) fail(`no update signature next to the installer (${signatureFile})`);
  layOut(version, { windows: { installer, signature: signatureFile } }, notes);
  console.log("This installer has no code signature: Windows warns before installing it.");
}
