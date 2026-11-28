// Builds a signed release and lays it out for armarius.app.
//
//   node scripts/release.mjs <version> [--notes "What changed"] [--site <path to armarius-site>]
//
// 1. Sets <version> in package.json, src-tauri/tauri.conf.json and src-tauri/Cargo.toml.
// 2. Builds the Windows installer with its update signature (Tauri's updater artifacts). The
//    private key is read from TAURI_SIGNING_PRIVATE_KEY (the key itself or the path to its file),
//    by default ~/.tauri/armarius.key; its password from TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
// 3. Copies the installer into <site>/releases/<version>/ and writes, next to it:
//    - releases/latest.json: what the application asks at start (Tauri's format, with the signature);
//    - releases/downloads.json: what the website's download box shows.
// Then build the site (node build.mjs in armarius-site) and upload dist/ as usual.
// Nothing is uploaded or committed by this script.

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const SITE_URL = "https://armarius.app";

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
const version = positional[0];
const notes = options["--notes"] ?? "";
const site = resolve(options["--site"] ?? join(ROOT, "..", "armarius-site"));
const configOverride = options["--config"]; // for tests only: a JSON merged into tauri.conf.json at build time

if (!version || !/^\d+\.\d+\.\d+$/.test(version)) fail("give the new version, e.g. node scripts/release.mjs 0.2.0");
if (!existsSync(join(site, "build.mjs"))) fail(`no website found at ${site} (use --site <path>)`);

// ---------- the signing key ----------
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

// The password is checked now, on a scratch file, rather than after a build of several minutes.
const probe = join(tmpdir(), `armarius-key-check-${process.pid}.txt`);
writeFileSync(probe, "Armarius\n");
let keyProblem = null;
try {
  execFileSync("pnpm", ["tauri", "signer", "sign", `"${probe}"`], {
    cwd: ROOT, env, stdio: "pipe", shell: process.platform === "win32",
  });
} catch (e) {
  const said = `${e.stderr ?? ""}${e.stdout ?? ""}`;
  keyProblem = /password/i.test(said) ? "wrong password for the signing key: nothing was built" : `the signing key could not be used: ${said.trim()}`;
}
rmSync(probe, { force: true });
rmSync(`${probe}.sig`, { force: true });
if (keyProblem) fail(keyProblem);

const conf = JSON.parse(readFileSync(join(ROOT, "src-tauri/tauri.conf.json"), "utf8"));
if (!conf.plugins?.updater?.pubkey && !configOverride) {
  fail("plugins.updater.pubkey is empty in tauri.conf.json: put the public key there first, or the application will refuse its own updates");
}

// ---------- the version, in the three places that hold it ----------
function setVersion(file, pattern, replacement) {
  const path = join(ROOT, file);
  const text = readFileSync(path, "utf8");
  if (!pattern.test(text)) fail(`no version found in ${file}`);
  writeFileSync(path, text.replace(pattern, replacement));
}
setVersion("package.json", /"version":\s*"[^"]+"/, `"version": "${version}"`);
setVersion("src-tauri/tauri.conf.json", /"version":\s*"[^"]+"/, `"version": "${version}"`);
setVersion("src-tauri/Cargo.toml", /^version\s*=\s*"[^"]+"/m, `version = "${version}"`);

// ---------- build ----------
// A signature left by an earlier build must never be taken for this one's.
rmSync(join(ROOT, `src-tauri/target/release/bundle/nsis/Armarius_${version}_x64-setup.exe.sig`), { force: true });
// The cover engine's library goes into the installer, beside the program (folder/ncnn.rs), with
// the licences of the library and of the model built into Armarius.
execFileSync(process.execPath, [join(ROOT, "scripts", "fetch-engine.mjs")], { cwd: ROOT, stdio: "inherit" });
const engine = Object.fromEntries(["ncnn.dll", "ncnn-LICENSE.txt", "Real-ESRGAN-LICENSE.txt"].map((f) => [`engine/${f}`, `engine/${f}`]));
const extra = configOverride ? JSON.parse(configOverride) : {};
const buildConfig = { ...extra, bundle: { ...(extra.bundle ?? {}), resources: { ...engine, ...(extra.bundle?.resources ?? {}) }, createUpdaterArtifacts: true } };
// Passed as a file: on Windows the shell would strip the quotes of inline JSON.
const buildConfigFile = join(tmpdir(), `armarius-release-${process.pid}.json`);
writeFileSync(buildConfigFile, JSON.stringify(buildConfig));
console.log(`Building Armarius ${version}…`);
try {
  execFileSync("pnpm", ["tauri", "build", "--bundles", "nsis", "--config", `"${buildConfigFile}"`], {
    cwd: ROOT, env, stdio: "inherit", shell: process.platform === "win32",
  });
} finally {
  rmSync(buildConfigFile, { force: true });
}

// ---------- lay out the release ----------
const bundleDir = join(ROOT, "src-tauri/target/release/bundle/nsis");
const installer = readdirSync(bundleDir).find((f) => f === `Armarius_${version}_x64-setup.exe`);
if (!installer) fail(`installer not found in ${bundleDir}`);
const signatureFile = join(bundleDir, `${installer}.sig`);
if (!existsSync(signatureFile)) fail(`no update signature next to the installer (${signatureFile})`);

const out = join(site, "releases");
const versionDir = join(out, version);
mkdirSync(versionDir, { recursive: true });
copyFileSync(join(bundleDir, installer), join(versionDir, installer));
copyFileSync(signatureFile, join(versionDir, `${installer}.sig`));

const path = `/releases/${version}/${installer}`;
const now = new Date();
writeFileSync(join(out, "latest.json"), JSON.stringify({
  version,
  notes,
  pub_date: now.toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: {
    "windows-x86_64": { signature: readFileSync(signatureFile, "utf8").trim(), url: `${SITE_URL}${path}` },
  },
}, null, 2) + "\n");
writeFileSync(join(out, "downloads.json"), JSON.stringify({
  version,
  date: now.toISOString().slice(0, 10),
  files: { windows: { url: path, size: statSync(join(versionDir, installer)).size } },
}, null, 2) + "\n");

console.log(`
Armarius ${version} is ready in ${versionDir}
  latest.json and downloads.json written in ${out}
Next: commit the version change here, then in ${site}: node build.mjs, and upload dist/ with FileZilla.`);
