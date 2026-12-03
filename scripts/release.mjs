// Releases of Armarius for Windows, laid out for armarius.app.
//
// The installer is built on GitHub and code-signed there with Azure Artifact Signing, in the name
// of Alder'Hand (so that Windows shows a known publisher); the update signature is made here, with
// the maintainer's key.
//
//   node scripts/release.mjs prepare <version>
//       Sets <version> in package.json, src-tauri/tauri.conf.json, src-tauri/Cargo.toml and
//       src-tauri/Cargo.lock, and says how to commit, tag and push: pushing the tag vX.Y.Z starts
//       .github/workflows/release.yml, which builds and signs the installer.
//
//   node scripts/release.mjs publish <version> [--notes "What changed"] [--site <path>]
//       Downloads the signed installer that the workflow kept for the tag v<version> (with the
//       GitHub CLI, gh), checks its code signature, signs it for the updater and copies it into
//       <site>/releases/<version>/, with releases/latest.json (what the application asks at
//       start) and releases/downloads.json (what the website's download box shows).
//
//   node scripts/release.mjs build
//       Builds the installer of the version in tauri.conf.json, without the update signature:
//       what the workflow runs.
//
//   node scripts/release.mjs <version> [--notes "…"] [--site <path>]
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
/** The publisher written in Armarius's code signing certificates (Azure Artifact Signing). */
const SIGNER = "CN=Alder'Hand";
const BUNDLE_DIR = join(ROOT, "src-tauri/target/release/bundle/nsis");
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
const COMMANDS = ["prepare", "publish", "build"];
const command = COMMANDS.includes(positional[0]) ? positional[0] : "local";
const version = command === "local" ? positional[0] : positional[1];
const notes = options["--notes"] ?? "";
const site = resolve(options["--site"] ?? join(ROOT, "..", "armarius-site"));
const configOverride = options["--config"]; // for tests only: a JSON merged into tauri.conf.json at build time

const installerName = (v) => `Armarius_${v}_x64-setup.exe`;
const readConf = () => JSON.parse(readFileSync(join(ROOT, "src-tauri/tauri.conf.json"), "utf8"));

function needVersion() {
  if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
    fail(`give the version, e.g. node scripts/release.mjs ${command === "local" ? "" : `${command} `}0.2.1`);
  }
}
function needSite() {
  if (!existsSync(join(site, "build.mjs"))) fail(`no website found at ${site} (use --site <path>)`);
}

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
function buildInstaller(v, { env = process.env, updaterArtifacts = false } = {}) {
  // A signature left by an earlier build must never be taken for this one's.
  rmSync(join(BUNDLE_DIR, `${installerName(v)}.sig`), { force: true });
  // The cover engine's library goes into the installer, beside the program (folder/ncnn.rs), with
  // the licences of the library and of the model built into Armarius.
  execFileSync(process.execPath, [join(ROOT, "scripts", "fetch-engine.mjs")], { cwd: ROOT, stdio: "inherit" });
  const engine = Object.fromEntries(["ncnn.dll", "ncnn-LICENSE.txt", "Real-ESRGAN-LICENSE.txt"].map((f) => [`engine/${f}`, `engine/${f}`]));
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
function downloadSigned(v, into) {
  const tag = `v${v}`;
  const runs = JSON.parse(gh(["run", "list", "--workflow", WORKFLOW, "--branch", tag, "--limit", "1", "--json", "databaseId,status,conclusion,url"]));
  if (!runs.length) fail(`no run of ${WORKFLOW} for the tag ${tag}: push it first (git push origin ${tag})`);
  const run = runs[0];
  if (run.status !== "completed") fail(`the build of ${tag} is not finished (${run.status}): ${run.url}`);
  if (run.conclusion !== "success") fail(`the build of ${tag} did not succeed (${run.conclusion}): ${run.url}`);
  gh(["run", "download", String(run.databaseId), "--name", SIGNED_ARTIFACT, "--dir", into]);
  const installer = join(into, installerName(v));
  if (!existsSync(installer)) fail(`the run of ${tag} kept no signed installer (did the signing step run?): ${run.url}`);
  return installer;
}

// ---------- lay out the release ----------
/** `signedBy`: who signed the installer's code, written in downloads.json for the website. */
function layOut(v, installer, signatureFile, signedBy = null) {
  const out = join(site, "releases");
  const versionDir = join(out, v);
  mkdirSync(versionDir, { recursive: true });
  const name = installerName(v);
  copyFileSync(installer, join(versionDir, name));
  copyFileSync(signatureFile, join(versionDir, `${name}.sig`));

  const path = `/releases/${v}/${name}`;
  const now = new Date();
  writeFileSync(
    join(out, "latest.json"),
    JSON.stringify(
      {
        version: v,
        notes,
        pub_date: now.toISOString().replace(/\.\d{3}Z$/, "Z"),
        platforms: {
          "windows-x86_64": { signature: readFileSync(signatureFile, "utf8").trim(), url: `${SITE_URL}${path}` },
        },
      },
      null,
      2,
    ) + "\n",
  );
  writeFileSync(
    join(out, "downloads.json"),
    JSON.stringify(
      {
        version: v,
        date: now.toISOString().slice(0, 10),
        files: { windows: { url: path, size: statSync(join(versionDir, name)).size } },
        ...(signedBy ? { signedBy } : {}),
      },
      null,
      2,
    ) + "\n",
  );

  console.log(`
Armarius ${v} is ready in ${versionDir}
  latest.json and downloads.json written in ${out}
Next, in ${site}: node build.mjs, and upload dist/ with FileZilla.`);
}

// ---------- commands ----------
if (command === "prepare") {
  needVersion();
  setVersions();
  console.log(`
Version ${version} set in package.json, tauri.conf.json, Cargo.toml and Cargo.lock.
Next:
  git commit -am "Release ${version}"
  git tag v${version}
  git push origin main v${version}
GitHub then builds the installer and signs it (Actions → Release). When the build is green:
  node scripts/release.mjs publish ${version} --notes "What changed"`);
} else if (command === "build") {
  buildInstaller(readConf().version);
} else if (command === "publish") {
  needVersion();
  needSite();
  if (process.platform !== "win32") fail("publish checks the code signature with Windows: run it on Windows");
  const env = updateKeyEnv();
  const work = join(tmpdir(), `armarius-publish-${process.pid}`);
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true });
  try {
    console.log(`Downloading the signed installer of v${version}…`);
    const installer = downloadSigned(version, work);
    const signature = codeSignature(installer);
    if (signature.status !== "Valid") fail(`the installer's code signature is not valid: ${signature.status} (${signature.message})`);
    if (!`${signature.subject}`.includes(SIGNER)) fail(`the installer is signed by ${signature.subject}, not by ${SIGNER}`);
    console.log(`Code signature valid: ${signature.subject}`);
    // after the code signature, which changes the file: the updater checks the file as served
    updateSign(installer, env);
    layOut(version, installer, `${installer}.sig`, "Alder'Hand");
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
} else {
  needVersion();
  needSite();
  const env = updateKeyEnv();
  setVersions();
  const installer = buildInstaller(version, { env, updaterArtifacts: true });
  const signatureFile = `${installer}.sig`;
  if (!existsSync(signatureFile)) fail(`no update signature next to the installer (${signatureFile})`);
  layOut(version, installer, signatureFile);
  console.log("This installer has no code signature: Windows warns before installing it.");
}
