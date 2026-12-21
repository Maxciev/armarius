// @vitest-environment node
// How a release is laid out for the website and the updater (session 72 of the audit): made-up
// files in a folder made for the test; nothing is signed, downloaded nor sent.
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { layOut, usualSystems } from "./lay-out.mjs";

let work, site;
beforeEach(() => {
  work = mkdtempSync(join(tmpdir(), "armarius-lay-out-"));
  site = join(work, "site");
  mkdirSync(site);
  vi.spyOn(console, "log").mockImplementation(() => {});
});
afterEach(() => {
  vi.restoreAllMocks();
  rmSync(work, { recursive: true, force: true });
});

/** A file of `work` that holds its own name. */
function file(name) {
  const path = join(work, name);
  writeFileSync(path, name);
  return path;
}
const windows = () => ({ installer: file("setup"), signature: file("setup.sig") });
const macos = () => ({ image: file("image"), update: file("update"), signature: file("update.sig") });
const linux = () => ({ appImage: file("AppImage"), appImageSignature: file("AppImage.sig"), deb: file("deb"), debSignature: file("deb.sig") });
const written = (name) => JSON.parse(readFileSync(join(site, "releases", name), "utf8"));

describe("a release laid out", () => {
  it("takes Linux with the two others from 0.9.2 on, and not before", () => {
    expect(usualSystems("0.9.1")).toEqual(["windows", "macos"]);
    for (const v of ["0.9.2", "0.9.10", "0.10.0", "1.0.0"]) expect(usualSystems(v)).toEqual(["windows", "macos", "linux"]);
  });

  it("names the three systems, each to the updater and to the website", () => {
    layOut(site, "0.9.2", { windows: windows(), macos: macos(), linux: linux() }, "One.\nTwo.", "Alder'Hand");
    const at = "/releases/0.9.2/Armarius_0.9.2_";
    const { version, files, signedBy } = written("downloads.json");
    expect(version).toBe("0.9.2");
    expect(signedBy).toBe("Alder'Hand");
    expect(files.windows).toEqual({ url: `${at}x64-setup.exe`, size: 5 });
    expect(files.macos).toEqual({ url: `${at}universal.dmg`, size: 5 });
    // the AppImage where the website looks for a system's file, the package inside it
    expect(files.linux).toEqual({ url: `${at}amd64.AppImage`, size: 8, deb: { url: `${at}amd64.deb`, size: 3 } });

    const latest = written("latest.json");
    expect(latest.notes).toBe("One.\nTwo.");
    expect(Object.keys(latest.platforms).sort()).toEqual(["darwin-aarch64", "darwin-x86_64", "linux-x86_64", "linux-x86_64-appimage", "linux-x86_64-deb", "windows-x86_64"]);
    // an update replaces a file by one of its own kind
    expect(latest.platforms["linux-x86_64-deb"]).toEqual({ signature: "deb.sig", url: `https://armarius.app${at}amd64.deb` });
    expect(latest.platforms["linux-x86_64"]).toEqual({ signature: "AppImage.sig", url: `https://armarius.app${at}amd64.AppImage` });
    // every address of the two lists is a file laid out
    const urls = [...Object.values(latest.platforms).map((p) => p.url.replace("https://armarius.app", "")), files.windows.url, files.macos.url, files.linux.url, files.linux.deb.url];
    for (const url of urls) expect(readFileSync(join(site, url), "utf8")).not.toBe("");
  });

  it("lets Linux join a release already laid out, and signs it in nobody's name", () => {
    layOut(site, "0.9.2", { linux: linux() }, "One.", "Alder'Hand");
    expect(written("downloads.json").signedBy).toBeUndefined();
    layOut(site, "0.9.2", { windows: windows() }, "One.", "Alder'Hand");
    expect(Object.keys(written("downloads.json").files).sort()).toEqual(["linux", "windows"]);
    expect(Object.keys(written("latest.json").platforms)).toContain("linux-x86_64-deb");
  });

  it("keeps a system's download of the release before, with its version, and tells the updater nothing for it", () => {
    layOut(site, "0.9.2", { windows: windows(), linux: linux() }, "One.");
    layOut(site, "0.9.3", { windows: windows() }, "Two.");
    const kept = written("downloads.json").files.linux;
    expect(kept.version).toBe("0.9.2");
    expect(kept.url).toBe("/releases/0.9.2/Armarius_0.9.2_amd64.AppImage");
    expect(kept.deb.url).toBe("/releases/0.9.2/Armarius_0.9.2_amd64.deb");
    expect(Object.keys(written("latest.json").platforms)).toEqual(["windows-x86_64"]);
  });
});
