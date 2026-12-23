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
//       Linux (an AppImage and a Debian package) is laid out with the two others from version
//       0.9.2 on, as a trial (docs/AUDIT.md, session 72); for an older one, with --only linux alone.
//       A system this release does not bring keeps, on the website, the download of the release
//       before (downloads.json, with its own version); the updater is told nothing for it.
//       The run must be the one the push of the tag started, and have built the commit the tag
//       names on GitHub: any other (a build started by hand, on main or elsewhere) is refused
//       before anything is downloaded or signed. --run names it, when the tag has more than one
//       (the latest is taken otherwise); its jobs can be run again (gh run rerun <id> --job <job>,
//       or --failed), which keeps it the tag's run. When the Mac's files are missing, publish says
//       which job to run again: the program's first attempt when no Mac compiled it (no approval
//       asked until one has), the job "macos" when one did.
//
//   node scripts/release.mjs build
//       Builds the version in tauri.conf.json, without the update signature: what the workflow
//       runs. On Windows, the installer; on a Mac, the application for Apple silicon and Intel
//       at once and its disk image (compile, then bundle). On Linux, the AppImage and the Debian
//       package.
//
//   node scripts/release.mjs compile
//   node scripts/release.mjs bundle
//       On a Mac, the two halves of build, which the workflow runs on two Macs: compile makes the
//       program alone, with no secret; bundle makes the application and its disk image from it,
//       without compiling again, and Tauri signs them when the certificate is given.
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
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { appImageName, debName, installerName, layOut, macImageName, macUpdateName, SYSTEMS, usualSystems } from "./lay-out.mjs";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const WORKFLOW = "release.yml";
const SIGNED_ARTIFACT = "Armarius-signed";
/** What the workflow keeps of a Mac build signed with the Developer ID and notarized. */
const MAC_ARTIFACT = "Armarius-macos";
/** What it keeps for Linux: the AppImage and the Debian package. */
const LINUX_ARTIFACT = "Armarius-linux";
/** The publisher written in Armarius's code signing certificates (Azure Artifact Signing). */
const SIGNER = "CN=Alder'Hand";
const BUNDLE_DIR = join(ROOT, "src-tauri/target/release/bundle/nsis");
/** One application for Apple silicon and Intel. */
const MAC_TARGET = "universal-apple-darwin";
const MAC_BUNDLE_DIR = join(ROOT, "src-tauri/target", MAC_TARGET, "release/bundle");
/** The program `compile` leaves, from which `bundle` makes the application. */
const MAC_PROGRAM = join(ROOT, "src-tauri/target", MAC_TARGET, "release/Armarius");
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
const COMMANDS = ["prepare", "notes", "publish", "build", "compile", "bundle", "pack"];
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
  // (quoted for the shell, which Windows alone needs to start pnpm)
  execFileSync("pnpm", ["tauri", "signer", "sign", shell ? `"${file}"` : file], { cwd: ROOT, env, stdio: "pipe", shell });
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

/**
 * On a Mac, Tauri with what the Mac's build is given: the cover engine's library goes among the
 * application's own (Contents/Frameworks), where Tauri signs it with the application, as Apple
 * asks; the licences go in its resources.
 */
function tauriMac(args) {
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
  try {
    execFileSync("pnpm", ["tauri", ...args, "--target", MAC_TARGET, "--config", buildConfigFile], { cwd: ROOT, stdio: "inherit" });
  } finally {
    rmSync(buildConfigFile, { force: true });
  }
}
/**
 * On a Mac: the program alone, for Apple silicon and Intel at once, with the window's pages inside
 * it; no application, nothing signed. The release workflow makes it on a Mac that holds no secret.
 */
