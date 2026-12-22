// The window's rule for pictures (`img-src` in tauri.conf.json) names its hosts (session 75b,
// docs/AUDIT.md). Until then it let in any address of the web, `http:` and `https:`, and a book's
// frames inherit the window's rules: a picture a book named elsewhere was fetched while it was read.
// The pictures the page itself fetches from the web are the covers proposed (the cover viewer, "To
// organize"), from the hosts the covers may be downloaded from (`COVER_HOSTS` in folder/apply.rs,
// read here, not changed): the rule is that list, each host with the hosts under it, as
// `host_allowed` reads it. Open Library's covers come from archive.org (ia….us.archive.org) after
// two redirections, which the rule must let through too: archive.org is in the list.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const pictures: string[] = config.app.security.csp["img-src"].split(/\s+/);
const apply = readFileSync(new URL("../src-tauri/src/folder/apply.rs", import.meta.url), "utf8");
const coverHosts = [...(apply.match(/const COVER_HOSTS: \[&str; \d+\] = \[([^\]]*)\]/)?.[1] ?? "").matchAll(/"([^"]+)"/g)].map((m) => m[1]);

describe("the window's rule for pictures", () => {
  it("lets in no address of the plain web, nor any of the web at large", () => {
    expect(pictures).not.toContain("http:");
    expect(pictures).not.toContain("https:");
    expect(pictures.filter((p) => p.startsWith("http://"))).toEqual(["http://asset.localhost"]);
  });

  it("names the hosts covers are downloaded from, and no other", () => {
    expect(coverHosts.length).toBeGreaterThan(3);
    expect(pictures.filter((p) => p.startsWith("https://"))).toEqual(coverHosts.flatMap((host) => [`https://${host}`, `https://*.${host}`]));
  });

  it("still lets in the window's own pictures", () => {
    for (const own of ["'self'", "asset:", "http://asset.localhost", "blob:", "data:"]) expect(pictures).toContain(own);
  });
});
