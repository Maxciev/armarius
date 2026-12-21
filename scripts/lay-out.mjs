// How a release is laid out in the website's folder (release.mjs, `publish`): each system's files in
// releases/<version>/, what the updater reads (latest.json) and what the download box shows
// (downloads.json). Apart from release.mjs, so that its tests run nothing else.

import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const SITE_URL = "https://armarius.app";
export const SYSTEMS = ["windows", "macos", "linux"];

export const installerName = (v) => `Armarius_${v}_x64-setup.exe`;
export const macImageName = (v) => `Armarius_${v}_universal.dmg`;
/** The application alone, packed: what the updater downloads on a Mac. */
export const macUpdateName = (v) => `Armarius_${v}_universal.app.tar.gz`;
/** For Linux: the file that runs as it is, which the updater replaces, and the Debian package. */
export const appImageName = (v) => `Armarius_${v}_amd64.AppImage`;
export const debName = (v) => `Armarius_${v}_amd64.deb`;

/**
 * The systems `publish` lays out when none is named (`--only`). Linux from version 0.9.2 on, the
 * first it is published with, as a trial; an older version takes it only by its name.
 */
export function usualSystems(v) {
  const [major, minor, patch] = v.split(".").map(Number);
  return SYSTEMS.filter((system) => system !== "linux" || major * 1e6 + minor * 1e3 + patch >= 9002);
}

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
function downloadsBefore(site, file, v, pieces) {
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
 * `site`: the website's folder. `pieces`: per system, the files to publish. Windows: { installer, signature }. macOS: { image,
 * update, signature } (the disk image a person downloads, the archive the updater downloads and
 * its signature). Linux: { appImage, appImageSignature, deb, debSignature } (each is what a person
 * downloads and what the updater does). A system that is not in `pieces` keeps its lines when the files are already of
 * this version. When they are of the release before, the website keeps that system's download
 * (downloads.json), and the updater is told nothing for it (latest.json): that file has one
 * version for every system, and an application told of this version with the files of the one
 * before would install itself again at each start. `signedBy`: who signed the code, written in
 * downloads.json for the website.
 */
export function layOut(site, v, pieces, notes, signedBy = null) {
  const out = join(site, "releases");
  const versionDir = join(out, v);
  mkdirSync(versionDir, { recursive: true });
  const now = new Date();
  const latest = sameVersion(join(out, "latest.json"), v, { version: v, notes: "", pub_date: now.toISOString().replace(/\.\d{3}Z$/, "Z"), platforms: {} });
  const before = downloadsBefore(site, join(out, "downloads.json"), v, pieces);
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