function compileMac(v) {
  console.log(`Compiling Armarius ${v} for macOS…`);
  tauriMac(["build", "--no-bundle"]);
  if (!existsSync(MAC_PROGRAM)) fail(`program not found: ${MAC_PROGRAM}`);
  return MAC_PROGRAM;
}
/**
 * On a Mac, after `compile` (here or on another Mac, its program put back in the same place): the
 * application and its disk image, which Tauri signs with the certificate when it is given
 * (APPLE_CERTIFICATE), ad hoc with APPLE_SIGNING_IDENTITY="-". Nothing is compiled again.
 */
function bundleMac(v) {
  if (!existsSync(MAC_PROGRAM)) fail(`no program at ${MAC_PROGRAM}: run node scripts/release.mjs compile first`);
  console.log(`Making the application of Armarius ${v} and its disk image…`);
  tauriMac(["bundle", "--bundles", "app,dmg"]);
  const image = join(MAC_BUNDLE_DIR, "dmg", macImageName(v));
  if (!existsSync(image)) fail(`disk image not found in ${join(MAC_BUNDLE_DIR, "dmg")}`);
  return image;
}
/** On a Mac: the two at once. */
function buildMac(v) {
  compileMac(v);
  return bundleMac(v);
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
/**
 * gh, the GitHub CLI. ARMARIUS_GH_STANDIN names a script that answers in its place: for the tests
 * only (scripts/release.test.mjs), which must never ask the real repository.
 */
function gh(args, { orElse } = {}) {
  const standIn = process.env.ARMARIUS_GH_STANDIN;
  try {
    return execFileSync(standIn ? process.execPath : "gh", standIn ? [standIn, ...args] : args, { cwd: ROOT, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  } catch (e) {
    if (e.code === "ENOENT") fail("the GitHub CLI (gh) is needed: https://cli.github.com, then gh auth login");
    const said = `${e.stderr ?? ""}`.trim() || e.message;
    if (orElse) fail(orElse(said));
    fail(`gh ${args.join(" ")}: ${said}`);
  }
}
const short = (sha) => `${sha ?? "?"}`.slice(0, 7);
/**
 * The run of the workflow the files come from: the run the push of the tag v<version> started, or
 * the one named with --run, which must be that same kind of run. Its files are signed for the
 * updater on its word: a run started by hand (on main, which signs too, or on any branch), or one
 * that built another commit than the tag's, is refused before anything is downloaded or signed.
 */
function releaseRun(v) {
  const tag = `v${v}`;
  let id = runId;
  if (!id) {
    const runs = JSON.parse(gh(["run", "list", "--workflow", WORKFLOW, "--branch", tag, "--event", "push", "--limit", "1", "--json", "databaseId"]));
    if (!runs.length) fail(`no run of ${WORKFLOW} started by the push of the tag ${tag}: push it first (git push origin ${tag})`);
    id = String(runs[0].databaseId);
  }
  const run = JSON.parse(gh(["run", "view", id, "--json", "databaseId,status,url,workflowName,jobs,event,headBranch,headSha"]));
  if (run.workflowName !== "Release") fail(`run ${id} is a run of "${run.workflowName}", not of the release workflow: ${run.url}`);
  // what GitHub says the tag is now (an annotated tag is followed to its commit)
  const commit = gh(["api", `repos/{owner}/{repo}/commits/refs/tags/${tag}`, "--jq", ".sha"], {
    orElse: (said) => `the tag ${tag} is not on GitHub (${said}): push it first (git push origin ${tag})`,
  }).trim();
  const differs = [];
  if (run.event !== "push") differs.push(`it was started by ${run.event === "workflow_dispatch" ? "hand" : `"${run.event}"`}, not by the push of the tag`);
  if (run.headBranch !== tag) differs.push(`it built ${run.headBranch}, not the tag ${tag}`);
  if (run.headSha !== commit) differs.push(`it built the commit ${short(run.headSha)}, and the tag ${tag} is the commit ${short(commit)}`);
  if (differs.length) fail(`run ${id} is not the run of the tag ${tag}: ${differs.join("; ")}. Nothing was downloaded nor signed: ${run.url}`);
  console.log(`Run ${id}: the push of the tag ${tag}, commit ${short(commit)}.`);
  if (run.status !== "completed") fail(`the build is not finished (${run.status}): ${run.url}`);
  const kept = gh(["api", `repos/{owner}/{repo}/actions/runs/${id}/artifacts`, "--jq", ".artifacts[].name"])
    .split(/\r?\n/)
    .filter(Boolean);
  return { ...run, kept };
}
/**
 * How to have the Mac's files made again in this run, when they are not there. The workflow
 * compiles the program outside the environment "release" ("macos-compile-1" to "-4", the next one
 * started only when GitHub lent the one before no Mac), then makes and signs the application in it
 * ("macos", which asks for the approval). So: when no attempt compiled the program, the first one
 * again, which asks for no approval until a program is there; when one did, "macos" alone, which
 * asks for it again. Never `--failed`, which would also run again a failed job of Windows, and ask
 * for its approval.
 */
function macAgain(run) {
  const compiled = run.jobs.some((j) => /^macos-compile-\d+$/.test(j.name) && j.conclusion === "success");
  const job = run.jobs.find((j) => j.name === (compiled ? "macos" : "macos-compile-1"));
  if (!job?.databaseId) return `gh run rerun ${run.databaseId} --failed`;
  return `gh run rerun ${run.databaseId} --job ${job.databaseId} (${compiled ? "the program is compiled: this asks for the approval again" : "no Mac compiled the program: this asks for no approval until one has"})`;
}
/** Why a system's files cannot be taken from this run, or null when they can. */
function unavailable(run, system) {
  const job = run.jobs.find((j) => j.name === system);
  if (!job) {
    if (system === "macos" && run.jobs.some((j) => j.name === "macos-compile-1")) return `no Mac application was made in this run; to make it: ${macAgain(run)}`;
    return `this run built nothing for ${system}`;
  }
  if (job.conclusion !== "success") {
    if (system === "macos") return `the Mac application was not made (${job.conclusion}); to make it: ${macAgain(run)}`;
    return `the ${system} build did not succeed (${job.conclusion})`;
  }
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
} else if (command === "compile" || command === "bundle") {
  if (process.platform !== "darwin") fail(`${command} is for the Mac application: run it on a Mac (elsewhere, build)`);
  if (command === "compile") compileMac(readConf().version);
  else bundleMac(readConf().version);
} else if (command === "pack") {
  if (process.platform !== "darwin") fail("pack is for the Mac application: run it on a Mac");
  packMac(readConf().version);
} else if (command === "publish") {
  needVersion();
  needSite();
  const wanted = only ? [only] : usualSystems(version);
  if (wanted.includes("windows") && process.platform !== "win32") fail("publish checks the installer's code signature with Windows: run it on Windows");
  const notes = updateNotes(version);
  // The run first: one that is not the tag's is refused before the key's password is asked.
  const run = releaseRun(version);
  // Without --only, Windows must be there; the Mac and Linux join when the run built them. (Before
  // the key's password too: what is missing is said without asking for it.)
  const pieces = {};
  for (const system of wanted) {
    const why = unavailable(run, system);
    if (!why) pieces[system] = true;
    else if (only || system === "windows") fail(`${why}: ${run.url}`);
    else
      console.log(
        `Nothing for ${system} in this release: ${why}. It can join later: ${system === "macos" ? "once made" : `gh run rerun ${run.databaseId} --failed`}, node scripts/release.mjs publish ${version} --only ${system} --run ${run.databaseId}`,
      );
  }
  const env = updateKeyEnv();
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
    layOut(site, version, pieces, notes, "Alder'Hand");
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
  layOut(site, version, { windows: { installer, signature: signatureFile } }, notes);
  console.log("This installer has no code signature: Windows warns before installing it.");
}
